import type { Bulk } from '../api/bulk';
import { firstAbove } from '../view/bodies';

type Point = [number, number, number];

/** The place of the tool in a path, when `share` of the move `move` is done. */
export function placeIn(path: Bulk, move: number, share: number): Point | null {
  const position = path.f32('position');
  const moves = path.u32('move');
  if (!position || !moves?.length) return null;
  const at = (i: number): Point => [position[i * 3] ?? 0, position[i * 3 + 1] ?? 0, position[i * 3 + 2] ?? 0];
  const end = firstAbove(moves, move);
  const start = firstAbove(moves, move - 1);
  if (end === start) return at(Math.max(0, start - 1));
  const lengths: number[] = [];
  let total = 0;
  for (let i = start; i + 1 < end; i += 2) {
    const [a, b] = [at(i), at(i + 1)];
    total += Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    lengths.push(total);
  }
  const way = total * Math.min(1, Math.max(0, share));
  const n = Math.max(0, lengths.findIndex((l) => l >= way));
  const [a, b] = [at(start + n * 2), at(start + n * 2 + 1)];
  const before = lengths[n - 1] ?? 0;
  const k = (way - before) / Math.max(1e-9, (lengths[n] ?? 1) - before);
  return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
}
