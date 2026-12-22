/** The list of the operations. Type to find one. */

import { useState } from 'react';
import { host } from '../api/client';
import { act } from '../state/act';
import { useSnap } from '../state/server';
import { openDialog, ui } from '../state/ui';
import { type Anchor, Popover } from '../ui/Popover';
import { GROUPS } from './kinds';

export function AddMenu({ at, onClose }: { at: Anchor; onClose: () => void }) {
  const snap = useSnap();
  const [find, setFind] = useState('');
  const selected = snap.toolpaths.find((t) => t.id === ui.get().sel);
  const setup = snap.setups.find((s) => s.id === selected?.setup_id) ?? snap.setups[0];
  const words = find.toLowerCase().split(/\s+/).filter(Boolean);
  const groups = GROUPS.map((g) => ({
    ...g,
    kinds: g.kinds.filter((k) => words.every((w) => `${k.label} ${k.does}`.toLowerCase().includes(w))),
  })).filter((g) => g.kinds.length);

  const add = async (kind: string) => {
    onClose();
    if (!setup) return;
    const r = await act<{ id?: number; toolpath_id?: number }>('add_toolpath_via_gui', { args: { operation_type: kind, setup_index: setup.index } });
    if (!r.ok) return;
    const id = r.result?.toolpath_id ?? r.result?.id;
    ui.set({ ws: 'toolpaths', tab: 'geometry', ...(id === undefined ? {} : { sel: id }) });
  };

  const addPair = async () => {
    onClose();
    if (!setup) return;
    const before = snap.toolpaths.map((t) => t.id);
    const r = await act('add_geodesic_body_and_edges', { args: { setup_index: setup.index } });
    const first = r.ok && (await host.state()).toolpaths.find((t) => !before.includes(t.id));
    if (first) ui.set({ ws: 'toolpaths', tab: 'geometry', sel: first.id });
  };

  return (
    <Popover at={at} onClose={onClose} label="Add a toolpath" className="addp">
      <input
        className="tx find1"
        aria-label="Find an operation"
        placeholder="Find an operation"
        value={find}
        onChange={(e) => setFind(e.target.value)}
        onKeyDown={(e) => {
          const only = groups[0]?.kinds[0];
          if (e.key === 'Enter' && only) void add(only.kind);
        }}
      />
      <div className="adds">
        {groups.map((g) => (
          <section key={g.title}>
            <h2>{g.title}</h2>
            <div className="tls">
              {g.kinds.map((k) => (
                <button type="button" className="tile" key={k.kind} data-tip={k.does} onClick={() => void add(k.kind)}>
                  <svg viewBox="0 0 96 54" aria-hidden="true" dangerouslySetInnerHTML={{ __html: k.picture }} />
                  <span>{k.label}</span>
                </button>
              ))}
            </div>
          </section>
        ))}
        {snap.models.some((m) => m.has_mesh) && (
          <button type="button" className="quiet" data-tip="One tool clears the body along the surface, and a second toolpath cuts the edges." onClick={() => void addPair()}>
            Geodesic body and edges
          </button>
        )}
        {snap.tools.length > 1 && snap.models.some((m) => m.has_mesh) && (
          <button
            type="button"
            className="quiet"
            data-tip="A large tool finishes the open areas, and smaller tools finish the rest."
            onClick={() => {
              onClose();
              openDialog({ kind: 'plan' });
            }}
          >
            Finishing plan with several tools
          </button>
        )}
        {groups.length === 0 && <p className="hint">No operation has this name.</p>}
      </div>
    </Popover>
  );
}
