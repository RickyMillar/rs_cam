/** The last state that the host sent. Only the event stream writes it. */

import { host, listen } from '../api/client';
import type { Snapshot, Toolpath } from '../api/types';
import { createStore, useStore } from './store';

interface Server {
  snap: Snapshot | null;
  online: boolean;
}

export const server = createStore<Server>({ snap: null, online: true });

export function connect(): () => void {
  const accept = (snap: Snapshot) => {
    const was = server.get().snap;
    if (was && snap.seq < was.seq && snap.project.path === was.project.path && server.get().online) return;
    server.set({ snap });
  };
  host.state().then(accept, () => server.set({ online: false }));
  return listen(accept, (online) => server.set({ online }));
}

export function snapshot(): Snapshot {
  const snap = server.get().snap;
  if (!snap) throw new Error('There is no state yet.');
  return snap;
}

/** The snapshot. Use it only below `App`, which waits for the first one. */
export function useSnap(): Snapshot {
  const snap = useStore(server, (s) => s.snap);
  if (!snap) throw new Error('There is no state yet.');
  return snap;
}

export function useOnline(): boolean {
  return useStore(server, (s) => s.online);
}

export function toolpathOf(snap: Snapshot, id: number | null): Toolpath | null {
  return snap.toolpaths.find((t) => t.id === id) ?? null;
}

/** The toolpaths in the run order: setup by setup. */
export function runOrder(snap: Snapshot): Toolpath[] {
  const byId = new Map(snap.toolpaths.map((t) => [t.id, t]));
  return snap.setups.flatMap((s) => s.toolpath_ids.map((id) => byId.get(id)).filter((t) => t !== undefined));
}

/** The number on the card of a toolpath, from 1. */
export function placeOf(snap: Snapshot, id: number): number {
  return runOrder(snap).findIndex((t) => t.id === id) + 1;
}

/** The host works on a plan or a lane is active. A run book that the host writes blocks no work. */
export function isBusy(snap: Snapshot): boolean {
  return snap.jobs.plan !== null || snap.jobs.lanes.some((l) => l.active && l.lane !== 'analysis' && !l.job?.startsWith('Run book'));
}
