/** How the tool goes into the wood, at one scale for the width and the depth. */

import { AxisText, Chart, pathOf } from '../charts/Chart';
import { num } from '../lib/format';

interface EntryProps {
  style: string;
  angle: number | null;
  /** Null when the engine takes it from the tool. */
  radius: number | null;
  pitch: number | null;
  /** From the feed height to the top of the cut, in mm. */
  drop: number;
  height: number;
}

const TOP = 28;
const BOTTOM = 24;

export function EntryDrawing({ style, angle, radius, pitch, drop, height }: EntryProps) {
  if (drop <= 0) return <p className="hint">The feed height is not above the top height, so there is no entry to draw.</p>;
  return (
    <Chart height={height} className="dg" label={`Entry: ${style}`}>
      {(width) => {
        const base = height - BOTTOM;
        const scale = (base - TOP) / drop;
        const cx = width * 0.48;
        return (
          <>
            <path className="e-pl" d={`M14 ${TOP}H${width - 14}M14 ${base}H${width - 14}`} />
            <AxisText x={width - 14} y={TOP - 6} anchor="end">
              Feed height
            </AxisText>
            <AxisText x={width - 14} y={base + 16} anchor="end">
              Top height
            </AxisText>
            <path className="lead2" d={`M26 ${TOP}V${base}M21 ${TOP}h10M21 ${base}h10`} />
            <AxisText x={38} y={(TOP + base) / 2 + 4}>
              {`${num(drop, 2)} mm`}
            </AxisText>
            {style === 'ramp' && angle ? (
              <Ramp angle={angle} drop={drop} scale={scale} base={base} width={width} cx={cx} />
            ) : style === 'helix' && pitch ? (
              <Helix radius={radius} pitch={pitch} drop={drop} scale={scale} cx={cx} />
            ) : (
              <>
                <path className="e-path" d={`M${cx} 4V${base}`} />
                <text className="ln" x={cx + 12} y={(TOP + base) / 2 + 4}>
                  {style === 'ramp' ? 'Automatic ramp angle' : 'Straight plunge'}
                </text>
              </>
            )}
          </>
        );
      }}
    </Chart>
  );
}

function Ramp({ angle, drop, scale, base, width, cx }: { angle: number; drop: number; scale: number; base: number; width: number; cx: number }) {
  const length = drop / Math.tan((angle * Math.PI) / 180);
  const from = cx - 60;
  const wide = Math.min(scale, (width - from - 50) / length);
  const to = from + length * wide;
  return (
    <>
      <path className="e-path" d={`M${from} 4V${TOP}L${to} ${base}`} />
      <text className="ln" x={(from + to) / 2 + 12} y={(TOP + base) / 2 - 8}>
        {`${num(angle)}°, ${num(length, 1)} mm long`}
      </text>
      {wide < scale && (
        <AxisText x={38} y={base + 16}>
          Length not to scale
        </AxisText>
      )}
    </>
  );
}

function Helix({ radius, pitch, drop, scale, cx }: { radius: number | null; pitch: number; drop: number; scale: number; cx: number }) {
  const r = radius === null ? 30 : Math.min(radius * scale, 74);
  const turns = Math.min(drop / pitch, 60);
  const points = Array.from({ length: Math.ceil(turns * 24) + 1 }, (_, i) => {
    const a = (i / 24) * 2 * Math.PI;
    return [cx + r * Math.cos(a), TOP + Math.min(drop, (i / 24) * pitch) * scale + Math.sin(a) * 4] as [number, number];
  });
  return (
    <>
      <path className="e-path" d={`M${cx + r} 4V${TOP}`} />
      <path className="e-path" d={pathOf(points)} />
      <text className="ln" x={cx + r + 16} y={TOP + (drop * scale) / 2 + 4}>
        {`${num(drop / pitch, 1)} turns, ${radius === null ? 'automatic radius' : `radius ${num(radius, 2)} mm`}`}
      </text>
    </>
  );
}

export function LeadDrawing({ radius }: { radius: number }) {
  return (
    <Chart height={84} className="dg" label={`Lead-in and lead-out with a radius of ${radius} mm`}>
      {(width) => {
        const r = Math.min(28, 12 + radius * 4);
        const y = 56;
        const a = width * 0.3;
        const b = width * 0.7;
        return (
          <>
            <path className="wallp" d={`M0 84V${y + 9}H${width}V84z`} />
            <path className="e-path" d={`M${a - r} ${y - r}A${r} ${r} 0 0 0 ${a} ${y}H${b}A${r} ${r} 0 0 0 ${b + r} ${y - r}`} />
            <path className="arr" d={`M${width / 2 - 4} ${y - 5}l8 5l-8 5`} />
            <text className="ln" x={a - r - 6} y={y - r + 4} textAnchor="end">
              In
            </text>
            <text className="ln" x={b + r + 6} y={y - r + 4}>
              Out
            </text>
          </>
        );
      }}
    </Chart>
  );
}
