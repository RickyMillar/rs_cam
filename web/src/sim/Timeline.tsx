/** The run by its time: play it, drag it, and see where each toolpath, pass and finding is. */

import { type ReactNode, useEffect, useRef } from 'react';
import type { RunSpan, Snapshot } from '../api/types';
import { type FindingRow, rowsOf, toActOn, useDiagnostics } from '../findings/diagnostics';
import { worstTone } from '../findings/FindingList';
import { classes, clamp, clock, num } from '../lib/format';
import { gesture } from '../lib/gesture';
import { placeOf, toolpathOf, useSnap } from '../state/server';
import { ui, useUi } from '../state/ui';
import { Icon, type IconName } from '../ui/Icon';
import { type Hotspot, useDepthPasses, useSlowPlaces } from './data';
import { goTo, playback, timeOf, usePlay } from './playback';

/** The time of a move of one toolpath. */
export function timeIn(times: Float32Array | null, span: RunSpan, move: number): number {
  return timeOf(times, span.start_move + move);
}

export function speedText(speed: number): string {
  return `${speed >= 10 ? num(speed, 0) : num(speed, 1)}×`;
}

function Transport() {
  const playing = usePlay((s) => s.playing);
  const speed = usePlay((s) => s.speed);
  const total = usePlay((s) => s.run?.total_s ?? null);
  const now = useRef<HTMLElement>(null);
  useEffect(() => {
    const show = () => {
      if (now.current) now.current.textContent = clock(playback.get().t);
    };
    show();
    return playback.subscribe(show);
  }, []);
  const button = (icon: IconName, label: string, tip: string, run: () => void, className?: string) => (
    <button type="button" className={classes('ib', className)} aria-label={label} data-tip={tip} onClick={run}>
      <Icon name={icon} />
    </button>
  );
  return (
    <>
      {button('prev', 'Step back', 'Step back one move (Left)', () => playback.step(-1))}
      {button(playing ? 'pause' : 'play', playing ? 'Pause' : 'Play', 'Play or pause (Space)', playback.toggle, 'pl')}
      {button('next', 'Step forward', 'Step forward one move (Right)', () => playback.step(1))}
      <span className="clk" data-tip="The time of the program on the machine">
        <b ref={now} /> / {clock(total)}
      </span>
      <label className="spd" data-tip={'1× is the real time of the machine.\nKeys [ and ]'}>
        Speed
        <input type="range" min={0} max={11} step={0.01} value={Math.log2(speed)} aria-label="Playback speed" onChange={(e) => playback.setSpeed(2 ** Number(e.target.value))} />
        <b>{speedText(speed)}</b>
      </label>
    </>
  );
}

function Pill(props: { name: string; icon: IconName; tone?: string; count: number; word: string; tip: string }) {
  const off = useUi((s) => s.noMarks.includes(props.name));
  const flip = () => ui.set((s) => ({ noMarks: off ? s.noMarks.filter((m) => m !== props.name) : [...s.noMarks, props.name] }));
  return (
    <button type="button" className="pill" aria-pressed={!off && props.count > 0} disabled={!props.count} aria-label={`${props.count} ${props.word}`} data-tip={props.tip} onClick={flip}>
      <Icon name={props.icon} className={props.tone} />
      <b>{props.count}</b>
      <span className="w">{props.word}</span>
    </button>
  );
}

export function Timeline() {
  const snap = useSnap();
  const run = usePlay((s) => s.run);
  const times = usePlay((s) => s.times);
  const error = usePlay((s) => s.error);
  const slow = useSlowPlaces(snap).data;
  const diagnostics = useDiagnostics(snap).data;
  const noMarks = useUi((s) => s.noMarks);
  if (!run) {
    return (
      <section id="timep" className="p" aria-label="Timeline">
        <p className="hint">{error ?? (snap.sim.key ? 'The run loads' : 'No simulation yet. Run Simulation shows the cut move by move.')}</p>
      </section>
    );
  }
  const total = run.total_s || 1;
  const acts = toActOn(diagnostics);
  const old = run.spans.filter((s) => toolpathOf(snap, s.toolpath_id)?.state !== 'done');
  const missing = snap.toolpaths.filter((t) => !run.spans.some((s) => s.toolpath_id === t.id));
  const hits = run.marks.filter((m) => m.kind.endsWith('collision'));
  const place = (s: number) => `${((s / total) * 100).toFixed(3)}%`;
  const names = acts.map((r) => `${r.diagnostic.scope.id === undefined ? '' : `${placeOf(snap, r.diagnostic.scope.id)} `}${r.diagnostic.face}`);
  return (
    <section id="timep" className="p" aria-label="Timeline">
      <div className="tr">
        <Transport />
        <span className="sp" />
        <Pill name="acts" icon="bad" count={acts.length} word="to act on" tip={names.slice(0, 12).join('\n') || 'Nothing to act on'} />
        {old.length > 0 && <Pill name="old" icon="warn" tone="t-warn" count={old.length} word="out of date" tip="Toolpaths that changed after this simulation" />}
        <Pill name="missing" icon="unk" count={missing.length} word="not simulated" tip={missing.map((t) => t.name).join('\n') || 'Each toolpath is in this simulation'} />
        <Pill name="hits" icon="block" count={hits.length} word="collisions" tip={hits.length ? 'Places where the holder or a rapid move touches the wood' : 'No collision'} />
        <Pill name="slow" icon="flag" count={slow?.hotspots.length ?? 0} word="slow places" tip={slow ? `The ${slow.hotspots.length} of ${slow.hotspots_total_matching} places that take the most time without a cut` : 'Not measured'} />
      </div>
      <Track snap={snap} total={total}>
        <div className="ops">
          {run.spans.map((s) => (
            <OpBar key={s.toolpath_id} snap={snap} span={s} left={place(s.start_s)} width={place(s.end_s - s.start_s)} acts={noMarks.includes('acts') ? [] : rowsOf(acts, s.toolpath_id)} />
          ))}
        </div>
        <Passes snap={snap} spans={run.spans} times={times} place={place} />
        <div className="mks">
          {!noMarks.includes('slow') && slow?.hotspots.map((h) => <SlowMark key={`${h.toolpath_id}/${h.move_start}`} h={h} spans={run.spans} times={times} place={place} />)}
          {!noMarks.includes('hits') &&
            hits.map((m, i) => (
              <button type="button" key={i} className="mk o" style={{ left: place(m.s) }} aria-label={m.label} data-tip={`${m.label}\nClick to go there.`} onClick={() => playback.seek(m.s)}>
                <Icon name="block" />
              </button>
            ))}
        </div>
      </Track>
    </section>
  );
}

function OpBar({ snap, span, left, width, acts }: { snap: Snapshot; span: RunSpan; left: string; width: string; acts: FindingRow[] }) {
  const t = toolpathOf(snap, span.toolpath_id);
  const on = useUi((s) => s.sel === span.toolpath_id);
  const noOld = useUi((s) => s.noMarks.includes('old'));
  const old = t?.state !== 'done';
  return (
    <div className={classes('op', on && 'on')} data-id={span.toolpath_id} style={{ left, width: `calc(${width} - 2px)` }} data-tip={`${t?.name ?? 'Deleted toolpath'}\n${clock(span.end_s - span.start_s)}${acts.map((r) => `\n${r.diagnostic.face}`).join('')}`}>
      <i>{t ? placeOf(snap, t.id) : ''}</i>
      <b>{t?.name ?? 'Deleted'}</b>
      {acts.length > 0 ? <Icon name="bad" className={`t-${worstTone(acts)}`} /> : old && !noOld ? <Icon name="warn" className="t-warn" /> : null}
    </div>
  );
}

function Passes({ snap, spans, times, place }: { snap: Snapshot; spans: RunSpan[]; times: Float32Array | null; place: (s: number) => string }) {
  const passes = useDepthPasses(snap).data?.span_summaries ?? [];
  return (
    <div className="sbs">
      {spans.map((s) => {
        const own = passes.filter((p) => p.toolpath_id === s.toolpath_id);
        const bars = own.length ? own.map((p) => ({ from: p.start_move, to: p.end_move, name: p.label || 'Pass', passes: p })) : [{ from: 0, to: s.end_move - s.start_move, name: 'The whole toolpath', passes: null }];
        return bars.map((b) => {
          const start = timeIn(times, s, b.from);
          const width = timeIn(times, s, b.to) - start;
          return (
            <button
              type="button"
              key={`${s.toolpath_id}/${b.from}`}
              className="sb"
              style={{ left: place(start), width: `calc(${place(width)} - 2px)` }}
              aria-label={b.name}
              data-tip={`${b.name}\nMoves ${b.from} to ${b.to}, ${clock(width)}${b.passes ? `\nDeepest cut ${num(b.passes.peak_axial_doc_mm, 2)} mm` : ''}\nClick to go there.`}
              onClick={() => playback.seek(start)}
            />
          );
        });
      })}
    </div>
  );
}

function SlowMark({ h, spans, times, place }: { h: Hotspot; spans: RunSpan[]; times: Float32Array | null; place: (s: number) => string }) {
  const span = spans.find((s) => s.toolpath_id === h.toolpath_id);
  if (!span) return null;
  return (
    <button
      type="button"
      className="mk"
      style={{ left: place(timeIn(times, span, h.move_start)) }}
      aria-label="Slow place"
      data-tip={`${num(h.wasted_runtime_s, 1)} s without a cut, from move ${h.move_start}\nClick to go there.`}
      onClick={() => goTo(h.toolpath_id, h.move_start)}
    />
  );
}

/** A press or a drag moves the playhead. */
function Track({ snap, total, children }: { snap: Snapshot; total: number; children: ReactNode }) {
  const head = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const show = () => {
      if (head.current) head.current.style.left = `${(playback.get().t / total) * 100}%`;
    };
    show();
    return playback.subscribe(show);
  }, [total, snap.sim.key]);
  return (
    <div
      className="tb"
      onPointerDown={(e) => {
        if (e.button !== 0 || (e.target instanceof Element && e.target.closest('.mk,.sb'))) return;
        const box = e.currentTarget.getBoundingClientRect();
        const was = playback.get().t;
        const at = (q: { clientX: number }) => clamp((q.clientX - box.left) / box.width, 0, 1) * total;
        playback.seek(at(e), true);
        gesture(e, {
          cursor: 'ew-resize',
          move: (q) => playback.seek(at(q), true),
          end: (_, q) => playback.seek(at(q)),
          cancel: () => playback.seek(was),
        });
      }}
    >
      {children}
      <div className="phd" ref={head} />
    </div>
  );
}
