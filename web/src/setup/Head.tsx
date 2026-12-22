/** The head of the Setup inspector. */

import type { ReactNode } from 'react';
import { ui } from '../state/ui';
import { TextField } from '../ui/NumberField';

export function Head(props: { name: string; tag?: ReactNode; sub: ReactNode; onRename?: ((name: string) => void) | undefined; right?: ReactNode; state?: ReactNode }) {
  return (
    <div className="hd0">
      <div className="ih">
        <h1>
          {props.tag && <i>{props.tag}</i>}
          {props.onRename ? <TextField className="nm" label="Name" value={props.name} onCommit={(v) => v && props.onRename?.(v)} /> : <span className="nm0">{props.name}</span>}
        </h1>
        {props.right ?? <span />}
        <p>{props.sub}</p>
        {props.state}
      </div>
    </div>
  );
}

export function BackTo({ setup }: { setup: number }) {
  return (
    <button type="button" className="quiet" onClick={() => ui.set({ item: { kind: 'setup', id: setup } })}>
      Back to the setup
    </button>
  );
}

/** One line at the end of a panel that does an act. */
export function ActRow(props: { icon: ReactNode; label: string; note?: string | undefined; disabled?: boolean; tip?: string | undefined; onClick: () => void }) {
  return (
    <button type="button" className="fh" disabled={props.disabled} data-tip={props.tip} onClick={props.onClick}>
      {props.icon}
      <b>{props.label}</b>
      <span>{props.note}</span>
    </button>
  );
}
