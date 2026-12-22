/** The items of the model with a tick for each selected one. */

import { useState } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { classes, human, num, plural } from '../lib/format';
import { errorText } from '../state/act';
import { say } from '../state/ui';
import { IconButton, Message } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { type Anchor, anchorOf, Menu } from '../ui/Popover';
import { editSelection, type ItemKey, type Offer, offersOf, type Target, useSelectionStatus } from './selection';

const SHOWN = 200;

function measureOf(key: ItemKey): string {
  if (key.kind === 'circle') return `Ø ${num(key.measure, 2)} mm`;
  if (key.kind === 'path') return `${num(key.measure, 1)} mm long`;
  if (key.kind === 'point') return '';
  return `${num(key.measure ** 2, 0)} mm²`;
}

export function SelectionList({ snap, t, target }: { snap: Snapshot; t: Toolpath; target: Target }) {
  const read = useSelectionStatus(snap, t, target);
  const [menu, setMenu] = useState<{ at: Anchor; offers: Offer[] } | null>(null);
  const status = read.data;
  if (!status) return read.error ? <Message>{read.error}</Message> : null;
  const items = status.item_states;
  const chosen = items.filter((i) => i.state !== 'not_selected');
  const free = items.filter((i) => i.state === 'not_selected');
  const counts = Object.entries(status.counts).map(([kind, n]) => plural(n, kind));
  const openOffers = async (e: Element, key: ItemKey) => {
    const at = anchorOf(e);
    try {
      setMenu({ at, offers: await offersOf(t, target, key) });
    } catch (error) {
      say(errorText(error), 'warn');
    }
  };
  return (
    <div className="sel">
      <div className="lr1">
        <span>{counts.length ? counts.join(', ') : 'Nothing is selected'}</span>
        <button type="button" className="lnk" disabled={!free.length} onClick={() => void editSelection(t, target, { add_picks: free.map((i) => i.key) })}>
          All
        </button>
        <button type="button" className="lnk" disabled={!chosen.length} onClick={() => void editSelection(t, target, { remove_picks: chosen.map((i) => i.key) })}>
          None
        </button>
      </div>
      <div className="sell" role="group" aria-label="Items of the model">
        {items.slice(0, SHOWN).map((i, n) => {
          const on = i.state !== 'not_selected';
          return (
            <div className="selr" key={n}>
              <button
                type="button"
                role="checkbox"
                aria-checked={on}
                className={classes('selb', on && 'on')}
                data-tip={on && i.state !== 'cut' ? human(i.state) : undefined}
                onClick={() => void editSelection(t, target, on ? { remove_pick: i.key } : { add_pick: i.key })}
              >
                <i className="tick">{on && <Icon name="check" />}</i>
                <span>{human(i.key.kind)}</span>
                <span className="mut">{i.key.layer ?? ''}</span>
                <span className="mut end">{measureOf(i.key)}</span>
              </button>
              <IconButton icon="dots" small label="Select items like this" onClick={() => void openOffers(document.activeElement ?? document.body, i.key)} />
            </div>
          );
        })}
        {items.length > SHOWN && <p className="hint">{items.length - SHOWN} more items are not in this list.</p>}
        {items.length === 0 && <p className="hint">The model has no item that this operation can use.</p>}
      </div>
      {status.refusal && <Message tone="warn">{status.refusal}</Message>}
      {status.lost.length > 0 && <Message tone="warn">{plural(status.lost.length, 'selected item')} not found in the model</Message>}
      {menu && (
        <Menu
          at={menu.at}
          label="Select items like this"
          items={menu.offers.map((o) => ({ label: `${o.label} (${o.count})`, run: () => void editSelection(t, target, o.edit) }))}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}
