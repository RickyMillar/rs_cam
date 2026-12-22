import { useSyncExternalStore } from 'react';

export interface Store<T> {
  get(): T;
  set(patch: Partial<T> | ((was: T) => Partial<T>)): void;
  subscribe(f: () => void): () => void;
}

export function createStore<T extends object>(first: T): Store<T> {
  let state = first;
  const listeners = new Set<() => void>();
  return {
    get: () => state,
    set(patch) {
      const p = typeof patch === 'function' ? patch(state) : patch;
      const keys = Object.keys(p) as (keyof T)[];
      if (keys.every((k) => Object.is(state[k], p[k]))) return;
      state = { ...state, ...p };
      for (const f of [...listeners]) f();
    },
    subscribe(f) {
      listeners.add(f);
      return () => listeners.delete(f);
    },
  };
}

/** Reads one part of a store. `pick` must return a stable value: a part of the state, not a new object. */
export function useStore<T extends object, R>(store: Store<T>, pick: (s: T) => R): R {
  return useSyncExternalStore(store.subscribe, () => pick(store.get()));
}
