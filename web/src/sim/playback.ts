/**
 * The playhead. The page moves the time and the tool; the host gives the stock at a move.
 *
 * The page asks for one stock at a time. While the host cuts, the tool goes on from the path and the times.
 */

import type { Bulk } from '../api/bulk';
import { host } from '../api/client';
import type { RunSpan, SimRun } from '../api/types';
import { clamp } from '../lib/format';
import { createStore, useStore } from '../state/store';
import { firstAbove } from '../view/bodies';
import { loadBulk, sources } from '../view/bulkCache';

interface Play {
  key: string | null;
  run: SimRun | null;
  times: Float32Array | null;
  error: string | null;
  playing: boolean;
  /** The speed against the real time of the machine. */
  speed: number;
  /** The time of the playhead, in seconds from the start. */
  t: number;
  /** The last stock of the host. */
  frame: Bulk | null;
  frameMove: number | null;
  /** The last stock is the complete one, and not the fast top surface. */
  whole: boolean;
}

export const SPEEDS = { min: 1, max: 2048 };

const store = createStore<Play>({
  key: null,
  run: null,
  times: null,
  error: null,
  playing: false,
  speed: 64,
  t: 0,
  frame: null,
  frameMove: null,
  whole: false,
});

export function usePlay<R>(pick: (s: Play) => R): R {
  return useStore(store, pick);
}

/** The count of moves that are complete at a time. */
export function moveAt(times: Float32Array | null, t: number): number {
  return times ? firstAbove(times, t + 1e-6) : 0;
}

/** The time at which a count of moves is complete. */
export function timeOf(times: Float32Array | null, move: number): number {
  return times && move > 0 ? (times[Math.min(move, times.length) - 1] ?? 0) : 0;
}

export function spanAt(run: SimRun | null, move: number): RunSpan | null {
  if (!run) return null;
  return run.spans.find((s) => move < s.end_move) ?? run.spans.at(-1) ?? null;
}

let wanted: { move: number; moving: boolean } | null = null;
let asking = false;

function served(w: { move: number; moving: boolean }): boolean {
  const { frameMove, whole } = store.get();
  return frameMove === w.move && (w.moving || whole);
}

async function pump(): Promise<void> {
  if (asking) return;
  asking = true;
  try {
    while (wanted !== null && !served(wanted)) {
      const ask: { move: number; moving: boolean } = wanted;
      const { key } = store.get();
      const frame = await host.playback(ask.move, ask.moving);
      if (store.get().key !== key) continue;
      if (frame.meta['waiting'] === true) await new Promise((r) => setTimeout(r, 90));
      else store.set({ frame, frameMove: ask.move, whole: !ask.moving, error: null });
    }
  } catch (e) {
    store.set({ error: e instanceof Error ? e.message : String(e), playing: false });
    wanted = null;
  } finally {
    asking = false;
  }
}

function want(moving: boolean): void {
  const { times, t, run } = store.get();
  if (!run) return;
  wanted = { move: Math.min(moveAt(times, t), run.total_moves), moving };
  void pump();
}

let last = 0;

function tick(now: number): void {
  const s = store.get();
  if (!s.playing || !s.run) return;
  const t = s.t + (Math.min(100, now - last) / 1000) * s.speed;
  last = now;
  const done = t >= s.run.total_s;
  store.set({ t: done ? s.run.total_s : t, playing: !done });
  want(!done);
  if (!done) requestAnimationFrame(tick);
}

export const playback = {
  /** Reads the run again when the simulation is a new one. */
  async sync(key: string | null, playhead: number): Promise<void> {
    if (store.get().key === key) return;
    wanted = null;
    store.set({ key, run: null, times: null, frame: null, frameMove: null, whole: false, playing: false, error: null, t: 0 });
    if (key === null) return;
    try {
      const [run, time] = await Promise.all([host.run(), loadBulk(sources.times(key).key, sources.times(key).load)]);
      if (store.get().key !== key) return;
      const times = time.f32('seconds');
      store.set({ run, times, t: timeOf(times, playhead) });
      want(false);
    } catch (e) {
      store.set({ error: e instanceof Error ? e.message : String(e) });
    }
  },
  toggle(): void {
    const { playing, run, t } = store.get();
    if (!run) return;
    if (playing) return playback.stop();
    store.set({ playing: true, t: t >= run.total_s - 1e-3 ? 0 : t });
    last = performance.now();
    requestAnimationFrame(tick);
  },
  stop(): void {
    if (!store.get().playing) return;
    store.set({ playing: false });
    want(false);
  },
  /** Goes to a time. `moving` is true while the person drags. */
  seek(t: number, moving = false): void {
    const { run } = store.get();
    if (!run) return;
    store.set({ t: clamp(t, 0, run.total_s), playing: false });
    want(moving);
  },
  /** Goes to the moment at which `move` is complete. */
  jump(move: number): void {
    playback.seek(timeOf(store.get().times, move));
  },
  step(by: number): void {
    const { times, t, run } = store.get();
    if (run) playback.jump(clamp(moveAt(times, t) + by, 0, run.total_moves));
  },
  faster(by: number): void {
    store.set((s) => ({ speed: clamp(s.speed * by, SPEEDS.min, SPEEDS.max) }));
  },
  setSpeed(speed: number): void {
    store.set({ speed: clamp(speed, SPEEDS.min, SPEEDS.max) });
  },
  get: store.get,
  subscribe: store.subscribe,
};

/** The place that a finding asked for before the run was here. */
let later: { id: number; move: number } | null = null;

/** Goes to a move of a toolpath. */
export function goTo(id: number, move: number): void {
  const { run, times } = store.get();
  if (!run) {
    later = { id, move };
    return;
  }
  const span = run.spans.find((s) => s.toolpath_id === id);
  if (span) playback.seek(timeOf(times, span.start_move + move));
}

store.subscribe(() => {
  if (!later || !store.get().run) return;
  const { id, move } = later;
  later = null;
  goTo(id, move);
});
