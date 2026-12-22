/** The tool in the wood, at the scale of the tool, with the width and the depth of the cut in the drawing. */

import type { Toolpath } from '../api/types';
import { AxisText, Chart, pathOf } from '../charts/Chart';
import { outlineOf, type ToolData } from '../tools/tools';
import { ParamNumber, tipOf } from './fields';
import type { ParamDef, Params } from './params';
import { labelOf } from './vocab';

/** The names that the engine uses for the side step and the down step. The first one that exists is drawn. */
const SIDE = ['stepover', 'raster_stepover', 'offset_stepover'];
const DOWN = ['depth_per_pass', 'z_step', 'max_stepdown', 'pitch', 'peck_depth', 'max_depth', 'pocket_depth'];

export function drawnParams(p: Params): { side: string | null; down: string | null } {
  const has = (name: string) => name in p.operation.params;
  return { side: SIDE.find(has) ?? null, down: DOWN.find(has) ?? null };
}

interface Props {
  t: Toolpath;
  p: Params;
  defs: readonly ParamDef[];
  tool: ToolData;
  /** The cut that the engine states, where the operation has no field for it. */
  stated: { ae_mm: number | null; ap_mm: number | null } | null;
  height: number;
}

export function CutDrawing({ t, p, defs, tool, stated, height }: Props) {
  const { side, down } = drawnParams(p);
  const value = (name: string | null) => (name && typeof p.operation.params[name] === 'number' ? (p.operation.params[name] as number) : null);
  const ae = value(side) ?? stated?.ae_mm ?? null;
  const ap = value(down) ?? stated?.ap_mm ?? null;
  const field = (name: string | null) => defs.find((d) => d.name === name);
  const sideDef = field(side);
  const downDef = field(down);
  return (
    <div className="dg cutd">
      <Chart height={height} label={`The cut: width ${ae ?? 'not set'} mm, depth ${ap ?? 'not set'} mm`}>
        {(width) => {
          const d = tool.diameter;
          const scale = Math.min(92 / d, (height - 62) / Math.max(ap ?? d / 2, d * 0.35));
          const floor = height - 26;
          const deep = (ap ?? 0) * scale;
          const wide = Math.min(ae ?? 0, d) * scale;
          const cx = Math.max(110, width * 0.34);
          const r = (d * scale) / 2;
          const top = floor - deep;
          const outline = outlineOf(tool).map(([x, z]) => [x * scale, floor - z * scale] as [number, number]);
          const cut = outline.filter(([, y]) => y > -20);
          const last = outline[cut.length];
          if (last) cut.push([last[0], -20]);
          const body = [...cut.map(([x, y]) => [cx + x, y] as [number, number]), ...[...cut].reverse().map(([x, y]) => [cx - x, y] as [number, number])];
          return (
            <>
              <path className="wallp" d={`M0 ${height}V${floor}H${cx + r}V${top}H${width}V${height}z`} />
              {deep > 0 && wide > 0 && <rect className="cutm" x={cx + r - wide} y={top} width={wide} height={deep} />}
              <path className="tl" d={pathOf(body, true)} />
              <path className="e-ax" d={`M${cx} 0V${floor + 8}`} />
              {wide > 0 && <path className="lead2" d={`M${cx + r - wide} ${floor + 6}v8M${cx + r} ${floor + 6}v8M${cx + r - wide} ${floor + 10}h${wide}`} />}
              {deep > 0 && <path className="lead2" d={`M${cx + r + 10} ${top}h8M${cx + r + 10} ${floor}h8M${cx + r + 14} ${top}v${deep}`} />}
              <AxisText x={cx - r - 8} y={14} anchor="end">
                {`Ø ${tool.diameter} mm`}
              </AxisText>
            </>
          );
        }}
      </Chart>
      <div className="onfs">
        {downDef && (
          <label className="onfr" data-tip={tipOf(downDef)}>
            <span>{labelOf(downDef.name)}</span>
            <ParamNumber t={t} def={downDef} value={p.operation.params[downDef.name]} />
          </label>
        )}
        {sideDef && (
          <label className="onfr" data-tip={tipOf(sideDef)}>
            <span>{labelOf(sideDef.name)}</span>
            <ParamNumber t={t} def={sideDef} value={p.operation.params[sideDef.name]} />
          </label>
        )}
      </div>
    </div>
  );
}
