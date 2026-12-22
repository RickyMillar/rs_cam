/** The doors of the Setup workspace that no MCP tool has. A door that the host does not have yet gives an error. */

import { getJson } from '../api/client';

export interface SetupDetail {
  datum: { xy: string; z: string; notes: string };
  /** The work zero in the view frame. Null when the person finds it by hand or with the pins. */
  zero: [number, number, number] | null;
  /** Null means each model. */
  models: number[] | null;
  pause_message: string | null;
  flip: string;
  /** Add it to a value of an obstacle or a stock change to get the view frame. */
  shift: [number, number, number];
  pins: { x: number; y: number; diameter: number; z0: number; z1: number }[];
  obstacles: ShownItem[];
  changes: ShownItem[];
}

export interface ShownItem {
  id: number;
  min: [number, number, number] | null;
  max: [number, number, number] | null;
}

export interface Material {
  group: string;
  name: string;
  janka_lbf: number | null;
  hardness_index: number | null;
  ks_n_mm2: number | null;
  f_edge_n_mm: number | null;
}

export interface Output {
  format: string;
  formats: { value: string; label: string }[];
  spindle_rpm: number;
  safe_z_mm: number;
  safe_z_in_use_mm: number;
  safe_rapids: boolean;
  high_feed_mm_min: number;
}

export const setupDoors = {
  setup: (id: number) => getJson<SetupDetail>(`/api/setup/${id}`),
  materials: () => getJson<Material[]>('/api/materials'),
  tool: (id: number) => getJson<Record<string, unknown>>(`/api/project-tool/${id}`),
  output: () => getJson<Output>('/api/output'),
};
