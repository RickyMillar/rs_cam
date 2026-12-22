/** The large data of the 3D view. The least used data goes away when the total is too large. */

import { useEffect, useReducer, useRef } from 'react';
import type { Bulk } from '../api/bulk';
import { type Fineness, host } from '../api/client';

interface Entry {
  load: Promise<Bulk>;
  bytes: number;
  used: number;
}

const LIMIT = 700e6;
const entries = new Map<string, Entry>();
let clock = 0;

function trim(): void {
  let total = 0;
  for (const e of entries.values()) total += e.bytes;
  const old = [...entries].filter(([, e]) => e.bytes > 0).sort((a, b) => a[1].used - b[1].used);
  for (const [key, e] of old) {
    if (total <= LIMIT) return;
    entries.delete(key);
    total -= e.bytes;
  }
}

export function loadBulk(key: string, load: () => Promise<Bulk>): Promise<Bulk> {
  const have = entries.get(key);
  if (have) {
    have.used = ++clock;
    return have.load;
  }
  const entry: Entry = { load: load(), bytes: 0, used: ++clock };
  entries.set(key, entry);
  entry.load.then(
    (b) => {
      entry.bytes = b.bytes;
      trim();
    },
    () => entries.delete(key),
  );
  return entry.load;
}

/** One large thing that a view can show. The key changes when the data changes. */
export interface Source {
  key: string;
  load: () => Promise<Bulk>;
}

export const sources = {
  model: (id: number, modelKey: string, setup: number, turn: string): Source => ({
    key: `model/${id}/${modelKey}/${setup}/${turn}`,
    load: () => host.model(id, setup),
  }),
  drawing: (id: number, modelKey: string, setup: number, turn: string): Source => ({
    key: `drawing/${id}/${modelKey}/${setup}/${turn}`,
    load: () => host.drawing(id, setup),
  }),
  path: (id: number, resultKey: string, turn: string): Source => ({
    key: `path/${id}/${resultKey}/${turn}`,
    load: () => host.path(id),
  }),
  start: (setup: number, version: string, fineness: Fineness = 'view'): Source => ({
    key: `start/${fineness}/${setup}/${version}`,
    load: () => host.stock('start', setup, fineness),
  }),
  final: (setup: number, simKey: string, turn: string, fineness: Fineness = 'view'): Source => ({
    key: `final/${fineness}/${setup}/${simKey}/${turn}`,
    load: () => host.stock('final', setup, fineness),
  }),
  after: (id: number, simKey: string, turn: string, fineness: Fineness = 'view'): Source => ({
    key: `after/${fineness}/${id}/${simKey}/${turn}`,
    load: () => host.stockAfter(id, fineness),
  }),
  times: (simKey: string): Source => ({ key: `times/${simKey}`, load: () => host.times() }),
};

export interface BulkRead {
  data: Bulk | null;
  error: string | null;
  /** The data belongs to an earlier key. */
  old: boolean;
}

/** Reads one large thing. The last data stays until the new data is here. */
export function useBulk(source: Source | null): BulkRead {
  const [, again] = useReducer((n: number) => n + 1, 0);
  const state = useRef<{ key: string | null; data: Bulk | null; error: string | null }>({ key: null, data: null, error: null });
  const key = source?.key ?? null;
  useEffect(() => {
    if (!source || key === null) {
      state.current = { key: null, data: null, error: null };
      again();
      return;
    }
    let live = true;
    const settle = (data: Bulk | null, error: string | null) => {
      if (!live) return;
      state.current = { key, data, error };
      again();
    };
    loadBulk(key, source.load).then(
      (b) => settle(b, null),
      (e: unknown) => settle(null, e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [key]);
  if (key === null) return { data: null, error: null, old: false };
  const { data, error, key: have } = state.current;
  return { data, error, old: have !== key };
}
