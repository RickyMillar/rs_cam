/** The boxes of obstacles and stock changes, in the frame of the setup. */

import { num } from '../lib/format';
import type { ShownItem } from './doors';
import type { ChangeShape, ObstacleShape, Vec3 } from './data';

export interface Box {
  min: Vec3;
  max: Vec3;
}

/** Moves a box between the frame of its values and the view frame. */
export function moved(b: Box, by: Vec3): Box {
  const at = (p: Vec3): Vec3 => [p[0] + by[0], p[1] + by[1], p[2] + by[2]];
  return { min: at(b.min), max: at(b.max) };
}

export const back = (v: Vec3): Vec3 => [-v[0], -v[1], -v[2]];

/** Only a box has its place in the read. For an outline or a model, the host gives the bounds. */
export function boxOf(g: ObstacleShape | ChangeShape): Box | null {
  return g.kind === 'box' ? { min: g.min, max: g.max } : null;
}

/** The place of an obstacle or a change in the view frame. */
export function shownBox(q: { id: number; geometry: ObstacleShape | ChangeShape }, known: readonly ShownItem[], shift: Vec3): Box | null {
  const own = boxOf(q.geometry);
  if (own) return moved(own, shift);
  const k = known.find((s) => s.id === q.id);
  return k?.min && k.max ? { min: k.min, max: k.max } : null;
}

/** The place of the stock in the frame of the values. */
export function stockText(size: Vec3, shift: Vec3): string {
  return (['X', 'Y', 'Z'] as const).map((a, i) => `${a} ${num(-(shift[i] ?? 0), 2)} to ${num((size[i] ?? 0) - (shift[i] ?? 0), 2)}`).join(', ');
}

export function modelIds(g: ObstacleShape | ChangeShape): number[] {
  if (g.kind === 'box') return [];
  if ('model_id' in g && typeof g.model_id === 'number') return [g.model_id];
  return g.model_ids ?? [];
}
