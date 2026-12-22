/** The reads of the Readiness page. */

import { callTool, host } from '../api/client';
import type { ExportOptions, ExportView, Snapshot, Toolpath } from '../api/types';
import { findingsVersion } from '../findings/diagnostics';
import { attempt } from '../state/act';
import { forget, type Read, useRead } from '../state/reads';
import { runOrder } from '../state/server';
import { createStore, useStore } from '../state/store';

/** The options are in the host and not in the state events, so each write of them moves this number. */
const writes = createStore({ n: 0 });

export function useExport(snap: Snapshot): Read<ExportView> {
  const n = useStore(writes, (s) => s.n);
  return useRead(snap.jobs.plan ? null : 'export', `${findingsVersion(snap)}/${n}`, host.exported);
}

export function setOptions(view: ExportView, change: Partial<ExportOptions>): void {
  void attempt(() => host.exportOptions({ ...view.options, ...change })).then(refreshExport);
}

export function editProject(edit: object): void {
  void attempt(() => host.edit(edit)).then(refreshExport);
}

export function refreshExport(): void {
  writes.set((s) => ({ n: s.n + 1 }));
}

export function useText(view: ExportView, at: number): Read<string> {
  return useRead(view.files[at] ? `export-text/${at}` : null, view.key, () => host.exportText(view.key, at));
}

/** The text of a large program is some megabytes. */
export function dropTexts(): void {
  forget('export-text/');
}

/** Toolpaths that follow each other with one tool, in one setup. */
export interface Load {
  tool_id: number | null;
  setup_id: number | null;
  toolpaths: Toolpath[];
}

export function loadsOf(snap: Snapshot): Load[] {
  const loads: Load[] = [];
  for (const t of runOrder(snap)) {
    if (!t.enabled) continue;
    const last = loads.at(-1);
    if (last && last.tool_id === t.tool_id && last.setup_id === t.setup_id) last.toolpaths.push(t);
    else loads.push({ tool_id: t.tool_id, setup_id: t.setup_id, toolpaths: [t] });
  }
  return loads;
}

export function toolChanges(snap: Snapshot): number {
  const loads = loadsOf(snap);
  return loads.filter((l, i) => i > 0 && l.tool_id !== loads[i - 1]?.tool_id).length;
}

interface ShoeRow {
  toolpath_index: number;
  resolved: string;
  gap_too_low: boolean;
}

/** The dust shoe of each toolpath, by its index. A machine with no shoe has no row. */
export function useShoes(snap: Snapshot): Map<number, ShoeRow> {
  const read = useRead('shoes', findingsVersion(snap), () => callTool<{ shoe_plan?: ShoeRow[] | null }>('inspect_machine'));
  return new Map((read.data?.shoe_plan ?? []).map((r) => [r.toolpath_index, r]));
}
