import { useEffect, useRef } from 'react';
import type { Toolpath } from '../api/types';
import { useSnap } from '../state/server';
import { askPicture, onPictures, type Picture, pictureKey, pictureOf } from './thumbs';

/** Draws a picture so that it fills the canvas. */
export function paint(c: HTMLCanvasElement | null, p: Picture | null): void {
  const g = c?.getContext('2d');
  if (!c || !g) return;
  const ratio = Math.min(2, devicePixelRatio || 1);
  const [w, h] = [c.clientWidth * ratio, c.clientHeight * ratio];
  if (!w || !h) return;
  c.width = w;
  c.height = h;
  c.dataset['shows'] = p?.shows ?? 'none';
  if (!p) return;
  const k = Math.max(w / p.canvas.width, h / p.canvas.height);
  g.imageSmoothingQuality = 'high';
  g.drawImage(p.canvas, (w - p.canvas.width * k) / 2, (h - p.canvas.height * k) / 2, p.canvas.width * k, p.canvas.height * k);
}

/** The picture of a toolpath. It keeps the last one until the new one is ready. */
export function Thumb({ t }: { t: Toolpath }) {
  const snap = useSnap();
  const ref = useRef<HTMLCanvasElement>(null);
  const key = pictureKey(snap, t);
  useEffect(() => {
    const show = () => paint(ref.current, pictureOf(key, t.id));
    // A toolpath that the engine works on now gets its picture when it is done.
    if (t.state !== 'generating') askPicture(snap, t);
    show();
    const stop = onPictures(show);
    const size = new ResizeObserver(show);
    if (ref.current) size.observe(ref.current);
    return () => {
      stop();
      size.disconnect();
    };
  }, [key, t.state]);
  return <canvas ref={ref} />;
}
