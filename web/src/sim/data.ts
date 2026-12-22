/** The reads of the Simulation workspace. */

import type { Bulk } from '../api/bulk';
import { callTool, host } from '../api/client';
import type { Snapshot } from '../api/types';
import { type Read, useRead } from '../state/reads';
import { useBulk } from '../view/bulkCache';

export interface Hotspot {
  toolpath_id: number;
  move_start: number;
  move_end: number;
  wasted_runtime_s: number;
  total_runtime_s: number;
  representative_position: [number, number, number] | null;
  peak_chipload_mm_per_tooth: number | null;
}

export interface SpanSummary {
  toolpath_id: number;
  span_id: number;
  kind: string;
  label: string;
  start_move: number;
  end_move: number;
  cutting_runtime_s: number;
  total_runtime_s: number;
  average_engagement: number;
  average_mrr_mm3_s: number;
  peak_axial_doc_mm: number;
  per_sample_peak_chipload_mm_per_tooth: number | null;
}

export interface CutTrace {
  hotspots: Hotspot[];
  hotspots_total_matching: number;
  span_summaries: SpanSummary[];
  summary: {
    total_runtime_s: number;
    cutting_runtime_s: number;
    air_cut_time_s: number;
    rapid_runtime_s: number;
    runtime_by_intent?: Record<string, number>;
  } | null;
}

const SLOW_PLACES = 20;

export function useSlowPlaces(snap: Snapshot): Read<CutTrace> {
  return useRead(snap.sim.key ? 'trace/all' : null, `${snap.sim.key}`, () =>
    callTool<CutTrace>('get_cut_trace', { args: { max_hotspots: SLOW_PLACES, max_issues: 0, max_semantic_summaries: 0, max_span_summaries: 0 } }),
  );
}

/** The depth passes of the run, with what the simulation measured in each. */
export function useDepthPasses(snap: Snapshot): Read<CutTrace> {
  return useRead(snap.sim.key ? 'trace/passes' : null, `${snap.sim.key}`, () =>
    callTool<CutTrace>('get_cut_trace', { args: { span_kind: 'depth_pass', max_hotspots: 0, max_issues: 0, max_semantic_summaries: 0, max_span_summaries: 2000 } }),
  );
}

export type Metric = 'chip' | 'deflection' | 'power' | 'force';

export interface MetricMeta {
  min: number | null;
  peak: number | null;
  peak_move: number | null;
  limit: number | null;
  floor: number | null;
  verdict: string | null;
}

export interface LoadMeta {
  nx: number;
  ny: number;
  width_max_mm: number;
  depth_max_mm: number;
  diameter_mm: number;
  budget_n: number | null;
  /** The lines of equal force, as shares of the force budget of the machine. */
  contours: { share: number; label: string; lines: [number, number][][] }[];
  /** The cuts whose force is above the budget. `over_budget_more` is the count that the engine left out. */
  over_budget: { ae_mm: number; ap_mm: number; force_n: number | null; move: number }[];
  over_budget_more: number;
  metrics: Partial<Record<Metric, MetricMeta>>;
}

export interface Load {
  bulk: Bulk;
  meta: LoadMeta;
}

const BUCKETS = 400;

/** The load over the time of one toolpath. */
export function useLoad(snap: Snapshot, id: number | null): { data: Load | null; error: string | null } {
  const key = snap.sim.key;
  const read = useBulk(key && id !== null ? { key: `load/${id}/${key}`, load: () => host.load(id, BUCKETS) } : null);
  const data = read.data && !read.old ? { bulk: read.data, meta: read.data.meta as unknown as LoadMeta } : null;
  return { data, error: read.error };
}

export const METRICS: readonly { key: Metric; name: string; unit: string; scale: number; does: string; high: string; act: string }[] = [
  { key: 'chip', name: 'Chipload', unit: 'mm', scale: 1, does: 'The thickest chip that each edge cuts.', high: 'Too thick: the edge takes too big a bite.', act: 'A lower feed rate or a faster spindle makes the chip thinner.' },
  { key: 'deflection', name: 'Tool deflection', unit: 'µm', scale: 1000, does: 'How far the tool tip bends away under the cutting force.', high: 'Too much: the cut is not at its place, and the tool can break.', act: 'Use a shorter tool, or a smaller depth or stepover.' },
  { key: 'power', name: 'Spindle power', unit: 'kW', scale: 1, does: 'The power that the cut takes from the spindle.', high: 'Too much: the spindle slows down or stops.', act: 'Lower the feed rate, the depth or the stepover.' },
  { key: 'force', name: 'Cut force', unit: 'N', scale: 1, does: 'The peak sideways force on the tool and the frame.', high: 'Too much: the frame moves, and the part shows it.', act: 'Lower the depth or the stepover.' },
];
