import type { Snapshot } from '../api/types';
import { plural } from '../lib/format';
import { SIM_WORDS } from '../lib/words';
import { cancelRun, generateAll, simulate } from '../state/project';
import { isBusy, useSnap } from '../state/server';
import { openDialog, ui, useUi, type Workspace } from '../state/ui';
import { State } from '../ui/controls';
import { ProjectMenu } from './ProjectMenu';

const WORKSPACES: readonly [Workspace, string][] = [
  ['setup', 'Setup'],
  ['toolpaths', 'Toolpaths'],
  ['simulation', 'Simulation'],
  ['readiness', 'Readiness'],
];

function counts(snap: Snapshot): { open: number; failed: number; blocked: number } {
  const on = snap.toolpaths.filter((t) => t.enabled);
  return {
    open: on.filter((t) => t.next_action !== 'none').length,
    failed: on.filter((t) => t.state === 'failed').length,
    blocked: on.filter((t) => t.state === 'not_ready').length,
  };
}

function Status({ snap }: { snap: Snapshot }) {
  const { open, failed, blocked } = counts(snap);
  const sim = SIM_WORDS[snap.sim.status];
  const { plan } = snap.jobs;
  if (isBusy(snap)) {
    return (
      <div className="status">
        <State tone="busy">{plan ? `Step ${plan.done + 1} of ${plan.total}` : 'The engine works'}</State>
        <button type="button" className="quiet" onClick={cancelRun}>
          Cancel
        </button>
      </div>
    );
  }
  return (
    <div className="status">
      {failed > 0 ? (
        <State tone="bad" icon="x">{`${failed} failed`}</State>
      ) : blocked > 0 ? (
        <State tone="warn">{`${blocked} not ready`}</State>
      ) : open > 0 ? (
        <State tone="warn">{`${plural(open, 'toolpath')} to generate`}</State>
      ) : (
        <State tone="ok">All toolpaths current</State>
      )}
      <State tone={sim.tone} icon={sim.icon}>
        {sim.word}
      </State>
      {open > 0 ? (
        <button type="button" className="pri" onClick={generateAll}>
          Generate All
        </button>
      ) : snap.sim.status !== 'current' ? (
        <button type="button" className="pri" onClick={simulate}>
          Run Simulation
        </button>
      ) : (
        <button type="button" className="quiet" onClick={() => openDialog({ kind: 'export' })}>
          Export G-code
        </button>
      )}
    </div>
  );
}

export function TopBar() {
  const snap = useSnap();
  const ws = useUi((s) => s.ws);
  return (
    <div id="top" className="p">
      <ProjectMenu />
      <nav className="ws" aria-label="Workspaces">
        {WORKSPACES.map(([value, label]) => (
          <button type="button" key={value} aria-current={ws === value ? 'page' : undefined} onClick={() => ui.set({ ws: value })}>
            {label}
          </button>
        ))}
      </nav>
      {snap.toolpaths.length > 0 && ws !== 'readiness' && <Status snap={snap} />}
    </div>
  );
}
