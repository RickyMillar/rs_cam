/** The larger charts and the complete tables of an operation. */

import { useState } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { num } from '../lib/format';
import { act } from '../state/act';
import { toolpathOf, useSnap } from '../state/server';
import { closeDialog, useUi } from '../state/ui';
import { LoadDialog } from '../sim/LoadDialog';
import { useTools } from '../tools/tools';
import { Message } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { CutChart, cutText, type Pick } from './CutChart';
import { useProgram } from './emitted';
import { type Rationale, useEnvelope, useMachine, useRationale } from './feeds';
import { LimitTable, useSpeeds } from './Feeds';
import { type Params, useParams } from './params';
import { SpeedChart } from './SpeedChart';

export function LargeDialog({ what }: { what: string }) {
  const snap = useSnap();
  const t = toolpathOf(snap, useUi((s) => s.sel));
  if (!t) return null;
  if (what === 'cells' || what.startsWith('load:')) return <LoadDialog what={what} />;
  if (what === 'cut') return <Cut snap={snap} t={t} />;
  if (what === 'speed') return <SpeedOf snap={snap} t={t} />;
  if (what === 'limits') return <Limits snap={snap} t={t} />;
  return <Vendor snap={snap} t={t} />;
}

function Cut({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const env = useEnvelope(snap, t).data;
  const [pick, setPick] = useState<Pick | null>(null);
  if (!env) return null;
  const point = pick && { ae_mm: pick.ae, ap_mm: pick.ap };
  const use = () => {
    if (!point) return;
    void act('apply_feeds', { toolpath_id: t.id, args: { pick: { point } } }).then((r) => r.ok && closeDialog());
  };
  return (
    <Dialog
      title={`Safe cut of ${t.name}`}
      name="large"
      foot={
        <>
          <span className="mut">{point ? `Picked: ${cutText(point, null).toLowerCase()}` : 'Click in the chart to pick a cut.'}</span>
          <span className="sp" />
          <button type="button" className="pri" disabled={!pick} data-tip="It also writes the speeds for this cut." onClick={use}>
            Use picked cut
          </button>
        </>
      }
    >
      <CutChart env={env} pick={pick} onPick={setPick} height={520} large />
    </Dialog>
  );
}

function SpeedOf({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const p = useParams(t).data;
  return p && <Speed snap={snap} t={t} p={p} />;
}

function Speed({ snap, t, p }: { snap: Snapshot; t: Toolpath; p: Params }) {
  const env = useEnvelope(snap, t).data;
  const advice = useRationale(snap, t).data;
  const machine = useMachine(snap).data;
  const program = useProgram(snap, t.id);
  const tool = useTools(snap).data?.find((q) => q.id === t.tool_id) ?? null;
  const { now, setDraft, write } = useSpeeds(t, p);
  return (
    <Dialog title={`Feed rate and spindle of ${t.name}`} name="large">
      <SpeedChart
        now={now}
        flutes={tool?.flute_count ?? null}
        machine={machine}
        advice={advice}
        rows={env?.limit_rows ?? []}
        program={program}
        lock={p.feeds_lock}
        height={520}
        onDraft={setDraft}
        onCommit={write}
        large
      />
      <p className="hint">Drag the dot to change the speeds.</p>
    </Dialog>
  );
}

function Limits({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const env = useEnvelope(snap, t).data;
  return (
    <Dialog title={`Limits of ${t.name}`} name="large">
      <LimitTable rows={env?.limit_rows ?? []} />
    </Dialog>
  );
}

type Band = NonNullable<NonNullable<Rationale['basis']>['vendor_band']>;

function Vendor({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const read = useRationale(snap, t);
  const band: Band | null = read.data?.basis?.vendor_band ?? null;
  return (
    <Dialog title={`Vendor data for ${t.name}`} name="large">
      {band ? (
        <table className="lt">
          <thead>
            <tr>
              <th>Vendor</th>
              <th>Row</th>
              <th>Chip, least</th>
              <th>Chip, most</th>
              <th>In use</th>
            </tr>
          </thead>
          <tbody>
            {band.members.map((m) => (
              <tr key={m.row}>
                <th>{m.vendor}</th>
                <td>{m.row}</td>
                <td>{m.chip_min_mm === null ? 'not given' : `${num(m.chip_min_mm, 4)} mm`}</td>
                <td>{m.chip_max_mm === null ? 'not given' : `${num(m.chip_max_mm, 4)} mm`}</td>
                <td>{m.row === band.lowest?.row ? 'yes' : ''}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <Message>{read.data ? 'No vendor row agrees with this tool, material and operation.' : (read.error ?? 'The data loads')}</Message>
      )}
    </Dialog>
  );
}
