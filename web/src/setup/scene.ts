/** The Setup workspace in the 3D view: obstacles, pins, stock changes and the work zero. */

import { useEffect } from 'react';
import type { Setup, Snapshot } from '../api/types';
import { useStore, createStore } from '../state/store';
import { useUi } from '../state/ui';
import { drafts, type ShownBox, type ShownPin } from '../view/drafts';
import { type Pin, type Vec3, useSetupDetail, useStock } from './data';
import { shownBox } from './shapes';

interface Live {
  kind: 'obstacle';
  id: number;
  min: Vec3;
  max: Vec3;
}

const live = createStore<{ box: Live | null; pins: readonly Pin[] | null }>({ box: null, pins: null });

/** A drag shows in the 3D view before the write. */
export function setLive(box: Live | null): void {
  live.set({ box });
}

export function setLivePins(pins: readonly Pin[] | null): void {
  live.set({ pins });
}

const OBSTACLE = '#8e9aa5';
const ADD = '#7fc4b0';
const REMOVE = '#e08a78';

export function useSetupScene(snap: Snapshot, setup: Setup | null): void {
  const stock = useStock(snap).data;
  const detail = useSetupDetail(snap, setup?.id ?? 0).data;
  const box = useStore(live, (s) => s.box);
  const draft = useStore(live, (s) => s.pins);
  const item = useUi((s) => s.item);
  const noShow = useUi((s) => s.noShow);
  useEffect(() => {
    if (!setup) return;
    const boxes: ShownBox[] = [];
    if (!noShow.includes('obstacles')) {
      for (const o of stock?.obstacles.find((q) => q.setup_id === setup.id)?.obstacles ?? []) {
        if (!o.enabled) continue;
        const b = box?.id === o.id && item.kind === 'obstacle' ? box : detail && shownBox(o, detail.obstacles, detail.shift);
        if (b) boxes.push({ min: b.min, max: b.max, colour: OBSTACLE, hot: item.kind === 'obstacle' && item.id === o.id, name: o.name, pick: { kind: 'obstacle', setup: setup.id, id: o.id } });
      }
    }
    if (!noShow.includes('changes')) {
      for (const c of stock?.stock_changes ?? []) {
        const known = c.setup_id === setup.id && c.enabled ? detail?.changes.find((q) => q.id === c.id) : null;
        if (known?.min && known.max) boxes.push({ min: known.min, max: known.max, colour: c.op === 'add' ? ADD : REMOVE, hot: item.kind === 'change' && item.id === c.id, name: c.name, pick: { kind: 'change', setup: setup.id, id: c.id } });
      }
    }
    // The pins are in the frame of the stock. That is the frame of a setup that is not turned.
    const plain = setup.face_up === 'top' && setup.z_rotation === '0';
    const high = setup.stock[2];
    const asIs = (list: readonly Pin[]): ShownPin[] => list.map((p) => ({ ...p, z0: 0, z1: high }));
    const pins = noShow.includes('pins') ? [] : draft && plain ? asIs(draft) : (detail?.pins ?? (plain ? asIs(stock?.alignment_pins ?? []) : []));
    drafts.set({ boxes, pins, zero: detail?.zero ?? null });
    return () => drafts.set({ boxes: [], pins: [], zero: null });
  }, [snap.project.revision, setup, stock, detail, box, draft, item, noShow]);
}
