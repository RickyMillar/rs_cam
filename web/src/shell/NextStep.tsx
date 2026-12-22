/** An empty project shows one next step. */

import { useState } from 'react';
import { AddMenu } from '../toolpaths/AddMenu';
import { useSnap } from '../state/server';
import { openDialog, ui, useUi } from '../state/ui';
import { type Anchor, anchorOf } from '../ui/Popover';

const TITLES = { setup: 'New project', toolpaths: 'No toolpaths yet', simulation: 'Nothing to simulate yet', readiness: 'Nothing to export yet' };

export function NextStep() {
  const snap = useSnap();
  const ws = useUi((s) => s.ws);
  const [at, setAt] = useState<Anchor | null>(null);
  const empty = snap.models.length === 0;
  const tools = snap.tools.length === 0;
  const [act, text] = empty
    ? ['Import a model', 'Start with the model that you want to cut.']
    : tools
      ? ['Choose a tool', 'Take one from the library, or make one.']
      : ['Add a toolpath', 'Choose what the tool does first.'];
  const go = (e: Element) => {
    if (empty) return openDialog({ kind: 'import' });
    if (tools) return ui.set({ ws: 'setup', dialog: { kind: 'library' } });
    setAt(anchorOf(e));
  };
  return (
    <aside className="insp p">
      <div className="nx">
        <h1>{TITLES[ws]}</h1>
        <p>{text}</p>
        <button type="button" className="pri" onClick={(e) => go(e.currentTarget)}>
          {act}
        </button>
        {empty && (
          <p className="mut">
            You can also{' '}
            <button type="button" className="lnk" onClick={() => openDialog({ kind: 'open' })}>
              open a project
            </button>
            .
          </p>
        )}
      </div>
      {at && <AddMenu at={at} onClose={() => setAt(null)} />}
    </aside>
  );
}
