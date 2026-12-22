/** The camera of the main view. The page owns it; the project does not hold it. */

import { createStore, useStore } from '../state/store';

export interface Pose {
  /** The turn around Z, in radians. 0 looks from the front. */
  yaw: number;
  /** The angle above the table, in radians. */
  pitch: number;
  distance: number;
  target: [number, number, number];
}

export type ViewName = 'top' | 'bottom' | 'front' | 'back' | 'left' | 'right' | 'corner';

const HALF = Math.PI / 2;
export const CORNER = { yaw: -0.5, pitch: 0.62 };

const NAMED: Record<ViewName, { yaw: number; pitch: number }> = {
  top: { yaw: 0, pitch: HALF },
  bottom: { yaw: 0, pitch: -HALF },
  front: { yaw: 0, pitch: 0 },
  back: { yaw: Math.PI, pitch: 0 },
  right: { yaw: HALF, pitch: 0 },
  left: { yaw: -HALF, pitch: 0 },
  corner: CORNER,
};

export const FOV = 28;

/** The distance that shows a box of this size. `free` is the part of the page with no panel on it. */
export function fitDistance(size: readonly number[], pitch: number, free: { w: number; h: number; page: number }): number {
  const [x = 1, y = 1, z = 1] = size;
  const flat = Math.hypot(x, y);
  const high = flat * Math.abs(Math.sin(pitch)) + z * Math.cos(pitch);
  const perPixel = Math.max(flat / free.w, high / free.h);
  return ((perPixel * free.page) / 2 / Math.tan((FOV * Math.PI) / 360) + flat * 0.35) * 1.06;
}

interface CameraState {
  pose: Pose;
  /** Grows when the view must fit again. */
  fit: number;
}

export const camera = createStore<CameraState>({
  pose: { ...CORNER, distance: 300, target: [50, 50, 0] },
  fit: 0,
});

export function useCamera<R>(pick: (s: CameraState) => R): R {
  return useStore(camera, pick);
}

let glide = 0;

function short(from: number, to: number): number {
  const turn = 2 * Math.PI;
  return from + ((((to - from + Math.PI) % turn) + turn) % turn) - Math.PI;
}

/** Turns to a pose in a short time. A person who wants no motion sees the end at once. */
export function moveTo(to: Partial<Pose>): void {
  cancelAnimationFrame(glide);
  const from = camera.get().pose;
  const end = { ...from, ...to };
  end.yaw = short(from.yaw, end.yaw);
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return camera.set({ pose: end });
  const start = performance.now();
  const mix = (a: number, b: number, k: number) => a + (b - a) * k;
  const step = (now: number) => {
    const t = Math.min(1, (now - start) / 220);
    const k = 1 - (1 - t) ** 3;
    camera.set({
      pose: {
        yaw: mix(from.yaw, end.yaw, k),
        pitch: mix(from.pitch, end.pitch, k),
        distance: mix(from.distance, end.distance, k),
        target: [0, 1, 2].map((i) => mix(from.target[i] ?? 0, end.target[i] ?? 0, k)) as Pose['target'],
      },
    });
    if (t < 1) glide = requestAnimationFrame(step);
  };
  glide = requestAnimationFrame(step);
}

export const views = {
  turn: (name: ViewName) => moveTo(NAMED[name]),
  fit: () => camera.set((s) => ({ fit: s.fit + 1 })),
  set: (pose: Partial<Pose>) => {
    cancelAnimationFrame(glide);
    camera.set((s) => ({ pose: { ...s.pose, ...pose } }));
  },
};
