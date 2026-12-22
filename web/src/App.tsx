import { useEffect } from 'react';
import { classes } from './lib/format';
import { installGestures } from './lib/gesture';
import { ExportPanel } from './ready/ExportPanel';
import { ReadyPanel } from './ready/ReadyPanel';
import { RunStrip, useSelection } from './run/RunStrip';
import { SetupPanel } from './setup/SetupPanel';
import { Dialogs } from './shell/Dialogs';
import { installKeys } from './shell/keys';
import { NextStep } from './shell/NextStep';
import { Notices } from './shell/Notices';
import { TopBar } from './shell/TopBar';
import { SimPanel } from './sim/SimPanel';
import { Timeline } from './sim/Timeline';
import { connect, server, useSnap } from './state/server';
import { useStore } from './state/store';
import { useUi } from './state/ui';
import { Inspector } from './toolpaths/Inspector';
import { Guard } from './ui/Guard';
import { Icon } from './ui/Icon';
import { TipLayer } from './ui/Tip';
import { MainView } from './view/MainView';

function Workspace() {
  const snap = useSnap();
  const ws = useUi((s) => s.ws);
  const t = useSelection();
  if (snap.toolpaths.length === 0 && ws !== 'setup') return <NextStep />;
  if (ws === 'toolpaths' && t) {
    return (
      <>
        <Inspector t={t} />
        <RunStrip />
      </>
    );
  }
  if (ws === 'simulation') {
    return (
      <>
        <SimPanel />
        {snap.jobs.plan ? <RunStrip /> : <Timeline />}
      </>
    );
  }
  if (ws === 'setup') return <SetupPanel />;
  if (ws === 'readiness') {
    return (
      <>
        <ReadyPanel />
        {snap.jobs.plan ? <RunStrip /> : <ExportPanel />}
      </>
    );
  }
  return null;
}

function Page() {
  const clean = useUi((s) => s.clean);
  const ws = useUi((s) => s.ws);
  const look = useUi((s) => (s.colour !== 'wood' && s.look !== 'model' && s.ws !== 'setup' ? 'lg-on' : ''));
  return (
    <div className={classes('page', clean && 'clean', look)}>
      <MainView>
        <TopBar />
        <Guard name={ws}>
          <Workspace />
        </Guard>
        <Notices />
      </MainView>
      <Dialogs />
      <TipLayer />
    </div>
  );
}

export function App() {
  const ready = useStore(server, (s) => s.snap !== null);
  const online = useStore(server, (s) => s.online);
  useEffect(() => {
    const stops = [connect(), installGestures(), installKeys()];
    return () => {
      for (const stop of stops) stop();
    };
  }, []);
  if (ready) return <Page />;
  return (
    <div className="start">
      <p className="boot" role="status">
        <Icon name={online ? 'busy' : 'warn'} />
        {online ? 'The project loads' : 'The engine does not answer. The page tries again by itself.'}
      </p>
    </div>
  );
}
