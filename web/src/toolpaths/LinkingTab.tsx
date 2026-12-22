import type { Toolpath } from '../api/types';
import { act } from '../state/act';
import { Cell, Fold, Message, Section, Switch } from '../ui/controls';
import { type Detail, type DressupField } from './detail';
import { EntryDrawing, LeadDrawing } from './EntryDrawing';
import { defsAt, ParamCells, tipOf } from './fields';
import { DressupControl } from './DressupControl';
import type { OperationSchema, Params, ParamValue } from './params';
import type { ToolData } from '../tools/tools';
import { labelOf } from './vocab';

/** The groups of the page. A field that no group names shows in `Advanced`. */
const GROUPS = [
  { title: 'Entry', names: ['entry_style', 'ramp_angle', 'helix_radius', 'helix_pitch', 'entry_clearance_mm'] },
  { title: 'Lead-in and lead-out', owner: 'lead_in_out', names: ['lead_radius', 'lead_in_feed_rate', 'lead_out_feed_rate'] },
  { title: 'Links', owner: 'link_moves', names: ['link_max_distance', 'link_feed_rate', 'optimize_rapid_order'] },
  { title: 'Path quality', names: ['arc_fitting', 'arc_tolerance', 'segment_merge', 'segment_merge_tolerance', 'dogbone', 'dogbone_angle'] },
] as const;

export function LinkingTab({ t, p, schema, detail, tool, tall }: { t: Toolpath; p: Params; schema: OperationSchema; detail: Detail | null; tool: ToolData | null; tall: boolean }) {
  const entry = defsAt(schema, p, 'entry');
  const links = defsAt(schema, p, 'links');
  const fields = detail?.dressups ?? [];
  const get = (name: string) => fields.find((f) => f.name === name);
  const named = new Set<string>(GROUPS.flatMap((g) => [...g.names, ...('owner' in g ? [g.owner] : [])]));
  const rest = fields.filter((f) => !named.has(f.name));
  const entryStyle = text(get('entry_style')?.value);
  const on = (f: DressupField) =>
    entryUses(f.name, entryStyle) && (!f.owner || get(f.owner)?.value === true || typeof get(f.owner)?.value === 'string');
  const v = (name: string) => p.operation.params[name];
  const height = tall ? 180 : 150;
  const drop = p.heights.feed_z !== null && p.heights.top_z !== null ? p.heights.feed_z - p.heights.top_z : 0;
  return (
    <>
      {entry.length > 0 && (
        <Section title="Entry of this operation">
          {tool && <EntryDrawing style={text(v('entry_style'))} angle={number(v('ramp_angle_deg'))} radius={typeof v('helix_radius_factor') === 'number' ? (v('helix_radius_factor') as number) * tool.diameter : null} pitch={number(v('helix_pitch'))} drop={drop} height={height} />}
          <ParamCells t={t} p={p} defs={entry} />
        </Section>
      )}
      {links.length > 0 && (
        <Section title="Links of this operation">
          <ParamCells t={t} p={p} defs={links} />
        </Section>
      )}
      {!detail && (
        <section className="late">
          <Message icon="busy">The values load</Message>
        </section>
      )}
      {GROUPS.map((g) => {
        const own = g.names.map(get).filter((f) => f !== undefined).filter(on);
        const owner = 'owner' in g ? get(g.owner) : undefined;
        if (!own.length && !owner) return null;
        return (
          <Section
            key={g.title}
            title={g.title}
            extra={owner && <Switch label={g.title} on={owner.value === true} onChange={(value) => void setDressup(t, owner.name, value)} />}
          >
            {g.title === 'Entry' && tool && (
              <EntryDrawing style={text(get('entry_style')?.value)} angle={number(get('ramp_angle')?.value)} radius={number(get('helix_radius')?.value)} pitch={number(get('helix_pitch')?.value)} drop={drop} height={height} />
            )}
            {owner?.name === 'lead_in_out' && owner.value === true && <LeadDrawing radius={number(get('lead_radius')?.value) ?? 0} />}
            {(!owner || owner.value === true) && <DressupCells t={t} fields={own} />}
          </Section>
        );
      })}
      {rest.length > 0 && (
        <section className="fds">
          <Fold name="dressups" title="Advanced" summary={rest.slice(0, 2).map((f) => labelOf(f.name).toLowerCase()).join(', ')}>
            {() => <DressupCells t={t} fields={rest.filter(on)} />}
          </Fold>
        </section>
      )}
    </>
  );
}

/** A ramp has an angle, and a helix has a radius and a pitch. */
function entryUses(name: string, style: string): boolean {
  if (name === 'ramp_angle') return style === 'ramp';
  if (name === 'helix_radius' || name === 'helix_pitch') return style === 'helix';
  return name !== 'entry_clearance_mm' || style !== 'none';
}

const text = (v: ParamValue | undefined) => (typeof v === 'string' ? v : 'none');
const number = (v: ParamValue | undefined) => (typeof v === 'number' ? v : null);

export function setDressup(t: Toolpath, key: string, value: ParamValue) {
  return act('set_dressup_field', { toolpath_id: t.id, args: { key, value } });
}

function DressupCells({ t, fields }: { t: Toolpath; fields: readonly DressupField[] }) {
  return (
    <div className="cells one1">
      {fields.map((f) => (
        <Cell key={f.name} label={labelOf(f.name)} tip={tipOf(f)}>
          <DressupControl field={f} onChange={(v) => void setDressup(t, f.name, v)} />
        </Cell>
      ))}
    </div>
  );
}
