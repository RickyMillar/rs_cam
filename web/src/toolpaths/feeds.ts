/** The reads of the cut limits, the recommendation and the program feeds. The engine makes each number and verdict. */

import { callTool } from '../api/client';
import type { Snapshot, Toolpath } from '../api/types';
import { human, num } from '../lib/format';
import { type Read, useRead } from '../state/reads';

export type CurvePoint = readonly [number, number];

export type Edge =
  | { kind: 'ap_ceiling' | 'ap_floor' | 'ae_ceiling' | 'ae_floor'; mm: number }
  | { kind: 'ap_curve'; points: CurvePoint[] }
  | { kind: 'ae_curve'; bound: 'floor' | 'ceiling'; points: CurvePoint[] }
  | { kind: 'per_point' }
  | { kind: 'unmodelled'; reason: string };

export interface CutLimit {
  kind: string;
  law: string;
  edge: Edge;
  binding_cut: string | null;
}

export interface CutPoint {
  ae_mm: number | null;
  ap_mm: number | null;
}

export interface CutMark {
  cut: string;
  occurs: string;
  at: { ae_mm: number; ap_mm: number; own_depth: boolean };
}

export type Tone = 'within' | 'exceeds' | 'exceeds_advisory' | 'no_number' | 'not_applicable';

export interface LimitRow {
  check: { limit: string; bound: number | null; value: number | null; unit: string };
  compared: string;
  detail: string;
  face: string;
  tone: Tone;
  subject: { kind: string; cut?: string; occurs?: string };
}

export type Axes =
  | { kind: 'plane'; ae: { min_mm: number; max_mm: number }; ap: { min_mm: number; max_mm: number } }
  | { kind: 'radial_bar'; ae: { min_mm: number; max_mm: number }; ap_mm: number }
  | { kind: 'axial_bar'; ap: { min_mm: number; max_mm: number }; ae_mm: number }
  | { kind: 'fixed'; ae_mm: number; ap_mm: number };

export interface Envelope {
  axes: Axes;
  boundary: CutLimit[];
  limit_rows: LimitRow[];
  notes: { face: string; text: string }[];
  operator: { kind: string } | null;
  outside_cut: unknown;
  plane_marks: { stated: { marks: CutMark[] } | null; proposal: { marks: CutMark[] } | null } | null;
  proposal: { value: CutPoint & { no_depth_text?: string } } | null;
  stated: CutPoint | null;
}

export interface Note {
  headline: string;
  detail: string;
  caution?: boolean;
}

export interface Rationale {
  basis: {
    headline: string;
    detail: string;
    entry: Note[] | null;
    force_line: Note | null;
    machine: { class: string; rigidity_basis: string } | null;
    plunge: { source: Note | null; value_mm_min: number | null } | null;
    ramp: { headline: string; detail: string; value_mm_min: number | null } | null;
    rpm: {
      value: number;
      feed_mm_min: number;
      plunge_mm_min: number;
      ramp_feed_mm_min: number | null;
      chip_load_mm: number;
      radial_lift: number | null;
      flutes: number;
    } | null;
    shipped_power: { required_kw: number; available_kw: number; case: string; feed_mm_min: number } | null;
    vendor_band: {
      lowest: { chip_min_mm: number | null; chip_max_mm: number | null; row: string; vendor: string } | null;
      members: { chip_min_mm: number | null; chip_max_mm: number | null; row: string; vendor: string }[];
    } | null;
  } | null;
  rationale: { entries: Note[] } | null;
}

export interface MachineInfo {
  name: string;
  cutting_feed_ceiling_mm_min: number;
  spindle: { min_rpm?: number; max_rpm?: number };
  rigidity: { force_budget_n: number | null; class: string; basis: string };
}

export interface Emitted {
  toolpath_id: number;
  line: string;
  warning: string | null;
  feeds: { cutting: { min_mm_min: number; max_mm_min: number; moves: number; above_stated: number } | null; stated_mm_min: number };
}

const version = (snap: Snapshot, t: Toolpath) => `${snap.project.revision}/${t.revision}/${t.result_key}/${snap.sim.key}`;

export function useEnvelope(snap: Snapshot, t: Toolpath): Read<Envelope> {
  return useRead(`envelope/${t.id}`, version(snap, t), async () => {
    return (await callTool<{ envelope: Envelope }>('get_safe_envelope', { toolpath_id: t.id })).envelope;
  });
}

export function useRationale(snap: Snapshot, t: Toolpath): Read<Rationale> {
  return useRead(`rationale/${t.id}`, version(snap, t), () => callTool<Rationale>('get_suggest_rationale', { toolpath_id: t.id }));
}

export function useMachine(snap: Snapshot): Read<MachineInfo> {
  return useRead('machine', `${snap.project.revision}`, () => callTool<MachineInfo>('inspect_machine'));
}

/** `flute_guard` gives `Flute guard`. The words are those of the desktop charts. */
const NAMES: Record<string, string> = {
  vendor_axial: 'Vendor DOC',
  vendor_depth_table: 'Depth table',
  rigidity: 'Rigidity DOC',
  corner_coverage: 'Corner cover',
  runtime: 'Move budget',
  engagement_floor: 'Smallest cut',
  diameter: 'Tool diameter',
};

export function limitName(kind: string): string {
  return NAMES[kind] ?? human(kind);
}

export function limitTip(l: CutLimit): string {
  const mm = 'mm' in l.edge ? `: ${num(l.edge.mm, 2)} mm` : '';
  return `${limitName(l.kind)}${mm}\n${l.law}${l.binding_cut ? `\nSet by the ${l.binding_cut}` : ''}`;
}

/** Reads a curve between its samples. */
export function along(points: readonly CurvePoint[], x: number): number {
  const first = points[0];
  if (!first) return Number.NaN;
  if (x <= first[0]) return first[1];
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1] as CurvePoint;
    const b = points[i] as CurvePoint;
    if (x <= b[0]) return b[0] === a[0] ? b[1] : a[1] + ((b[1] - a[1]) * (x - a[0])) / (b[0] - a[0]);
  }
  return (points.at(-1) as CurvePoint)[1];
}

/** The smallest depth at which a width curve accepts the width `ae`, or null when none does. */
function shallowest(edge: Extract<Edge, { kind: 'ae_curve' }>, ae: number): number | null {
  const good = (limit: number) => (edge.bound === 'floor' ? ae >= limit : ae <= limit);
  const { points } = edge;
  for (let i = 0; i < points.length; i++) {
    const p = points[i] as CurvePoint;
    if (!good(p[1])) continue;
    const q = points[i - 1];
    if (!q) return edge.bound === 'floor' ? p[0] : 0;
    return q[1] === p[1] ? p[0] : q[0] + ((p[0] - q[0]) * (ae - q[1])) / (p[1] - q[1]);
  }
  return null;
}

/** The depth band that the drawn limits leave open at a width. */
export function openBand(limits: readonly CutLimit[], ae: number): { low: number; high: number } | null {
  let low = 0;
  let high = Infinity;
  for (const { edge } of limits) {
    if (edge.kind === 'ap_ceiling') high = Math.min(high, edge.mm);
    if (edge.kind === 'ap_curve') high = Math.min(high, along(edge.points, ae));
    if (edge.kind === 'ap_floor') low = Math.max(low, edge.mm);
    if (edge.kind === 'ae_ceiling' && ae > edge.mm) return null;
    if (edge.kind === 'ae_floor' && ae < edge.mm) return null;
    if (edge.kind === 'ae_curve') {
      const d = shallowest(edge, ae);
      if (d === null) return null;
      low = Math.max(low, d);
    }
  }
  return low < high ? { low, high } : null;
}
