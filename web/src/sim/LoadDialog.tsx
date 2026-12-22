/** The larger charts of the Simulation workspace. */

import { closeDialog, useUi } from '../state/ui';
import { toolpathOf, useSnap } from '../state/server';
import { useEnvelope } from '../toolpaths/feeds';
import type { Snapshot, Toolpath } from '../api/types';
import { Message } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { type Metric, METRICS, useLoad } from './data';
import { CellChart, MetricChart, peakText } from './LoadCharts';
import { goTo } from './playback';

export function LoadDialog({ what }: { what: string }) {
  const snap = useSnap();
  const t = toolpathOf(snap, useUi((s) => s.sel));
  if (!t) return null;
  return what === 'cells' ? <Cells snap={snap} t={t} /> : <Load snap={snap} t={t} metric={what.slice(5) as Metric} />;
}

function Load({ snap, t, metric }: { snap: Snapshot; t: Toolpath; metric: Metric }) {
  const load = useLoad(snap, t.id).data;
  const word = METRICS.find((m) => m.key === metric);
  if (!load || !word) return null;
  const m = load.meta.metrics[metric] ?? null;
  const go = (move: number) => {
    closeDialog();
    goTo(t.id, move);
  };
  return (
    <Dialog title={`${word.name} of ${t.name}`} name="large">
      <p className="pk">{peakText(m, word.scale, word.unit)}</p>
      <h2>Load over the time</h2>
      <MetricChart load={load} metric={metric} overTime large height={280} now={null} onMove={go} />
      <h2>Share of the cut time at each load</h2>
      <MetricChart load={load} metric={metric} overTime={false} large height={200} now={null} onMove={go} />
      <Message>
        {word.does} {word.high} {word.act}
      </Message>
      <p className="hint">Click a chart to go to that move.</p>
    </Dialog>
  );
}

function Cells({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const load = useLoad(snap, t.id).data;
  const env = useEnvelope(snap, t).data;
  if (!load) return null;
  return (
    <Dialog title={`Width and depth of the cut in ${t.name}`} name="large">
      <CellChart
        load={load}
        env={env}
        height={520}
        onMove={(move) => {
          closeDialog();
          goTo(t.id, move);
        }}
      />
    </Dialog>
  );
}

