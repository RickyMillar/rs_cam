/** The stock from above, with the things on and around it. The scale is the same on both axes. */

import type { PointerEvent, ReactNode } from 'react';
import { AxisText, Chart } from '../charts/Chart';
import { classes, num } from '../lib/format';
import { gesture } from '../lib/gesture';

export interface PlanBox {
  key: string;
  x: number;
  y: number;
  w: number;
  d: number;
  css: string;
  tip: string;
  round?: boolean;
  /** The distance that the tool keeps, drawn as a dashed line. */
  clear?: number;
  /** A drag in the drawing. `done` is true at the end, and null after `Esc`. */
  onMove?: (dx: number, dy: number, done: boolean | null) => void;
}

export interface PlanPin {
  x: number;
  y: number;
  diameter: number;
  tip: string;
  tone?: string | undefined;
}

export interface Axis {
  /** The flip axis is the line `x = at` or `y = at`. */
  along: 'x' | 'y';
  at: number;
}

export interface Scale {
  X: (x: number) => number;
  Y: (y: number) => number;
  k: number;
}

interface Props {
  size: readonly [number, number];
  height: number;
  label: string;
  boxes?: readonly PlanBox[];
  pins?: readonly PlanPin[];
  axis?: Axis | null;
  /** A drag on an empty place, in mm. */
  onDrag?: (dx: number, dy: number, done: boolean | null) => void;
  children?: (s: Scale) => ReactNode;
}

/** The engine writes the axis as `x = 32.5 mm`. */
export function axisOf(text: string | null | undefined): Axis | null {
  const m = /^\s*([xy])\s*=\s*(-?[\d.]+)/i.exec(text ?? '');
  return m ? { along: (m[1] as string).toLowerCase() as 'x' | 'y', at: Number(m[2]) } : null;
}

export function Plan({ size: [w, d], height, label, boxes = [], pins = [], axis, onDrag, children }: Props) {
  const all = [{ x: 0, y: 0, w, d }, ...boxes.map((b) => ({ x: b.x - (b.clear ?? 0), y: b.y - (b.clear ?? 0), w: b.w + 2 * (b.clear ?? 0), d: b.d + 2 * (b.clear ?? 0) }))];
  const x0 = Math.min(...all.map((b) => b.x));
  const x1 = Math.max(...all.map((b) => b.x + b.w));
  const y0 = Math.min(...all.map((b) => b.y));
  const y1 = Math.max(...all.map((b) => b.y + b.d));
  return (
    <Chart className="planv" height={height} label={label}>
      {(width) => {
        const k = Math.min((width - 28) / (x1 - x0), (height - 40) / (y1 - y0));
        const left = (width - k * (x1 - x0)) / 2 - x0 * k;
        const base = 12 + y1 * k;
        const s: Scale = { X: (x) => left + x * k, Y: (y) => base - y * k, k };
        const drag = (move: (dx: number, dy: number, done: boolean | null) => void) => (e: PointerEvent) => {
          e.stopPropagation();
          const at = (q: { clientX: number; clientY: number }) => [(q.clientX - e.clientX) / k, (e.clientY - q.clientY) / k] as const;
          gesture(e, {
            min: 3,
            cursor: 'grabbing',
            move: (q) => move(...at(q), false),
            end: (moved, q) => moved && move(...at(q), true),
            cancel: () => move(0, 0, null),
          });
        };
        return (
          <g onPointerDown={onDrag && drag(onDrag)}>
            {onDrag && <rect className="hit" x={0} y={0} width={width} height={height} />}
            <rect className="mat" x={s.X(0)} y={s.Y(d)} width={w * k} height={d * k} />
            {boxes.map((b) => (
              <g key={b.key} className={b.onMove && 'mov'} data-tip={b.tip} onPointerDown={b.onMove && drag(b.onMove)}>
                {b.clear ? <rect className="clr" x={s.X(b.x - b.clear)} y={s.Y(b.y + b.d + b.clear)} width={(b.w + 2 * b.clear) * k} height={(b.d + 2 * b.clear) * k} rx={b.clear * k} /> : null}
                <rect className={b.css} {...(b.round ? { rx: '50%' } : {})} x={s.X(b.x)} y={s.Y(b.y + b.d)} width={Math.max(1, b.w * k)} height={Math.max(1, b.d * k)} />
              </g>
            ))}
            {axis && <path className="fax" d={axis.along === 'x' ? `M${s.X(axis.at)} ${s.Y(d) - 8}V${s.Y(0) + 8}` : `M${s.X(0) - 8} ${s.Y(axis.at)}H${s.X(w) + 8}`} />}
            {pins.map((p, i) => (
              <circle key={i} className={classes('pin', p.tone)} cx={s.X(p.x)} cy={s.Y(p.y)} r={Math.max(3, (p.diameter / 2) * k)} data-tip={p.tip} />
            ))}
            <AxisText x={s.X(w / 2)} y={height - 6} anchor="middle">
              {`X ${num(w, 2)} mm, Y ${num(d, 2)} mm`}
            </AxisText>
            {children?.(s)}
          </g>
        );
      }}
    </Chart>
  );
}
