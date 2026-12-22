/** The shapes that an operation or its boundary uses. The engine resolves them and gives the edits. */

import { callTool } from '../api/client';
import type { Snapshot, Toolpath } from '../api/types';
import { act } from '../state/act';
import { type Read, useRead } from '../state/reads';

export type Target = 'op' | 'boundary';

/** The name of an item. The page copies it and does not read it. */
export type ItemKey = { kind: string; layer?: string | null; measure: number; [part: string]: unknown };

export interface ModelItem {
  key: ItemKey;
  kind: string;
  layer: string | null;
  measure: number;
  role: string | null;
}

export interface SelectionStatus {
  counts: Record<string, number>;
  item_states: { key: ItemKey; state: string; floor_z: number | null }[];
  lost: unknown[];
  notes: unknown[];
  refusal: string | null;
  selection: unknown;
}

export interface Offer {
  label: string;
  count: number;
  edit: Record<string, unknown>;
}

export function useSelectionStatus(snap: Snapshot, t: Toolpath, target: Target): Read<SelectionStatus> {
  return useRead(`selection/${target}/${t.id}`, `${snap.project.revision}/${t.revision}`, () =>
    callTool<SelectionStatus>('selection_status', { toolpath_id: t.id, args: { target } }),
  );
}

export function offersOf(t: Toolpath, target: Target, key: ItemKey): Promise<Offer[]> {
  return callTool<{ offers: Offer[] }>('list_rule_offers', { toolpath_id: t.id, args: { target, key } }).then((r) => r.offers);
}

export function editSelection(t: Toolpath, target: Target, change: Record<string, unknown>) {
  return act('edit_toolpath_selection', { toolpath_id: t.id, args: { target, edit: change } });
}
