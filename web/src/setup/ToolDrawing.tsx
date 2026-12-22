/** The outline of a tool with its lengths. The scale is the same on both axes. */

import { Chart, pathOf } from '../charts/Chart';
import { num } from '../lib/format';
import { outlineOf, type ToolData } from '../tools/tools';

export function ToolDrawing({ tool, known, stickout, shank }: { tool: ToolData; /** The project states the cutting length. */ known: boolean; stickout: number | null; shank: number | null }) {
  const half = outlineOf(tool);
  const wide = Math.max(...half.map(([r]) => r));
  const top = half.at(-1)?.[1] ?? tool.cutting_length;
  const high = Math.max(stickout ?? 0, top);
  const height = 220;
  return (
    <Chart height={height} label={`${tool.name}, diameter ${num(tool.diameter, 3)} mm, cutting length ${num(tool.cutting_length, 2)} mm`}>
      {(width) => {
        const k = Math.min((height - 64) / high, 130 / Math.max(2 * wide, shank ?? 0));
        const cx = width * 0.42;
        const base = height - 34;
        const y = (z: number) => base - z * k;
        const side = half.map(([r, z]) => [cx + r * k, y(z)] as [number, number]);
        const other = [...half].reverse().map(([r, z]) => [cx - r * k, y(z)] as [number, number]);
        const right = cx + Math.max(wide, (shank ?? 0) / 2, 12 / k) * k + 24;
        const r = (tool.diameter / 2) * k;
        const lengths: [string, number, number][] = [[known ? `${num(tool.cutting_length, 2)} cutting` : `${num(tool.cutting_length, 2)} assumed`, tool.cutting_length, right]];
        if (stickout !== null) lengths.push([`${num(stickout, 2)} stickout`, stickout, right + 92]);
        return (
          <>
            {stickout !== null && <rect className="hold" x={cx - Math.max(22, wide * k + 8)} y={y(stickout) - 22} width={2 * Math.max(22, wide * k + 8)} height={22} />}
            {stickout !== null && shank !== null && stickout > top && <rect className="tool" x={cx - (shank / 2) * k} y={y(stickout)} width={shank * k} height={(stickout - top) * k} />}
            <path className="tool" d={pathOf([...side, ...other], true)} />
            <path className="mk1" d={`M${cx - wide * k - 8} ${y(tool.cutting_length)}H${cx + wide * k + 8}`} />
            {lengths.map(([text, v, x]) => (
              <g className="dim" key={text}>
                <path d={`M${x - 5} ${base}h10M${x - 5} ${y(v)}h10M${x} ${base}V${y(v)}`} />
                <text x={x + 8} y={(base + y(v)) / 2 + 4}>
                  {text}
                </text>
              </g>
            ))}
            <g className="dim">
              <path d={`M${cx - r} ${base + 8}v10M${cx + r} ${base + 8}v10M${cx - r} ${base + 13}H${cx + r}`} />
              <text x={cx - r - 8} y={base + 18} textAnchor="end">{`Ø${num(tool.diameter, 3)}`}</text>
            </g>
          </>
        );
      }}
    </Chart>
  );
}
