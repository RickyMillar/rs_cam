/** The finishing plan: a large tool finishes the open areas, and each smaller tool finishes what is left. */

import { useState } from 'react';
import { postJson } from '../api/client';
import type { Snapshot } from '../api/types';
import { num, plural } from '../lib/format';
import { act, attempt } from '../state/act';
import { useSnap } from '../state/server';
import { closeDialog, ui } from '../state/ui';
import { Cell, Cells, Fold, Message, Rows, Select, Switch } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { NumberField } from '../ui/NumberField';

interface Tier {
  tool: number;
  strategy: string;
  /** The person chooses the feeds of each tool. The page fills in nothing. */
  feeds: '' | 'suggest' | 'set';
  feed: number | null;
  rpm: number | null;
}

interface Dials {
  coarseness: number;
  overlap_mm: number;
  cusp_height_mm: number;
  tolerance_mm: number;
  cell_mm: number;
  coarse_skips_fine_islands: boolean;
  monotone_cell_decomposition: boolean;
}

interface Preview {
  plan: {
    ladder: { tier: number; tool_id: number; tool_name: string; map_cells: number }[];
    map: { cell_mm: number; unassigned_cells: number };
    per_tier: { tier: number; tool_id: number; islands: number; owned_area_mm2: number; machining_area_mm2: number; cap: { dropped: number } }[];
    band_advisories: unknown[];
  };
  svg: string | null;
}

const STRATEGIES = [
  { value: 'unified_finish', label: 'By slope' },
  { value: 'scallop', label: 'Rings' },
  { value: 'iso_scallop', label: 'Even rings' },
];
const START: Dials = {
  coarseness: 1,
  overlap_mm: 2,
  cusp_height_mm: 0.03,
  tolerance_mm: 0.05,
  cell_mm: 0.4,
  coarse_skips_fine_islands: false,
  monotone_cell_decomposition: true,
};

/** The tool sorts the plan from large to small. The arrays of the call have this order too. */
function ladder(snap: Snapshot, tiers: readonly Tier[], order: readonly number[]): Tier[] {
  const place = (t: Tier) => {
    const at = order.indexOf(t.tool);
    return at < 0 ? order.length - (snap.tools.find((q) => q.id === t.tool)?.diameter ?? 0) / 1000 : at;
  };
  return [...tiers].sort((a, b) => place(a) - place(b));
}

export function PlanDialog() {
  const snap = useSnap();
  const solids = snap.models.filter((m) => m.has_mesh);
  const selected = snap.toolpaths.find((t) => t.id === ui.get().sel);
  const [setup, setSetup] = useState(() => snap.setups.find((s) => s.id === selected?.setup_id)?.id ?? snap.setups[0]?.id ?? 0);
  const [model, setModel] = useState(solids[0]?.id ?? -1);
  const [tiers, setTiers] = useState<Tier[]>([]);
  const [dials, setDials] = useState(START);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [busy, setBusy] = useState<'' | 'preview' | 'plan'>('');
  const [error, setError] = useState('');
  const index = snap.setups.find((s) => s.id === setup)?.index ?? 0;

  const stale = (run: () => void) => {
    run();
    setPreview(null);
    setError('');
  };
  const dial = (change: Partial<Dials>) => stale(() => setDials((d) => ({ ...d, ...change })));
  const toggle = (tool: number) =>
    stale(() => setTiers((all) => (all.some((t) => t.tool === tool) ? all.filter((t) => t.tool !== tool) : [...all, { tool, strategy: 'unified_finish', feeds: '', feed: null, rpm: null }])));
  const change = (tool: number, to: Partial<Tier>) => setTiers((all) => all.map((t) => (t.tool === tool ? { ...t, ...to } : t)));
  const spec = { setup_index: index, model_id: model, tool_ids: tiers.map((t) => t.tool), ...dials };

  const look = async () => {
    setBusy('preview');
    setError('');
    const r = await attempt(() => postJson<Preview>('/api/finish-plan', spec), true);
    setBusy('');
    if (r.ok) setPreview(r.result);
    else setError(r.error);
  };
  const complete = tiers.every((t) => t.feeds === 'suggest' || (t.feeds === 'set' && t.feed !== null && t.rpm !== null));
  const make = async () => {
    if (!preview) return;
    setBusy('plan');
    setError('');
    const rows = ladder(snap, tiers, preview.plan.ladder.map((l) => l.tool_id));
    const args = {
      ...spec,
      tier_strategies: rows.map((t) => t.strategy),
      tier_feeds: rows.map((t) => (t.feeds === 'set' ? { set: { feed_rate_mm_min: t.feed, spindle_rpm: t.rpm } } : 'suggest')),
    };
    const r = await act('plan_multitool_finishing', { args }, true);
    setBusy('');
    if (!r.ok) return setError(r.error);
    closeDialog();
    ui.set({ ws: 'toolpaths' });
  };

  if (solids.length === 0) {
    return (
      <Dialog title="Finishing plan">
        <Message>The project has no 3D model.</Message>
      </Dialog>
    );
  }
  return (
    <Dialog
      title="Finishing plan"
      name="large"
      foot={
        <>
          {preview && !complete && <span className="mut">Choose the feeds of each tool.</span>}
          <span className="sp" />
          <button type="button" className={preview ? 'quiet' : 'pri'} disabled={tiers.length < 2 || busy !== ''} onClick={() => void look()}>
            {busy === 'preview' ? 'The engine measures the regions' : 'Preview'}
          </button>
          <button type="button" className={preview ? 'pri' : 'quiet'} disabled={!preview || !complete || busy !== ''} onClick={() => void make()}>
            {busy === 'plan' ? 'The engine adds them' : `Add ${plural(tiers.length, 'toolpath')}`}
          </button>
        </>
      }
    >
      <div className="plan2">
        <div>
          <Cells one>
            <Cell label="Setup">
              <Select label="Setup" value={String(setup)} choices={snap.setups.map((s) => ({ value: String(s.id), label: s.name }))} onChange={(v) => stale(() => setSetup(Number(v)))} />
            </Cell>
            <Cell label="Model">
              <Select label="Model" value={String(model)} choices={solids.map((m) => ({ value: String(m.id), label: m.name }))} onChange={(v) => stale(() => setModel(Number(v)))} />
            </Cell>
          </Cells>
          <h2>Tools</h2>
          <div className="lst tall">
            {snap.tools.map((tool) => {
              const t = tiers.find((q) => q.tool === tool.id);
              return (
                <div key={tool.id} className="tier">
                  <Switch label={`Use T${tool.number} ${tool.name}`} text={`T${tool.number} ${tool.name}`} on={!!t} onChange={() => toggle(tool.id)} />
                  {t && (
                    <div className="tr2">
                      <Select label="Path" value={t.strategy} choices={STRATEGIES} onChange={(strategy) => change(t.tool, { strategy })} />
                      <Select
                        label="Feeds"
                        value={t.feeds}
                        choices={[
                          { value: '', label: 'Choose the feeds' },
                          { value: 'suggest', label: 'Suggested feeds' },
                          { value: 'set', label: 'Own feeds' },
                        ]}
                        onChange={(v) => change(t.tool, { feeds: v as Tier['feeds'] })}
                      />
                      {t.feeds === 'set' && (
                        <>
                          <NumberField label="Feed" unit="mm/min" step={10} value={t.feed} empty="Feed" min={0} openMin onCommit={(feed) => change(t.tool, { feed })} />
                          <NumberField label="Spindle" unit="RPM" integer step={100} value={t.rpm} empty="RPM" min={0} openMin onCommit={(rpm) => change(t.tool, { rpm })} />
                        </>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
          <Cells one>
            <Cell label="Region size" tip="Less than 1 gives many small regions. More than 1 gives a few large ones.">
              <NumberField label="Region size" unit="×" step={0.1} value={dials.coarseness} min={0.25} max={4} onCommit={(v) => v !== null && dial({ coarseness: v })} />
            </Cell>
            <Cell label="Overlap" tip="The smaller tool cuts this far into the area of the larger one.">
              <NumberField label="Overlap" unit="mm" value={dials.overlap_mm} min={0} onCommit={(v) => v !== null && dial({ overlap_mm: v })} />
            </Cell>
            <Cell label="Cusp height" tip="The ridge between two passes. All tools have the same one.">
              <NumberField label="Cusp height" unit="mm" step={0.005} value={dials.cusp_height_mm} min={0} openMin onCommit={(v) => v !== null && dial({ cusp_height_mm: v })} />
            </Cell>
          </Cells>
          <Fold name="plan/more" title="More">
            {() => (
              <Cells one>
                <Cell label="Left material" tip="A smaller tool cuts where a larger one leaves more than this.">
                  <NumberField label="Left material" unit="mm" step={0.01} value={dials.tolerance_mm} min={0} openMin onCommit={(v) => v !== null && dial({ tolerance_mm: v })} />
                </Cell>
                <Cell label="Map cell" tip="A smaller cell takes much more time.">
                  <NumberField label="Map cell" unit="mm" step={0.05} value={dials.cell_mm} min={0.3} max={2} onCommit={(v) => v !== null && dial({ cell_mm: v })} />
                </Cell>
                <Cell label="First tool skips the small regions">
                  <Switch label="First tool skips the small regions" on={dials.coarse_skips_fine_islands} onChange={(on) => dial({ coarse_skips_fine_islands: on })} />
                </Cell>
                <Cell label="Split flat areas to save travel">
                  <Switch label="Split flat areas to save travel" on={dials.monotone_cell_decomposition} onChange={(on) => dial({ monotone_cell_decomposition: on })} />
                </Cell>
              </Cells>
            )}
          </Fold>
        </div>
        <div className="pmap">
          {error && <Message tone="bad">{error}</Message>}
          {preview ? (
            <>
              {preview.svg && <img alt="Regions of the finishing plan, from above" src={`data:image/svg+xml;utf8,${encodeURIComponent(preview.svg)}`} />}
              <Rows
                rows={preview.plan.ladder.map((l) => {
                  const own = preview.plan.per_tier.find((p) => p.tier === l.tier);
                  return [l.tool_name, own ? (own.islands ? `${plural(own.islands, 'region')}, ${num(own.machining_area_mm2 / 100, 1)} cm²` : 'nothing to cut') : 'the full surface'] as const;
                })}
              />
            </>
          ) : (
            !error && <p className="hint">{busy === 'preview' ? 'The engine measures the regions.' : tiers.length < 2 ? 'Switch on two tools or more.' : 'The preview shows the region of each tool.'}</p>
          )}
        </div>
      </div>
    </Dialog>
  );
}
