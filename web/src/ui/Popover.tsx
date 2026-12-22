/** A menu or a small panel at an element or at the pointer. It closes on `Esc` or a press outside. */

import { type ReactNode, useEffect, useLayoutEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import { classes } from '../lib/format';
import { Icon, type IconName } from './Icon';

export interface Anchor {
  x: number;
  y: number;
  /** The top of the element, for a panel that opens above it. */
  top?: number;
}

export function anchorOf(e: Element): Anchor {
  const r = e.getBoundingClientRect();
  return { x: r.left, y: r.bottom + 5, top: r.top - 5 };
}

export function Popover(props: { at: Anchor; onClose: () => void; children: ReactNode; className?: string; label: string; role?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const close = useRef(props.onClose);
  close.current = props.onClose;

  useLayoutEffect(() => {
    const e = box.current;
    if (!e) return;
    const { x, y, top } = props.at;
    const h = e.offsetHeight;
    e.style.left = `${Math.max(8, Math.min(innerWidth - e.offsetWidth - 8, x))}px`;
    e.style.top = `${y + h + 8 > innerHeight && top !== undefined ? Math.max(8, top - h) : Math.max(8, Math.min(y, innerHeight - h - 8))}px`;
  });

  useEffect(() => {
    const was = document.activeElement;
    box.current?.querySelector<HTMLElement>('button:not(:disabled),input,select')?.focus({ preventScroll: true });
    const down = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) close.current();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopImmediatePropagation();
      close.current();
    };
    addEventListener('pointerdown', down, true);
    addEventListener('keydown', key, true);
    return () => {
      removeEventListener('pointerdown', down, true);
      removeEventListener('keydown', key, true);
      if (was instanceof HTMLElement && was.isConnected) was.focus({ preventScroll: true });
    };
  }, []);

  return createPortal(
    <div id="pop" ref={box} role={props.role ?? 'dialog'} aria-label={props.label} className={props.className}>
      {props.children}
    </div>,
    document.body,
  );
}

export interface MenuItem {
  label: string;
  icon?: IconName;
  keys?: string;
  run?: () => void;
  disabled?: boolean;
  danger?: boolean;
  checked?: boolean;
  note?: string | undefined;
}

export function Menu(props: { at: Anchor; items: (MenuItem | 'line')[]; onClose: () => void; label: string }) {
  const move = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const way = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!way) return;
    e.preventDefault();
    e.stopPropagation();
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled)')];
    const i = all.indexOf(document.activeElement as HTMLElement);
    all[(i + way + all.length) % all.length]?.focus();
  };
  return (
    <Popover at={props.at} onClose={props.onClose} label={props.label} className="menu" role="menu">
      <div onKeyDown={move}>
        {props.items.map((item, i) =>
          item === 'line' ? (
            <i className="ln1" key={`line${String(i)}`} />
          ) : (
            <button
              type="button"
              role="menuitem"
              key={item.label}
              className={classes(item.danger && 't-bad') || undefined}
              disabled={item.disabled}
              data-tip={item.note}
              onClick={() => {
                props.onClose();
                item.run?.();
              }}
            >
              {item.checked ? <Icon name="check" /> : item.icon ? <Icon name={item.icon} /> : null}
              <span>{item.label}</span>
              {item.keys && <kbd>{item.keys}</kbd>}
            </button>
          ),
        )}
      </div>
    </Popover>
  );
}
