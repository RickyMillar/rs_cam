/** The tool library of this PC. A tool that you add is a copy in the project. */

import { useState } from 'react';
import { callTool } from '../api/client';
import { fixed, num } from '../lib/format';
import { act } from '../state/act';
import { useRead } from '../state/reads';
import { server } from '../state/server';
import { closeDialog, say, ui } from '../state/ui';
import { Cell, Cells, Message, Segments, Select } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { NumberField, TextField } from '../ui/NumberField';

interface CatalogTool {
  index: number;
  name: string;
  type: string;
  size_label: string;
  diameter_mm: number;
  cutting_length_mm: number | null;
  shank_diameter_mm: number | null;
  flutes: number | null;
}

interface Catalog {
  catalog: string;
  tools: CatalogTool[];
}

export const KINDS = [
  { value: 'end_mill', label: 'Flat end mill' },
  { value: 'ball_nose', label: 'Ball nose' },
  { value: 'bull_nose', label: 'Bull nose' },
  { value: 'v_bit', label: 'V-bit' },
  { value: 'tapered_ball_nose', label: 'Tapered ball nose' },
];
const kindWord = (kind: string) => KINDS.find((k) => k.value === kind)?.label ?? kind;

async function readAll(): Promise<Catalog[]> {
  const { catalogs } = await callTool<{ catalogs: { catalog: string }[] }>('list_tool_library');
  return Promise.all(catalogs.map((c) => callTool<Catalog>('list_tool_catalog', { args: { catalog: c.catalog } })));
}

/** The new tool is the last one of the project. */
function showNewest(): void {
  const newest = server.get().snap?.tools.at(-1);
  if (newest && ui.get().ws === 'setup') ui.set({ item: { kind: 'tool', id: newest.id } });
}

export function LibraryDialog() {
  const [part, setPart] = useState<'library' | 'new'>('library');
  return (
    <Dialog title="Add a tool" name="library">
      <Segments
        label="Where the tool comes from"
        value={part}
        choices={[
          { value: 'library', label: 'From the library' },
          { value: 'new', label: 'New tool' },
        ]}
        onChange={setPart}
      />
      {part === 'library' ? <Library /> : <NewTool />}
    </Dialog>
  );
}

function Library() {
  const read = useRead('library', String(ui.get().dialog?.kind), readAll);
  const [catalog, setCatalog] = useState('');
  const [find, setFind] = useState('');
  const [added, setAdded] = useState<string[]>([]);
  if (!read.data) return <Message icon={read.error ? 'warn' : 'busy'}>{read.error ?? 'The library loads'}</Message>;
  const words = find.toLowerCase().split(/\s+/).filter(Boolean);
  const rows = read.data
    .filter((c) => !catalog || c.catalog === catalog)
    .flatMap((c) => c.tools.map((t) => ({ ...t, catalog: c.catalog })))
    .filter((t) => words.every((w) => `${t.name} ${kindWord(t.type)} ${t.size_label} ${t.catalog}`.toLowerCase().includes(w)));
  const add = async (t: (typeof rows)[number]) => {
    const r = await act('add_tool_from_library', { args: { catalog: t.catalog, index: t.index } });
    if (!r.ok) return;
    setAdded((a) => [...a, `${t.catalog}/${t.index}`]);
    say(`${t.name} is in the project.`);
    showNewest();
  };
  return (
    <>
      <div className="lbar">
        <Select
          label="Catalog"
          value={catalog}
          choices={[{ value: '', label: 'All catalogs' }, ...read.data.map((c) => ({ value: c.catalog, label: c.catalog.replaceAll('_', ' ') }))]}
          onChange={setCatalog}
        />
        <input className="tx" data-first aria-label="Find a tool" placeholder="Find a tool" value={find} onChange={(e) => setFind(e.target.value)} />
        <span className="mut">{rows.length}</span>
      </div>
      <div className="lst tall">
        {rows.map((t) => {
          const id = `${t.catalog}/${t.index}`;
          const facts = [t.size_label, t.flutes && `${t.flutes} fl`, t.cutting_length_mm && `cuts ${num(t.cutting_length_mm, 1)} mm`, t.shank_diameter_mm && `shank ${num(t.shank_diameter_mm, 2)} mm`];
          return (
            <div className="lt1" key={id}>
              <button type="button" className="nos" data-tip={t.name} onDoubleClick={() => void add(t)}>
                <b>{t.name}</b>
                <span>{[kindWord(t.type), ...facts].filter(Boolean).join(', ')}</span>
              </button>
              <button type="button" className="quiet s" aria-label={`Add ${t.name}`} onClick={() => void add(t)}>
                {added.includes(id) ? 'Add again' : 'Add'}
              </button>
            </div>
          );
        })}
        {rows.length === 0 && <p className="hint">{read.data.length ? 'No tool has this name.' : 'This PC has no tool catalog.'}</p>}
      </div>
    </>
  );
}

interface Draft {
  kind: string;
  name: string;
  diameter: number | null;
  /** The size that only this kind has. */
  extra: number | null;
  shaft: number | null;
  flutes: number | null;
  cutting: number | null;
  shank: number | null;
  stickout: number | null;
  centre: 'unknown' | 'yes' | 'no';
  /** The measured centre of a tool that does not cut there. */
  core: number | null;
  blade: number | null;
}

const EXTRA: Record<string, { label: string; unit: string; arg: string; max?: number } | undefined> = {
  bull_nose: { label: 'Corner radius', unit: 'mm', arg: 'corner_radius' },
  v_bit: { label: 'Included angle', unit: '°', arg: 'included_angle', max: 180 },
  tapered_ball_nose: { label: 'Taper, one side', unit: '°', arg: 'taper_half_angle', max: 90 },
};

/** A size that nobody states stays unknown. The engine then warns, and it invents no number. */
function NewTool() {
  const [d, setD] = useState<Draft>({ kind: 'end_mill', name: '', diameter: null, extra: null, shaft: null, flutes: null, cutting: null, shank: null, stickout: null, centre: 'unknown', core: null, blade: null });
  const set = (change: Partial<Draft>) => setD((was) => ({ ...was, ...change }));
  const extra = EXTRA[d.kind];
  const auto = d.diameter === null ? '' : `${kindWord(d.kind)} ${fixed(d.diameter, 2)} mm`;
  const flat = d.kind === 'end_mill' || d.kind === 'bull_nose';
  const ready = d.diameter !== null && (!extra || d.extra !== null) && (!flat || d.centre !== 'no' || (d.core !== null && d.blade !== null));
  const size = (key: 'diameter' | 'extra' | 'shaft' | 'flutes' | 'cutting' | 'shank' | 'stickout' | 'core' | 'blade', label: string, unit: string, more: { integer?: boolean; max?: number; tip?: string; empty?: string } = {}) => (
    <Cell label={label} {...(more.tip ? { tip: more.tip } : {})}>
      <NumberField
        label={label}
        unit={unit}
        value={d[key]}
        empty={more.empty ?? 'Not known'}
        clearable
        min={0}
        openMin
        max={more.max ?? null}
        openMax={more.max !== undefined}
        integer={more.integer ?? false}
        onCommit={(v) => set({ [key]: v })}
      />
    </Cell>
  );
  const add = async () => {
    const args: Record<string, unknown> = { name: d.name || auto, tool_type: d.kind, diameter: d.diameter };
    if (extra) args[extra.arg] = d.extra;
    const more = { shaft_diameter: d.kind === 'tapered_ball_nose' ? d.shaft : null, flute_count: d.flutes, cutting_length: d.cutting, shank_diameter: d.shank, stickout: d.stickout };
    for (const [k, v] of Object.entries(more)) if (v !== null) args[k] = v;
    if (flat && d.centre === 'yes') args.centre_cutting = 'yes';
    if (flat && d.centre === 'no') args.centre_cutting = { no: { centre_core_diameter_mm: d.core, blade_protrusion_mm: d.blade } };
    const r = await act('add_tool', { args });
    if (!r.ok) return;
    closeDialog();
    showNewest();
  };
  return (
    <>
      <Cells one>
        <Cell label="Type">
          <Select label="Type" value={d.kind} choices={KINDS} onChange={(kind) => set({ kind, extra: null })} />
        </Cell>
        <Cell label="Name">
          <TextField label="Name" value={d.name} placeholder={auto || 'Name of the tool'} onCommit={(name) => set({ name })} />
        </Cell>
        {size('diameter', d.kind === 'tapered_ball_nose' ? 'Ball diameter' : 'Diameter', 'mm', { empty: 'Set it' })}
        {extra && size('extra', extra.label, extra.unit, { empty: 'Set it', ...(extra.max ? { max: extra.max } : {}) })}
        {d.kind === 'tapered_ball_nose' && size('shaft', 'Shaft diameter', 'mm', { empty: '6.35' })}
        {size('flutes', 'Flutes', '', { integer: true })}
        {size('cutting', 'Cutting length', 'mm')}
        {size('shank', 'Shank diameter', 'mm')}
        {size('stickout', 'Stick-out', 'mm', { tip: 'From the holder to the tip.' })}
        {flat && (
          <Cell label="Cuts at its centre" tip="An operation that plunges needs this fact.">
            <Select
              label="Cuts at its centre"
              value={d.centre}
              choices={[
                { value: 'unknown', label: 'Not known' },
                { value: 'yes', label: 'Yes' },
                { value: 'no', label: 'No' },
              ]}
              onChange={(centre) => set({ centre: centre as Draft['centre'] })}
            />
          </Cell>
        )}
        {flat && d.centre === 'no' && size('core', 'Centre core diameter', 'mm', { empty: 'Set it' })}
        {flat && d.centre === 'no' && size('blade', 'Blade protrusion', 'mm', { empty: 'Set it' })}
      </Cells>
      <div className="ra pf">
        <span className="sp" />
        <button type="button" className="pri" disabled={!ready} onClick={() => void add()}>
          Add tool
        </button>
      </div>
    </>
  );
}
