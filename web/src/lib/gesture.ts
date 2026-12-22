/**
 * The one owner of every drag that changes a value.
 *
 * A drag shows a draft in the page, and the write goes to the host at the end. `Esc` or a lost pointer ends the
 * drag with no write. From the press to the release the other keys do nothing, and after `Esc` the release makes no
 * click.
 */

export interface Gesture {
  /** The drag starts after this distance in pixels. */
  min?: number;
  axis?: 'x' | 'y';
  cursor?: string;
  move(e: PointerEvent): void;
  end(moved: boolean, e: PointerEvent): void;
  cancel?(): void;
}

interface Held {
  g: Gesture;
  x: number;
  y: number;
  on: boolean;
  spent: boolean;
}

let held: Held | null = null;

/** True from the press to the release. */
export function dragging(): boolean {
  return held !== null;
}

function mark(on: boolean, cursor = ''): void {
  document.body.classList.toggle('dragging', on);
  document.body.style.cursor = on ? cursor : '';
}

function cancel(h: Held): void {
  h.spent = true;
  mark(false);
  h.g.cancel?.();
}

function release(h: Held): void {
  // The click comes directly after the release, so the drag must live until then.
  setTimeout(() => {
    if (held === h) held = null;
  }, 0);
}

export function gesture(e: { clientX: number; clientY: number }, g: Gesture): void {
  held = { g, x: e.clientX, y: e.clientY, on: false, spent: false };
}

function onMove(e: PointerEvent): void {
  if (!held || held.spent) return;
  if (!held.on) {
    const x = Math.abs(e.clientX - held.x);
    const y = Math.abs(e.clientY - held.y);
    const way = held.g.axis === 'x' ? x : held.g.axis === 'y' ? y : Math.hypot(x, y);
    if (way < (held.g.min ?? 1)) return;
    held.on = true;
    mark(true, held.g.cursor);
  }
  held.g.move(e);
}

function onUp(e: PointerEvent): void {
  const h = held;
  if (!h) return;
  if (h.spent) return release(h);
  held = null;
  mark(false);
  h.g.end(h.on, e);
}

export function installGestures(): () => void {
  const stop = new AbortController();
  const all = { signal: stop.signal };
  const first = { signal: stop.signal, capture: true };
  addEventListener(
    'pointerdown',
    (e) => {
      if (!held || !e.isPrimary) return;
      if (!held.spent) cancel(held);
      held = null;
    },
    first,
  );
  addEventListener('pointermove', onMove, all);
  addEventListener('pointerup', onUp, all);
  addEventListener(
    'pointercancel',
    () => {
      if (!held) return;
      if (!held.spent) cancel(held);
      release(held);
    },
    all,
  );
  addEventListener(
    'keydown',
    (e) => {
      if (!held) return;
      e.stopImmediatePropagation();
      if (!/^F\d/.test(e.key)) e.preventDefault();
      if (e.key === 'Escape' && !held.spent) cancel(held);
    },
    first,
  );
  addEventListener(
    'click',
    (e) => {
      if (!held?.spent) return;
      held = null;
      e.preventDefault();
      e.stopImmediatePropagation();
    },
    first,
  );
  return () => stop.abort();
}

let count = 0;

/** A new name for the writes of one act. The host makes one undo step from them. */
export function gestureName(what: string): string {
  return `${what}#${Date.now().toString(36)}${++count}`;
}
