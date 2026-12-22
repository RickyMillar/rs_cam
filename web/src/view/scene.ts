/** What the main view shows, from the state of the host and the state of the page. */

import type { Setup, Snapshot, Toolpath } from '../api/types';
import type { Fineness } from '../api/client';
import type { Look } from '../state/ui';
import { type Source, sources } from './bulkCache';

/** The view frame of a setup: each value that moves the data of the host in it. */
export function turnOf(snap: Snapshot, setup: Setup): string {
  return `${setup.face_up}/${setup.z_rotation}/${snap.project.stock.join('x')}/${snap.project.stock_origin.join()}`;
}

/** The enabled toolpath that comes before this one in its setup, or null. */
export function toolpathBefore(snap: Snapshot, setup: Setup, id: number): Toolpath | null {
  const at = setup.toolpath_ids.indexOf(id);
  for (const other of setup.toolpath_ids.slice(0, Math.max(0, at)).reverse()) {
    const t = snap.toolpaths.find((q) => q.id === other);
    if (t?.enabled) return t;
  }
  return null;
}

export function startSource(snap: Snapshot, setup: Setup, fineness: Fineness = 'view'): Source {
  return sources.start(setup.id, `${snap.sim.key ?? '-'}/${turnOf(snap, setup)}`, fineness);
}

/** The stock that a choice of `Show` gives, or null when no simulation holds it. */
export function stockSource(snap: Snapshot, setup: Setup, t: Toolpath | null, look: Look, fineness: Fineness = 'view'): Source | null {
  const turn = turnOf(snap, setup);
  const { key } = snap.sim;
  if (look === 'model') return null;
  if (look === 'finished') return key ? sources.final(setup.id, key, turn, fineness) : null;
  // The run holds no stock for a toolpath that is off. Its stock is the one before it.
  const shown = t && (look === 'before' || !t.enabled) ? toolpathBefore(snap, setup, t.id) : t;
  if (!shown) return startSource(snap, setup, fineness);
  return key ? sources.after(shown.id, key, turn, fineness) : null;
}

export function pathSource(snap: Snapshot, setup: Setup, t: Toolpath): Source | null {
  return t.result_key ? sources.path(t.id, t.result_key, turnOf(snap, setup)) : null;
}
