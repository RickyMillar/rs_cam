import { useState } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { num } from '../lib/format';
import { act } from '../state/act';
import { placeOf, runOrder } from '../state/server';
import { Cell, Cells, Fold, Message, Section, Select, Switch } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import { defsAt, ParamCells } from './fields';
import type { Boundary, OperationSchema, Params, RestAnalysis } from './params';
import { SelectionList } from './SelectionList';

export function GeometryTab({ snap, t, p, schema }: { snap: Snapshot; t: Toolpath; p: Params; schema: OperationSchema }) {
  const selects = 'selection' in p.operation.params;
  const model = snap.models.find((m) => m.id === t.model_id);
  const defs = defsAt(schema, p, 'geometry');
  return (
    <>
      <Section title="Input">
        <Cells one>
          <Cell label="Model">
            <Select
              label="Model"
              value={`${t.model_id}`}
              choices={[...(model ? [] : [{ value: `${t.model_id}`, label: 'No model' }]), ...snap.models.map((m) => ({ value: `${m.id}`, label: m.name }))]}
              onChange={(id) => void act('set_toolpath_model', { toolpath_id: t.id, args: { model_id: Number(id) } })}
            />
          </Cell>
        </Cells>
        {defs.length > 0 && <ParamCells t={t} p={p} defs={defs} />}
        {model?.error && <Message tone="bad">{model.error}</Message>}
        {model?.has_mesh && !selects && <Reach t={t} />}
      </Section>
      {selects && (
        <Section title="Items to cut">
          <SelectionList snap={snap} t={t} target="op" />
        </Section>
      )}
      <BoundarySection snap={snap} t={t} boundary={p.boundary} />
      <section className="fds">
        <Fold name="rest" title="Rest regions it gives" summary={p.rest_analysis.enabled ? 'on' : 'off'}>
          {() => <RestSection t={t} rest={p.rest_analysis} />}
        </Fold>
      </section>
    </>
  );
}

const SOURCES: Record<string, string> = {
  stock: 'Stock',
  model_silhouette: 'Outline of the model',
  selection: 'Selected shapes',
  derived_rest_regions: 'Rest regions of another toolpath',
  planned_tier_regions: 'Regions of the finishing plan',
};

function sourceOf(b: Boundary): string {
  return typeof b.source === 'string' ? b.source : (Object.keys(b.source)[0] ?? 'stock');
}

function BoundarySection({ snap, t, boundary }: { snap: Snapshot; t: Toolpath; boundary: Boundary }) {
  const source = sourceOf(boundary);
  const inner = typeof boundary.source === 'object' ? (boundary.source[source] as { source_toolpath_id?: number; holes?: boolean; selection?: unknown }) : null;
  const others = runOrder(snap).filter((q) => q.id !== t.id);
  const write = (change: Record<string, unknown>) =>
    void act('set_boundary_config', {
      toolpath_id: t.id,
      args: {
        enabled: boundary.enabled,
        source,
        containment: boundary.containment,
        offset: boundary.offset,
        ...(inner?.source_toolpath_id === undefined ? {} : { source_toolpath_id: inner.source_toolpath_id }),
        ...(source === 'selection' ? { selection: inner?.selection, holes: inner?.holes ?? false } : {}),
        ...change,
      },
    });
  const choose = (next: string) => {
    if (next === 'selection') return write({ source: next, selection: { rules: [], picks: [] }, holes: false, source_toolpath_id: undefined });
    if (next === 'derived_rest_regions') return write({ source: next, source_toolpath_id: others[0]?.id, selection: undefined, holes: undefined });
    write({ source: next, source_toolpath_id: undefined, selection: undefined, holes: undefined });
  };
  // The plan writes its own regions, so a person cannot choose that source here.
  const names = Object.keys(SOURCES).filter((k) => k === source || (k !== 'planned_tier_regions' && (k !== 'derived_rest_regions' || others.length > 0)));
  return (
    <Section title="Boundary" extra={<Switch label="Boundary" on={boundary.enabled} onChange={(enabled) => write({ enabled })} />}>
      {boundary.enabled && (
        <>
          <Cells one>
            <Cell label="Source">
              <Select label="Boundary source" value={source} choices={names.map((k) => ({ value: k, label: SOURCES[k] ?? k }))} onChange={choose} />
            </Cell>
            {source === 'derived_rest_regions' && (
              <Cell label="Regions of">
                <Select
                  label="Toolpath that gives the regions"
                  value={`${inner?.source_toolpath_id ?? ''}`}
                  choices={others.map((q) => ({ value: `${q.id}`, label: `${placeOf(snap, q.id)} ${q.name}` }))}
                  onChange={(id) => write({ source_toolpath_id: Number(id) })}
                />
              </Cell>
            )}
            {source === 'selection' && (
              <Cell label="Cut inside the holes" tip="Cuts inside the holes of the shapes and stays off the shapes.">
                <Switch label="Cut inside the holes" on={inner?.holes ?? false} onChange={(holes) => write({ holes })} />
              </Cell>
            )}
            <Cell label="Tool position">
              <Select
                label="Tool position at the boundary"
                value={boundary.containment}
                choices={[
                  { value: 'center', label: 'Centre on the line' },
                  { value: 'inside', label: 'Tool inside' },
                  { value: 'outside', label: 'Tool past the line' },
                ]}
                onChange={(containment) => write({ containment })}
              />
            </Cell>
            <Cell label="Offset" tip="A positive value makes the area larger.">
              <NumberField name="boundary_offset" label="Boundary offset" unit="mm" step={0.1} value={boundary.offset} onCommit={(v) => v !== null && write({ offset: v })} />
            </Cell>
          </Cells>
          {source === 'selection' && <SelectionList snap={snap} t={t} target="boundary" />}
        </>
      )}
    </Section>
  );
}

function RestSection({ t, rest }: { t: Toolpath; rest: RestAnalysis }) {
  const write = (change: Partial<RestAnalysis>) => void act('set_rest_analysis_config', { toolpath_id: t.id, args: { enabled: rest.enabled, ...change } });
  const field = (key: 'cell_mm' | 'min_valley_depth' | 'region_margin_mm', label: string, tip: string) => (
    <Cell label={label} tip={tip}>
      <NumberField label={label} unit="mm" step={0.05} min={0} value={rest[key]} onCommit={(v) => v !== null && write({ [key]: v })} />
    </Cell>
  );
  return (
    <Cells one>
      <Cell label="Find the rest material" tip="After the toolpath, the engine finds the regions where material stays. Another toolpath can use them as its boundary.">
        <Switch label="Find the rest material" on={rest.enabled} onChange={(enabled) => write({ enabled })} />
      </Cell>
      {rest.enabled && (
        <>
          {field('min_valley_depth', 'Smallest rest depth', 'Material counts as rest when it stands more than this above the surface.')}
          {field('region_margin_mm', 'Margin around a region', 'Each region grows by this distance.')}
          {field('cell_mm', 'Grid cell', 'A smaller cell finds finer regions and takes more time.')}
        </>
      )}
    </Cells>
  );
}

interface ReachAnswer {
  unreachable_pct_of_measured_area: number;
  unresolved_pct_of_measured_area: number;
  max_gap_mm: number;
  tolerance_mm: number;
  grid_note: string;
  is_measured: boolean;
}

/** How much of the surface the tool can touch. The engine measures it only when a person asks. */
function Reach({ t }: { t: Toolpath }) {
  const key = `${t.id}/${t.revision}`;
  const [answer, setAnswer] = useState<{ key: string; text: string; tip: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const measure = async () => {
    setBusy(true);
    const r = await act<ReachAnswer>('reach_map', { toolpath_id: t.id });
    setBusy(false);
    if (!r.ok) return;
    const a = r.result;
    setAnswer({
      key,
      text: a.is_measured ? `Cannot reach ${num(a.unreachable_pct_of_measured_area, 1)} %` : 'Not measured',
      tip: `${a.grid_note.replaceAll(' · ', '\n')}\nLargest gap: ${num(a.max_gap_mm, 2)} mm`,
    });
  };
  const now = answer?.key === key ? answer : null;
  return (
    <Cell label="Reach of the tool" tip={now?.tip ?? 'Measures the part of the surface that this tool can touch.'}>
      <span>{now?.text ?? 'Not measured'}</span>
      <button type="button" className="lnk" disabled={busy} onClick={() => void measure()}>
        {busy ? 'Works' : 'Measure'}
      </button>
    </Cell>
  );
}
