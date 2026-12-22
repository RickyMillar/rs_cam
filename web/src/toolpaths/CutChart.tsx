/** The depth and width limits of a cut. A line is a limit, the dot is the cut now, and a diamond is the suggestion. */

import type { KeyboardEvent, PointerEvent } from 'react';
import { around, AxisText, Chart, Diamond, Labels, Limit, pathOf, segmentsOf, Square, Upright } from '../charts/Chart';
import { type Label, type Segment, ticks } from '../charts/labels';
import { clamp, classes, num, upperFirst } from '../lib/format';
import { gesture } from '../lib/gesture';
import { along, type Axes, type CutLimit, type CutPoint, type Envelope, limitName, limitTip, openBand } from './feeds';

export interface Pick {
  ae: number;
  ap: number;
}

interface Props {
  env: Envelope;
  pick: Pick | null;
  onPick: (p: Pick | null) => void;
  height: number;
  /** The complete range of the axes. */
  large?: boolean;
}

const LEFT = 44;
const RIGHT = 10;
const TOP = 10;
const BOTTOM = 36;

export function cutText(p: { ae_mm: number | null; ap_mm: number | null }, d: number | null): string {
  const width = p.ae_mm === null ? '' : `width ${num(p.ae_mm)} mm${d ? ` (${num((p.ae_mm / d) * 100, 0)} % of the tool)` : ''}`;
  const depth = p.ap_mm === null ? '' : `depth ${num(p.ap_mm)} mm`;
  return upperFirst([depth, width].filter(Boolean).join(', '));
}

function diameterOf(env: Envelope): number | null {
  const e = env.boundary.find((l) => l.kind === 'diameter')?.edge;
  return e && 'mm' in e ? e.mm : null;
}

/** The marks of the cuts that the plan makes besides the main cut. One mark for each place. */
function planned(env: Envelope): { x: number; y: number; tip: string }[] {
  const places = new Map<string, { x: number; y: number; names: string[] }>();
  for (const m of env.plane_marks?.stated?.marks ?? []) {
    if (m.cut === 'body') continue;
    const key = `${m.at.ae_mm.toFixed(3)}/${m.at.ap_mm.toFixed(3)}`;
    const name = upperFirst(m.cut) + (m.occurs === 'may_occur' ? ' (does not always occur)' : '');
    const at = places.get(key);
    if (at) at.names.push(name);
    else places.set(key, { x: m.at.ae_mm, y: m.at.ap_mm, names: [name] });
  }
  return [...places.values()].map((p) => ({ ...p, tip: `${p.names.join('\n')}\n${cutText({ ae_mm: p.x, ap_mm: p.y }, diameterOf(env))}` }));
}

function topOf(env: Envelope, axes: Extract<Axes, { kind: 'plane' }>, pick: Pick | null, large: boolean): number {
  if (large) return axes.ap.max_mm;
  const points = [env.stated?.ap_mm ?? 0, env.proposal?.value.ap_mm ?? 0, pick?.ap ?? 0, ...planned(env).map((p) => p.y)];
  const lowest = Math.min(...env.boundary.map((l) => (l.edge.kind === 'ap_ceiling' ? l.edge.mm : l.edge.kind === 'ap_curve' ? along(l.edge.points, axes.ae.max_mm) : Infinity)));
  const need = Math.max(...points, Number.isFinite(lowest) ? lowest : 0, 0.5) * 1.35;
  return Math.min(axes.ap.max_mm, ticks(0, need, 5).at(-1) === undefined ? need : need);
}

export function CutChart(props: Props) {
  const { axes } = props.env;
  if (axes.kind === 'plane') return <Plane {...props} axes={axes} />;
  return <Bar {...props} />;
}

function Plane({ env, axes, pick, onPick, height, large }: Props & { axes: Extract<Axes, { kind: 'plane' }> }) {
  const top = topOf(env, axes, pick, large ?? false);
  const d = diameterOf(env);
  const wide = axes.ae.max_mm;
  const now = env.stated;
  const outside = env.operator?.kind === 'outside';
  return (
    <Chart
      height={height}
      className="safec"
      label={`Depth against width of the cut. ${now ? cutText(now, d) : 'The cut is not set.'}`}
      onPointerDown={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        const was = pick;
        const go = (q: { clientX: number; clientY: number }) => {
          const ae = ((q.clientX - box.left - LEFT) / (box.width - LEFT - RIGHT)) * wide;
          const ap = ((height - BOTTOM - (q.clientY - box.top)) / (height - TOP - BOTTOM)) * top;
          onPick({ ae: Number(clamp(ae, axes.ae.min_mm, wide).toFixed(2)), ap: Number(clamp(ap, axes.ap.min_mm, top).toFixed(2)) });
        };
        press(e, go, () => onPick(was));
      }}
    >
      {(width) => {
        const X = (ae: number) => LEFT + (ae / wide) * (width - LEFT - RIGHT);
        const Y = (ap: number) => height - BOTTOM - (Math.min(ap, top) / top) * (height - TOP - BOTTOM);
        const right = width - RIGHT;
        const base = height - BOTTOM;
        const upper: [number, number][] = [];
        const lower: [number, number][] = [];
        for (let i = 0; i <= 160; i++) {
          const ae = axes.ae.min_mm + (wide - axes.ae.min_mm) * (i / 160) ** 2;
          const band = openBand(env.boundary, ae);
          if (!band || band.low > top) continue;
          upper.push([X(ae), Y(band.high)]);
          lower.unshift([X(ae), Y(band.low)]);
        }
        const lines = drawn(env.boundary, top, X, Y, { left: LEFT, right, base, top: TOP });
        const high = env.boundary.flatMap((l) => (l.edge.kind === 'ap_ceiling' && l.edge.mm > top ? [`${limitName(l.kind)} ${num(l.edge.mm, 1)} mm`] : []));
        const segments: Segment[] = lines.flatMap((l) => segmentsOf(l.points));
        const at = pick ? { ae_mm: pick.ae, ap_mm: pick.ap } : now;
        const cuts = planned(env);
        const sug = env.proposal?.value;
        const apart = sug && now && sug.ae_mm !== null && sug.ap_mm !== null && (Math.abs(sug.ae_mm - (now.ae_mm ?? 0)) > 0.005 || Math.abs(sug.ap_mm - (now.ap_mm ?? 0)) > 0.005);
        const labels: Label[] = lines.map((l) => l.label);
        if (high.length) labels.push({ text: `${high[0]}${high.length > 1 ? `, +${high.length - 1}` : ''} higher`, x: right - 6, y: TOP + 11, anchor: 'end', dim: true });
        const marks = [...cuts.map((c) => around(X(c.x), Y(c.y))), ...(at?.ae_mm && at.ap_mm ? [around(X(at.ae_mm), Y(at.ap_mm), 10)] : [])];
        return (
          <>
            <rect className="plane" x={LEFT} y={TOP} width={right - LEFT} height={base - TOP} />
            {ticks(0, top, 4).map((v) => (
              <g key={v}>
                <path className="grid" d={`M${LEFT} ${Y(v)}H${right}`} />
                <AxisText x={LEFT - 7} y={Y(v) + 4} anchor="end">
                  {num(v)}
                </AxisText>
              </g>
            ))}
            {[0, 25, 50, 75, 100].map((p) => (
              <AxisText key={p} x={X((wide * p) / 100)} y={height - 19} anchor={p === 0 ? 'start' : p === 100 ? 'end' : 'middle'}>
                {d ? `${num(((wide * p) / 100 / d) * 100, 0)}${p === 100 ? ' %' : ''}` : num((wide * p) / 100, 1)}
              </AxisText>
            ))}
            <AxisText x={(LEFT + right) / 2} y={height - 4} anchor="middle">
              {d ? 'Width, % of the tool diameter' : 'Width, mm'}
            </AxisText>
            <Upright y={(TOP + base) / 2}>Depth, mm</Upright>
            <path className="safe" d={pathOf([...upper, ...lower], true)} />
            {lines.map((l) => (
              <Limit key={l.key} points={l.points} tip={l.tip} className={l.main ? 'bind' : undefined} />
            ))}
            <Labels labels={labels} segments={segments} marks={marks} width={width} height={height} />
            {cuts.map((c) => (
              <Square key={c.tip} x={Math.min(right - 6, X(c.x))} y={Y(c.y)} tip={c.tip} />
            ))}
            {apart && !pick && <Diamond x={X(sug.ae_mm ?? 0)} y={Y(sug.ap_mm ?? 0)} tip={`Suggested cut\n${cutText(sug, d)}`} />}
            {pick && now?.ae_mm && now.ap_mm && <circle className="ghost-r" cx={X(now.ae_mm)} cy={Y(now.ap_mm)} r={6.5} data-tip={`The cut now\n${cutText(now, d)}`} />}
            {at && at.ae_mm !== null && at.ap_mm !== null && (
              <Dot
                x={X(at.ae_mm)}
                y={Y(at.ap_mm)}
                out={outside && !pick}
                name={pick ? 'Picked cut' : 'The cut now'}
                text={cutText(at, d)}
                onStep={(dx, dy) =>
                  onPick({
                    ae: clamp(Number(((at.ae_mm ?? 0) + dx * wide * 0.01).toFixed(3)), axes.ae.min_mm, wide),
                    ap: clamp(Number(((at.ap_mm ?? 0) + dy * 0.1).toFixed(3)), axes.ap.min_mm, axes.ap.max_mm),
                  })
                }
              />
            )}
          </>
        );
      }}
    </Chart>
  );
}

interface Line {
  key: string;
  points: [number, number][];
  tip: string;
  label: Label;
  main: boolean;
}

function drawn(
  limits: readonly CutLimit[],
  top: number,
  X: (v: number) => number,
  Y: (v: number) => number,
  box: { left: number; right: number; base: number; top: number },
): Line[] {
  const out: Line[] = [];
  limits.forEach((l, i) => {
    const key = `${l.kind}${i}`;
    const name = limitName(l.kind);
    const tip = limitTip(l);
    const { edge } = l;
    if (edge.kind === 'ap_ceiling' && edge.mm <= top) {
      out.push({ key, tip, main: false, points: [[box.left, Y(edge.mm)], [box.right, Y(edge.mm)]], label: { text: name, x: box.right - 6, y: Y(edge.mm) - 5, anchor: 'end' } });
    } else if (edge.kind === 'ae_ceiling' && X(edge.mm) <= box.right + 0.5) {
      // The edge of the chart is the tool diameter already.
      if (l.kind === 'diameter') return;
      out.push({ key, tip, main: false, points: [[X(edge.mm), box.top], [X(edge.mm), box.base]], label: { text: name, x: X(edge.mm) - 5, y: box.base - 7, anchor: 'end' } });
    } else if (edge.kind === 'ap_curve') {
      const points = edge.points.map(([ae, ap]) => [X(ae), Y(ap)] as [number, number]);
      if (edge.points.every((p) => p[1] > top)) return;
      const last = points.at(-1) ?? [box.right, box.top];
      out.push({ key, tip, main: true, points, label: { text: name, x: box.right - 6, y: last[1] + 15, anchor: 'end' } });
    } else if (edge.kind === 'ae_curve') {
      const points = edge.points.filter((p) => p[0] <= top).map(([ap, ae]) => [Math.min(X(ae), box.right), Y(ap)] as [number, number]);
      const low = points[0];
      if (points.length > 1 && low) out.push({ key, tip, main: false, points, label: { text: name, x: Math.min(low[0], box.right - 90), y: box.base - 7 } });
    }
  });
  return out;
}

function press(e: PointerEvent, go: (q: { clientX: number; clientY: number }) => void, back: () => void): void {
  if (e.button !== 0) return;
  e.preventDefault();
  go(e);
  gesture(e, { move: go, end: () => undefined, cancel: back });
}

function Dot(props: { x: number; y: number; out: boolean; name: string; text: string; onStep?: (dx: number, dy: number) => void }) {
  const key = (e: KeyboardEvent) => {
    const step = { ArrowUp: [0, 1], ArrowDown: [0, -1], ArrowRight: [1, 0], ArrowLeft: [-1, 0] }[e.key];
    if (!step || !props.onStep) return;
    e.preventDefault();
    e.stopPropagation();
    props.onStep(step[0] ?? 0, step[1] ?? 0);
  };
  return (
    <circle
      className={classes('setp', props.out && 'out')}
      cx={props.x}
      cy={props.y}
      r={6.5}
      tabIndex={props.onStep ? 0 : -1}
      role="slider"
      aria-label={props.name}
      aria-valuetext={props.text}
      aria-valuenow={0}
      data-tip={`${props.name}\n${props.text}${props.out ? '\nIt is outside a limit.' : ''}`}
      onKeyDown={key}
    />
  );
}

/** A cut with one free axis, or with none. */
function Bar({ env, pick, onPick, large }: Props) {
  const { axes } = env;
  const width = axes.kind === 'radial_bar';
  const free = axes.kind === 'radial_bar' ? axes.ae : axes.kind === 'axial_bar' ? axes.ap : null;
  const value = (p: CutPoint | null | undefined) => (width ? p?.ae_mm : p?.ap_mm) ?? null;
  const picked = pick && (width ? pick.ae : pick.ap);
  const now = value(env.stated);
  const sug = value(env.proposal?.value);
  const limits = env.boundary.flatMap((l) => {
    const e = l.edge;
    if (e.kind === (width ? 'ae_ceiling' : 'ap_ceiling') && 'mm' in e) return [{ limit: l, mm: e.mm }];
    if (!width && e.kind === 'ap_curve' && 'ae_mm' in axes) return [{ limit: l, mm: along(e.points, axes.ae_mm) }];
    return [];
  });
  const lowest = Math.min(...limits.map((l) => l.mm));
  const all = Math.max(...limits.map((l) => l.mm), now ?? 0);
  const max = (large || !Number.isFinite(lowest) ? all : Math.min(all, Math.max(lowest * 2.5, (now ?? 0) * 1.3))) * 1.08 || 1;
  const shown = limits.filter((l) => l.mm <= max).sort((a, b) => a.mm - b.mm);
  const rows = Math.min(3, shown.length);
  const height = (large ? 110 : 56) + rows * 14;
  const y = height - 34;
  const title = width ? 'Width' : 'Depth';
  return (
    <Chart
      height={height}
      className={free ? 'safec' : 'safec still'}
      label={`${title} of the cut: ${now === null ? 'not set' : `${num(now)} mm`}`}
      onPointerDown={(e) => {
        if (!free) return;
        const box = e.currentTarget.getBoundingClientRect();
        const was = pick;
        const go = (q: { clientX: number }) => {
          const v = Number(clamp(((q.clientX - box.left - 8) / (box.width - 38)) * max, free.min_mm, Math.min(free.max_mm, max)).toFixed(3));
          onPick(width ? { ae: v, ap: env.stated?.ap_mm ?? 0 } : { ae: env.stated?.ae_mm ?? 0, ap: v });
        };
        press(e, go, () => onPick(was));
      }}
    >
      {(w) => {
        const X = (v: number) => 8 + (v / max) * (w - 38);
        const at = picked ?? now;
        return (
          <>
            <rect className="plane" x={8} y={y - 9} width={w - 38} height={18} rx={4} />
            {Number.isFinite(lowest) && <rect className="safe" x={8} y={y - 9} width={Math.max(0, X(Math.min(lowest, max)) - 8)} height={18} rx={4} />}
            {shown.map((l, i) => {
              const up = 14 + (rows - 1 - Math.min(i, 2)) * 14;
              const x = X(l.mm);
              const end = x > w * 0.6;
              return (
                <g key={l.limit.kind + String(l.mm)}>
                  <Limit points={[[x, y - up], [x, y + 12]]} tip={limitTip(l.limit)} className={i === 0 ? 'bind' : undefined} />
                  <text className="ln" x={x + (end ? -5 : 5)} y={y - up + 9} textAnchor={end ? 'end' : 'start'}>
                    {limitName(l.limit.kind)}
                  </text>
                </g>
              );
            })}
            {ticks(0, max, 4).map((v, i, list) => (
              <AxisText key={v} x={X(v)} y={y + 27} anchor={i ? 'middle' : 'start'}>
                {num(v)}
                {i === list.length - 1 ? ' mm' : ''}
              </AxisText>
            ))}
            {picked === null && sug !== null && now !== null && Math.abs(sug - now) > 0.002 && <Diamond x={X(sug)} y={y} tip={`Suggested ${title.toLowerCase()}: ${num(sug)} mm`} />}
            {picked !== null && now !== null && <circle className="ghost-r" cx={X(now)} cy={y} r={6.5} />}
            {at !== null && (
              <Dot
                x={X(Math.min(at, max))}
                y={y}
                out={env.operator?.kind === 'outside' && picked === null}
                name={picked === null ? `${title} now` : `Picked ${title.toLowerCase()}`}
                text={`${num(at)} mm`}
                {...(free
                  ? {
                      onStep: (dx: number, dy: number) => {
                        const v = clamp(Number((at + ((dx || dy) * max) / 50).toFixed(3)), free.min_mm, free.max_mm);
                        onPick(width ? { ae: v, ap: env.stated?.ap_mm ?? 0 } : { ae: env.stated?.ae_mm ?? 0, ap: v });
                      },
                    }
                  : {})}
              />
            )}
          </>
        );
      }}
    </Chart>
  );
}
