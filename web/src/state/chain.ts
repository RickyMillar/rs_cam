/** Walks the dependency lines that the host gives. It holds no rule of its own. */

import type { Edge } from '../api/types';

function walk(edges: readonly Edge[], id: number, next: (e: Edge, at: number) => number | null): Set<number> {
  const out = new Set<number>();
  const todo = [id];
  for (let at = todo.pop(); at !== undefined; at = todo.pop()) {
    for (const e of edges) {
      const n = next(e, at);
      if (n !== null && n !== id && !out.has(n)) {
        out.add(n);
        todo.push(n);
      }
    }
  }
  return out;
}

/** Each toolpath that `id` needs. */
export function needs(edges: readonly Edge[], id: number): Set<number> {
  return walk(edges, id, (e, at) => (e.from === at ? e.to : null));
}

/** Each toolpath that needs `id`. */
export function follows(edges: readonly Edge[], id: number): Set<number> {
  return walk(edges, id, (e, at) => (e.to === at ? e.from : null));
}
