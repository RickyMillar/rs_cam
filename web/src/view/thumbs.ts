/** The small pictures. One hidden stage draws them, one after the other, from the real stock and the real path. */

import type { Object3D } from 'three';
import type { Bulk } from '../api/bulk';
import type { Setup, Snapshot, Toolpath } from '../api/types';
import { box, boxEdges, COLOURS, path, solid } from './bodies';
import { loadBulk, sources } from './bulkCache';
import { CORNER, fitDistance } from './camera';
import { pathSource, startSource, stockSource, toolpathBefore, turnOf } from './scene';
import { Stage } from './stage';

export const PICTURE = { w: 332, h: 206 };

export interface Picture {
  canvas: HTMLCanvasElement;
  /** What the picture shows. */
  shows: 'after' | 'before' | 'setup';
}

const LIMIT = 90;
const pictures = new Map<string, Picture>();
const latest = new Map<number, Picture>();
/** The setups have their own numbers, so they have their own list. */
const latestSetup = new Map<number, Picture>();
const waiting = new Map<string, { make: () => Promise<Picture | null>; list: Map<number, Picture>; id: number }>();
const listeners = new Set<() => void>();
let stage: Stage | null = null;
let running = false;

/** The key changes when the picture must change. */
export function pictureKey(snap: Snapshot, t: Toolpath): string {
  const setup = snap.setups.find((s) => s.id === t.setup_id);
  if (!setup) return `none/${t.id}`;
  const stock = stockSource(snap, setup, t, 'after', 'picture') ?? startSource(snap, setup, 'picture');
  return `${stock.key}|${pathSource(snap, setup, t)?.key ?? '-'}`;
}

export function pictureOf(key: string, id: number): Picture | null {
  return pictures.get(key) ?? latest.get(id) ?? null;
}

export function onPictures(f: () => void): () => void {
  listeners.add(f);
  return () => listeners.delete(f);
}

export function askPicture(snap: Snapshot, t: Toolpath): void {
  const key = pictureKey(snap, t);
  if (pictures.has(key) || waiting.has(key)) return;
  waiting.set(key, { make: () => make(snap, t), list: latest, id: t.id });
  void run();
}

/** The picture of a setup shows the models in the stock, as they lie on the machine. */
export function setupPictureKey(snap: Snapshot, setup: Setup): string {
  return `setup/${setup.id}/${turnOf(snap, setup)}/${snap.models.filter((m) => m.has_mesh).map((m) => m.key).join()}/${snap.project.revision}`;
}

export function setupPictureOf(key: string, id: number): Picture | null {
  return pictures.get(key) ?? latestSetup.get(id) ?? null;
}

export function askSetupPicture(snap: Snapshot, setup: Setup): void {
  const key = setupPictureKey(snap, setup);
  if (pictures.has(key) || waiting.has(key)) return;
  waiting.set(key, { make: () => makeSetup(snap, setup), list: latestSetup, id: setup.id });
  void run();
}

async function firstOf(list: { load: () => Promise<Bulk>; key: string; after: boolean }[]): Promise<{ bulk: Bulk; after: boolean } | null> {
  for (const s of list) {
    try {
      return { bulk: await loadBulk(s.key, s.load), after: s.after };
    } catch {
      // The host does not hold this stock. The next one in the list is the stock before it.
    }
  }
  return null;
}

async function make(snap: Snapshot, t: Toolpath): Promise<Picture | null> {
  const setup = snap.setups.find((s) => s.id === t.setup_id);
  if (!setup) return null;
  const list = [];
  const after = stockSource(snap, setup, t, 'after', 'picture');
  if (after) list.push({ ...after, after: true });
  const prior = toolpathBefore(snap, setup, t.id);
  const before = prior && stockSource(snap, setup, prior, 'after', 'picture');
  if (before) list.push({ ...before, after: false });
  list.push({ ...startSource(snap, setup, 'picture'), after: false });
  const stock = await firstOf(list);
  if (!stock) return null;
  const line = pathSource(snap, setup, t);
  const track = line ? await loadBulk(line.key, line.load).catch(() => null) : null;
  const drawn = track && path(track, { cut: COLOURS.cut, entry: COLOURS.entry, rapids: false, planes: [], opacity: stock.after ? 0.2 : 0.9 });
  return shoot(setup, stock.after ? 'after' : 'before', solid(stock.bulk, { mode: 'wood', colour: COLOURS.wood, cut: [] }), drawn?.object);
}

async function makeSetup(snap: Snapshot, setup: Setup): Promise<Picture> {
  const parts = [];
  for (const m of snap.models.filter((q) => q.has_mesh)) {
    const s = sources.model(m.id, m.key, setup.id, turnOf(snap, setup));
    const bulk = await loadBulk(s.key, s.load).catch(() => null);
    if (bulk) parts.push(solid(bulk, { colour: COLOURS.model, cut: [] }));
  }
  return shoot(setup, 'setup', ...parts, box([0, 0, 0], setup.stock, COLOURS.wood, 0.35));
}

function shoot(setup: Setup, shows: Picture['shows'], ...objects: (Object3D | null | undefined)[]): Picture {
  stage ??= new Stage(document.createElement('canvas'), { ratio: 2, keep: true });
  stage.resize(PICTURE.w, PICTURE.h);
  const [x, y, z] = setup.stock;
  stage.setPose({
    ...CORNER,
    target: [x / 2, y / 2, z / 2],
    distance: fitDistance(setup.stock, CORNER.pitch, { w: PICTURE.w * 0.9, h: PICTURE.h * 0.86, page: PICTURE.h }),
  });
  stage.put('all', ...objects, boxEdges(setup.stock));
  stage.drawNow();
  const canvas = document.createElement('canvas');
  canvas.width = PICTURE.w * 2;
  canvas.height = PICTURE.h * 2;
  canvas.getContext('2d')?.drawImage(stage.renderer.domElement, 0, 0);
  stage.put('all');
  return { canvas, shows };
}

async function run(): Promise<void> {
  if (running) return;
  running = true;
  for (let next = waiting.entries().next(); !next.done; next = waiting.entries().next()) {
    const [key, job] = next.value;
    const picture = await job.make().catch(() => null);
    waiting.delete(key);
    if (picture) {
      pictures.set(key, picture);
      job.list.set(job.id, picture);
      if (pictures.size > LIMIT) pictures.delete(pictures.keys().next().value as string);
    }
    for (const f of [...listeners]) f();
    await new Promise((r) => setTimeout(r, 0));
  }
  running = false;
}
