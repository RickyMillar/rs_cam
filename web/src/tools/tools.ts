/** The full data of the tools of the project, and the outline of a tool for a drawing. */

import { callTool } from '../api/client';
import type { Snapshot } from '../api/types';
import { type Read, useRead } from '../state/reads';

export interface ToolData {
  id: number;
  name: string;
  tool_type: string;
  diameter: number;
  cutting_length: number;
  flute_count: number;
  corner_radius_mm?: number;
  included_angle_deg: number;
  taper_half_angle_deg: number;
  cut_direction: string;
  size_label: string;
  size_units: string;
  [key: string]: unknown;
}

export function useTools(snap: Snapshot): Read<ToolData[]> {
  return useRead('tools', `${snap.project.revision}`, () => callTool<ToolData[]>('list_tools'));
}

export type Outline = [r: number, z: number][];

function ball(r: number): Outline {
  return Array.from({ length: 13 }, (_, i) => [r * Math.sin((i * Math.PI) / 24), r * (1 - Math.cos((i * Math.PI) / 24))]);
}

/** Half of the cutting part, from the tip up. `r` is the distance to the axis. */
export function outlineOf(t: ToolData): Outline {
  const r = t.diameter / 2;
  const top = t.cutting_length;
  switch (t.tool_type) {
    case 'ball_nose':
      return [...ball(r), [r, top]];
    case 'tapered_ball_nose':
      return [...ball(r), [r + (top - r) * Math.tan((t.taper_half_angle_deg * Math.PI) / 180), top]];
    case 'v_bit': {
      const high = r / Math.tan((t.included_angle_deg * Math.PI) / 360);
      return high < top ? [[0, 0], [r, high], [r, top]] : [[0, 0], [(r * top) / high, top]];
    }
    case 'bull_nose': {
      const c = Math.min(t.corner_radius_mm ?? 0, r);
      return [[0, 0], ...ball(c).map(([x, z]) => [r - c + x, z] as [number, number]), [r, top]];
    }
    default:
      return [[0, 0], [r, 0], [r, top]];
  }
}
