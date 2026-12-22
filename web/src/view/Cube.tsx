/** The view cube. A click on a side turns the view to it. */

import { useEffect, useRef } from 'react';
import { camera, type Pose, views, type ViewName } from './camera';

type V3 = [number, number, number];

const SIDES: { name: ViewName; word: string; n: V3; u: V3; v: V3 }[] = [
  { name: 'top', word: 'Top', n: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0] },
  { name: 'bottom', word: 'Bottom', n: [0, 0, -1], u: [1, 0, 0], v: [0, -1, 0] },
  { name: 'front', word: 'Front', n: [0, -1, 0], u: [1, 0, 0], v: [0, 0, 1] },
  { name: 'back', word: 'Back', n: [0, 1, 0], u: [-1, 0, 0], v: [0, 0, 1] },
  { name: 'right', word: 'Right', n: [1, 0, 0], u: [0, 1, 0], v: [0, 0, 1] },
  { name: 'left', word: 'Left', n: [-1, 0, 0], u: [0, -1, 0], v: [0, 0, 1] },
];

/** Turns a direction of the project into the page: x right, y down, z to the eye. */
function turn(p: V3, pose: Pose): V3 {
  const [cy, sy, cp, sp] = [Math.cos(pose.yaw), Math.sin(pose.yaw), Math.cos(pose.pitch), Math.sin(pose.pitch)];
  const x = p[0] * cy + p[1] * sy;
  const back = -p[0] * sy + p[1] * cy;
  return [x, -(p[2] * cp + back * sp), p[2] * sp - back * cp];
}

function corners(side: (typeof SIDES)[number], pose: Pose, r: number, c: number): [number, number][] {
  return ([[-1, -1], [1, -1], [1, 1], [-1, 1]] as const).map(([a, b]) => {
    const p = [0, 1, 2].map((i) => (side.n[i] ?? 0) + a * (side.u[i] ?? 0) + b * (side.v[i] ?? 0)) as V3;
    const [x, y] = turn(p, pose);
    return [c + x * r, c + y * r];
  });
}

function draw(canvas: HTMLCanvasElement, pose: Pose): void {
  const g = canvas.getContext('2d');
  const size = canvas.clientWidth;
  if (!g || !size) return;
  const ratio = devicePixelRatio || 1;
  canvas.width = canvas.height = size * ratio;
  g.scale(ratio, ratio);
  const r = size * 0.27;
  for (const side of SIDES) {
    const [, , near] = turn(side.n, pose);
    if (near < 0.03) continue;
    const q = corners(side, pose, r, size / 2);
    g.beginPath();
    for (const [x, y] of q) g.lineTo(x, y);
    g.closePath();
    const light = Math.round(200 + 45 * near);
    g.fillStyle = `rgb(${light - 8},${light - 3},${light})`;
    g.fill();
    g.strokeStyle = '#5b6873';
    g.stroke();
    if (near < 0.3) continue;
    const [a, b, , d] = q as [[number, number], [number, number], [number, number], [number, number]];
    g.save();
    g.transform((b[0] - a[0]) / 2 / r, (b[1] - a[1]) / 2 / r, (a[0] - d[0]) / 2 / r, (a[1] - d[1]) / 2 / r, (b[0] + d[0]) / 2, (b[1] + d[1]) / 2);
    g.fillStyle = '#20272d';
    g.font = `600 ${size * 0.13}px 'Ubuntu Sans rs', sans-serif`;
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText(side.word, 0, 0);
    g.restore();
  }
}

function inside(q: [number, number][], x: number, y: number): boolean {
  let sign = 0;
  return q.every(([ax, ay], i) => {
    const [bx, by] = q[(i + 1) % q.length] as [number, number];
    const s = Math.sign((bx - ax) * (y - ay) - (by - ay) * (x - ax));
    if (!sign) sign = s;
    return s === sign;
  });
}

export function Cube() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const paint = () => ref.current && draw(ref.current, camera.get().pose);
    paint();
    void document.fonts.ready.then(paint);
    addEventListener('resize', paint);
    const stop = camera.subscribe(paint);
    return () => {
      stop();
      removeEventListener('resize', paint);
    };
  }, []);
  return (
    <canvas
      id="cube"
      ref={ref}
      aria-label="View cube"
      data-tip="Click a side to turn the view"
      onClick={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        const { pose } = camera.get();
        const hit = SIDES.find(
          (s) => turn(s.n, pose)[2] > 0.03 && inside(corners(s, pose, box.width * 0.27, box.width / 2), e.clientX - box.left, e.clientY - box.top),
        );
        views.turn(hit?.name ?? 'corner');
      }}
    />
  );
}
