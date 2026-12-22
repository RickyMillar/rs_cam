/** The parts that each chart shares: its size, its axes, its limit lines and its marks. */

import { type PointerEvent, type ReactNode, type RefObject, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { classes } from '../lib/format';
import { type Box, type Label, place, type Segment } from './labels';

export function useWidth(ref: RefObject<HTMLElement | null>): number {
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const e = ref.current;
    if (!e) return;
    const read = () => setWidth(Math.round(e.clientWidth));
    read();
    const watch = new ResizeObserver(read);
    watch.observe(e);
    return () => watch.disconnect();
  }, [ref]);
  return width;
}

/** The box of a drawing. The drawing gets the width of the panel. */
export function Chart(props: {
  height: number;
  label: string;
  className?: string;
  children: (width: number) => ReactNode;
  onPointerDown?: (e: PointerEvent<SVGSVGElement>) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const width = useWidth(box);
  return (
    <div ref={box} className={classes('ch', props.className)} style={{ minHeight: props.height }}>
      {width > 0 && (
        <svg
          className="cv"
          width={width}
          height={props.height}
          viewBox={`0 0 ${width} ${props.height}`}
          role="img"
          aria-label={props.label}
          onPointerDown={props.onPointerDown}
        >
          {props.children(width)}
        </svg>
      )}
    </div>
  );
}

const r1 = (v: number) => Math.round(v * 10) / 10;

export function pathOf(points: readonly (readonly [number, number])[], close = false): string {
  return points.length ? `M${points.map(([x, y]) => `${r1(x)} ${r1(y)}`).join('L')}${close ? 'z' : ''}` : '';
}

export function segmentsOf(points: readonly (readonly [number, number])[]): Segment[] {
  return points.slice(1).map((p, i) => {
    const q = points[i] ?? p;
    return [q[0], q[1], p[0], p[1]] as const;
  });
}

/** A limit line with a wide place for the pointer. */
export function Limit(props: { points: readonly (readonly [number, number])[]; tip: string; className?: string }) {
  const d = pathOf(props.points);
  return (
    <g data-tip={props.tip}>
      <path className="hitl" d={d} />
      <path className={classes('lim', props.className)} d={d} />
    </g>
  );
}

export function Diamond({ x, y, tip }: { x: number; y: number; tip: string }) {
  return <path className="sug" data-tip={tip} d={`M${r1(x)} ${r1(y - 7)}l7 7l-7 7l-7 -7z`} />;
}

export function Square({ x, y, tip, over }: { x: number; y: number; tip: string; over?: boolean }) {
  return (
    <g data-tip={tip}>
      <rect className="hit" x={x - 10} y={y - 10} width={20} height={20} />
      <path className={classes('plan', over && 'over')} d={`M${r1(x - 4.5)} ${r1(y - 4.5)}h9v9h-9z`} />
    </g>
  );
}

export function AxisText(props: { x: number; y: number; children: ReactNode; anchor?: 'start' | 'middle' | 'end' }) {
  return (
    <text className="ax" x={r1(props.x)} y={r1(props.y)} textAnchor={props.anchor ?? 'start'}>
      {props.children}
    </text>
  );
}

export function Upright({ y, children }: { y: number; children: ReactNode }) {
  return (
    <text className="ax" transform={`translate(11 ${r1(y)}) rotate(-90)`} textAnchor="middle">
      {children}
    </text>
  );
}

let pen: CanvasRenderingContext2D | null = null;

function widthOf(text: string): number {
  pen ??= document.createElement('canvas').getContext('2d');
  if (!pen) return text.length * 6.4;
  pen.font = `12px ${getComputedStyle(document.body).fontFamily}`;
  return pen.measureText(text).width;
}

export function Labels(props: { labels: readonly Label[]; segments: readonly Segment[]; marks: readonly Box[]; width: number; height: number }) {
  const { labels, segments, marks, width, height } = props;
  const key = JSON.stringify([labels, segments, marks, width, height]);
  const placed = useMemo(() => place(labels, widthOf, { width, height, segments, boxes: marks }), [key]);
  return (
    <>
      {placed.map((l) => (
        <text key={l.text} className={classes('ln', l.strong && 'b', l.dim && 'dim-t')} x={r1(l.x)} y={r1(l.y)} textAnchor={l.anchor ?? 'start'}>
          {l.text}
        </text>
      ))}
    </>
  );
}

export function around(x: number, y: number, r = 8): Box {
  return [x - r, y - r, x + r, y + r];
}
