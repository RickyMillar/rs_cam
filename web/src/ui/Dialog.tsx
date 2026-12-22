/** A window over the page. The keyboard stays in it, and `Esc` closes it. */

import { type ReactNode, useEffect, useRef } from 'react';
import { closeDialog } from '../state/ui';
import { IconButton } from './controls';

export function Dialog(props: { title: string; children: ReactNode; foot?: ReactNode; name?: string; onClose?: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const close = props.onClose ?? closeDialog;
  const last = useRef(close);
  last.current = close;

  useEffect(() => {
    const was = document.activeElement;
    const e = box.current;
    (e?.querySelector<HTMLElement>('[data-first]') ?? e?.querySelector<HTMLElement>('.dbody button, .dbody input, .foot button'))?.focus();
    const key = (k: KeyboardEvent) => {
      if (document.getElementById('pop')) return;
      if (k.key === 'Escape') {
        if (k.target instanceof HTMLInputElement && k.target.classList.contains('in')) return;
        k.preventDefault();
        k.stopImmediatePropagation();
        last.current();
      }
      if (k.key === 'Tab' && e) {
        const all = [...e.querySelectorAll<HTMLElement>('button:not(:disabled),input,select,[tabindex="0"]')].filter((q) => q.offsetWidth);
        const i = all.indexOf(document.activeElement as HTMLElement);
        k.preventDefault();
        all[(i + (k.shiftKey ? -1 : 1) + all.length) % all.length]?.focus();
      }
    };
    addEventListener('keydown', key, true);
    return () => {
      removeEventListener('keydown', key, true);
      if (was instanceof HTMLElement && was.isConnected) was.focus({ preventScroll: true });
    };
  }, []);

  return (
    <>
      <div id="shb" onPointerDown={close} />
      <div id="shd" className={`d-${props.name ?? 'plain'}`} role="dialog" aria-modal="true" aria-label={props.title} ref={box}>
        <header className="dh0">
          <h1>{props.title}</h1>
          <span className="sp" />
          <IconButton icon="x" label="Close" onClick={close} />
        </header>
        <div className="dbody">{props.children}</div>
        {props.foot && <footer className="foot">{props.foot}</footer>}
      </div>
    </>
  );
}
