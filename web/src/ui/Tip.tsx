/** The hover text: one layer for the page. An element gives its text in `data-tip`. */

import { useEffect, useRef, useState } from 'react';
import { dragging } from '../lib/gesture';

interface Shown {
  text: string;
  box: DOMRect;
}

export function TipLayer() {
  const [shown, setShown] = useState<Shown | null>(null);
  const el = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let timer = 0;
    let owner: Element | null = null;
    const hide = () => {
      clearTimeout(timer);
      owner = null;
      setShown(null);
    };
    const over = (e: Event) => {
      const t = e.target instanceof Element ? e.target.closest('[data-tip]') : null;
      if (t === owner) return;
      hide();
      const text = t?.getAttribute('data-tip');
      if (!t || !text || dragging()) return;
      owner = t;
      timer = window.setTimeout(() => {
        if (t.isConnected) setShown({ text, box: t.getBoundingClientRect() });
      }, 320);
    };
    const focus = (e: FocusEvent) => {
      if (e.target instanceof Element && e.target.matches(':focus-visible')) over(e);
    };
    document.addEventListener('pointerover', over);
    document.addEventListener('focusin', focus);
    for (const n of ['pointerdown', 'keydown', 'wheel'] as const) document.addEventListener(n, hide, { capture: true, passive: true });
    return () => {
      hide();
      document.removeEventListener('pointerover', over);
      document.removeEventListener('focusin', focus);
      for (const n of ['pointerdown', 'keydown', 'wheel'] as const) document.removeEventListener(n, hide, { capture: true });
    };
  }, []);

  useEffect(() => {
    const e = el.current;
    if (!e || !shown) return;
    const w = e.offsetWidth;
    const h = e.offsetHeight;
    const { box } = shown;
    const below = box.bottom + h + 12 < innerHeight;
    e.style.left = `${Math.max(6, Math.min(innerWidth - w - 6, box.left + box.width / 2 - w / 2))}px`;
    e.style.top = `${below ? box.bottom + 7 : Math.max(6, box.top - h - 7)}px`;
    e.classList.add('on');
  }, [shown]);

  if (!shown) return null;
  return (
    <div id="tip" ref={el} role="tooltip" key={shown.text}>
      {shown.text.split('\n').map((line, i) => (
        <div key={line + String(i)} className={i ? undefined : 'a'}>
          {line}
        </div>
      ))}
    </div>
  );
}
