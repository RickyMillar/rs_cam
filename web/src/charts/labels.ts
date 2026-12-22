/** Puts the labels of a chart in free places. A label crosses no line, no mark and no other label. */

export type Segment = readonly [x0: number, y0: number, x1: number, y1: number];
/** left, top, right, bottom */
export type Box = readonly [number, number, number, number];

export interface Label {
  text: string;
  x: number;
  y: number;
  anchor?: 'start' | 'middle' | 'end';
  strong?: boolean;
  dim?: boolean;
}

export interface Obstacles {
  width: number;
  height: number;
  segments: readonly Segment[];
  boxes: readonly Box[];
}

const DX = [0, 6, 12, 20, 30, 45, 65, 90, 130, 180, 240];
const DY = [0, 4, 8, 12, 16, 21, 26, 32];
const both = (list: number[]) => list.flatMap((d) => (d ? [d, -d] : [0]));

/** The places to try, the nearest first. */
const TRIES = both(DX)
  .flatMap((x) => both(DY).map((y) => ({ x, y, far: Math.abs(x) * 0.7 + Math.abs(y) })))
  .sort((a, b) => a.far - b.far);

const ASCENT = 10;
const DESCENT = 3;

export function boxOf(l: Label, width: number): Box {
  const left = l.anchor === 'end' ? l.x - width : l.anchor === 'middle' ? l.x - width / 2 : l.x;
  return [left - 2, l.y - ASCENT, left + width + 2, l.y + DESCENT];
}

function overlap(a: Box, b: Box): boolean {
  return a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
}

/** True when a part of the segment is inside the box. */
export function crosses(s: Segment, b: Box): boolean {
  const dx = s[2] - s[0];
  const dy = s[3] - s[1];
  let from = 0;
  let to = 1;
  const sides: [number, number][] = [
    [-dx, s[0] - b[0]],
    [dx, b[2] - s[0]],
    [-dy, s[1] - b[1]],
    [dy, b[3] - s[1]],
  ];
  for (const [p, q] of sides) {
    if (p === 0) {
      if (q <= 0) return false;
    } else if (p < 0) from = Math.max(from, q / p);
    else to = Math.min(to, q / p);
  }
  return from < to;
}

/** A label that has no free place is left out. The hover text of its line still names it. */
export function place(labels: readonly Label[], widthOf: (text: string) => number, o: Obstacles): Label[] {
  const taken: Box[] = [...o.boxes];
  const out: Label[] = [];
  for (const l of labels) {
    const width = widthOf(l.text);
    for (const t of TRIES) {
      const moved = { ...l, x: l.x + t.x, y: l.y + t.y };
      const b = boxOf(moved, width);
      const inside = b[0] >= 1 && b[2] <= o.width - 1 && b[1] >= 0 && b[3] <= o.height;
      if (!inside || taken.some((q) => overlap(b, q)) || o.segments.some((s) => crosses(s, b))) continue;
      taken.push(b);
      out.push(moved);
      break;
    }
  }
  return out;
}

/** Round axis values from `low` to `high`, about `count` of them. */
export function ticks(low: number, high: number, count = 5): number[] {
  const span = high - low;
  if (!(span > 0)) return [low];
  const raw = span / count;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = ([1, 2, 2.5, 5, 10].find((m) => m * power >= raw) ?? 10) * power;
  const out: number[] = [];
  for (let k = Math.ceil(low / step - 1e-9); k * step <= high + step * 1e-6; k++) out.push(Number((k * step).toFixed(9)));
  return out;
}
