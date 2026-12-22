/** The feed rates that the program has now, for each toolpath. */

import { callTool } from '../api/client';
import type { Snapshot } from '../api/types';
import { type Read, useRead } from '../state/reads';
import type { Emitted, LimitRow } from './feeds';

export interface LoadReport {
  emitted_feeds: Emitted[];
  limit_rows: LimitRow[];
  load_report: { per_toolpath: LoadRow[] } | null;
  per_depth_pass: Record<string, DepthPass[]> | null;
  summary: { exceeds: number; within: number; total_toolpaths: number; exceeds_breakdown: { gate: string; group: string; toolpath_id: number }[] } | null;
}

export interface DepthPass {
  pass_index: number;
  z_level: number;
  cutting_runtime_s: number;
  average_engagement: number;
  average_mrr_mm3_s: number;
  peak_axial_doc_mm: number;
  per_sample_peak_chipload_mm_per_tooth: number | null;
  total_removed_volume_est_mm3: number;
}

export interface LoadRow {
  toolpath_id: number;
  [gate: string]: unknown;
}

export function useLoadReport(snap: Snapshot): Read<LoadReport> {
  const paths = snap.toolpaths.map((t) => t.result_key).join();
  return useRead('load', `${snap.project.revision}/${snap.sim.key}/${paths}`, () => callTool<LoadReport>('get_tool_load_report'));
}

export function useProgram(snap: Snapshot, id: number): Emitted | null {
  return useLoadReport(snap).data?.emitted_feeds.find((e) => e.toolpath_id === id) ?? null;
}
