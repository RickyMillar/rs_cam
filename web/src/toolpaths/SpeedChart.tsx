/** Feed rate against spindle speed: the limits of the machine, the recommended point and the speeds now. */

import { around, AxisText, Chart, Diamond, Labels, Limit, segmentsOf, Upright } from '../charts/Chart';
import { type Label, type Segment, ticks } from '../charts/labels';
import { clamp, classes, num } from '../lib/format';
import { gesture } from '../lib/gesture';
import type { Emitted, LimitRow, MachineInfo, Rationale } from './feeds';

export interface Speeds {
  feed: number | null;
  rpm: number | null;
}

interface Props {
  now: Speeds;
  flutes: number | null;
  machine: MachineInfo | null;
  advice: Rationale | null;
  rows: readonly LimitRow[];
  program: Emitted | null;
  lock: string;
  height: number;
  large?: boolean;
  onDraft: (s: Speeds | null) => void;
  onCommit: (key: 'feed_rate' | 'spindle_rpm', value: number) => void;
}

const LEFT = 58;
const RIGHT = 14;
const TOP = 12;
const BOTTOM = 36;

type Points = [number, number][];

export function SpeedChart(props: Props) {
  const { now, machine, advice, flutes, program, height } = props;
  const rec = advice?.basis?.rpm ?? null;
  const band = advice?.basis?.vendor_band?.lowest ?? null;
  const cap = machine?.cutting_feed_ceiling_mm_min ?? null;
  const low = machine?.spindle.min_rpm ?? null;
  const high = machine?.spindle.max_rpm ?? null;
  const rubs = props.rows.find((r) => r.check.limit === 'rubbing_floor' && r.check.bound !== null)?.check.bound ?? null;
  const fed = program?.feeds.cutting ?? null;
  const need = Math.max(now.feed ?? 0, rec?.feed_mm_min ?? 0, fed?.max_mm_min ?? 0, 500) * 1.25;
  const maxFeed = cap !== null && (props.large || cap <= need * 1.6) ? Math.max(cap * 1.08, need) : need;
  const maxRpm = Math.max(high ?? 0, now.rpm ?? 0, rec?.value ?? 0, 1000) * 1.1;
  const ceiling = Math.min(maxFeed, cap ?? maxFeed);

  return (
    <Chart className="spd" height={height} label={`Feed rate against spindle speed. Now ${num(now.feed ?? Number.NaN)} mm/min at ${num(now.rpm ?? Number.NaN)} RPM.`}>
      {(width) => {
        const right = width - RIGHT;
        const base = height - BOTTOM;
        const X = (v: number) => LEFT + (Math.min(v, maxRpm) / maxRpm) * (right - LEFT);
        const Y = (v: number) => base - (Math.min(v, maxFeed) / maxFeed) * (base - TOP);
        /** The line of one chip per tooth, up to the walls. */
        const chipLine = (chip: number): Points => {
          const slope = chip * (flutes ?? 0);
          const rpm = Math.min(high ?? maxRpm, slope > 0 ? ceiling / slope : maxRpm);
          return [
            [X(0), Y(0)],
            [X(rpm), Y(rpm * slope)],
          ];
        };
        const lines: { name: string; tip: string; points: Points; className?: string; label?: Label }[] = [];
        const labels: Label[] = [];
        const wall = (name: string, tip: string, points: Points, label: Omit<Label, 'text'>) => {
          lines.push({ name, tip, points });
          labels.push({ text: name, ...label });
        };
        if (cap !== null) {
          if (cap <= maxFeed) wall('Max feed', `Max feed\n${num(cap)} mm/min, the cutting feed limit of the machine`, [[LEFT, Y(cap)], [right, Y(cap)]], { x: LEFT + 6, y: Y(cap) + 14 });
          else labels.push({ text: `Max feed ${num(cap)} is higher`, x: LEFT + 6, y: TOP + 11, dim: true });
        }
        if (low !== null) wall('Min RPM', `Min RPM\n${num(low)} RPM, the slowest spindle speed`, [[X(low), base], [X(low), Y(ceiling)]], { x: X(low) + 6, y: Y(ceiling * 0.82) });
        if (high !== null) wall('Max RPM', `Max RPM\n${num(high)} RPM, the fastest spindle speed`, [[X(high), base], [X(high), Y(ceiling)]], { x: X(high) - 6, y: Y(ceiling * 0.7), anchor: 'end' });
        if (rubs !== null && flutes) {
          const points = chipLine(rubs);
          wall('Rubbing', `Rubbing\n${num(rubs)} mm/tooth. Below this line the edge rubs and does not cut.`, points, { x: X((low ?? 0) * 1.1), y: Y((low ?? 0) * 1.1 * rubs * flutes) - 7 });
        }
        if (band && flutes) {
          for (const [chip, word] of [[band.chip_min_mm, 'lowest'], [band.chip_max_mm, 'highest']] as const) {
            if (chip === null || band.chip_min_mm === null) continue;
            lines.push({ name: `band ${word}`, className: 'cont', tip: `Vendor range\n${num(chip, 4)} mm/tooth, the ${word} chip of ${band.vendor}\n${band.row}`, points: chipLine(chip) });
          }
        }
        if (rec && flutes) lines.push({ name: 'chip', className: 'iso', tip: `Equal chip\n${num(rec.chip_load_mm, 4)} mm/tooth, the recommended chip`, points: chipLine(rec.feed_mm_min / rec.value / flutes) });
        const segments: Segment[] = lines.flatMap((l) => segmentsOf(l.points));
        const marks = [];
        const at = now.feed !== null && now.rpm !== null ? { x: X(now.rpm), y: Y(now.feed), chip: flutes ? now.feed / now.rpm / flutes : null } : null;
        if (at) {
          marks.push(around(at.x, at.y, 9));
          labels.push({ text: 'Now', x: at.x + 11, y: at.y + 4, strong: true });
        }
        if (rec) {
          marks.push(around(X(rec.value), Y(rec.feed_mm_min), 9));
          const same = at && Math.hypot(at.x - X(rec.value), at.y - Y(rec.feed_mm_min)) < 14;
          if (!same) labels.push({ text: 'Recommended', x: X(rec.value) - 12, y: Y(rec.feed_mm_min) + 4, anchor: 'end' });
        }
        return (
          <>
            {ticks(0, maxFeed, 4).map((v) => (
              <g key={v}>
                <path className="grid" d={`M${LEFT} ${Y(v)}H${right}`} />
                <AxisText x={LEFT - 7} y={Y(v) + 4} anchor="end">
                  {num(v)}
                </AxisText>
              </g>
            ))}
            {ticks(0, maxRpm, 4).map((v, i) => (
              <AxisText key={v} x={X(v)} y={height - 19} anchor={i ? 'middle' : 'start'}>
                {num(v)}
              </AxisText>
            ))}
            <AxisText x={(LEFT + right) / 2} y={height - 4} anchor="middle">
              Spindle, RPM
            </AxisText>
            <Upright y={(TOP + base) / 2}>Feed, mm/min</Upright>
            {low !== null && <path className="nogo" d={`M${LEFT} ${base}H${X(low)}V${Y(ceiling)}H${LEFT}z`} />}
            {high !== null && <path className="nogo" d={`M${X(high)} ${base}H${right}V${Y(ceiling)}H${X(high)}z`} />}
            {lines.map((l) => (
              <Limit key={l.name} points={l.points} tip={l.tip} className={l.className} />
            ))}
            <Labels labels={labels} segments={segments} marks={marks} width={width} height={height} />
            {rec && <Diamond x={X(rec.value)} y={Y(rec.feed_mm_min)} tip={`Recommended\n${num(rec.value)} RPM, ${num(rec.feed_mm_min)} mm/min`} />}
            {fed && now.rpm !== null && (
              <rect
                className={classes('prog', !program?.warning && 'fine')}
                x={X(now.rpm) - 12}
                y={Y(fed.max_mm_min) - 2}
                width={24}
                height={Math.max(4, Y(fed.min_mm_min) - Y(fed.max_mm_min) + 2)}
                data-tip={`The program runs ${num(fed.min_mm_min)} to ${num(fed.max_mm_min)} mm/min`}
              />
            )}
            {at && (
              <circle
                className="setp"
                cx={at.x}
                cy={at.y}
                r={6.5}
                data-tip={`Now\n${num(now.rpm ?? 0)} RPM, ${num(now.feed ?? 0)} mm/min${at.chip === null ? '' : `\n${num(at.chip, 4)} mm/tooth`}`}
                onPointerDown={(e) => {
                  if (e.button !== 0) return;
                  e.preventDefault();
                  const box = e.currentTarget.ownerSVGElement?.getBoundingClientRect();
                  if (!box) return;
                  const free = props.lock === 'feed' ? 'spindle_rpm' : 'feed_rate';
                  let value: number | null = null;
                  gesture(e, {
                    min: 3,
                    cursor: free === 'feed_rate' ? 'ns-resize' : 'ew-resize',
                    move: (q) => {
                      value =
                        free === 'feed_rate'
                          ? Math.round((clamp((base - (q.clientY - box.top)) / (base - TOP), 0.002, 1) * maxFeed) / 10) * 10
                          : Math.round((clamp((q.clientX - box.left - LEFT) / (right - LEFT), 0.01, 1) * maxRpm) / 100) * 100;
                      props.onDraft(free === 'feed_rate' ? { ...now, feed: value } : { ...now, rpm: value });
                    },
                    end: (moved) => {
                      if (moved && value !== null) props.onCommit(free, value);
                      else props.onDraft(null);
                    },
                    cancel: () => props.onDraft(null),
                  });
                }}
              />
            )}
          </>
        );
      }}
    </Chart>
  );
}
