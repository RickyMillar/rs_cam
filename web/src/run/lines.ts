/** The drawing of the dependency lines. The lines themselves come from the host. */

import type { Edge } from '../api/types';

export interface Place {
  left: number;
  width: number;
  /** The setup of the card is closed, so the line goes to the setup. */
  folded: boolean;
}

export interface Line {
  edge: Edge;
  path: string;
  arrow: string;
  middle: number;
  top: number;
}

const R = 5;

/** A line starts at its source, and the arrow is at the toolpath that reads it. */
export function linesOf(edges: readonly Edge[], order: readonly number[], place: (id: number) => Place | null, base: number): Line[] {
  const out: Line[] = [];
  for (const edge of edges) {
    const a = place(edge.to);
    const b = place(edge.from);
    if (!a || !b || (a.folded && b.folded)) continue;
    const regions = edge.kind === 'regions';
    const far = Math.abs(order.indexOf(edge.to) - order.indexOf(edge.from)) > 1;
    const top = regions ? base - 21 : far ? base - 14 : base - 9;
    const end = base - 2;
    const x0 = a.left + a.width * (regions ? 0.58 : 0.7);
    const x1 = b.left + b.width * (regions ? 0.42 : 0.3);
    const s = x1 > x0 ? 1 : -1;
    out.push({
      edge,
      path: `M${x0} ${end}V${top + R}Q${x0} ${top} ${x0 + R * s} ${top}H${x1 - R * s}Q${x1} ${top} ${x1} ${top + R}V${end}`,
      arrow: `M${x1 - 3.5} ${end - 5}l3.5 5l3.5 -5`,
      middle: (x0 + x1) / 2,
      top,
    });
  }
  return out;
}

/** The order of the cards after one card moves to a new place. */
export function moved(order: readonly number[], id: number, to: number): number[] {
  const rest = order.filter((i) => i !== id);
  rest.splice(to, 0, id);
  return rest;
}

/** The place for a dragged card whose middle is at `centre`. */
export function dropPlace(cards: readonly { left: number; width: number }[], from: number, centre: number): number {
  return cards.filter((r, i) => i !== from && r.left + r.width / 2 < centre + (i > from ? 1 : 0)).length;
}
