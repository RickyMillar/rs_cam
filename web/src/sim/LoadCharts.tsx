/** The load of a cut in the simulation: the share of the time at each load, the load over the time, and the cells. */

import { useMemo } from 'react';
import type { Bulk } from '../api/bulk';
import { around, AxisText, Chart, Labels, Limit, pathOf, segmentsOf, Square, Upright } from '../charts/Chart';
import { ticks } from '../charts/labels';
import { clamp, classes, num } from '../lib/format';
import type { Envelope } from '../toolpaths/feeds';
import { limitName, limitTip } from '../toolpaths/feeds';
import { type Load, type LoadMeta, type Metric, METRICS, type MetricMeta } from './data';

const NO_FLOATS = new Float32Array();
const NO_MOVES = new Uint32Array();
const floats = (b: Bulk, name: string) => b.f32(name) ?? NO_FLOATS;
const movesOf = (b: Bulk) => b.u32('move') ?? NO_MOVES;

export function short(v: number): string {
  return v === 0 ? '0' : num(Number(v.toPrecision(Math.abs(v) < 0.1 ? 2 : 3)), 6);
}

export function peakText(m: { peak: number | null; limit: number | null } | null, scale: number, unit: string): string {
  if (!m || m.peak === null) return 'No number for this cut';
  if (m.limit === null) return `Peak ${short(m.peak * scale)} ${unit}, no limit`;
  return `${num((m.peak / m.limit) * 100, 0)} % of ${short(m.limit * scale)} ${unit}`;
}

interface CardProps {
  load: Load;
  metric: Metric;
  overTime: boolean;
  height: number;
  large?: boolean;
  /** The time in the toolpath, when the playhead is in it. */
  now: number | null;
  onMove: (move: number) => void;
}

export function MetricChart(props: CardProps) {
  const m = props.load.meta.metrics[props.metric];
  const word = METRICS.find((q) => q.key === props.metric);
  if (!m || m.peak === null || !word) return <p className="hint">The engine gives no number for this cut.</p>;
  return props.overTime ? <OverTime {...props} m={m} word={word} /> : <Shares {...props} m={m} word={word} />;
}

type Word = (typeof METRICS)[number];

/** Bars from the least to the peak value. A limit beyond the peak is after a break in the axis. */
function Shares({ load, metric, m, word, height, large, onMove }: CardProps & { m: MetricMeta; word: Word }) {
  const shares = floats(load.bulk, `${metric}_time`);
  // The engine gives the edges. The first and the last bar hold the rare values, so they can be wide.
  const edges = floats(load.bulk, `${metric}_edge`);
  const firsts = load.bulk.u32(`${metric}_move`) ?? NO_MOVES;
  const low = edges[0] ?? m.min ?? 0;
  const peak = edges[edges.length - 1] ?? m.peak ?? 1;
  const most = Math.max(...shares, 1e-9);
  const far = m.limit !== null && m.limit > peak;
  const left = large ? 14 : 4;
  const top = large ? 22 : 6;
  const base = height - (large ? 34 : 15);
  const text = (v: number) => short(v * word.scale);
  return (
    <Chart height={height} label={`${word.name}: share of the cut time from ${text(low)} to ${text(peak)} ${word.unit}`}>
      {(width) => {
        const end = width - (far ? (large ? 54 : 17) : 4);
        const X = (v: number) => left + ((v - low) / (peak - low || 1)) * (end - left);
        const limitAt = far ? width - 5 : X(m.limit ?? 0);
        return (
          <>
            {Array.from(shares, (v, i) => {
              const [from, to] = [edges[i] ?? low, edges[i + 1] ?? peak];
              const [x, wide] = [X(from), X(to) - X(from)];
              if (wide <= 0) return null;
              const at = (from + to) / 2;
              const tall = v > 0 ? Math.max(1.5, (v / most) * (base - top)) : 0;
              const gap = Math.min(0.75, wide / 4);
              return (
                <g key={i} data-tip={v > 0 ? `${text(from)} to ${text(to)} ${word.unit}\n${num(v, 1)} s of the cut\nClick to go to a move with this load.` : undefined} onClick={() => v > 0 && onMove(firsts[i] ?? 0)}>
                  <rect className={classes('hb', m.limit !== null && at > m.limit && 'over', m.floor !== null && at < m.floor && 'under')} x={x + gap} y={base - tall} width={Math.max(0.5, wide - 2 * gap)} height={tall} />
                  <rect className="hit" x={x} y={top} width={wide} height={base - top} />
                </g>
              );
            })}
            <path className="axl" d={`M${left} ${base}H${end}`} />
            {m.limit !== null && (
              <g data-tip={`Limit ${text(m.limit)} ${word.unit}${far ? '\nIt is beyond the end of the axis.' : ''}`}>
                {far && <path className="axl" d={`M${end} ${base}h3M${end + 7} ${base}H${limitAt}M${end + 1} ${base + 4}l4-8M${end + 5} ${base + 4}l4-8`} />}
                <path className="lim" d={`M${limitAt} ${top - 2}V${base}`} />
                <rect className="hit" x={limitAt - 9} y={top - 2} width={14} height={base - top + 4} />
              </g>
            )}
            {m.floor !== null && m.floor > low && m.floor < peak && <Limit points={[[X(m.floor), top - 2], [X(m.floor), base]]} tip={`Rubbing floor ${text(m.floor)} ${word.unit}`} />}
            <AxisText x={left} y={height - 3}>
              {text(low)}
            </AxisText>
            <AxisText x={end} y={height - 3} anchor="end">
              {`${Math.abs(peak - (m.peak ?? peak)) < 1e-6 * Math.abs(peak) ? 'peak ' : ''}${text(peak)} ${word.unit}`}
            </AxisText>
          </>
        );
      }}
    </Chart>
  );
}

function OverTime({ load, metric, m, word, height, large, now, onMove }: CardProps & { m: MetricMeta; word: Word }) {
  const series = floats(load.bulk, metric);
  const times = floats(load.bulk, 's');
  const moves = movesOf(load.bulk);
  const peak = m.peak ?? 1;
  const inside = m.limit !== null && m.limit <= peak * (large ? 4 : 1.15);
  const most = inside ? Math.max(peak, m.limit ?? 0) * 1.12 : peak * 1.15;
  const total = times.length > 1 ? (times[times.length - 1] ?? 1) + ((times[1] ?? 0) - (times[0] ?? 0)) : 1;
  const left = large ? 54 : 4;
  const top = large ? 22 : 6;
  const base = height - (large ? 34 : 15);
  const text = (v: number) => short(v * word.scale);
  return (
    <Chart
      height={height}
      label={`${word.name} over the time of the toolpath`}
      onPointerDown={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        const share = clamp((e.clientX - box.left - left) / (box.width - left - 4), 0, 0.9999);
        onMove(moves[Math.floor(share * moves.length)] ?? 0);
      }}
    >
      {(width) => {
        const end = width - 4;
        const X = (s: number) => left + (s / total) * (end - left);
        const Y = (v: number) => base - (v / most) * (base - top);
        const pieces: [number, number][][] = [[]];
        series.forEach((v, i) => {
          if (Number.isFinite(v)) pieces.at(-1)?.push([X(times[i] ?? 0), Y(v)]);
          else if (pieces.at(-1)?.length) pieces.push([]);
        });
        return (
          <>
            {large && ticks(0, most * word.scale, 4).map((v) => (
              <g key={v}>
                <path className="grid" d={`M${left} ${Y(v / word.scale)}H${end}`} />
                <AxisText x={left - 6} y={Y(v / word.scale) + 4} anchor="end">
                  {num(v)}
                </AxisText>
              </g>
            ))}
            {pieces.map((p, i) => (
              <path key={i} className="ser" d={pathOf(p.length === 1 && p[0] ? [p[0], [p[0][0] + 1.5, p[0][1]]] : p)} />
            ))}
            {m.limit !== null && inside && <Limit points={[[left, Y(m.limit)], [end, Y(m.limit)]]} tip={`Limit ${text(m.limit)} ${word.unit}`} />}
            {m.limit !== null && !inside && (
              <g data-tip={`Limit ${text(m.limit)} ${word.unit}\nIt is above the top of the axis.`}>
                <path className="lim" d={`M${end - 18} ${top - 2}H${end}`} />
                <path className="axl" d={`M${end - 13} ${top + 9}l4-5 4 5`} />
                <rect className="hit" x={end - 20} y={0} width={20} height={top + 10} />
              </g>
            )}
            {m.floor !== null && m.floor < most && <Limit points={[[left, Y(m.floor)], [end, Y(m.floor)]]} tip={`Rubbing floor ${text(m.floor)} ${word.unit}`} />}
            {now !== null && <path className="ph" d={`M${X(now)} ${top - 4}V${base}`} />}
            <AxisText x={left} y={height - 3}>
              start
            </AxisText>
            <AxisText x={end} y={height - 3} anchor="end">
              end
            </AxisText>
          </>
        );
      }}
    </Chart>
  );
}

/** Where the cut time is, by the width and the depth of the cut, with the limits of the envelope. */
export function CellChart({ load, env, height, onMove }: { load: Load; env: Envelope | null; height: number; onMove: (move: number) => void }) {
  const cells = floats(load.bulk, 'heat');
  const firsts = load.bulk.u32('heat_move') ?? NO_MOVES;
  const meta: LoadMeta = load.meta;
  const { nx, ny, width_max_mm: wide, depth_max_mm: deep, diameter_mm: d } = meta;
  const most = useMemo(() => Math.max(...cells, 1e-9), [cells]);
  const stated = env?.stated;
  return (
    <Chart className="heat" height={height} label="Width and depth of the cut. A brighter cell holds more of the cut time.">
      {(width) => {
        const left = 40;
        const right = width - 10;
        const top = 10;
        const base = height - 34;
        const X = (ae: number) => left + (ae / wide) * (right - left);
        const Y = (ap: number) => base - (Math.min(ap, deep) / deep) * (base - top);
        const cw = (right - left) / nx;
        const ch = (base - top) / ny;
        const lines = (env?.boundary ?? []).flatMap((l, i) => {
          const points: [number, number][] | null =
            l.edge.kind === 'ap_ceiling' && l.edge.mm <= deep
              ? [[left, Y(l.edge.mm)], [right, Y(l.edge.mm)]]
              : l.edge.kind === 'ap_curve' && l.edge.points.some((p) => p[1] <= deep)
                ? l.edge.points.map(([ae, ap]) => [X(ae), Y(ap)])
                : null;
          return points ? [{ key: `${l.kind}${i}`, l, points, main: l.edge.kind === 'ap_curve' }] : [];
        });
        const labels = lines.map(({ l, points }) => ({ text: limitName(l.kind), x: right - 6, y: (points.at(-1)?.[1] ?? 0) - 5, anchor: 'end' as const }));
        const cuts = env?.plane_marks?.stated?.marks.filter((m) => m.cut !== 'body') ?? [];
        return (
          <>
            <rect className="plane" x={left} y={top} width={right - left} height={base - top} />
            {meta.contours.map((c) =>
              c.lines.map((l, i) => <path key={`${c.share}/${i}`} className="iso" data-tip={`Force line, ${c.label}${meta.budget_n === null ? '' : `\nThe budget is ${num(meta.budget_n, 0)} N`}`} d={pathOf(l.map(([ae, ap]) => [X(ae), Y(ap)] as const))} />),
            )}
            {Array.from(cells, (v, k) => {
              if (v <= 0) return null;
              const i = k % nx;
              const j = Math.floor(k / nx);
              const tip = `Width ${num(((i + 0.5) / nx) * wide, 2)} mm, depth ${num(((j + 0.5) / ny) * deep, 2)} mm\n${num(v, 1)} s of the cut\nClick to go to the first of these cuts.`;
              return <rect key={k} onClick={() => onMove(firsts[k] ?? 0)} className="hc still" style={{ opacity: 0.12 + 0.88 * Math.sqrt(v / most) }} x={left + i * cw} y={base - (j + 1) * ch} width={Math.max(0.5, cw - 0.5)} height={Math.max(0.5, ch - 0.5)} data-tip={tip} />;
            })}
            {meta.over_budget.map((o, i) => (
              <circle key={i} className="overc" cx={Math.min(right, X(o.ae_mm))} cy={Y(o.ap_mm)} r={2.5} onClick={() => onMove(o.move)} data-tip={`Over the force budget${o.force_n === null ? '' : `\n${num(o.force_n, 0)} N of ${num(meta.budget_n ?? 0, 0)} N`}\nClick to go to this cut.`} />
            ))}
            {lines.map((q) => (
              <Limit key={q.key} points={q.points} tip={limitTip(q.l)} className={q.main ? 'bind' : undefined} />
            ))}
            <Labels labels={labels} segments={lines.flatMap((q) => segmentsOf(q.points))} marks={stated?.ae_mm && stated.ap_mm ? [around(X(stated.ae_mm), Y(stated.ap_mm))] : []} width={width} height={height} />
            {ticks(0, deep, 4).map((v) => (
              <AxisText key={v} x={left - 6} y={Y(v) + 4} anchor="end">
                {num(v)}
              </AxisText>
            ))}
            {[0, 25, 50, 75, 100].map((p) => (
              <AxisText key={p} x={X((d * p) / 100)} y={height - 18} anchor={p === 0 ? 'start' : p === 100 ? 'end' : 'middle'}>
                {p}
                {p === 100 ? ' %' : ''}
              </AxisText>
            ))}
            <AxisText x={(left + right) / 2} y={height - 4} anchor="middle">
              Width, % of the tool diameter
            </AxisText>
            <Upright y={(top + base) / 2}>Depth, mm</Upright>
            {cuts.map((c, i) => (
              <Square key={i} x={Math.min(right - 6, X(c.at.ae_mm))} y={Y(c.at.ap_mm)} tip={`Planned: ${c.cut}${c.occurs === 'may_occur' ? '\nThis cut does not always occur.' : ''}`} />
            ))}
            {stated?.ae_mm && stated.ap_mm && <circle className="setp" cx={Math.min(right - 6, X(stated.ae_mm))} cy={Y(stated.ap_mm)} r={6} data-tip={`The stated cut\nWidth ${num(stated.ae_mm, 2)} mm, depth ${num(stated.ap_mm, 2)} mm`} />}
          </>
        );
      }}
    </Chart>
  );
}
