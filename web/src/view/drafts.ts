/** What a panel adds to the 3D view: planes, boxes, the work zero, and a tool that takes the clicks. */

import { createStore, useStore } from '../state/store';
import { type SetupItem, ui } from '../state/ui';
import type { Stage } from './stage';

export interface ShownBox {
  min: readonly number[];
  max: readonly number[];
  colour: string;
  hot: boolean;
  name?: string;
  /** The item that a click on it opens. */
  pick?: SetupItem;
}

export interface ShownPin {
  x: number;
  y: number;
  diameter: number;
  z0: number;
  z1: number;
}

interface Handler {
  /** Takes a press. True keeps the camera still. */
  press?(e: PointerEvent, stage: Stage): boolean;
  click?(e: PointerEvent, stage: Stage): void;
}

interface Drafts {
  planes: { z: number; hot: boolean }[];
  boxes: ShownBox[];
  pins: readonly ShownPin[];
  zero: readonly number[] | null;
  handler: Handler | null;
}

const store = createStore<Drafts>({ planes: [], boxes: [], pins: [], zero: null, handler: null });

export function useDrafts<R>(pick: (s: Drafts) => R): R {
  return useStore(store, pick);
}

export const drafts = {
  set: store.set,
  press: (e: PointerEvent, stage: Stage) => store.get().handler?.press?.(e, stage) ?? false,
  click: (e: PointerEvent, stage: Stage) => {
    const { handler, boxes } = store.get();
    if (handler?.click) return handler.click(e, stage);
    const found = boxes
      .map((b) => ({ item: b.pick, at: stage.hit(e.clientX, e.clientY, b.min, b.max) }))
      .filter((q) => q.item && q.at !== null)
      .sort((a, b) => (a.at ?? 0) - (b.at ?? 0))[0];
    if (found?.item) ui.set({ item: found.item });
  },
};
