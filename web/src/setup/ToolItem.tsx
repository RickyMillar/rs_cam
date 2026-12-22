/** One tool of the project. A drag on a dimension of the drawing or on a value writes it. */

import type { Snapshot, Tool } from '../api/types';
import { num, plural } from '../lib/format';
import { act } from '../state/act';
import { edit } from '../state/edits';
import { KINDS } from '../shell/LibraryDialog';
import { openDialog, ui } from '../state/ui';
import { useTools } from '../tools/tools';
import { Cell, Cells, Message, Section, Segments, Select } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { NumberField } from '../ui/NumberField';
import { useToolFields } from './data';
import { CentreCutting } from './CentreCutting';
import { ActRow, Head } from './Head';
import { ToolDrawing } from './ToolDrawing';

interface Field {
  /** The name in the read. */
  key: string;
  /** The name that the tool `set_tool_param` takes. */
  param: string;
  label: string;
  unit: string;
  step: number;
  tip?: string;
  only?: string[];
  integer?: boolean;
  /** Zero is allowed. */
  zero?: boolean;
  /** An empty value means not known. */
  clears?: boolean;
}

const FIELDS: Field[] = [
  { key: 'diameter', param: 'diameter', label: 'Diameter', unit: 'mm', step: 0.05 },
  { key: 'cutting_length', param: 'cutting_length', label: 'Cutting length', unit: 'mm', step: 0.5 },
  { key: 'flute_count', param: 'flute_count', label: 'Flutes', unit: '', step: 1, integer: true },
  { key: 'corner_radius_mm', param: 'corner_radius_mm', label: 'Corner radius', unit: 'mm', step: 0.1, only: ['end_mill'], zero: true },
  { key: 'corner_radius', param: 'corner_radius', label: 'Corner radius', unit: 'mm', step: 0.1, only: ['bull_nose'], zero: true },
  { key: 'included_angle_deg', param: 'included_angle', label: 'Included angle', unit: '°', step: 1, only: ['v_bit'] },
  { key: 'v_tip_diameter', param: 'v_tip_diameter', label: 'Tip diameter', unit: 'mm', step: 0.05, only: ['v_bit'], zero: true, clears: true, tip: 'Zero for a sharp point. A V-bit operation needs this fact.' },
  { key: 'taper_half_angle_deg', param: 'taper_half_angle', label: 'Taper half angle', unit: '°', step: 0.1, only: ['tapered_ball_nose'] },
  { key: 'shaft_diameter', param: 'shaft_diameter', label: 'Shaft diameter', unit: 'mm', step: 0.1, only: ['tapered_ball_nose'] },
  { key: 'shank_diameter', param: 'shank_diameter', label: 'Shank diameter', unit: 'mm', step: 0.05 },
  { key: 'stickout', param: 'stickout', label: 'Stickout', unit: 'mm', step: 0.5, tip: 'From the holder to the tip.' },
  { key: 'helix_deg', param: 'helix_deg', label: 'Helix', unit: '°', step: 1, zero: true },
];

const DIRECTIONS = [
  { value: 'up_cut', label: 'Up' },
  { value: 'down_cut', label: 'Down' },
  { value: 'compression', label: 'Compression' },
  { value: 'straight', label: 'Straight' },
];

export function ToolItem({ snap, tool }: { snap: Snapshot; tool: Tool }) {
  const at = snap.tools.findIndex((t) => t.id === tool.id);
  const base = useTools(snap).data?.find((t) => t.id === tool.id);
  const more = useToolFields(snap, tool.id).data;
  const all: Record<string, unknown> = { ...base, ...more };
  const users = snap.toolpaths.filter((t) => t.tool_id === tool.id);
  const write = (param: string, value: unknown) => void act('set_tool_param', { args: { index: at, param, value } });
  const value = (key: string) => (typeof all[key] === 'number' ? all[key] : null);
  const shown = FIELDS.filter((f) => (!f.only || f.only.includes(tool.kind)) && f.key in all);
  return (
    <>
      <Head name={tool.name} tag={`T${tool.number}`} onRename={(name) => void edit({ edit: 'tool', id: tool.id, name })} sub={`${tool.kind_label}, ${String(all['size_label'] ?? `Ø${num(tool.diameter, 3)} mm`)}`} />
      <Section title="Size">
        {base ? (
          <>
            <div className="dg">
              <ToolDrawing tool={base} known={value('cutting_length') !== null} stickout={value('stickout')} shank={value('shank_diameter')} />
            </div>
            <Cells>
              {shown.map((f) => (
                <Cell key={f.param} label={f.label} {...(f.tip ? { tip: f.tip } : {})}>
                  <NumberField label={f.label} unit={f.unit} step={f.step} min={0} openMin={!f.zero} integer={f.integer ?? false} empty="Not known" clearable={f.clears ?? false} value={value(f.key)} onCommit={(v) => write(f.param, v)} />
                </Cell>
              ))}
            </Cells>
            {more && (tool.kind === 'end_mill' || tool.kind === 'bull_nose') && <CentreCutting fact={more['centre_cutting']} write={(v) => write('centre_cutting', v)} />}
            <Cells one>
              <Cell label="Type" tip="A new type keeps the sizes that it can use.">
                <Select label="Type" value={tool.kind} choices={KINDS} onChange={(tool_type) => void edit({ edit: 'tool', id: tool.id, tool_type })} />
              </Cell>
              <Cell label="Number" tip="The tool number in the G-code.">
                <NumberField label="Tool number" step={1} min={0} integer value={tool.number} onCommit={(number) => number !== null && void edit({ edit: 'tool', id: tool.id, number })} />
              </Cell>
              <Cell label="Cut direction" tip="The way that the flutes move the chips.">
                <Select label="Cut direction" value={String(all['cut_direction'] ?? '')} choices={DIRECTIONS} onChange={(v) => write('cut_direction', v)} />
              </Cell>
              {'tool_material' in all && (
                <Cell label="Material">
                  <Segments
                    label="Tool material"
                    value={String(all['tool_material'])}
                    choices={[
                      { value: 'carbide', label: 'Carbide' },
                      { value: 'hss', label: 'HSS' },
                    ]}
                    onChange={(v) => write('tool_material', v)}
                  />
                </Cell>
              )}
              <Cell label="Show sizes in" tip="It changes the text only.">
                <Segments
                  label="Show sizes in"
                  value={String(all['size_units'] ?? '')}
                  choices={[
                    { value: 'metric', label: 'mm' },
                    { value: 'imperial', label: 'inches' },
                  ]}
                  onChange={(v) => write('size_units', v)}
                />
              </Cell>
            </Cells>
          </>
        ) : (
          <Message icon="busy">The tool loads</Message>
        )}
      </Section>
      <Section title="Used by">
        {users.length === 0 && <p className="mut em">No toolpath</p>}
        {users.map((t) => (
          <button type="button" key={t.id} className="fh" onClick={() => ui.set({ ws: 'toolpaths', sel: t.id })}>
            <Icon name="right" />
            <b>{t.name}</b>
            <span>{snap.setups.find((s) => s.id === t.setup_id)?.name}</span>
          </button>
        ))}
      </Section>
      <section className="fds">
        <ActRow icon={<Icon name="plus" />} label="Duplicate tool" onClick={() => void edit({ edit: 'duplicate_tool', id: tool.id })} />
        <ActRow
          icon={<Icon name="x" />}
          label="Delete tool"
          onClick={() => {
            const run = () => void act('remove_tool', { args: { index: at } }).then((r) => r.ok && ui.set({ item: { kind: 'stock' } }));
            if (!users.length) return run();
            openDialog({ kind: 'ask', title: `Delete ${tool.name}?`, text: `${plural(users.length, 'toolpath')} ${users.length === 1 ? 'uses' : 'use'} it. Ctrl Z puts it back.`, accept: 'Delete tool', run });
          }}
        />
      </section>
    </>
  );
}
