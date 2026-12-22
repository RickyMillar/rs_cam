/** The machines of this PC. A machine that you use is a copy in the project. */

import { useState } from 'react';
import { callTool, getJson } from '../api/client';
import { num } from '../lib/format';
import { act } from '../state/act';
import { edit } from '../state/edits';
import { forget, useRead } from '../state/reads';
import { closeDialog, say, ui } from '../state/ui';
import { Message, Segments } from '../ui/controls';
import { Dialog } from '../ui/Dialog';

interface Library {
  machines: { name: string; profile_name: string; max_feed_mm_min: number; kinematics: { acceleration_xyz_mm_s2: number[]; junction_deviation_mm: number } | null }[];
}

const PARTS = [
  { value: 'library', label: 'Library' },
  { value: 'built-in', label: 'Built-in' },
  { value: 'settings', label: 'From $$' },
] as const;

export function MachinesDialog() {
  const [part, setPart] = useState<(typeof PARTS)[number]['value']>('library');
  return (
    <Dialog title="Change the machine" name="library">
      <Segments label="Where the machine comes from" value={part} choices={PARTS} onChange={setPart} />
      {part === 'library' && <Saved />}
      {part === 'built-in' && <BuiltIn />}
      {part === 'settings' && <Settings />}
    </Dialog>
  );
}

function Saved() {
  const read = useRead('machines', String(ui.get().dialog?.kind), () => callTool<Library>('list_machine_library'));
  const [name, setName] = useState('');
  if (!read.data) return <Message icon={read.error ? 'warn' : 'busy'}>{read.error ?? 'The library loads'}</Message>;
  const { machines } = read.data;
  const there = machines.some((m) => m.name === name.trim());
  const use = async (file: string) => {
    if ((await act('load_machine_from_library', { args: { name: file } })).ok) closeDialog();
  };
  const save = async () => {
    if (!(await edit({ edit: 'save_machine', name })).ok) return;
    forget('machines');
    say(`${name.trim()} is in the library.`);
    setName('');
  };
  return (
    <>
      <div className="lst tall">
        {machines.map((m) => (
          <div className="lt1" key={m.name}>
            <button type="button" className="nos" data-tip={m.profile_name} onDoubleClick={() => void use(m.name)}>
              <b>{m.name.replaceAll('_', ' ')}</b>
              <span>
                {[`${num(m.max_feed_mm_min, 0)} mm/min`, m.kinematics && `${m.kinematics.acceleration_xyz_mm_s2.map((a) => num(a, 0)).join(', ')} mm/s²`].filter(Boolean).join(', ')}
              </span>
            </button>
            <button type="button" className="quiet s" onClick={() => void use(m.name)}>
              Use
            </button>
          </div>
        ))}
        {machines.length === 0 && <p className="hint">This PC has no saved machine.</p>}
      </div>
      <div className="ra pf">
        <input className="tx" aria-label="Name in the library" placeholder="Save the machine of this project as" value={name} onChange={(e) => setName(e.target.value)} />
        <button type="button" className={there ? 'dgr' : 'quiet'} disabled={!name.trim()} onClick={() => void save()}>
          {there ? 'Replace' : 'Save'}
        </button>
      </div>
    </>
  );
}

function BuiltIn() {
  const read = useRead('machine-presets', '1', () => getJson<string[]>('/api/machine-presets'));
  if (!read.data) return <Message icon={read.error ? 'warn' : 'busy'}>{read.error ?? 'The list loads'}</Message>;
  const use = async (name: string) => {
    if ((await edit({ edit: 'machine_preset', name })).ok) closeDialog();
  };
  return (
    <div className="lst tall">
      {read.data.map((name) => (
        <div className="lt1" key={name}>
          <button type="button" className="nos" onDoubleClick={() => void use(name)}>
            <b>{name}</b>
          </button>
          <button type="button" className="quiet s" onClick={() => void use(name)}>
            Use
          </button>
        </div>
      ))}
    </div>
  );
}

function Settings() {
  const [dump, setDump] = useState('');
  const read = async () => {
    if ((await act('import_machine_settings', { args: { dump } })).ok) closeDialog();
  };
  return (
    <>
      <p className="hint">Send $$ to the controller and paste the answer. It sets the feed, the acceleration and the junction deviation.</p>
      <textarea className="tx dump" aria-label="Answer of the controller" placeholder="$0=5.0" value={dump} onChange={(e) => setDump(e.target.value)} />
      <div className="ra pf">
        <span className="sp" />
        <button type="button" className="pri" disabled={!dump.includes('=')} onClick={() => void read()}>
          Use these values
        </button>
      </div>
    </>
  );
}
