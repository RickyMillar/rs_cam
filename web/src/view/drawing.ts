/** The lines of the drawings in the 3D view. In the Geometry tab a click on an item selects it for the operation. */

import { useEffect, useRef } from 'react';
import { BufferAttribute, BufferGeometry, DoubleSide, Group, Mesh, MeshBasicMaterial } from 'three';
import { LineMaterial } from 'three/examples/jsm/lines/LineMaterial.js';
import { LineSegments2 } from 'three/examples/jsm/lines/LineSegments2.js';
import { LineSegmentsGeometry } from 'three/examples/jsm/lines/LineSegmentsGeometry.js';
import type { Bulk } from '../api/bulk';
import type { Setup, Snapshot, Toolpath } from '../api/types';
import { editSelection, type ItemKey, useSelectionStatus } from '../toolpaths/selection';
import { type Look, useUi } from '../state/ui';
import { loadBulk, sources } from './bulkCache';
import { dispose } from './bodies';
import { drafts } from './drafts';
import { turnOf } from './scene';
import type { Stage } from './stage';

const PLAIN = '#22313b';
const FREE = '#4a5a65';
const CHOSEN = '#13824a';
const HOT = '#ffffff';
/** The distance in pixels at which the pointer reaches a line. */
const NEAR = 9;

/** The name of an item as text. Two answers of the engine can differ in the last digit of a number. */
const nameOf = (k: ItemKey) => JSON.stringify(k, (_, v: unknown) => (typeof v === 'number' ? v.toFixed(4) : v));

interface Pen {
  colour: string;
  /** In pixels. */
  width: number;
}

/** One object for each pen. The lines show through the stock, because a cut can take the wood away below them. */
function lines(bulk: Bulk, penOf: (item: number) => Pen): Group {
  const group = new Group();
  const position = bulk.f32('position');
  const item = bulk.u32('item');
  if (!position || !item) return group;
  const parts = new Map<Pen, number[]>();
  for (let i = 0; i < item.length; i += 2) {
    const pen = penOf(item[i] ?? 0);
    let part = parts.get(pen);
    if (!part) parts.set(pen, (part = []));
    for (let k = i * 3; k < i * 3 + 6; k++) part.push(position[k] ?? 0);
  }
  for (const [{ colour, width }, part] of parts) {
    const o = new LineSegments2(new LineSegmentsGeometry().setPositions(part), new LineMaterial({ color: colour, linewidth: width, depthTest: false, transparent: true }));
    o.renderOrder = 1 + width;
    group.add(o);
  }
  return group;
}

const PENS = {
  plain: { colour: PLAIN, width: 1.5 },
  item: { colour: CHOSEN, width: 3 },
  free: { colour: FREE, width: 1.5 },
  chosen: { colour: CHOSEN, width: 3 },
  hot: { colour: HOT, width: 3.5 },
} satisfies Record<string, Pen>;

/** The faces of a solid. The mesh takes the ray of the pointer and is not in the picture. */
function facesOf(bulk: Bulk, keys: readonly { key: ItemKey }[]) {
  const position = bulk.f32('face_position');
  const face = bulk.u32('face');
  if (!position || !face) return null;
  const g = new BufferGeometry();
  g.setAttribute('position', new BufferAttribute(position, 3));
  const item = new Map(keys.flatMap(({ key }, n) => (typeof key['brep'] === 'number' ? [[key['brep'], n] as const] : [])));
  return { target: new Mesh(g, new MeshBasicMaterial({ side: DoubleSide })), position, itemOf: (triangle: number) => item.get(face[triangle] ?? -1) ?? null, count: face.length };
}

/** The coloured faces: the chosen ones and the one under the pointer. */
function paintFaces(faces: NonNullable<ReturnType<typeof facesOf>>, colourOf: (item: number) => string | null): Mesh[] {
  const parts = new Map<string, number[]>();
  for (let i = 0; i < faces.count; i++) {
    const item = faces.itemOf(i);
    const colour = item === null ? null : colourOf(item);
    if (colour === null) continue;
    const part = parts.get(colour) ?? [];
    parts.set(colour, part);
    for (let k = i * 9; k < i * 9 + 9; k++) part.push(faces.position[k] ?? 0);
  }
  return [...parts].map(([color, part]) => {
    const g = new BufferGeometry();
    g.setAttribute('position', new BufferAttribute(Float32Array.from(part), 3));
    const mesh = new Mesh(g, new MeshBasicMaterial({ color, transparent: true, opacity: 0.55, side: DoubleSide, depthTest: false, depthWrite: false }));
    mesh.renderOrder = 1;
    return mesh;
  });
}

/** The item with the nearest line to a pixel, or null. */
function itemAt(bulk: Bulk, stage: Stage, px: number, py: number): number | null {
  const p = bulk.f32('position');
  const item = bulk.u32('item');
  if (!p || !item) return null;
  let best = NEAR ** 2;
  let found: number | null = null;
  for (let i = 0; i < item.length; i += 2) {
    const [ax, ay] = stage.project([p[i * 3] ?? 0, p[i * 3 + 1] ?? 0, p[i * 3 + 2] ?? 0]);
    const [bx, by] = stage.project([p[i * 3 + 3] ?? 0, p[i * 3 + 4] ?? 0, p[i * 3 + 5] ?? 0]);
    const [dx, dy] = [bx - ax, by - ay];
    const k = Math.min(1, Math.max(0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy || 1)));
    const d = (px - ax - k * dx) ** 2 + (py - ay - k * dy) ** 2;
    if (d < best) [best, found] = [d, item[i] ?? null];
  }
  return found;
}

/** Draws the drawings that the workspace needs. */
export function useDrawings(stage: Stage | null, snap: Snapshot, setup: Setup | null, t: Toolpath | null, on: boolean, look: Look | null): void {
  const show = useUi((s) => look !== null || !s.noShow.includes('models'));
  const item = useUi((s) => (s.ws === 'setup' && s.item.kind === 'model' ? s.item.id : null));
  const tab = useUi((s) => s.ws === 'toolpaths' && s.tab === 'geometry');
  // The work on a toolpath shows its own drawing only. The Setup workspace shows each drawing of the setup.
  const list =
    !on || !setup || !show
      ? []
      : look === null
        ? snap.models.filter((m) => m.lines === 'drawing')
        : tab || look === 'model'
          ? snap.models.filter((m) => m.id === t?.model_id && m.lines !== null)
          : [];
  const wanted = setup ? list.map((m) => ({ id: m.id, source: sources.drawing(m.id, m.key, setup.id, turnOf(snap, setup)) })) : [];
  const key = wanted.map((w) => w.source.key).join();
  useEffect(() => {
    if (!stage || !key || (tab && look !== null)) return;
    let live = true;
    void Promise.all(wanted.map(({ id, source }) => loadBulk(source.key, source.load).then((b) => lines(b, () => (id === item ? PENS.item : PENS.plain)), () => null))).then((all) => {
      if (live) stage.put('drawing', ...all);
    });
    return () => {
      live = false;
      stage.put('drawing');
    };
  }, [stage, key, item, tab]);
}

/** Shows which items the operation cuts, and lets a person choose them in the view. It has no picture of its own. */
export function useDrawingPick(stage: Stage | null, snap: Snapshot, setup: Setup, t: Toolpath): void {
  const model = snap.models.find((m) => m.id === t.model_id);
  const status = useSelectionStatus(snap, t, 'op').data;
  const states = status?.item_states;
  const chosen = useRef(new Map<string, boolean>());
  chosen.current = new Map(states?.map((s) => [nameOf(s.key), s.state !== 'not_selected']));
  const mark = states?.map((s) => s.state).join() ?? '';
  const source = model?.lines ? sources.drawing(model.id, model.key, setup.id, turnOf(snap, setup)) : null;
  const key = source?.key ?? null;
  useEffect(() => {
    if (!stage || !source) return;
    let live = true;
    let stop = () => {};
    void loadBulk(source.key, source.load).then((bulk) => {
      if (!live) return;
      const keys = (bulk.meta['keys'] as ItemKey[]).map((k) => ({ key: k, on: chosen.current.get(nameOf(k)) }));
      let hot: number | null = null;
      const pen = (n: number) => (n === hot ? PENS.hot : keys[n]?.on ? PENS.chosen : PENS.free);
      const faces = facesOf(bulk, keys);
      const draw = () => stage.put('drawing', lines(bulk, pen), ...(faces ? paintFaces(faces, (n) => (n === hot ? HOT : keys[n]?.on ? CHOSEN : null)) : []));
      draw();
      const at = (e: PointerEvent) => {
        let n = itemAt(bulk, stage, e.clientX, e.clientY);
        if (n === null && faces) {
          const triangle = stage.triangle(e.clientX, e.clientY, faces.target);
          n = triangle === null ? null : faces.itemOf(triangle);
        }
        return n !== null && keys[n]?.on !== undefined ? n : null;
      };
      const move = (e: PointerEvent) => {
        const view = e.target instanceof HTMLCanvasElement && e.target.id === 'gl';
        const n = view && e.buttons === 0 ? at(e) : null;
        if (n === hot) return;
        hot = n;
        document.getElementById('gl')?.style.setProperty('cursor', n === null ? '' : 'pointer');
        draw();
      };
      const click = (e: PointerEvent) => {
        const n = at(e);
        const k = n === null ? undefined : keys[n];
        if (k) void editSelection(t, 'op', k.on ? { remove_pick: k.key } : { add_pick: k.key });
      };
      addEventListener('pointermove', move);
      drafts.set({ handler: { click } });
      stop = () => {
        if (faces) dispose(faces.target);
        removeEventListener('pointermove', move);
        document.getElementById('gl')?.style.removeProperty('cursor');
        drafts.set({ handler: null });
      };
    }, () => undefined);
    return () => {
      live = false;
      stop();
      stage.put('drawing');
    };
  }, [stage, key, mark, t.id]);
}
