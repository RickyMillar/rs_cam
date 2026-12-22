/** The cache of the reads. A slot keeps its last value while a newer version loads, so a panel never becomes empty. */

import { useEffect, useSyncExternalStore } from 'react';
import { errorText } from './act';

interface Slot {
  version: string;
  data: unknown;
  error: string | null;
  /** The version that loads now, or null. */
  pending: string | null;
  read: Read<unknown>;
  used: number;
}

export interface Read<T> {
  data: T | null;
  error: string | null;
  loading: boolean;
  /** The data belongs to an earlier version. */
  old: boolean;
}

const EMPTY: Read<never> = { data: null, error: null, loading: true, old: false };
const NONE: Read<never> = { data: null, error: null, loading: false, old: false };
const LIMIT = 160;

const slots = new Map<string, Slot>();
const listeners = new Set<() => void>();
let clock = 0;

function tell(): void {
  for (const f of [...listeners]) f();
}

function subscribe(f: () => void): () => void {
  listeners.add(f);
  return () => listeners.delete(f);
}

function trim(): void {
  if (slots.size <= LIMIT) return;
  const oldest = [...slots].filter(([, s]) => s.pending === null).sort((a, b) => a[1].used - b[1].used);
  for (const [k] of oldest.slice(0, slots.size - LIMIT)) slots.delete(k);
}

function view(slot: Slot, version: string): void {
  const old = slot.version !== version;
  slot.read = { data: slot.data, error: slot.error, loading: slot.pending !== null, old };
}

/** Loads a slot when its version is not the wanted one. */
export function ask<T>(key: string, version: string, load: () => Promise<T>): Promise<void> {
  let slot = slots.get(key);
  if (slot && (slot.pending === version || (slot.pending === null && slot.version === version))) return Promise.resolve();
  if (!slot) {
    slot = { version: '', data: null, error: null, pending: null, read: EMPTY, used: ++clock };
    slots.set(key, slot);
    trim();
  }
  const mine = slot;
  mine.pending = version;
  view(mine, version);
  tell();
  const settle = (data: unknown, error: string | null) => {
    if (mine.pending !== version) return; // a newer version loads
    mine.pending = null;
    mine.version = version;
    if (error === null) mine.data = data;
    mine.error = error;
    view(mine, version);
    tell();
  };
  return load().then(
    (data) => settle(data, null),
    (e: unknown) => settle(null, errorText(e)),
  );
}

/** Reads a value for a version. A null key reads nothing. */
export function useRead<T>(key: string | null, version: string, load: () => Promise<T>): Read<T> {
  useEffect(() => {
    if (key !== null) void ask(key, version, load);
  }, [key, version]);
  const read = useSyncExternalStore(subscribe, () => (key === null ? NONE : (slots.get(key)?.read ?? EMPTY)));
  const slot = key === null ? undefined : slots.get(key);
  if (slot) slot.used = ++clock;
  return read as Read<T>;
}

/** Forgets a slot, so that the next read asks the host again. */
export function forget(prefix: string): void {
  for (const key of [...slots.keys()]) if (key.startsWith(prefix)) slots.delete(key);
  tell();
}
