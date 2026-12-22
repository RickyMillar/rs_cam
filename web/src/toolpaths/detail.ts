/** What the operation holds besides its parameters. The host gives it at `/api/toolpath/{id}`. */

import { host } from '../api/client';
import type { Snapshot, Toolpath } from '../api/types';
import { type Read, useRead } from '../state/reads';
import type { ParamDef, ParamValue } from './params';

export type HeightKey = 'clearance_z' | 'retract_z' | 'feed_z' | 'top_z' | 'bottom_z';

/** One field of the dressups. `owner` is the switch that must be on before the field can change. */
export interface DressupField extends ParamDef {
  value: ParamValue;
  owner?: string | null;
}

export interface Detail {
  stock_source: 'fresh' | 'from_remaining_stock';
  dressups: DressupField[];
  /** The heights that a person set. The others follow a rule of the engine. */
  heights_set: HeightKey[];
  shoe: { mode: 'auto' | 'gap' | 'raised' | 'off'; gap_mm: number | null } | null;
  /** The height of the stock bottom, in the frame of the heights. */
  stock_bottom_z: number | null;
}

export function useDetail(snap: Snapshot, t: Toolpath): Read<Detail> {
  return useRead(`detail/${t.id}`, `${snap.project.revision}/${t.revision}`, () => host.toolpath(t.id));
}
