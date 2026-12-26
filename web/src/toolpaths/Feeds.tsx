/** The speeds of an operation: the chart, the values, the recommendation and each limit. */

import { type ReactNode, useState } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { num, plural, upperFirst } from '../lib/format';
import { act } from '../state/act';
import { openDialog } from '../state/ui';
import { Fold, IconButton, Message, Rows, Section, Segments } from '../ui/controls';
import { Icon } from '../ui/Icon';
import type { ToolData } from '../tools/tools';
import { type Emitted, type Envelope, type LimitRow, type MachineInfo, type Rationale, useMachine } from './feeds';
import { ParamCell } from './fields';
import type { ParamDef, Params } from './params';
import { SpeedChart, type Speeds } from './SpeedChart';

interface Props {
  snap: Snapshot;
  t: Toolpath;
  p: Params;
  defs: readonly ParamDef[];
  tool: ToolData | null;
  env: Envelope | null;
  advice: Rationale | null;
  program: Emitted | null;
  tall: boolean;
}

const numeric = (p: Params, name: string) => {
  const v = p.operation.params[name];
  return typeof v === 'number' ? v : null;
};

export function speedsOf(p: Params): Speeds {
  return { feed: numeric(p, 'feed_rate'), rpm: numeric(p, 'spindle_rpm') };
}

/** The speeds of an operation, with the draft of a drag in the chart. */
export function useSpeeds(t: Toolpath, p: Params) {
  const [draft, setDraft] = useState<Speeds | null>(null);
  const write = (param: string, value: number) => {
    void act('set_toolpath_param', { toolpath_id: t.id, args: { param, value } }).then(() => setDraft(null));
  };
  return { now: draft ?? speedsOf(p), setDraft, write };
}

export function FeedsSection({ snap, t, p, defs, tool, env, advice, program, tall }: Props) {
  const machine = useMachine(snap).data;
  const { now, setDraft, write } = useSpeeds(t, p);
  const flutes = tool?.flute_count ?? null;
  const rows = env?.limit_rows ?? [];
  const over = rows.filter((r) => r.subject.kind !== 'planned' && r.tone === 'exceeds');
  const rec = advice?.basis?.rpm ?? null;
  const same = rec !== null && now.feed === rec.feed_mm_min && now.rpm === rec.value;
  const chip = now.feed !== null && now.rpm !== null && flutes ? now.feed / now.rpm / flutes : null;
  return (
    <>
      <Section
        title="Feed rate and spindle"
        extra={
          <>
            <IconButton icon="big" small label="Larger chart" onClick={() => openDialog({ kind: 'large', what: 'speed' })} />
            {rec && (
              <button
                type="button"
                className="quiet s"
                disabled={same}
                data-tip={`${num(rec.value)} RPM, feed rate ${num(rec.feed_mm_min)}, plunge rate ${num(rec.plunge_mm_min)}${rec.ramp_feed_mm_min ? `, ramp rate ${num(rec.ramp_feed_mm_min)}` : ''} mm/min\nThe cut stays.`}
                onClick={() => void act('apply_feeds', { toolpath_id: t.id })}
              >
                {same ? 'Matches the suggestion' : 'Use suggested'}
              </button>
            )}
          </>
        }
      >
        <SpeedChart
          now={now}
          flutes={flutes}
          machine={machine}
          advice={advice}
          rows={rows}
          program={program}
          lock={p.feeds_lock}
          height={tall ? 196 : 170}
          onDraft={setDraft}
          onCommit={write}
        />
        <div className="cells spc">
          {defs.map((d) => (
            <ParamCell key={d.name} t={t} def={d} value={p.operation.params[d.name]} />
          ))}
          {chip !== null && (
            <div className="cell" data-tip={`Feed rate / (spindle × ${plural(flutes ?? 0, 'edge')})\nThe engine keeps the ${p.feeds_lock} when you edit another speed.`}>
              <span className="lb">Chipload</span>
              <span className="ro">{num(chip, 4)} mm</span>
            </div>
          )}
        </div>
        {over.length > 0 && (
          <Message tone="warn" tip={over.map((r) => r.face.replaceAll(' · ', ': ')).join('\n')}>
            {upperFirst(over[0]?.face.replaceAll(' · ', ', ') ?? '')}
            {over.length > 1 ? `, and ${over.length - 1} more` : ''}
          </Message>
        )}
        <Message tone={program?.warning ? 'warn' : undefined} tip={program?.warning ?? 'The feed rates in the program, after the feed optimisation.'}>
          {program ? `Program ${program.line.replaceAll(' · ', ', ')}` : 'Program: no toolpath yet'}
        </Message>
      </Section>
      <section className="fds">
        <Fold name="advice" title="Recommendation" summary={advice?.basis?.headline ?? 'none'}>
          {() => <Advice snap={snap} t={t} advice={advice} machine={machine} />}
        </Fold>
        <Fold name="limits" title={plural(rows.length, 'limit')} summary={<OverCount rows={rows} />}>
          {() => <LimitTable rows={rows.filter((r) => r.subject.kind !== 'planned' && r.tone.startsWith('exceeds'))} all={rows.length} />}
        </Fold>
        <button type="button" className="fh" onClick={() => openDialog({ kind: 'large', what: 'vendor' })}>
          <Icon name="right" />
          <b>Vendor data</b>
          <span>opens a table</span>
        </button>
      </section>
    </>
  );
}

function OverCount({ rows }: { rows: readonly LimitRow[] }) {
  const n = rows.filter((r) => r.tone === 'exceeds').length;
  return <span className={n ? 't-warn' : undefined}>{n} over</span>;
}

const TONES: Record<LimitRow['tone'], { icon: 'ok' | 'bad' | 'warn' | 'unk'; css: string }> = {
  within: { icon: 'ok', css: '' },
  exceeds: { icon: 'bad', css: 't-bad' },
  exceeds_advisory: { icon: 'warn', css: 't-warn' },
  no_number: { icon: 'unk', css: '' },
  not_applicable: { icon: 'unk', css: '' },
};

export function LimitTable({ rows, all }: { rows: readonly LimitRow[]; all?: number }) {
  return (
    <>
      <table className="kv lr">
        <tbody>
          {rows.map((r, i) => {
            const [cut, ...rest] = r.face.split(' · ');
            const { icon, css } = TONES[r.tone];
            const { value, bound, unit } = r.check;
            return (
              <tr key={i} className={css} data-tip={r.detail}>
                <th>
                  <Icon name={icon} />
                  {cut}
                </th>
                <td>{rest.join(', ')}</td>
                <td>{value === null || bound === null ? '' : `${num(value)} / ${num(bound)} ${unit}`}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {rows.length === 0 && <p className="hint">No limit is exceeded.</p>}
      {all !== undefined && (
        <button type="button" className="lnk" onClick={() => openDialog({ kind: 'large', what: 'limits' })}>
          All {all} limits
        </button>
      )}
    </>
  );
}

function Advice({ snap, t, advice, machine }: { snap: Snapshot; t: Toolpath; advice: Rationale | null; machine: MachineInfo | null }) {
  const b = advice?.basis;
  if (!b) return <p className="hint">The engine has no recommendation for this operation.</p>;
  const rows: ([ReactNode, ReactNode, string?] | null)[] = [
    b.rpm && ['Spindle', `${num(b.rpm.value)} RPM`],
    b.rpm && ['Feed rate', `${num(b.rpm.feed_mm_min)} mm/min`],
    b.rpm && ['Plunge rate', `${num(b.rpm.plunge_mm_min)} mm/min`, b.plunge?.source?.headline],
    b.ramp?.value_mm_min ? ['Ramp rate', `${num(b.ramp.value_mm_min)} mm/min`, b.ramp.headline] : null,
    b.rpm && ['Chipload', `${num(b.rpm.chip_load_mm, 4)} mm/tooth`],
    b.rpm?.radial_lift ? ['Feed lift, thin chip', `${num(b.rpm.radial_lift, 2)}×`] : null,
    b.shipped_power && ['Power, worst cut', `${num(b.shipped_power.required_kw)} of ${num(b.shipped_power.available_kw)} kW`, `Case: ${b.shipped_power.case}, at ${num(b.shipped_power.feed_mm_min)} mm/min`],
    machine?.rigidity.force_budget_n ? ['Force budget', `${num(machine.rigidity.force_budget_n, 1)} N`, machine.rigidity.basis] : null,
    ['Source', b.headline, b.detail],
  ];
  const notes = [...(b.entry ?? []), ...(b.force_line ? [b.force_line] : []), ...(advice.rationale?.entries ?? [])];
  return (
    <>
      <Rows rows={rows} />
      {notes.map((n) => (
        <p className="hint" key={n.headline} data-tip={n.detail.length < 400 ? n.detail : undefined}>
          {n.headline}
        </p>
      ))}
      <Policy snap={snap} t={t} />
    </>
  );
}

/** The spindle policy of the whole project. The host has no read for the policy now, so each button is an act. */
function Policy({ snap }: { snap: Snapshot; t: Toolpath }) {
  const value = snap.project.spindle_strategy ?? null;
  if (value === null) return null;
  return (
    <Rows
      rows={[
        [
          'Spindle policy',
          <Segments
            key="policy"
            label="Spindle policy of the project"
            value={value}
            choices={[
              { value: 'match_chart', label: 'Match chart', tip: 'Uses the RPM of the vendor chart, at or below the RPM ceiling of the project.' },
              { value: 'constant_chip', label: 'Constant chip', tip: 'Holds the chip and raises the RPM to the first limit.' },
            ]}
            onChange={(strategy) => void act('set_spindle_strategy', { args: { strategy, rpm_ceiling: snap.project.rpm_ceiling ?? null } })}
          />,
          'It is a setting of the project. It changes each recommendation.',
        ],
      ]}
    />
  );
}
