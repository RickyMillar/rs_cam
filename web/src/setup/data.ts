/** The reads of the Setup workspace. */

import { callTool } from '../api/client';
import { type Material, type Output, type SetupDetail, setupDoors } from './doors';
import type { Setup, Snapshot } from '../api/types';
import { act, type Outcome } from '../state/act';
import { type Read, useRead } from '../state/reads';

export type Vec3 = [number, number, number];

export type ObstacleShape =
  | { kind: 'box'; min: Vec3; max: Vec3 }
  | { kind: 'outline_extrude'; model_ids: number[]; z_bottom: number; z_top: number }
  | { kind: 'model'; model_id?: number; model_ids?: number[] };

export interface Obstacle {
  id: number;
  name: string;
  enabled: boolean;
  clearance: number;
  geometry: ObstacleShape;
}

export type ChangeShape =
  | { kind: 'model'; model_id?: number; model_ids?: number[] }
  | { kind: 'outline_fill'; model_ids: number[]; level_z: number }
  | { kind: 'outline_extrude'; model_ids: number[]; z_bottom: number; z_top: number };

export interface StockChange {
  id: number;
  name: string;
  enabled: boolean;
  op: 'add' | 'remove';
  material: string | null;
  cut_as: 'stock_material' | 'own_material';
  geometry: ChangeShape;
  position: number;
  setup_id: number;
  volume_label: string | null;
}

export interface Pin {
  x: number;
  y: number;
  diameter: number;
}

interface PinFinding {
  face?: string;
  message?: string;
  headline?: string;
  text?: string;
  detail?: string;
}

export interface PinReport {
  pin_count: number;
  pins: Pin[];
  flip_axis: string | null;
  flip_kind: string;
  judged_setup: { index: number; name: string; face_up: string; z_rotation: string } | null;
  seats: boolean | null;
  seat_mismatch_mm: number | null;
  keyed: boolean;
  keying_bar_mm: number;
  keying_margin_mm: number | null;
  wall_need_mm: number;
  wall_to_part_mm: number | null;
  wall_to_stock_edge_mm: number | null;
  wall_to_keep_out_mm: number | null;
  part_models: string[];
  pin_tools: { pin_diameter_mm: number; tool_id: number | null; toolpath_name: string | null; blocker: string | null }[];
  preset: Preset | null;
  findings: (PinFinding | string)[];
  out_of_bounds: unknown[];
}

export type Preset =
  | { name: 'axis_plus_mirror_pair'; axis_along: number; pair_along: number; pair_across: number; diameter: number }
  | { name: 'two_mixed_diameters'; small_along: number; large_along: number; small_diameter: number; large_diameter: number }
  | { name: 'custom' };

export interface StockInfo {
  dimensions: { x: number; y: number; z: number };
  origin: { x: number; y: number; z: number };
  material: string;
  auto_from_model: boolean;
  padding: number;
  flip_axis: string | null;
  alignment_pins: Pin[];
  pin_report: PinReport | null;
  stock_changes: StockChange[];
  obstacles: { setup_id: number; setup_index: number; obstacles: Obstacle[] }[];
}

const version = (snap: Snapshot) => `${snap.project.path}/${snap.project.revision}/${snap.undo.steps.at(-1)?.id ?? 0}/${snap.sim.key ?? ''}`;

export function useStock(snap: Snapshot): Read<StockInfo> {
  return useRead('setup/stock', version(snap), () => callTool<StockInfo>('inspect_stock'));
}

export function useSetupDetail(snap: Snapshot, id: number): Read<SetupDetail> {
  return useRead(`setup/one/${id}`, version(snap), () => setupDoors.setup(id));
}

export function useMaterials(): Read<Material[]> {
  return useRead('setup/materials', '1', setupDoors.materials);
}

export function useOutput(snap: Snapshot): Read<Output> {
  return useRead('setup/output', version(snap), setupDoors.output);
}

export function useToolFields(snap: Snapshot, id: number): Read<Record<string, unknown>> {
  return useRead(`setup/tool/${id}`, version(snap), () => setupDoors.tool(id));
}

export interface HeadPart {
  name: string;
  kind: 'hard' | 'soft';
  /** Absent for a shelf, which has no end at the side. */
  diameter_mm?: number;
  height_mm: number;
}

export interface MachineData {
  name: string;
  class: string;
  cutting_feed_ceiling_mm_min: number;
  max_feed_mm_min: number;
  max_shank_mm: number;
  spindle: { min_rpm?: number; max_rpm?: number; type: string };
  power: { rated_power_kw?: number; rated_rpm?: number; type: string };
  rigidity: { class: string; basis: string; force_budget_n: number | null; adaptive_woc_factor?: number };
  kinematics: {
    configured: boolean;
    acceleration_mm_s2: number | null;
    acceleration_xyz_mm_s2: Vec3 | null;
    junction_deviation_mm: number | null;
    jerk_mm_s3: number | null;
    max_rate_xyz_mm_min: Vec3 | null;
  };
  head: { name: string; mount_mm: number; parts: HeadPart[]; shoe?: { normal_gap_mm: number; parts: HeadPart[] } };
}

export function useMachineData(snap: Snapshot): Read<MachineData> {
  return useRead('setup/machine', version(snap), () => callTool<MachineData>('inspect_machine'));
}

export interface ModelInfo {
  id: number;
  name: string;
  path: string;
  kind: string;
  units: string;
  bbox?: { min: number[]; max: number[] };
  dimensions?: { x: number; y: number; z: number };
  polygons?: { bbox_2d: { min: [number, number]; max: [number, number] }; count: number };
  items?: { summary: string };
  import_options?: { join_tolerance_mm: number };
  import_report?: { summary: string } | null;
  open_shapes: OpenShape[];
  drawing_edits: DrawingEdit[];
  lost_edits: number;
  load_error: string | null;
  triangle_count?: number;
}

export interface OpenShape {
  index: number;
  key: unknown;
  layer: string | null;
  length_mm: number;
  gap_mm: number;
  can_close_with_line: boolean;
  can_move_ends_together: boolean;
}

export interface DrawingEdit {
  index: number;
  label: string;
  outcome: 'applied' | 'lost' | 'not_replayed';
  reason?: string;
}

export function useModelInfo(snap: Snapshot): Read<ModelInfo[]> {
  const keys = snap.models.map((m) => m.key).join();
  return useRead('setup/models', `${version(snap)}/${keys}`, () => callTool<ModelInfo[]>('inspect_model'));
}

/** The place of a model in the frame of the stock corner. */
export function partBox(m: ModelInfo, stock: StockInfo): { x: number; y: number; w: number; d: number } | null {
  const b = m.bbox ?? (m.polygons && { min: m.polygons.bbox_2d.min, max: m.polygons.bbox_2d.max });
  const [x0, y0] = b?.min ?? [];
  const [x1, y1] = b?.max ?? [];
  if (x0 === undefined || y0 === undefined || x1 === undefined || y1 === undefined) return null;
  return { x: x0 - stock.origin.x, y: y0 - stock.origin.y, w: x1 - x0, d: y1 - y0 };
}

/** An act on a setup. The tools take its place in the list. */
export function onSetup(setup: Setup, name: string, args: Record<string, unknown>, gesture?: string): Promise<Outcome<unknown>> {
  return act(name, { args: { setup_index: setup.index, ...args }, ...(gesture ? { gesture } : {}) });
}
