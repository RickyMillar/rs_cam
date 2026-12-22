/** The large 3D view behind the panels. */

import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { DoubleSide, Mesh, MeshBasicMaterial, PlaneGeometry } from 'three';
import type { Setup, Snapshot, Toolpath } from '../api/types';
import { gesture } from '../lib/gesture';
import { clamp } from '../lib/format';
import { useStock } from '../setup/data';
import { playback, moveAt, spanAt, timeOf, usePlay } from '../sim/playback';
import { placeIn } from '../sim/toolPlace';
import { toolpathOf, useSnap } from '../state/server';
import { useSettled } from '../state/settled';
import { ui, useUi } from '../state/ui';
import { Icon } from '../ui/Icon';
import { axes, box, boxEdges, COLOURS, grid, path, type PathObject, pin, solid, tool, type ToolShape } from './bodies';
import { type BulkRead, loadBulk, sources, useBulk } from './bulkCache';
import { camera, fitDistance, useCamera, views } from './camera';
import { Cube } from './Cube';
import { drafts, useDrafts } from './drafts';
import { useDrawingPick, useDrawings } from './drawing';
import { pathSource, stockSource, turnOf } from './scene';
import { type Free, Stage } from './stage';
import { ViewBar } from './ViewBar';

const FAR = -1e6;

/** The part of the page that the panels cover. */
function covered(): Free {
  if (ui.get().clean) return { left: 0, top: 0, right: 0, bottom: 0 };
  const rect = (q: string) => document.querySelector(q)?.getBoundingClientRect();
  const insp = rect('.insp');
  const strip = rect('#runp,#timep,#outp,#setupp');
  const bar = rect('#vb') ?? rect('#top');
  return {
    left: 0,
    top: bar ? bar.bottom : 0,
    right: insp?.width ? innerWidth - insp.left : 0,
    bottom: strip?.width ? innerHeight - strip.top : 0,
  };
}

function useStage() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [stage, setStage] = useState<Stage | null>(null);
  useEffect(() => {
    if (!canvas.current) return;
    const s = new Stage(canvas.current);
    setStage(s);
    const place = () => {
      s.resize(innerWidth, innerHeight);
      s.setFree(covered());
    };
    place();
    const watch = new ResizeObserver(place);
    for (const e of document.querySelectorAll('.p')) watch.observe(e);
    const panels = new MutationObserver(() => {
      watch.disconnect();
      for (const e of document.querySelectorAll('.p')) watch.observe(e);
      place();
    });
    const root = canvas.current.parentElement;
    if (root) panels.observe(root, { childList: true });
    addEventListener('resize', place);
    const pose = () => s.setPose(camera.get().pose);
    pose();
    const stops = [camera.subscribe(pose), ui.subscribe(() => s.setFree(covered()))];
    return () => {
      for (const f of stops) f();
      watch.disconnect();
      panels.disconnect();
      removeEventListener('resize', place);
      s.close();
    };
  }, []);
  return { canvas, stage };
}

function useFit(stage: Stage | null, snap: Snapshot, setup: Setup | null) {
  const count = useCamera((s) => s.fit);
  const size = setup?.stock ?? snap.project.stock;
  const [x, y, z] = size;
  useEffect(() => {
    if (!stage || !(x > 0 && y > 0)) return;
    const go = () =>
      views.set({
        target: [x / 2, y / 2, z / 2],
        distance: fitDistance([x, y, z], camera.get().pose.pitch, stage.freeSize()),
      });
    go();
    // The panels get their size after the first draw.
    const timer = setTimeout(go, 60);
    return () => clearTimeout(timer);
  }, [stage, count, x, y, z, snap.project.path]);
}

/** The drag turns the view, `Shift` or the right button moves it, and the wheel zooms. */
function useMouse(stage: Stage | null, root: React.RefObject<HTMLElement | null>) {
  useEffect(() => {
    const e = root.current;
    if (!e || !stage) return;
    const down = (d: PointerEvent) => {
      if (!(d.target instanceof HTMLCanvasElement) || d.target.id !== 'gl' || drafts.press(d, stage)) return;
      const from = camera.get().pose;
      const move = d.shiftKey || d.button === 2;
      gesture(d, {
        min: 3,
        cursor: move ? 'move' : 'grabbing',
        move: (m) => {
          const [dx, dy] = [m.clientX - d.clientX, m.clientY - d.clientY];
          if (!move) {
            return views.set({ yaw: from.yaw - dx * 0.008, pitch: clamp(from.pitch + dy * 0.008, -Math.PI / 2, Math.PI / 2) });
          }
          const k = stage.scale();
          const [cy, sy, cp, sp] = [Math.cos(from.yaw), Math.sin(from.yaw), Math.cos(from.pitch), Math.sin(from.pitch)];
          const [x, y, z] = from.target;
          views.set({ target: [x - dx * k * cy - dy * k * sy * sp, y - dx * k * sy + dy * k * cy * sp, z + dy * k * cp] });
        },
        end: (moved) => {
          if (!moved && d.button === 0) drafts.click(d, stage);
        },
        cancel: () => views.set(from),
      });
    };
    const wheel = (w: WheelEvent) => {
      if (!(w.target instanceof HTMLCanvasElement) || w.target.id !== 'gl') return;
      w.preventDefault();
      const { distance } = camera.get().pose;
      views.set({ distance: clamp(distance * 1.0012 ** w.deltaY, 5, 5e4) });
    };
    const menu = (m: Event) => m.preventDefault();
    e.addEventListener('pointerdown', down);
    e.addEventListener('wheel', wheel, { passive: false });
    e.addEventListener('contextmenu', menu);
    return () => {
      e.removeEventListener('pointerdown', down);
      e.removeEventListener('wheel', wheel);
      e.removeEventListener('contextmenu', menu);
    };
  }, [stage, root]);
}

/** The handle of the section. It moves the cut plane from the front to the back. */
function Grip({ stage, setup }: { stage: Stage; setup: Setup }) {
  const ref = useRef<HTMLButtonElement>(null);
  const section = useUi((s) => s.section);
  const long = setup.stock[1];
  useEffect(() => {
    stage.plane.constant = section > 0 ? -(section / 100) * long : -FAR;
    stage.draw();
    return stage.onDraw(() => {
      const e = ref.current;
      if (!e) return;
      const [x, y] = stage.project([0, (section / 100) * long, 0]);
      e.style.left = `${x}px`;
      e.style.top = `${y}px`;
    });
  }, [stage, section, long]);
  const set = (v: number) => ui.set({ section: clamp(v, 0, 96) });
  return (
    <button
      type="button"
      id="grip"
      ref={ref}
      aria-label="Section position"
      onPointerDown={(e) => {
        const from = section;
        const a = stage.project([0, (from / 100) * long, 0]);
        const b = stage.project([0, (from / 100) * long + long / 10, 0]);
        const d = [(b[0] - a[0]) / 10, (b[1] - a[1]) / 10] as const;
        const l = d[0] ** 2 + d[1] ** 2;
        if (l < 0.01) return;
        gesture(e, {
          cursor: 'grabbing',
          move: (m) => set(from + ((m.clientX - e.clientX) * d[0] + (m.clientY - e.clientY) * d[1]) / l),
          end: () => undefined,
          cancel: () => set(from),
        });
      }}
      onKeyDown={(e) => {
        const way = { ArrowUp: 3, ArrowRight: 3, ArrowDown: -3, ArrowLeft: -3 }[e.key];
        if (!way) return;
        e.preventDefault();
        e.stopPropagation();
        set(section + way);
      }}
    >
      <Icon name="grip" />
    </button>
  );
}

function note(snap: Snapshot, live: Snapshot, t: Toolpath | null, look: string, stock: BulkRead, simulation: boolean, waits: boolean, setup: boolean): ReactNode {
  if (live.jobs.plan) return 'The view keeps the last complete result until the run is done.';
  if (simulation) return waits ? <span className="late">The engine cuts the stock to this place.</span> : null;
  if (setup) return null;
  if (stock.old) return <span className="late">The stock loads.</span>;
  if (look === 'model') return null;
  if (!snap.sim.key) return snap.toolpaths.length ? 'No simulation yet. The view shows the stock at the start.' : null;
  if (stock.error) return 'The simulation holds no stock for this place. The view shows the stock at the start.';
  if (!snap.sim.fresh) return 'The view shows the last simulation. It is out of date.';
  if (t && !t.enabled) return 'This toolpath is off.';
  return null;
}

/** Shows the stock, the model and the paths of a toolpath. */
function useWork(stage: Stage | null, snap: Snapshot, setup: Setup | null, t: Toolpath | null, on: boolean): BulkRead {
  const look = useUi((s) => s.look);
  const colour = useUi((s) => s.colour);
  const paths = useUi((s) => s.paths);
  const rapids = useUi((s) => s.rapids);
  const hidden = useUi((s) => s.hidden);
  const want = on && setup ? stockSource(snap, setup, t, look) : null;
  const stock = useBulk(want);
  const none = on && setup && look !== 'model' && (want === null || stock.error !== null);
  const start = useBulk(none && setup ? sources.start(setup.id, turnOf(snap, setup)) : null);
  const model = snap.models.find((m) => m.id === t?.model_id) ?? snap.models.find((m) => m.has_mesh);
  const part = useBulk(on && setup && look === 'model' && model?.has_mesh ? sources.model(model.id, model.key, setup.id, turnOf(snap, setup)) : null);
  const shown = look === 'model' ? part.data : (stock.data ?? start.data);
  const high = setup?.stock[2] ?? 1;

  useEffect(() => {
    if (!stage || !on) return;
    if (!shown) return stage.put('stock');
    stage.put(
      'stock',
      solid(shown, look === 'model' ? { colour: COLOURS.model, cut: [stage.plane], open: true } : { mode: colour, colour: COLOURS.wood, height: high, cut: [stage.plane] }),
    );
  }, [stage, on, shown, colour, look === 'model', high]);

  const list = useMemo(() => {
    if (!setup || !on || look === 'finished') return [];
    const own = paths === 'all' ? setup.toolpath_ids : t ? [t.id] : [];
    return own.map((id) => toolpathOf(snap, id)).filter((q) => q?.result_key && !hidden.includes(q.id)) as Toolpath[];
  }, [snap, setup, on, paths, t?.id, hidden, look]);
  return usePaths(stage, snap, setup, list, t?.id ?? null, rapids, on, stock);
}

function usePaths(
  stage: Stage | null,
  snap: Snapshot,
  setup: Setup | null,
  list: Toolpath[],
  selected: number | null,
  rapids: boolean,
  on: boolean,
  stock: BulkRead,
): BulkRead {
  const wanted = setup ? list.map((t) => ({ id: t.id, source: pathSource(snap, setup, t) })) : [];
  const key = wanted.map((w) => w.source?.key).join(',');
  useEffect(() => {
    if (!stage || !on) return;
    let live = true;
    void Promise.all(
      wanted.map(async ({ id, source }) => {
        if (!source) return null;
        const data = await loadBulk(source.key, source.load).catch(() => null);
        const mine = id === selected;
        return data && path(data, { cut: mine ? COLOURS.cut : COLOURS.other, entry: mine ? COLOURS.entry : COLOURS.other, rapids: rapids && mine, planes: [stage.plane] });
      }),
    ).then((all) => {
      if (live) stage.put('paths', ...all.map((p) => p?.object));
    });
    return () => {
      live = false;
    };
  }, [stage, on, key, selected, rapids]);
  return stock;
}

/** The stock at the playhead, the path up to it, and the tool. */
function usePlayback(stage: Stage | null, snap: Snapshot, on: boolean) {
  const run = usePlay((s) => s.run);
  const times = usePlay((s) => s.times);
  const span = usePlay((s) => spanAt(s.run, moveAt(s.times, s.t)));
  // The answer to an earlier place can arrive late. The stock of another setup has another frame.
  const frame = usePlay((s) => (s.frameMove !== null && spanAt(s.run, s.frameMove)?.setup_id === span?.setup_id ? s.frame : null));
  const colour = useUi((s) => s.colour);
  const rapids = useUi((s) => s.rapids);
  const hidden = useUi((s) => s.hidden);
  const setup = snap.setups.find((s) => s.id === span?.setup_id) ?? null;
  const high = setup?.stock[2] ?? 1;
  const t = toolpathOf(snap, span?.toolpath_id ?? null);
  const track = useBulk(on && setup && t ? pathSource(snap, setup, t) : null);
  const shape = frame?.meta['tool'] as (ToolShape & { x: number; y: number; z: number }) | null | undefined;
  const line = useRef<PathObject | null>(null);

  useEffect(() => {
    if (!stage || !on) return;
    stage.put('stock', frame && solid(frame, { mode: colour, colour: COLOURS.wood, height: high, cut: [stage.plane] }));
  }, [stage, on, frame, colour, high]);

  useEffect(() => {
    if (!stage || !on) return;
    const show = track.data && t && !hidden.includes(t.id);
    line.current = show && track.data ? path(track.data, { cut: COLOURS.cut, entry: COLOURS.entry, rapids, planes: [stage.plane] }) : null;
    stage.put('paths', line.current?.object);
  }, [stage, on, track.data, rapids, hidden]);

  const profile = shape ? `${shape.kind}/${shape.radius}/${shape.stickout}/${shape.cutting_length}` : '';
  useEffect(() => {
    if (!stage || !on) return;
    stage.put('tool', shape ? tool(shape) : null);
    return () => stage.put('tool');
  }, [stage, on, profile]);

  useEffect(() => {
    if (!stage || !on || !span) return;
    const place = () => {
      const s = playback.get();
      const move = moveAt(s.times, s.t);
      const own = move - span.start_move;
      line.current?.upTo(own - 1);
      const from = timeOf(s.times, move);
      const step = (s.times?.[move] ?? from) - from;
      const at = track.data && !track.old && placeIn(track.data, own, step > 0 ? (s.t - from) / step : 1);
      const layer = stage.layer('tool');
      if (at) layer?.position.set(...at);
      else if (shape) layer?.position.set(shape.x, shape.y, shape.z);
      stage.draw();
    };
    place();
    return playback.subscribe(place);
  }, [stage, on, span, track.data, track.old, run, times, profile, rapids]);
  return { setup, waits: on && run !== null && frame === null };
}

/** The Setup workspace: the stock at the start of the setup, and each model in it. */
function useSetupView(stage: Stage | null, snap: Snapshot, setup: Setup | null, on: boolean) {
  const look = useUi((s) => s.stockLook);
  const models = useUi((s) => !s.noShow.includes('models'));
  const info = useStock(snap).data;
  // A stock change gives another body.
  const turn = setup ? turnOf(snap, setup) : '';
  const made = info?.stock_changes.map((c) => `${c.id}${c.enabled}${c.op}${JSON.stringify(c.geometry)}`).join() ?? '';
  const list = on && setup && info && models ? snap.models.filter((m) => m.has_mesh) : [];
  const keys = list.map((m) => m.key).join();
  const start = useBulk(on && setup && info && look !== 'off' ? sources.start(setup.id, `${snap.sim.key ?? '-'}/${turn}/${made}`) : null);
  useEffect(() => {
    if (!stage || !on) return;
    stage.put('tool');
    stage.put('paths');
    stage.put('stock', look !== 'off' && start.data ? solid(start.data, { colour: COLOURS.wood, cut: [stage.plane], ...(look === 'clear' ? { opacity: 0.32 } : {}) }) : null);
  }, [stage, on, start.data, look]);
  useEffect(() => {
    if (!stage || !on || !setup) return;
    let live = true;
    void Promise.all(
      list.map((m) => {
        const s = sources.model(m.id, m.key, setup.id, turn);
        return loadBulk(s.key, s.load).catch(() => null);
      }),
    ).then((all) => {
      if (live) stage.put('models', ...all.map((b) => b && solid(b, { colour: COLOURS.model, cut: [stage.plane], open: true })));
    });
    return () => {
      live = false;
      stage.put('models');
    };
  }, [stage, on, keys, turn, setup?.id]);
}

/** The planes of the heights in the Heights tab, and the drafts of the Setup workspace. */
function useExtras(stage: Stage | null, setup: Setup | null) {
  const extra = useDrafts((s) => s.planes);
  const boxes = useDrafts((s) => s.boxes);
  const pins = useDrafts((s) => s.pins);
  const zero = useDrafts((s) => s.zero);
  const [x, y, z] = setup?.stock ?? [1, 1, 1];
  useEffect(() => {
    if (!stage) return;
    stage.put(
      'extra',
      ...extra.map((p) => {
        const mesh = new Mesh(
          new PlaneGeometry(x * 1.12, y * 1.12),
          new MeshBasicMaterial({ color: p.hot ? '#ffd98a' : '#ffffff', transparent: true, opacity: p.hot ? 0.3 : 0.1, side: DoubleSide, depthWrite: false }),
        );
        mesh.position.set(x / 2, y / 2, p.z);
        const edge = boxEdges([x * 1.12, y * 1.12, 0.001], p.hot ? '#ffd98a' : '#ffffff', p.hot ? 1 : 0.6);
        edge.position.z = p.z;
        return [mesh, edge];
      }).flat(),
      ...boxes.map((b) => box(b.min, b.max, b.colour, b.hot ? 0.55 : 0.3)),
      ...pins.map((p) => pin(p)),
      zero ? axes(zero, Math.max(x, y) * 0.16) : null,
    );
  }, [stage, extra, boxes, pins, zero, x, y, z]);
}

/** It draws nothing in the page. It is there only while the Geometry tab chooses items. */
function DrawingPick(props: { stage: Stage; snap: Snapshot; setup: Setup; t: Toolpath }) {
  useDrawingPick(props.stage, props.snap, props.setup, props.t);
  return null;
}

export function MainView({ children }: { children: ReactNode }) {
  const live = useSnap();
  const settled = useSettled();
  const ws = useUi((s) => s.ws);
  const sel = useUi((s) => s.sel);
  const look = useUi((s) => s.look);
  const tab = useUi((s) => s.tab);
  const chosen = useUi((s) => s.setup);
  const root = useRef<HTMLElement>(null);
  const { canvas, stage } = useStage();
  const snap = ws === 'setup' ? live : settled;
  const simulation = ws === 'simulation';
  const t = toolpathOf(snap, sel);
  const { key, playhead } = snap.sim;

  useEffect(() => {
    if (simulation) void playback.sync(key, playhead);
    else playback.stop();
  }, [simulation, key]);

  const { setup: cutting, waits } = usePlayback(stage, snap, simulation);
  const own = snap.setups.find((s) => s.id === (ws === 'setup' ? chosen : t?.setup_id)) ?? snap.setups[0] ?? null;
  const setup = (simulation && cutting) || own;
  const stock = useWork(stage, snap, own, t, !simulation && ws !== 'setup');
  useSetupView(stage, snap, own, ws === 'setup');
  useDrawings(stage, snap, own, t, !simulation, ws === 'setup' ? null : look);
  useMouse(stage, root);
  useFit(stage, snap, setup);
  useExtras(stage, setup);

  const [x = 0, y = 0, z = 0] = setup?.stock ?? [];
  useEffect(() => {
    if (!stage || !(x > 0)) return;
    stage.put('room', grid([x, y, z]), boxEdges([x, y, z]));
  }, [stage, x, y, z]);

  const words = note(snap, live, t, look, stock, simulation, waits, ws === 'setup');
  return (
    <main id="view" ref={root}>
      <canvas id="gl" ref={canvas} aria-label="3D view" />
      <Cube />
      {stage && own && t && ws === 'toolpaths' && tab === 'geometry' && <DrawingPick stage={stage} snap={live} setup={own} t={t} />}
      {stage && setup && x > 0 && <Grip stage={stage} setup={setup} />}
      {snap.models.length > 0 && <ViewBar stock={stock} high={z} />}
      <div className="vn" role="status">
        {words && (
          <>
            <Icon name="unk" />
            {words}
          </>
        )}
      </div>
      {children}
    </main>
  );
}
