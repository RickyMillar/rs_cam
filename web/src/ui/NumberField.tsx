/** A number: drag it, click it to type, or step it with the arrow keys. */

import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from 'react';
import { classes, fixed, num, parseNumber } from '../lib/format';
import { gesture } from '../lib/gesture';
import { say } from '../state/ui';

export interface NumberSpec {
  label: string;
  unit?: string;
  decimals?: number;
  step?: number;
  min?: number | null;
  max?: number | null;
  /** The limit itself is not allowed. */
  openMin?: boolean;
  openMax?: boolean;
  integer?: boolean;
}

export interface NumberFieldProps extends NumberSpec {
  value: number | null;
  /** What shows when there is no value, for example `Auto`. */
  empty?: string;
  /** The value comes from a rule and not from the operator. */
  auto?: boolean;
  /** An empty text clears the value. */
  clearable?: boolean;
  disabled?: boolean;
  onCommit: (v: number | null) => void;
  /** Follows a drag before the write, for a drawing that shows the draft. */
  onDraft?: (v: number | null) => void;
  name?: string;
}

/** Says why a number cannot be used. An empty text means that it can. */
export function refuse(s: NumberSpec, v: number): string {
  const u = s.unit ? ` ${s.unit}` : '';
  if (s.integer && !Number.isInteger(v)) return `${s.label} must be a whole number.`;
  if (s.min !== null && s.min !== undefined) {
    if (s.openMin && v <= s.min) return `${s.label} must be more than ${num(s.min)}${u}.`;
    if (v < s.min) return `${s.label} must be ${num(s.min)}${u} or more.`;
  }
  if (s.max !== null && s.max !== undefined) {
    if (s.openMax && v >= s.max) return `${s.label} must be less than ${num(s.max)}${u}.`;
    if (v > s.max) return `${s.label} must be ${num(s.max)}${u} or less.`;
  }
  return '';
}

/** Puts a dragged number into the range of its field. */
export function settle(s: NumberSpec, v: number): number {
  const step = s.step ?? 0.1;
  const lowest = s.min ?? -Infinity;
  const highest = s.max ?? Infinity;
  let x = Math.round(v / step) * step;
  if (x < lowest || (s.openMin && x <= lowest)) x = s.openMin ? lowest + step : lowest;
  if (x > highest || (s.openMax && x >= highest)) x = s.openMax ? highest - step : highest;
  return Number(x.toFixed(s.integer ? 0 : 6));
}

export function NumberField(props: NumberFieldProps) {
  const { value, disabled, onCommit, onDraft } = props;
  const [draft, setDraft] = useState<number | null>(null);
  const [typing, setTyping] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLSpanElement>(null);
  const open = useRef(false);
  const step = props.step ?? (props.integer ? 1 : 0.1);
  const shown = draft ?? value;

  // The host answers a write with a new value. The draft lives until then.
  useEffect(() => setDraft(null), [value]);
  useEffect(() => {
    if (typing !== null) input.current?.select();
    // Only the start of the typing selects the text.
  }, [typing !== null]);

  const startTyping = () => {
    open.current = true;
    setTyping(value === null ? '' : num(value, 6).replace('−', '-'));
  };

  const draftTo = (v: number | null) => {
    setDraft(v);
    onDraft?.(v);
  };

  const commit = (v: number | null) => {
    onDraft?.(null);
    if (v === value) return setDraft(null);
    setDraft(v);
    onCommit(v);
    // A refused write brings no new value, so the draft must not stay.
    setTimeout(() => setDraft(null), 1500);
  };

  const press = (e: PointerEvent) => {
    if (disabled || typing !== null || e.button !== 0) return;
    e.preventDefault();
    box.current?.focus({ preventScroll: true });
    const from = value ?? props.min ?? 0;
    let now = value;
    gesture(e, {
      min: 3,
      axis: 'x',
      cursor: 'ew-resize',
      move: (m) => {
        now = settle(props, from + Math.round((m.clientX - e.clientX) / 4) * step * (m.shiftKey ? 0.2 : 1));
        draftTo(now);
      },
      end: (moved) => (moved ? commit(now) : startTyping()),
      cancel: () => draftTo(null),
    });
  };

  const finish = (keep: boolean) => {
    // Enter closes the input, and the close gives a blur also. Only the first one counts.
    if (!open.current) return;
    open.current = false;
    const text = typing ?? '';
    setTyping(null);
    if (!keep) return;
    if (text.trim() === '') {
      if (props.clearable) commit(null);
      return;
    }
    const v = parseNumber(text);
    const why = v === null ? `${props.label} must be a number.` : refuse(props, v);
    if (why) say(`${why} It stays ${value === null ? (props.empty ?? 'empty') : num(value)}.`, 'warn');
    else commit(v);
  };

  const key = (e: KeyboardEvent) => {
    if (typing !== null) {
      e.stopPropagation();
      if (e.key === 'Enter') finish(true);
      if (e.key === 'Escape') finish(false);
      if (e.key === 'Enter' || e.key === 'Escape') box.current?.focus({ preventScroll: true });
      return;
    }
    if (disabled) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      startTyping();
    }
    const way = e.key === 'ArrowUp' ? 1 : e.key === 'ArrowDown' ? -1 : 0;
    if (way) {
      e.preventDefault();
      e.stopPropagation();
      commit(settle(props, (shown ?? props.min ?? 0) + way * step * (e.shiftKey ? 10 : 1)));
    }
  };

  const text = shown === null ? (props.empty ?? 'Not set') : props.decimals === undefined ? num(shown) : fixed(shown, props.decimals);
  return (
    <span
      ref={box}
      className={classes('fld', typing !== null && 'editing', props.auto && 'auto', shown === null && 'auto', disabled && 'info', draft !== null && 'drag')}
      role="spinbutton"
      tabIndex={disabled ? -1 : 0}
      aria-label={props.label}
      aria-valuenow={shown ?? undefined}
      aria-valuetext={`${text} ${props.unit ?? ''}`}
      aria-disabled={disabled}
      data-field={props.name}
      onPointerDown={press}
      onKeyDown={key}
    >
      {typing === null ? (
        <span className="v">{text}</span>
      ) : (
        <input
          ref={input}
          className="in"
          aria-label={props.label}
          value={typing}
          autoFocus
          onChange={(e) => setTyping(e.target.value)}
          onBlur={() => finish(true)}
        />
      )}
      {props.unit && shown !== null && <span className="u">{props.unit}</span>}
    </span>
  );
}

/** One line of text. Enter or a click outside writes it, and Esc keeps the old text. */
export function TextField(props: { value: string; label: string; onCommit: (v: string) => void; className?: string; placeholder?: string; name?: string }) {
  const [text, setText] = useState<string | null>(null);
  const drop = useRef(false);
  const done = () => {
    if (text !== null && !drop.current && text.trim() !== props.value) props.onCommit(text.trim());
    drop.current = false;
    setText(null);
  };
  return (
    <input
      className={classes('tx', props.className)}
      aria-label={props.label}
      data-field={props.name}
      placeholder={props.placeholder}
      value={text ?? props.value}
      onChange={(e) => setText(e.target.value)}
      onBlur={done}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'Escape') drop.current = true;
        if (e.key === 'Escape' || e.key === 'Enter') e.currentTarget.blur();
      }}
    />
  );
}
