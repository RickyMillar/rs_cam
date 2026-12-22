/** The findings of the engine. The page sorts nothing into good or bad by itself. */

import { callTool } from '../api/client';
import type { Snapshot } from '../api/types';
import { type Read, useRead } from '../state/reads';

export interface Finding {
  id: string;
  face: string;
  message: string;
  severity: string;
  state: string;
  source: string;
  confidence: string;
  scope: { kind: string; id?: number };
  anchor: { kind: string; key?: string };
}

export interface FindingRow {
  class: string;
  occurrences: number;
  diagnostic: Finding;
  worst: { move_index?: number; position?: number[] } | null;
}

export interface ToolpathNumbers {
  toolpath_id: number;
  move_count: number | null;
  cutting_distance_mm: number | null;
  rapid_distance_mm: number | null;
  collision_count: number | null;
  rapid_collision_count: number | null;
}

export interface Diagnostics {
  triage: { safety: FindingRow[]; actions: FindingRow[]; advisories: { items: FindingRow[] } };
  verdict: string;
  verdict_line: string;
  verdicts: { kind: string; headline: string; fix_hint: string; offender_toolpath_ids: number[]; severity: string }[];
  per_toolpath: ToolpathNumbers[];
  collision_count: number | null;
  rapid_collision_count: number | null;
  total_runtime_s: number | null;
}

/** All that can change a finding. */
export function findingsVersion(snap: Snapshot): string {
  const states = snap.toolpaths.map((t) => `${t.revision}:${t.state}`).join();
  return `${snap.project.revision}/${snap.sim.key}/${snap.sim.status}/${states}`;
}

export function useDiagnostics(snap: Snapshot): Read<Diagnostics> {
  // During a run the numbers change at each step, so the page waits for the end.
  return useRead(snap.jobs.plan ? null : 'diagnostics', findingsVersion(snap), () => callTool<Diagnostics>('get_diagnostics'));
}

export function toActOn(d: Diagnostics | null): FindingRow[] {
  return d ? [...d.triage.safety, ...d.triage.actions] : [];
}

export function rowsOf(rows: readonly FindingRow[], toolpath: number): FindingRow[] {
  return rows.filter((r) => r.diagnostic.scope.kind === 'toolpath' && r.diagnostic.scope.id === toolpath);
}
