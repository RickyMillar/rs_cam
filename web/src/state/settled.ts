/** The last snapshot with no run in progress. The main view shows this one, so it changes only when a run is done. */

import type { Snapshot } from '../api/types';
import { server } from './server';
import { useStore } from './store';

let settled: Snapshot | null = null;

server.subscribe(() => {
  const { snap } = server.get();
  if (snap && (snap.jobs.plan === null || !settled || settled.project.path !== snap.project.path)) settled = snap;
});

export function useSettled(): Snapshot {
  const snap = useStore(server, () => settled);
  if (!snap) throw new Error('There is no state yet.');
  return snap;
}
