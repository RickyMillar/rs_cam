/** Readiness: the verdict, the checks and the run sheet. The engine makes each verdict. */

import { Fragment, type ReactNode, useState } from 'react';
import type { ExportView, Snapshot, Toolpath } from '../api/types';
import { type Diagnostics, toActOn, useDiagnostics } from '../findings/diagnostics';
import { byKind, FindingList, show } from '../findings/FindingList';
import { clock, plural } from '../lib/format';
import { SIM_WORDS } from '../lib/words';
import { act } from '../state/act';
import { cancelRun, generateAll, simulate } from '../state/project';
import { isBusy, useSnap } from '../state/server';
import { openDialog, say, select, ui } from '../state/ui';
import { Fold, Section, type Tone } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { loadsOf, toolChanges, useExport, useShoes } from './data';

function Check({ tone, label, children, act: go, tip }: { tone: Tone; label: string; children: ReactNode; act?: ReactNode; tip?: string }) {
  return (
    <div className="ck1" data-tip={tip}>
      <span className={`state t-${tone}`}>
        <Icon name={tone === 'mut' ? 'unk' : tone} />
      </span>
      <span className="lb">{label}</span>
      <span className={tone === 'ok' ? 'vl' : `vl t-${tone}`}>{children}</span>
      {go}
    </div>
  );
}

function Link({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button type="button" className="lnk" onClick={onClick}>
      {children}
    </button>
  );
}

function Verdict({ snap, d }: { snap: Snapshot; d: Diagnostics | null }) {
  const rows = toActOn(d);
  const on = snap.toolpaths.filter((t) => t.enabled);
  const failed = on.filter((t) => t.state === 'failed');
  const { plan } = snap.jobs;
  const say = (tone: Tone, head: string, text: string, go: ReactNode) => (
    <div className="hd0">
      <div className={`vd vd-${tone}`}>
        <Icon name={tone === 'mut' ? 'unk' : tone} />
        <div>
          <h1>{head}</h1>
          {text && <p>{text}</p>}
        </div>
        {go}
      </div>
    </div>
  );
  const button = (label: string, run: () => void, quiet = false) => (
    <button type="button" className={quiet ? 'quiet' : 'pri'} onClick={run}>
      {label}
    </button>
  );
  if (isBusy(snap)) return say('busy', 'A run is in progress', plan ? `Step ${plan.done + 1} of ${plan.total}` : '', button('Cancel', cancelRun, true));
  const [bad] = failed;
  if (bad) return say('bad', `${plural(failed.length, 'toolpath')} failed`, bad.reason ?? bad.name, button('Show it', () => open(bad)));
  if (on.some((t) => t.next_action !== 'none')) return say('warn', 'Not all toolpaths are current', '', button('Generate All', generateAll));
  if (snap.sim.status !== 'current') return say('unk', 'The simulation is not current', 'The findings and the collisions need it.', button('Run Simulation', simulate));
  const [first] = byKind(rows);
  if (first) return say('bad', `${rows.length} to act on`, '', button('Show the first', () => first.rows[0] && show(first.rows[0])));
  return say('ok', 'Ready to export', '', button('Export G-code', () => openDialog({ kind: 'export' })));
}

function open(t: Toolpath): void {
  select(t.id);
  ui.set({ ws: 'toolpaths' });
}

/** The holder check is one job for each toolpath. */
function useHolderCheck(snap: Snapshot, d: Diagnostics | null) {
  const [busy, setBusy] = useState(0);
  const of = new Map(d?.per_toolpath.map((r) => [r.toolpath_id, r.collision_count]));
  const current = snap.toolpaths.filter((t) => t.enabled && t.state === 'done');
  const open = current.filter((t) => (of.get(t.id) ?? null) === null);
  const hits = current.reduce((a, t) => a + (of.get(t.id) ?? 0), 0);
  const check = async () => {
    let failed = 0;
    for (const [i, t] of open.entries()) {
      setBusy(open.length - i);
      if (!(await act('collision_check', { toolpath_id: t.id }, true)).ok) failed++;
    }
    setBusy(0);
    if (failed > 0) say(`The engine cannot check the holder of ${plural(failed, 'toolpath')}.`, 'warn');
  };
  return { busy, open: open.length, all: current.length, hits, check };
}

function Checks({ snap, d, view }: { snap: Snapshot; d: Diagnostics | null; view: ExportView | null }) {
  const on = snap.toolpaths.filter((t) => t.enabled);
  const done = on.filter((t) => t.state === 'done' && t.next_action === 'none').length;
  const current = snap.sim.status === 'current';
  const rapid = current ? (d?.rapid_collision_count ?? null) : null;
  const holder = useHolderCheck(snap, d);
  const lines = view?.files.flatMap((f) => f.findings.filter((q) => q.severity !== 'info')) ?? [];
  const errors = lines.some((q) => q.severity === 'error');
  const changes = toolChanges(snap);
  const notes = d?.triage.advisories.items ?? [];
  const word = SIM_WORDS[snap.sim.status];
  return (
    <Section title="Checks">
      <Check
        tone={done === on.length ? 'ok' : 'warn'}
        label="Toolpaths"
        act={done === on.length ? <Link onClick={() => ui.set({ ws: 'toolpaths' })}>Open</Link> : <Link onClick={generateAll}>Generate All</Link>}
      >
        {done} of {on.length} current
      </Check>
      <Check
        tone={word.tone}
        label="Simulation"
        act={current ? <Link onClick={() => ui.set({ ws: 'simulation' })}>Open</Link> : <Link onClick={simulate}>Run Simulation</Link>}
      >
        {current ? 'up to date' : word.word.replace(/^Simulation /, '').toLowerCase()}
      </Check>
      <Check tone={rapid === null ? 'unk' : rapid > 0 ? 'bad' : 'ok'} label="Rapid collisions" tip="The simulation finds the rapid moves that go through the stock.">
        {rapid === null ? 'not checked' : rapid || 'none'}
      </Check>
      <Check
        tone={holder.busy ? 'busy' : holder.hits ? 'bad' : holder.open ? 'unk' : 'ok'}
        label="Holder clearance"
        tip="The holder and the head against the stock."
        act={current && holder.open > 0 && !holder.busy ? <Link onClick={() => void holder.check()}>Check</Link> : undefined}
      >
        {holder.busy ? `${holder.busy} to check` : holder.hits ? plural(holder.hits, 'hit') : holder.open ? `${holder.open} of ${holder.all} not checked` : 'clear'}
      </Check>
      <Check
        tone={!view || view.error ? 'unk' : errors ? 'bad' : lines.length ? 'warn' : 'ok'}
        label="G-code"
        tip={lines[0] ? `Line ${lines[0].line}: ${lines[0].text}` : 'The rules of the controller.'}
      >
        {!view || view.error ? 'no program' : lines.length ? `${plural(lines.length, 'line')} to look at` : 'no finding'}
      </Check>
      <Check
        tone={current ? 'ok' : 'unk'}
        label="Cycle time"
        tip={'The time of the last simulation. A tool change adds the time of the person.'}
      >
        {current ? clock(snap.sim.total_s) : 'not simulated'}
        {changes > 0 && `, ${plural(changes, 'tool change')}`}
      </Check>
      <Fold name="ready/notes" title="Notes" summary={notes.length}>
        {() => <FindingList snap={snap} rows={notes} names prefix="ready-notes" />}
      </Fold>
    </Section>
  );
}

function RunSheet({ snap }: { snap: Snapshot }) {
  const shoes = useShoes(snap);
  const loads = loadsOf(snap);
  return (
    <Section title="Run sheet">
      <table className="rs">
        <tbody>
          {loads.map((l, i) => {
            const tool = snap.tools.find((t) => t.id === l.tool_id);
            const setup = snap.setups.find((s) => s.id === l.setup_id);
            const texts = l.toolpaths.map((t) => shoes.get(t.index)).filter((r) => r !== undefined);
            return (
              <Fragment key={`${l.setup_id}/${l.toolpaths[0]?.id}`}>
                {snap.setups.length > 1 && l.setup_id !== loads[i - 1]?.setup_id && (
                  <tr className="sg">
                    <th colSpan={3}>{setup?.name}</th>
                  </tr>
                )}
                <tr>
                  <td>{i + 1}</td>
                  <td>
                    <b>{tool ? `T${tool.number} ${tool.name}` : 'No tool'}</b>
                    <span>
                      {l.toolpaths.map((t, k) => (
                        <Fragment key={t.id}>
                          {k > 0 && ', '}
                          <Link onClick={() => open(t)}>{t.name}</Link>
                        </Fragment>
                      ))}
                    </span>
                  </td>
                  <td className={texts.some((r) => r.gap_too_low) ? 't-warn' : 'mut'}>{[...new Set(texts.map((r) => r.resolved))].join(', ')}</td>
                </tr>
              </Fragment>
            );
          })}
        </tbody>
      </table>
    </Section>
  );
}

export function ReadyPanel() {
  const snap = useSnap();
  const d = useDiagnostics(snap).data;
  const view = useExport(snap).data;
  const rows = snap.sim.status === 'current' ? toActOn(d) : [];
  return (
    <aside className="insp p" aria-label="Readiness">
      <Verdict snap={snap} d={d} />
      {rows.length > 0 && (
        <Section>
          <FindingList snap={snap} rows={rows} names prefix="ready" />
        </Section>
      )}
      <Checks snap={snap} d={d} view={view} />
      <RunSheet snap={snap} />
    </aside>
  );
}
