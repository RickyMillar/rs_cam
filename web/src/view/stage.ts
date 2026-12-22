/** One three.js stage: a camera, the lights, and named layers of objects. It draws only when something changed. */

import {
  AmbientLight,
  DirectionalLight,
  Group,
  type Mesh,
  type Object3D,
  PerspectiveCamera,
  Plane,
  Raycaster,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
} from 'three';
import { dispose } from './bodies';
import { FOV, type Pose } from './camera';

export interface Free {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export class Stage {
  readonly renderer: WebGLRenderer;
  /** The section plane. It removes what is in front of it. */
  readonly plane = new Plane(new Vector3(0, 1, 0), 0);
  private readonly scene = new Scene();
  private readonly camera = new PerspectiveCamera(FOV, 1, 1, 1e5);
  private readonly key = new DirectionalLight('#ffffff', 2.1);
  private readonly layers = new Map<string, Group>();
  private readonly listeners = new Set<() => void>();
  private pose: Pose | null = null;
  private free: Free = { left: 0, top: 0, right: 0, bottom: 0 };
  private size = { w: 1, h: 1 };
  private readonly ray = new Raycaster();
  private frame = 0;

  constructor(canvas: HTMLCanvasElement, o: { ratio?: number; keep?: boolean } = {}) {
    this.renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, preserveDrawingBuffer: o.keep ?? false });
    this.renderer.setPixelRatio(o.ratio ?? Math.min(2, devicePixelRatio || 1));
    this.renderer.localClippingEnabled = true;
    this.camera.up.set(0, 0, 1);
    this.scene.add(new AmbientLight('#dfe8ee', 1.15), this.key, this.key.target);
  }

  resize(w: number, h: number): void {
    if (w === this.size.w && h === this.size.h) return;
    this.size = { w, h };
    this.renderer.setSize(w, h, false);
    this.place();
  }

  /** The part of the canvas that no panel covers. The target sits in its middle. */
  setFree(free: Free): void {
    this.free = free;
    this.place();
  }

  freeSize(): { w: number; h: number; page: number } {
    const { left, right, top, bottom } = this.free;
    return { w: Math.max(80, this.size.w - left - right), h: Math.max(80, this.size.h - top - bottom), page: this.size.h };
  }

  setPose(pose: Pose): void {
    this.pose = pose;
    this.place();
  }

  private place(): void {
    const { w, h } = this.size;
    const { pose, camera } = this;
    if (!pose) return;
    const [x, y, z] = pose.target;
    const flat = Math.cos(pose.pitch) * pose.distance;
    const top = Math.abs(Math.cos(pose.pitch)) < 1e-3;
    camera.up.set(top ? Math.sin(-pose.yaw) * Math.sign(pose.pitch) : 0, top ? Math.cos(pose.yaw) * Math.sign(pose.pitch) : 0, top ? 0 : 1);
    camera.position.set(x + Math.sin(pose.yaw) * flat, y - Math.cos(pose.yaw) * flat, z + Math.sin(pose.pitch) * pose.distance);
    camera.lookAt(x, y, z);
    camera.aspect = w / h;
    camera.near = pose.distance / 60;
    camera.far = pose.distance * 12;
    const dx = (this.free.right - this.free.left) / 2;
    const dy = (this.free.bottom - this.free.top) / 2;
    camera.setViewOffset(w, h, dx, dy, w, h);
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
    this.key.position.copy(camera.position).add(new Vector3(-flat * 0.5, flat * 0.2, pose.distance * 0.9));
    this.key.target.position.set(x, y, z);
    this.key.target.updateMatrixWorld();
    this.draw();
  }

  /** Replaces one named layer. The old objects free their memory. */
  put(name: string, ...objects: (Object3D | null | undefined)[]): void {
    const was = this.layers.get(name);
    if (was) {
      this.scene.remove(was);
      dispose(was);
    }
    const group = new Group();
    for (const o of objects) if (o) group.add(o);
    this.layers.set(name, group);
    this.scene.add(group);
    this.draw();
  }

  layer(name: string): Group | undefined {
    return this.layers.get(name);
  }

  /** A place in the project as pixels of the canvas. */
  project(p: readonly number[]): [number, number] {
    const v = new Vector3(p[0] ?? 0, p[1] ?? 0, p[2] ?? 0).project(this.camera);
    return [((v.x + 1) / 2) * this.size.w, ((1 - v.y) / 2) * this.size.h];
  }

  /** The size of one pixel at the target, in mm. */
  scale(): number {
    return (2 * (this.pose?.distance ?? 1) * Math.tan((FOV * Math.PI) / 360)) / this.size.h;
  }

  /** The place on the plane at this height that is under a pixel, or null. */
  pick(px: number, py: number, z: number): [number, number] | null {
    const v = new Vector3((px / this.size.w) * 2 - 1, 1 - (py / this.size.h) * 2, 0.5).unproject(this.camera);
    const o = this.camera.position;
    const k = (z - o.z) / (v.z - o.z);
    return Number.isFinite(k) && k > 0 ? [o.x + (v.x - o.x) * k, o.y + (v.y - o.y) * k] : null;
  }

  /** The distance to a box under a pixel, or null. */
  hit(px: number, py: number, min: readonly number[], max: readonly number[]): number | null {
    const v = new Vector3((px / this.size.w) * 2 - 1, 1 - (py / this.size.h) * 2, 0.5).unproject(this.camera);
    const from = this.camera.position.toArray();
    const way = v.sub(this.camera.position).normalize().toArray();
    let [near, far] = [0, Infinity];
    for (let i = 0; i < 3; i++) {
      const [o = 0, d = 0, a = 0, b = 0] = [from[i], way[i], min[i], max[i]];
      const [p, q] = [(a - o) / d, (b - o) / d];
      near = Math.max(near, Math.min(p, q));
      far = Math.min(far, Math.max(p, q));
    }
    return near <= far ? near : null;
  }

  /** The first triangle of a mesh under a pixel, or null. */
  triangle(px: number, py: number, mesh: Mesh): number | null {
    this.ray.setFromCamera(new Vector2((px / this.size.w) * 2 - 1, 1 - (py / this.size.h) * 2), this.camera);
    return this.ray.intersectObject(mesh, false)[0]?.faceIndex ?? null;
  }

  onDraw(f: () => void): () => void {
    this.listeners.add(f);
    f();
    return () => this.listeners.delete(f);
  }

  draw(): void {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      this.drawNow();
    });
  }

  drawNow(): void {
    this.renderer.render(this.scene, this.camera);
    for (const f of this.listeners) f();
  }

  close(): void {
    cancelAnimationFrame(this.frame);
    for (const g of this.layers.values()) dispose(g);
    this.layers.clear();
    this.renderer.dispose();
  }
}
