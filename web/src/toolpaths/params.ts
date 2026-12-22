/** The full read of one toolpath: its operation, heights, boundary and rest analysis. */

import { callTool } from '../api/client';
import type { Toolpath } from '../api/types';
import { act, type Outcome } from '../state/act';
import { type Read, useRead } from '../state/reads';

export type ParamValue = number | string | boolean | null | ParamValue[] | { [key: string]: ParamValue };

export interface ParamDef {
  name: string;
  type: string;
  optional: boolean;
  default: ParamValue;
  range?: ParamRange | null;
  description?: string | null;
}

export interface ParamRange {
  min?: number | null;
  max?: number | null;
  min_exclusive?: boolean;
}

export interface OperationSchema {
  operation_type: string;
  label: string;
  params: ParamDef[];
  tool_constraints?: { required_tool_type?: string | null; supports_v_bit?: boolean };
  floor?: unknown;
}

export interface Heights {
  clearance_z: number | null;
  retract_z: number | null;
  feed_z: number | null;
  top_z: number | null;
  bottom_z: number | null;
  top_from: string | null;
  floor: Floor | null;
  floor_z: number | null;
  floor_label: string | null;
  floor_refusal: string | null;
}

export interface Floor {
  from: string;
  depth?: number;
  z?: number;
  key?: unknown;
}

export interface Boundary {
  enabled: boolean;
  source: string | { [key: string]: unknown };
  containment: string;
  offset: number;
}

export interface RestAnalysis {
  enabled: boolean;
  cell_mm: number;
  min_valley_depth: number;
  region_margin_mm: number;
}

export interface Params {
  id: number;
  name: string;
  enabled: boolean;
  tool_id: number | null;
  model_id: number;
  unset: string[];
  operation: { kind: string; params: Record<string, ParamValue>; param_schema: Record<string, { type: string }> };
  boundary: Boundary;
  rest_analysis: RestAnalysis;
  feeds_lock: 'chipload' | 'feed' | 'spindle';
  heights: Heights;
  runtime: {
    status: string;
    stale: boolean;
    error: string | null;
    feeds: { stage: string; statement: string } | null;
  };
}

export function useParams(t: Toolpath | null): Read<Params> {
  return useRead(t ? `params/${t.id}` : null, `${t?.revision}/${t?.state}`, () =>
    callTool<Params>('get_toolpath_params', { toolpath_id: t?.id ?? 0 }),
  );
}

export function useSchema(kind: string | null): Read<OperationSchema> {
  return useRead(kind ? `schema/${kind}` : null, 'fixed', () =>
    callTool<OperationSchema>('get_operation_schema', { args: { operation_type: kind } }),
  );
}

export function setParam(t: Toolpath, param: string, value: ParamValue, gesture?: string): Promise<Outcome<unknown>> {
  return act('set_toolpath_param', { toolpath_id: t.id, args: { param, value }, ...(gesture ? { gesture } : {}) });
}
