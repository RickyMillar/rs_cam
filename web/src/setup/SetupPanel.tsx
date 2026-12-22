/** The Setup workspace: the strip at the bottom, and one item at the right. */

import { type ReactNode, useEffect, useRef } from 'react';
import type { Setup, Snapshot } from '../api/types';
import { useSnap } from '../state/server';
import { type SetupItem as Item, useUi } from '../state/ui';
import { MachineItem } from './MachineItem';
import { ModelItem } from './ModelItem';
import { OutputItem } from './OutputItem';
import { PinsItem } from './PinsItem';
import { useSetupScene } from './scene';
import { SetupItem } from './SetupItem';
import { SetupStrip } from './SetupStrip';
import { ChangeItem, ObstacleItem } from './ShapeItems';
import { StockItem } from './StockItem';
import { ToolItem } from './ToolItem';

function body(snap: Snapshot, item: Item): ReactNode {
  const setup = (id: number): Setup | undefined => snap.setups.find((s) => s.id === id);
  switch (item.kind) {
    case 'setup': {
      const s = setup(item.id);
      return s && <SetupItem key={s.id} snap={snap} setup={s} />;
    }
    case 'pins':
      return <PinsItem snap={snap} />;
    case 'output':
      return <OutputItem snap={snap} />;
    case 'machine':
      return <MachineItem snap={snap} />;
    case 'obstacle': {
      const s = setup(item.setup);
      return s && <ObstacleItem snap={snap} setup={s} id={item.id} />;
    }
    case 'change': {
      const s = setup(item.setup);
      return s && <ChangeItem key={item.id} snap={snap} setup={s} id={item.id} />;
    }
    case 'model': {
      const m = snap.models.find((q) => q.id === item.id);
      return m && <ModelItem key={m.id} snap={snap} model={m} />;
    }
    case 'tool': {
      const t = snap.tools.find((q) => q.id === item.id);
      return t && <ToolItem key={t.id} snap={snap} tool={t} />;
    }
    default:
      return null;
  }
}

export function SetupPanel() {
  const snap = useSnap();
  const item = useUi((s) => s.item);
  const chosen = useUi((s) => s.setup);
  const setup = snap.setups.find((s) => s.id === chosen) ?? snap.setups[0] ?? null;
  useSetupScene(snap, setup);
  const box = useRef<HTMLElement>(null);
  const place = JSON.stringify(item);
  useEffect(() => {
    box.current?.scrollTo({ top: 0 });
  }, [place]);
  // An item that an undo or a delete took away gives the stock.
  const shown = body(snap, item);
  return (
    <>
      <aside className="insp p" ref={box} aria-label="Setup">
        {shown ?? <StockItem snap={snap} />}
      </aside>
      <SetupStrip snap={snap} item={shown ? item : { kind: 'stock' }} setup={setup} />
    </>
  );
}
