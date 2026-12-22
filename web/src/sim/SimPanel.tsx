/** The panel of the Simulation workspace. It follows the playhead, except when a person pins a toolpath. */

import { type ReactNode, useEffect } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { rowsOf, toActOn, useDiagnostics } from '../findings/diagnostics';
import { FindingList, worstTone } from '../findings/FindingList';
import { classes, clock, num, upperFirst } from '../lib/format';
import { ACTION_WORDS, SIM_WORDS } from '../lib/words';
import { generateAll, simulate } from '../state/project';
import { isBusy, placeOf, toolpathOf, useSnap } from '../state/server';
import { openDialog, type SimTab, ui, useUi } from '../state/ui';
import { type LoadReport, useLoadReport } from '../toolpaths/emitted';
import { type LimitRow, useEnvelope } from '../toolpaths/feeds';
import { useTall } from '../toolpaths/Inspector';
import { IconButton, Message, Rows, Section, State, Tabs } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { type Metric, METRICS, useDepthPasses, useLoad, useSlowPlaces } from './data';
import { CellChart, MetricChart, peakText, short } from './LoadCharts';
import { goTo, moveAt, playback, spanAt, usePlay } from './playback';
import { RunSettings } from './RunSettings';

/** The toolpath under the playhead. */
function useAt(): { id: number; move: number; s: number } | null {
  const span = usePlay((s) => spanAt(s.run, moveAt(s.times, s.t)));
  // The numbers change many times each second, so the panel reads them ten times each second at most.
  const tick = usePlay((s) => Math.round(s.t / Math.max(0.1, s.playing ? s.speed / 10 : 0.001)));
  void tick;
  if (!span) return null;
  const { times, t } = playback.get();
  return { id: span.toolpath_id, move: Math.max(0, moveAt(times, t) - span.start_move), s: Math.max(0, t - span.start_s) };
}

export function SimPanel() {
  const snap = useSnap();
  const at = useAt();
  const pin = useUi((s) => s.pin);
  const tab = useUi((s) => s.simTab);
  const id = toolpathOf(snap, pin) ? pin : (at?.id ?? null);
  // The run strip and the other workspaces keep the toolpath that the playhead was in.
  useEffect(() => {
    if (id !== null) ui.set({ sel: id });
  }, [id]);
  const sel = useUi((s) => s.sel);
  const t = toolpathOf(snap, id ?? sel) ?? snap.toolpaths[0] ?? null;
  const diagnostics = useDiagnostics(snap).data;
  if (!t) return null;
  const acts = toActOn(diagnostics);
  const tabs: { value: SimTab; label: ReactNode }[] = [
    { value: 'metrics', label: 'Metrics' },
    { value: 'findings', label: <>Findings{acts.length > 0 && <em className={worstTone(acts) === 'bad' ? undefined : 'w'}>{acts.length}</em>}</> },
    { value: 'navigate', label: 'Navigate' },
    { value: 'run', label: 'Run' },
  ];
  const word = SIM_WORDS[snap.sim.status];
  const missing = toolpathOf(snap, snap.sim.missing_toolpath_id);
  return (
    <aside className="insp p" aria-label="Simulation">
      <div className="hd0">
        <div className="ih">
          <h1>
            <i>{placeOf(snap, t.id)}</i>
            {t.name}
            <IconButton
              icon="pin"
              small
              className="pin"
              label={pin === t.id ? 'Release this toolpath' : 'Pin this toolpath'}
              pressed={pin === t.id}
              tip={pin === t.id ? 'Release it. The panel then follows the playhead.' : 'Pin it. The panel then stays on this toolpath.'}
              onClick={() => ui.set({ pin: pin === t.id ? null : t.id })}
            />
          </h1>
          <button type="button" className={snap.sim.status === 'current' ? 'quiet' : 'pri'} disabled={isBusy(snap)} onClick={simulate}>
            Run Simulation
          </button>
          <p>{toolName(snap, t)}</p>
          <State tone={word.tone} icon={word.icon} tip={missing ? `${missing.name}: ${ACTION_WORDS[missing.next_action]}` : undefined}>
            {word.word}
            {missing ? `: ${missing.name} has no current toolpath` : ''}
          </State>
        </div>
        <Tabs value={tab} tabs={tabs} onChange={(simTab) => ui.set({ simTab })} />
        {pin === t.id && at && at.id !== t.id && (
          <Message icon="pin">
            Pinned. The playhead is in {placeOf(snap, at.id)} {toolpathOf(snap, at.id)?.name}.
          </Message>
        )}
      </div>
      {tab === 'metrics' && <MetricsTab snap={snap} t={t} now={at?.id === t.id ? at.s : null} />}
      {tab === 'findings' && <FindingsTab snap={snap} t={t} />}
      {tab === 'navigate' && <NavigateTab snap={snap} at={at} />}
      {tab === 'run' && <RunTab snap={snap} />}
    </aside>
  );
}

function toolName(snap: Snapshot, t: Toolpath): string {
  const tool = snap.tools.find((q) => q.id === t.tool_id);
  return tool ? `T${tool.number} ${tool.name}` : 'No tool';
}

// ---------- metrics ----------

const lasts = new Map<string, unknown>();

/** The last value that was not empty. An edit takes the numbers away, and the panel keeps them with a mark. */
function useLast<T>(key: string, now: T | null): T | null {
  if (now !== null) lasts.set(key, now);
  return now ?? ((lasts.get(key) as T | undefined) ?? null);
}

type Peaks = [string, string][];

function MetricsTab({ snap, t, now }: { snap: Snapshot; t: Toolpath; now: number | null }) {
  const read = useLoad(snap, t.id).data;
  const own = `${snap.project.path}/${t.id}`;
  const load = { data: useLast(`${own}/load`, read) };
  const reading = useLoadReport(snap);
  const fresh = reading.data && !reading.old ? reading.data : null;
  const peaks = useLast<Peaks>(`${own}/peaks`, peaksOf(fresh, t.id));
  const report = useLast(`${own}/report`, fresh && hasNumbers(fresh, t.id) ? fresh : null);
  const env = useEnvelope(snap, t).data;
  const tall = useTall();
  const overTime = useUi((s) => s.overTime);
  const program = report?.emitted_feeds.find((e) => e.toolpath_id === t.id);
  const current = snap.sim.status === 'current';
  if (!current && !load.data && !peaks) {
    return (
      <section>
        <Message icon="unk">{SIM_WHY[snap.sim.status] ?? 'The simulation is out of date, and it holds no load for this toolpath.'}</Message>
        <GenerateFirst snap={snap} />
      </section>
    );
  }
  const flip = (m: Metric) => ui.set({ overTime: overTime.includes(m) ? overTime.filter((k) => k !== m) : [...overTime, m] });
  return (
    <>
      {!current && (
        <section>
          <Message tone="warn">These numbers are out of date. They are from the last simulation.</Message>
          <GenerateFirst snap={snap} />
        </section>
      )}
      <Section title="Load of the cut">
        {program && (
          <Message tone={program.warning ? 'warn' : undefined} tip={program.warning ?? undefined}>
            Program {program.line.replaceAll(' · ', ', ')}
          </Message>
        )}
        {load.data ? (
          <div className="mets">
            {METRICS.map((m) => {
              const meta = load.data?.meta.metrics[m.key];
              const over = meta?.verdict === 'exceeds';
              const time = overTime.includes(m.key);
              return (
                <div className="met" key={m.key}>
                  <div className="mh" data-tip={`${m.does}\n${m.high}\n${m.act}`}>
                    <b>{m.name}</b>
                    {meta?.verdict && <Icon name={over ? 'bad' : meta.verdict === 'within' ? 'ok' : 'unk'} className={over ? 't-bad' : meta.verdict === 'within' ? 't-ok' : ''} />}
                    <span className="sp" />
                    <IconButton icon={time ? 'bars' : 'wave'} small label="Change the chart" tip={time ? 'Show the share of the time' : 'Show the load over the time'} onClick={() => flip(m.key)} />
                    <IconButton icon="big" small label="Larger chart" onClick={() => openDialog({ kind: 'large', what: `load:${m.key}` })} />
                  </div>
                  <p className="pk">{peakText(meta ?? null, m.scale, m.unit)}</p>
                  {load.data && <MetricChart load={load.data} metric={m.key} overTime={time} height={tall ? 74 : 62} now={now} onMove={(move) => goTo(t.id, move)} />}
                </div>
              );
            })}
          </div>
        ) : peaks ? (
          <Rows rows={peaks} />
        ) : reading.loading ? (
          <Message icon="busy">The numbers load</Message>
        ) : (
          <Message>The simulation has no load for this toolpath</Message>
        )}
      </Section>
      {load.data && (
        <Section title="Width and depth of the cut" extra={<IconButton icon="big" small label="Larger chart" onClick={() => openDialog({ kind: 'large', what: 'cells' })} />}>
          <CellChart load={load.data} env={env} height={tall ? 226 : 190} onMove={(move) => goTo(t.id, move)} />
          <div className="keys">
            <span>
              <i className="k-t" />
              Cut time
            </span>
            <span>
              <i className="k-n" />
              Stated cut
            </span>
            <span>
              <i className="k-q" />
              Planned cut
            </span>
            {load.data.meta.over_budget.length > 0 && (
              <span data-tip="The force of these cuts is above the force budget of the machine.">
                <i className="k-o" />
                Over the budget
              </span>
            )}
          </div>
        </Section>
      )}
      <GroupTable report={report} id={t.id} />
    </>
  );
}

const SIM_WHY: Partial<Record<Snapshot['sim']['status'], string>> = {
  no_run: 'No simulation yet. A simulation measures the load of each cut.',
  not_generated: 'Not all toolpaths are current. Generate them, then the simulation can measure each cut.',
  released: 'The engine released the last simulation to save memory.',
  running: 'The simulation runs.',
};

/** `Run Simulation` is in the head of the panel. It is not enough when a toolpath has no result. */
function GenerateFirst({ snap }: { snap: Snapshot }) {
  if (snap.sim.status !== 'not_generated') return null;
  return (
    <button type="button" className="quiet s runnow" disabled={isBusy(snap)} onClick={generateAll}>
      Generate All
    </button>
  );
}

interface LoadRow {
  cut_force?: { peak_n?: number; budget_n?: number };
  power?: { peak_kw?: number; available_kw?: number };
  deflection?: { peak_mm?: number; bounds?: { exceeds_mm: number } };
  chipload?: { approach_to_max?: { observed_mm_per_tooth: number; bounds: { max_mm_per_tooth: number | null } } | null };
}

function rowsIn(report: LoadReport, id: number): GroupRow[] {
  return (report.limit_rows as unknown as { toolpath_id: number; rows: GroupRow[] }[]).find((r) => r.toolpath_id === id)?.rows ?? [];
}

function hasNumbers(report: LoadReport, id: number): boolean {
  return rowsIn(report, id).some((r) => r.check.value !== null && r.subject.group);
}

/** The peaks of the report. The panel shows them where the host has no curve for the toolpath. */
function peaksOf(report: LoadReport | null, id: number): Peaks | null {
  const row = report?.load_report?.per_toolpath.find((r) => r.toolpath_id === id) as LoadRow | undefined;
  if (!row) return null;
  const chip = row.chipload?.approach_to_max;
  const all: [string, number | undefined, number | null | undefined, string, number][] = [
    ['Chipload, peak', chip?.observed_mm_per_tooth, chip?.bounds.max_mm_per_tooth, 'mm', 1],
    ['Tool deflection, peak', row.deflection?.peak_mm, row.deflection?.bounds?.exceeds_mm, 'µm', 1000],
    ['Spindle power, peak', row.power?.peak_kw, row.power?.available_kw, 'kW', 1],
    ['Cut force, peak', row.cut_force?.peak_n, row.cut_force?.budget_n, 'N', 1],
  ];
  const rows = all.flatMap(([name, peak, limit, unit, k]): Peaks => (typeof peak === 'number' ? [[name, `${short(peak * k)}${limit ? ` of ${short(limit * k)}` : ''} ${unit}`]] : []));
  return rows.length ? rows : null;
}

const GROUPS = ['body', 'entry', 'cleanup', 'link', 'drill'];
const LIMITS: Record<string, string> = {
  chip_max: 'Chip maximum',
  chip_min: 'Chip minimum',
  power: 'Spindle power',
  spindle_power: 'Spindle power',
  deflection: 'Tool deflection',
  force_budget: 'Force budget',
  vendor_depth: 'Vendor depth',
  vendor_axial: 'Vendor DOC',
  vendor_depth_table: 'Depth table',
  rubbing_floor: 'Rubbing',
};

type GroupRow = LimitRow & { subject: { group?: string } };

function GroupTable({ report, id }: { report: LoadReport | null; id: number }) {
  const rows = report ? rowsIn(report, id) : [];
  const names = [...new Set(rows.map((r) => r.check.limit))];
  const groups = GROUPS.filter((g) => rows.some((r) => r.subject.group === g && r.check.value !== null));
  if (!names.length || !groups.length) return null;
  return (
    <Section title="Limits for each group of cuts">
      <table className="lt">
        <thead>
          <tr>
            <th>% of the limit</th>
            {groups.map((g) => (
              <th key={g}>{g}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {names.map((name) => (
            <tr key={name}>
              <th>{LIMITS[name] ?? upperFirst(name.replaceAll('_', ' '))}</th>
              {groups.map((g) => (
                <GroupCell key={g} row={rows.find((r) => r.check.limit === name && r.subject.group === g)} />
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </Section>
  );
}

function GroupCell({ row }: { row: GroupRow | undefined }) {
  const value = row?.check.value ?? null;
  const bound = row?.check.bound ?? null;
  const share = value !== null && bound ? (value / bound) * 100 : null;
  const bad = row?.tone === 'exceeds';
  const advice = row?.tone === 'exceeds_advisory';
  return (
    <td className={classes(bad && 't-bad', advice && 't-warn')} data-tip={row?.detail}>
      {bad ? <Icon name="bad" /> : advice ? <Icon name="warn" /> : null}
      {share === null ? '–' : num(share, share < 10 ? 1 : 0)}
    </td>
  );
}

// ---------- findings ----------

function FindingsTab({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const read = useDiagnostics(snap);
  const slow = useSlowPlaces(snap).data;
  const d = read.data;
  const acts = rowsOf(toActOn(d), t.id);
  const notes = rowsOf(d?.triage.advisories.items ?? [], t.id);
  const whole = [...toActOn(d), ...(d?.triage.advisories.items ?? [])].filter((r) => r.diagnostic.scope.kind !== 'toolpath');
  const places = slow?.hotspots.filter((h) => h.toolpath_id === t.id) ?? [];
  const most = Math.max(...places.map((h) => h.wasted_runtime_s), 1);
  const old = snap.sim.status === 'out_of_date';
  return (
    <>
      <Section title="To act on">
        <FindingList snap={snap} rows={acts} prefix="act" />
        {d && acts.length === 0 && (
          <Message tone={old || !snap.sim.key ? undefined : 'ok'}>{!snap.sim.key ? 'Not simulated' : old ? 'Nothing in the last simulation. It is out of date.' : 'Nothing to act on'}</Message>
        )}
        {read.error && <Message tone="bad">{read.error}</Message>}
      </Section>
      {notes.length > 0 && (
        <Section title="Notes">
          <FindingList snap={snap} rows={notes} prefix="note" />
        </Section>
      )}
      {whole.length > 0 && (
        <Section title="Whole project">
          <FindingList snap={snap} rows={whole} prefix="project" />
        </Section>
      )}
      {places.length > 0 && (
        <Section title="Slow places" extra={<span className="mut">time without a cut</span>}>
          <ol className="slw">
            {places.map((h) => (
              <li key={h.move_start}>
                <button type="button" data-tip={`Moves ${h.move_start} to ${h.move_end}\n${num(h.total_runtime_s, 1)} s in total\nClick to go there.`} onClick={() => goTo(t.id, h.move_start)}>
                  <i style={{ width: `${Math.max(1.5, (h.wasted_runtime_s / most) * 100)}%` }} />
                  <b>{num(h.wasted_runtime_s, 1)} s</b>
                  <span>move {h.move_start}</span>
                  <span>{h.representative_position?.map((v) => num(v, 1)).join(', ')}</span>
                </button>
              </li>
            ))}
          </ol>
          {slow && <p className="hint">The project has {slow.hotspots_total_matching} slow places. The list holds the {slow.hotspots.length} largest of them.</p>}
        </Section>
      )}
    </>
  );
}

// ---------- navigate ----------

function NavigateTab({ snap, at }: { snap: Snapshot; at: { id: number; move: number; s: number } | null }) {
  const passes = useDepthPasses(snap).data?.span_summaries ?? [];
  const run = usePlay((s) => s.run);
  const span = run?.spans.find((s) => s.toolpath_id === at?.id);
  const t = toolpathOf(snap, at?.id ?? null);
  if (!at || !span || !t) {
    return (
      <section>
        <Message>No simulation yet</Message>
      </section>
    );
  }
  const own = passes.filter((p) => p.toolpath_id === at.id);
  const pass = own.find((p) => at.move >= p.start_move && at.move <= p.end_move);
  const { frame } = playback.get();
  const tool = frame?.meta['tool'] as { x: number; y: number; z: number } | null | undefined;
  return (
    <>
      <Section title="Now playing">
        <Rows
          rows={[
            ['Toolpath', `${placeOf(snap, t.id)} ${t.name}`],
            ['Move', `${at.move} of ${span.end_move - span.start_move}`],
            ['Time in the toolpath', `${clock(at.s)} of ${clock(span.end_s - span.start_s)}`],
            tool ? ['Tool at', `${num(tool.x, 1)}, ${num(tool.y, 1)}, ${num(tool.z, 1)} mm`, 'From the corner of the stock'] : null,
          ]}
        />
        <button type="button" className="lnk" onClick={() => goTo(t.id, 0)}>
          Go to the start of the toolpath
        </button>
      </Section>
      {pass && (
        <Section title="Pass">
          <Rows
            rows={[
              ['Name', pass.label || 'Pass'],
              ['Moves', `${pass.start_move} to ${pass.end_move}`],
              ['Cut time', clock(pass.cutting_runtime_s)],
              ['Engagement, mean', `${num(pass.average_engagement * 100, 0)} %`],
              ['Removal rate, mean', `${num((pass.average_mrr_mm3_s * 60) / 1000, 2)} cm³/min`],
              pass.per_sample_peak_chipload_mm_per_tooth === null ? null : ['Chipload, peak', `${num(pass.per_sample_peak_chipload_mm_per_tooth, 4)} mm`],
              ['Depth, peak', `${num(pass.peak_axial_doc_mm, 2)} mm`],
            ]}
          />
        </Section>
      )}
      {own.length > 1 && (
        <Section title="All passes">
          <ol className="slw">
            {own.map((p) => (
              <li key={p.span_id}>
                <button type="button" className={p === pass ? 'on' : undefined} onClick={() => goTo(t.id, p.start_move)}>
                  <b>{clock(p.cutting_runtime_s)}</b>
                  <span>{p.label}</span>
                  <span>{num(p.peak_axial_doc_mm, 2)} mm deep</span>
                </button>
              </li>
            ))}
          </ol>
        </Section>
      )}
    </>
  );
}

// ---------- run ----------

function RunTab({ snap }: { snap: Snapshot }) {
  const run = usePlay((s) => s.run);
  const d = useDiagnostics(snap).data;
  const trace = useSlowPlaces(snap).data;
  const ids = new Set(run?.spans.map((s) => s.toolpath_id) ?? []);
  const own = d?.per_toolpath.filter((r) => ids.has(r.toolpath_id)) ?? [];
  const sum = (key: 'cutting_distance_mm' | 'rapid_distance_mm') => own.reduce((a, r) => a + (r[key] ?? 0), 0);
  const tools = run?.spans.map((s) => toolpathOf(snap, s.toolpath_id)?.tool_id) ?? [];
  const parts = trace?.summary?.runtime_by_intent;
  return (
    <>
      {run && (
        <Section title="Program">
          <Rows
            className="big"
            rows={[
              ['Time on the machine', clock(run.total_s)],
              ['Moves', `${run.total_moves}`],
              ['Toolpaths', `${run.spans.length} of ${snap.toolpaths.length}`],
              ['Tool changes', `${tools.filter((q, i) => i > 0 && q !== tools[i - 1]).length}`],
              own.length ? ['Cut distance', `${num(sum('cutting_distance_mm') / 1000, 1)} m`] : null,
              own.length ? ['Rapid distance', `${num(sum('rapid_distance_mm') / 1000, 1)} m`] : null,
            ]}
          />
        </Section>
      )}
      {parts && (
        <Section title="Where the time goes">
          <Rows
            rows={Object.entries(parts)
              .filter(([k, v]) => k !== 'total_s' && v > 0)
              .map(([k, v]) => [upperFirst(k.replace(/_s$/, '')), `${clock(v)}, ${num((v / (parts['total_s'] || 1)) * 100, 0)} %`])}
          />
        </Section>
      )}
      <RunSettings snap={snap} />
    </>
  );
}
