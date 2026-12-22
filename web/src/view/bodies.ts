/** Makes three.js objects from the arrays of the host. It has no state. */

import {
  BackSide,
  BoxGeometry,
  BufferAttribute,
  BufferGeometry,
  CylinderGeometry,
  Color,
  DoubleSide,
  EdgesGeometry,
  Group,
  LatheGeometry,
  LineBasicMaterial,
  LineSegments,
  type Material,
  Mesh,
  MeshBasicMaterial,
  MeshStandardMaterial,
  type Object3D,
  type Plane,
  Vector2,
} from 'three';
import type { Bulk } from '../api/bulk';
import type { Colour } from '../state/ui';

export const COLOURS = {
  wood: '#c79a63',
  model: '#8f979d',
  cap: '#8a5f25',
  edge: '#e6edf2',
  grid: '#76838c',
  cut: '#0b4f86',
  other: '#66502f',
  entry: '#2f9e8f',
  rapid: '#ffffff',
  tool: '#c9d1d7',
  obstacle: '#d8706a',
  pin: '#f3bd58',
};

/** The two ends of the deviation colours, in mm. */
export const DEVIATION_RANGE = 1;

// The legend of the view uses the same colours.
const MIDDLE = new Color('#e8e6db');
const DEEP = new Color('#1f6bcc');
const LEFT = new Color('#d95c0d');
const LOW = new Color('#123345');
const HALFWAY = new Color('#3b8c8c');
const HIGH = new Color('#f5edc2');

function paint(count: number, at: (i: number, c: Color) => void): BufferAttribute {
  const out = new Float32Array(count * 3);
  const c = new Color();
  for (let i = 0; i < count; i++) {
    at(i, c);
    out.set([c.r, c.g, c.b], i * 3);
  }
  return new BufferAttribute(out, 3);
}

/** The colour of each vertex, or null for one colour. */
function colours(bulk: Bulk, mode: Colour, height: number): BufferAttribute | null {
  const position = bulk.f32('position');
  if (!position) return null;
  const count = position.length / 3;
  if (mode === 'deviation') {
    const deviation = bulk.f32('deviation');
    if (!deviation) return null;
    return paint(count, (i, c) => {
      const d = (deviation[i] ?? 0) / DEVIATION_RANGE;
      if (Number.isNaN(d)) c.copy(MIDDLE);
      else c.lerpColors(MIDDLE, d < 0 ? DEEP : LEFT, Math.min(1, Math.abs(d)));
    });
  }
  if (mode === 'height') {
    return paint(count, (i, c) => {
      const k = 2 * Math.min(1, Math.max(0, (position[i * 3 + 2] ?? 0) / height));
      if (k < 1) c.lerpColors(LOW, HALFWAY, k);
      else c.lerpColors(HALFWAY, HIGH, k - 1);
    });
  }
  const own = bulk.u8('color');
  return own && own.length === position.length ? linear(own) : null;
}

/** The colours of the host are sRGB, and three.js calculates in linear light. */
function linear(own: Uint8Array): BufferAttribute {
  const out = new Uint16Array(own.length);
  for (let i = 0; i < own.length; i++) out[i] = LINEAR[own[i] ?? 0] ?? 0;
  return new BufferAttribute(out, 3, true);
}

const LINEAR = Uint16Array.from({ length: 256 }, (_, i) => {
  const v = i / 255;
  return Math.round(65535 * (v < 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
});

function geometryOf(bulk: Bulk): BufferGeometry | null {
  const position = bulk.f32('position');
  const index = bulk.u32('index');
  if (!position || !index) return null;
  const g = new BufferGeometry();
  g.setAttribute('position', new BufferAttribute(position, 3));
  g.setIndex(new BufferAttribute(index, 1));
  return g;
}

/** A solid with a cheap cut face: the back faces behind the section plane have one flat colour.
 *  An `open` surface has no inside, so its back has its own colour. */
export function solid(bulk: Bulk, o: { mode?: Colour; colour: string; height?: number; cut: Plane[]; opacity?: number; open?: boolean }): Group | null {
  const g = geometryOf(bulk);
  if (!g) return null;
  const vertex = o.mode ? colours(bulk, o.mode, o.height ?? 1) : null;
  if (vertex) g.setAttribute('color', vertex);
  const front = new MeshStandardMaterial({
    color: vertex ? '#ffffff' : o.colour,
    vertexColors: vertex !== null,
    flatShading: true,
    roughness: 0.92,
    metalness: 0,
    clippingPlanes: o.cut,
    polygonOffset: true,
    polygonOffsetFactor: 1,
    polygonOffsetUnits: 1,
    transparent: o.opacity !== undefined,
    opacity: o.opacity ?? 1,
    depthWrite: o.opacity === undefined,
  });
  const group = new Group();
  group.add(new Mesh(g, front));
  // A clear body has no cap, because the cap hides what is in it.
  if (o.cut.length && o.opacity === undefined) {
    group.add(new Mesh(g, new MeshBasicMaterial({ color: o.open ? o.colour : COLOURS.cap, side: BackSide, clippingPlanes: o.cut })));
  }
  return group;
}

export interface PathObject {
  object: Group;
  /** Shows the path up to a move of the toolpath, or all of it. */
  upTo(move: number | null): void;
}

/** A path from pairs of vertices. The kinds have their own colours: 0 rapid, 1 cut, 2 entry or link. */
export function path(bulk: Bulk, o: { cut: string; entry: string; rapids: boolean; planes: Plane[]; opacity?: number }): PathObject | null {
  const position = bulk.f32('position');
  const kind = bulk.u8('kind');
  const move = bulk.u32('move');
  if (!position || !kind || !move) return null;
  const attribute = new BufferAttribute(position, 3);
  const group = new Group();
  const parts: { g: BufferGeometry; moves: Uint32Array }[] = [];
  const line = (k: number, colour: string, opacity: number) => {
    const list: number[] = [];
    for (let i = 0; i < kind.length; i += 2) if (kind[i] === k) list.push(i, i + 1);
    if (!list.length) return;
    const g = new BufferGeometry();
    g.setAttribute('position', attribute);
    g.setIndex(new BufferAttribute(Uint32Array.from(list), 1));
    const m = new LineBasicMaterial({ color: colour, transparent: opacity < 1, opacity, clippingPlanes: o.planes });
    group.add(new LineSegments(g, m));
    parts.push({ g, moves: Uint32Array.from(list, (i) => move[i] ?? 0) });
  };
  const all = o.opacity ?? 1;
  if (o.rapids) line(0, COLOURS.rapid, 0.32 * all);
  line(2, o.entry, all);
  line(1, o.cut, all);
  return {
    object: group,
    upTo(at) {
      for (const { g, moves } of parts) g.setDrawRange(0, at === null ? Infinity : firstAbove(moves, at));
    },
  };
}

/** The first index of a rising list with a value above `v`. */
export function firstAbove(list: ArrayLike<number>, v: number): number {
  let a = 0;
  let b = list.length;
  while (a < b) {
    const m = (a + b) >> 1;
    if ((list[m] ?? 0) > v) b = m;
    else a = m + 1;
  }
  return a;
}

export function boxEdges(size: readonly number[], colour = COLOURS.edge, opacity = 0.7): LineSegments {
  const [x = 1, y = 1, z = 1] = size;
  const box = new BoxGeometry(x, y, z);
  const line = new LineSegments(new EdgesGeometry(box), new LineBasicMaterial({ color: colour, transparent: true, opacity }));
  box.dispose();
  line.position.set(x / 2, y / 2, z / 2);
  return line;
}

export function box(min: readonly number[], max: readonly number[], colour: string, opacity: number): Group {
  const size = [0, 1, 2].map((i) => Math.max(0.01, (max[i] ?? 0) - (min[i] ?? 0)));
  const group = new Group();
  const [x = 1, y = 1, z = 1] = size;
  const body = new Mesh(
    new BoxGeometry(x, y, z),
    new MeshBasicMaterial({ color: colour, transparent: true, opacity, depthWrite: false, side: DoubleSide }),
  );
  body.position.set(x / 2, y / 2, z / 2);
  group.add(body, boxEdges(size, colour, 0.95));
  group.position.set(min[0] ?? 0, min[1] ?? 0, min[2] ?? 0);
  return group;
}

/** An alignment pin. It shows through the stock. */
export function pin(p: { x: number; y: number; diameter: number; z0: number; z1: number }): Mesh {
  const long = Math.max(0.01, p.z1 - p.z0);
  const mesh = new Mesh(new CylinderGeometry(p.diameter / 2, p.diameter / 2, long, 24), new MeshBasicMaterial({ color: '#e0b04a', transparent: true, opacity: 0.8, depthTest: false }));
  mesh.rotation.x = Math.PI / 2;
  mesh.position.set(p.x, p.y, (p.z0 + p.z1) / 2);
  mesh.renderOrder = 4;
  return mesh;
}

/** A grid on the table, with a line for each `step` mm. */
export function grid(size: readonly number[]): LineSegments {
  const [x = 1, y = 1] = size;
  const long = Math.max(x, y);
  const step = 10 ** Math.floor(Math.log10(long / 4)) * (long / 4 / 10 ** Math.floor(Math.log10(long / 4)) >= 5 ? 5 : 1);
  const pad = Math.ceil((long * 0.35) / step) * step;
  const [x0, x1] = [-pad, Math.ceil(x / step) * step + pad];
  const [y0, y1] = [-pad, Math.ceil(y / step) * step + pad];
  const p: number[] = [];
  for (let a = x0; a <= x1 + 1e-6; a += step) p.push(a, y0, 0, a, y1, 0);
  for (let b = y0; b <= y1 + 1e-6; b += step) p.push(x0, b, 0, x1, b, 0);
  const g = new BufferGeometry();
  g.setAttribute('position', new BufferAttribute(Float32Array.from(p), 3));
  const line = new LineSegments(g, new LineBasicMaterial({ color: COLOURS.grid, transparent: true, opacity: 0.55 }));
  line.position.z = -0.05;
  return line;
}

/** Three short lines: X red, Y green, Z blue. */
export function axes(at: readonly number[], length: number): LineSegments {
  const g = new BufferGeometry();
  const l = length;
  g.setAttribute('position', new BufferAttribute(new Float32Array([0, 0, 0, l, 0, 0, 0, 0, 0, 0, l, 0, 0, 0, 0, 0, 0, l]), 3));
  const c = [new Color('#ff6b5e'), new Color('#62d17f'), new Color('#6db3ff')];
  g.setAttribute('color', new BufferAttribute(Float32Array.from(c.flatMap((q) => [q.r, q.g, q.b, q.r, q.g, q.b])), 3));
  const line = new LineSegments(g, new LineBasicMaterial({ vertexColors: true, depthTest: false }));
  line.renderOrder = 5;
  line.position.set(at[0] ?? 0, at[1] ?? 0, at[2] ?? 0);
  return line;
}

export interface ToolShape {
  radius: number;
  kind: string;
  stickout: number;
  cutting_length: number;
}

/** The tool with its tip at the origin. A shape that the host does not name draws as a plain cylinder. */
export function tool(t: ToolShape): Group {
  const r = t.radius;
  const cut = Math.max(t.cutting_length, r);
  const top = Math.max(t.stickout, cut);
  const p: Vector2[] = [new Vector2(0, 0)];
  if (/v_bit/.test(t.kind)) p.push(new Vector2(r, Math.min(cut, r * 2)));
  else if (/ball/.test(t.kind)) {
    for (let i = 1; i <= 8; i++) p.push(new Vector2(r * Math.sin((i * Math.PI) / 16), r * (1 - Math.cos((i * Math.PI) / 16))));
  } else p.push(new Vector2(r, 0));
  p.push(new Vector2(r, cut));
  const look = (colour: string, opacity: number) =>
    new MeshStandardMaterial({ color: colour, transparent: true, opacity, roughness: 0.4, side: DoubleSide });
  const group = new Group();
  const turn = (points: Vector2[], m: Material) => {
    const mesh = new Mesh(new LatheGeometry(points, 28), m);
    mesh.rotation.x = Math.PI / 2;
    group.add(mesh);
  };
  turn(p, look(COLOURS.tool, 0.72));
  if (top > cut) turn([new Vector2(r, cut), new Vector2(r, top)], look(COLOURS.tool, 0.35));
  return group;
}

/** Frees the memory of the graphics card. */
export function dispose(object: Object3D): void {
  object.traverse((o) => {
    const { geometry, material } = o as Partial<Mesh>;
    geometry?.dispose();
    for (const m of Array.isArray(material) ? material : material ? [material] : []) m.dispose();
  });
}
