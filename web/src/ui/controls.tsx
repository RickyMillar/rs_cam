/** The small controls that each panel uses. */

import { type ReactNode, useId } from 'react';
import { classes } from '../lib/format';
import { toggleFold, useUi } from '../state/ui';
import { Icon, type IconName } from './Icon';

export type Tone = 'ok' | 'warn' | 'bad' | 'unk' | 'busy' | 'mut';

export function State({ tone, icon, children, tip }: { tone: Tone; icon?: IconName; children: ReactNode; tip?: string }) {
  const name = icon ?? (tone === 'mut' ? 'unk' : tone);
  return (
    <span className={`state t-${tone}`} data-tip={tip}>
      <Icon name={name} />
      <span>{children}</span>
    </span>
  );
}

/** One line of text with a mark. */
export function Message({ tone, icon, children, tip }: { tone?: Tone; icon?: IconName; children: ReactNode; tip?: string }) {
  const name = icon ?? (tone && tone !== 'mut' ? tone : 'unk');
  return (
    <p className={classes('msg', tone && `t-${tone}`)} data-tip={tip}>
      <Icon name={name} />
      <span>{children}</span>
    </p>
  );
}

export function IconButton(props: {
  icon: IconName;
  label: string;
  onClick: () => void;
  small?: boolean;
  pressed?: boolean;
  disabled?: boolean;
  tip?: string;
  className?: string;
}) {
  return (
    <button
      type="button"
      className={classes('ib', props.small && 'sm', props.className)}
      aria-label={props.label}
      aria-pressed={props.pressed}
      data-tip={props.tip ?? props.label}
      disabled={props.disabled}
      onClick={props.onClick}
    >
      <Icon name={props.icon} />
    </button>
  );
}

export interface Choice<T extends string> {
  value: T;
  label: string;
  tip?: string;
  disabled?: boolean;
}

export function Segments<T extends string>(props: {
  value: T | null;
  choices: readonly Choice<T>[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <span className="seg" role="group" aria-label={props.label}>
      {props.choices.map((c) => (
        <button
          type="button"
          key={c.value}
          aria-pressed={c.value === props.value}
          disabled={c.disabled}
          data-tip={c.tip}
          onClick={() => props.onChange(c.value)}
        >
          {c.label}
        </button>
      ))}
    </span>
  );
}

export function Select(props: {
  value: string;
  choices: readonly Choice<string>[];
  onChange: (v: string) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <select
      className="dd"
      aria-label={props.label}
      value={props.value}
      disabled={props.disabled}
      onChange={(e) => props.onChange(e.target.value)}
    >
      {props.choices.map((c) => (
        <option key={c.value} value={c.value} disabled={c.disabled}>
          {c.label}
        </option>
      ))}
    </select>
  );
}

export function Switch(props: { on: boolean; onChange: (on: boolean) => void; label: string; text?: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      className="sw"
      role="switch"
      aria-checked={props.on}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.on)}
    >
      <i />
      <span className="v">{props.text ?? (props.on ? 'On' : 'Off')}</span>
    </button>
  );
}

/** One row of a form: a name at the left and a control at the right. */
export function Cell({ label, tip, children, off }: { label: string; tip?: string; children: ReactNode; off?: boolean }) {
  return (
    <div className={classes('cell', off && 'dis')} data-tip={tip}>
      <span className="lb">{label}</span>
      <span className="rg">{children}</span>
    </div>
  );
}

export function Cells({ children, one, className }: { children: ReactNode; one?: boolean; className?: string }) {
  return <div className={classes('cells', one && 'one1', className)}>{children}</div>;
}

export function Section({ title, extra, children, className }: { title?: ReactNode; extra?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={className}>
      {(title || extra) && (
        <h2>
          {title}
          <span className="sp" />
          {extra}
        </h2>
      )}
      {children}
    </section>
  );
}

/** A part that the operator opens. The page remembers it. */
export function Fold({ name, title, summary, children }: { name: string; title: string; summary?: ReactNode; children: () => ReactNode }) {
  const open = useUi((s) => s.folds[name] ?? false);
  const id = useId();
  return (
    <div className={classes('fd', open && 'open')}>
      <button type="button" className="fh" aria-expanded={open} aria-controls={id} onClick={() => toggleFold(name)}>
        <Icon name={open ? 'down' : 'right'} />
        <b>{title}</b>
        <span>{summary}</span>
      </button>
      {open && (
        <div className="fb" id={id}>
          {children()}
        </div>
      )}
    </div>
  );
}

export function Tabs<T extends string>(props: { value: T; tabs: readonly { value: T; label: ReactNode }[]; onChange: (v: T) => void }) {
  return (
    <div className="tabs" role="tablist">
      {props.tabs.map((t) => (
        <button type="button" role="tab" key={t.value} aria-selected={t.value === props.value} onClick={() => props.onChange(t.value)}>
          {t.label}
        </button>
      ))}
    </div>
  );
}

export function Rows({ rows, className }: { rows: readonly (readonly [ReactNode, ReactNode, string?] | null)[]; className?: string }) {
  return (
    <table className={classes('kv', className)}>
      <tbody>
        {rows.map((r, i) =>
          r === null ? null : (
            <tr key={i} data-tip={r[2]}>
              <th>{r[0]}</th>
              <td>{r[1]}</td>
            </tr>
          ),
        )}
      </tbody>
    </table>
  );
}
