/** The panel of the selected operation: its name, tool and state, and its settings in four tabs. */

import { useEffect, useRef, useState } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { STATE_WORDS, stateLine } from '../lib/words';
import { act } from '../state/act';
import { edit } from '../state/edits';
import { generate } from '../state/project';
import { isBusy, placeOf, useSnap } from '../state/server';
import { openDialog, type OpTab, ui, useUi } from '../state/ui';
import { useTools } from '../tools/tools';
import { IconButton, Message, State, Tabs } from '../ui/controls';
import { TextField } from '../ui/NumberField';
import { type Anchor, anchorOf } from '../ui/Popover';
import { AiMark } from './AiMark';
import { useDetail } from './detail';
import { GeometryTab } from './GeometryTab';
import { HeightsTab } from './HeightsTab';
import { LinkingTab } from './LinkingTab';
import { useParams, useSchema } from './params';
import { PassesTab } from './PassesTab';
import { ToolpathMenu } from './ToolpathMenu';

const TABS: readonly { value: OpTab; label: string }[] = [
  { value: 'geometry', label: 'Geometry' },
  { value: 'passes', label: 'Passes' },
  { value: 'heights', label: 'Heights' },
  { value: 'linking', label: 'Linking' },
];

export function useTall(): boolean {
  const [tall, setTall] = useState(innerHeight >= 960);
  useEffect(() => {
    const read = () => setTall(innerHeight >= 960);
    addEventListener('resize', read);
    return () => removeEventListener('resize', read);
  }, []);
  return tall;
}

export function Inspector({ t }: { t: Toolpath }) {
  const snap = useSnap();
  const tab = useUi((s) => s.tab);
  const box = useRef<HTMLElement>(null);
  useEffect(() => {
    box.current?.scrollTo({ top: 0 });
  }, [t.id, tab]);
  return (
    <aside className="insp p" ref={box} aria-label={`Settings of ${t.name}`}>
      <Head snap={snap} t={t} tab={tab} />
      <Body key={t.id} snap={snap} t={t} tab={tab} />
    </aside>
  );
}

function Head({ snap, t, tab }: { snap: Snapshot; t: Toolpath; tab: OpTab }) {
  const [menu, setMenu] = useState<Anchor | null>(null);
  const word = STATE_WORDS[t.state];
  const line = stateLine(snap, t);
  return (
    <div className="hd0">
      <div className="ih">
        <h1>
          <i>{placeOf(snap, t.id)}</i>
          <TextField name="toolpath-name" className="nm" label="Name of the operation" value={t.name} onCommit={(name) => name && void edit({ edit: 'rename_toolpath', id: t.id, name })} />
        </h1>
        <span className="hb1">
          <button type="button" className="quiet" disabled={isBusy(snap) || !t.enabled} onClick={() => generate(t)}>
            {t.result_key ? 'Regenerate' : 'Generate'}
          </button>
          <IconButton icon="dots" label="More acts" tip={'More acts\nThe same menu: a right click on the picture'} onClick={() => setMenu(anchorOf(document.activeElement ?? document.body))} />
        </span>
        <p>
          <ToolSelect snap={snap} t={t} />
        </p>
        <div className="st2">
          <State tone={word.tone} icon={word.icon} tip={line.length > 40 ? line : undefined}>
            {line}
          </State>
          <AiMark snap={snap} t={t} />
        </div>
      </div>
      <Tabs value={tab} tabs={TABS} onChange={(value) => ui.set({ tab: value })} />
      {menu && <ToolpathMenu t={t} at={menu} onClose={() => setMenu(null)} />}
    </div>
  );
}

function ToolSelect({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  return (
    <select
      className="dd tl"
      aria-label="Tool"
      value={t.tool_id ?? ''}
      onChange={(e) => {
        if (e.target.value === 'library') openDialog({ kind: 'library' });
        else void act('set_toolpath_tool', { toolpath_id: t.id, args: { tool_id: Number(e.target.value) } });
      }}
    >
      {t.tool_id === null && <option value="">No tool</option>}
      {snap.tools.map((q) => (
        <option key={q.id} value={q.id}>
          T{q.number} {q.name}
        </option>
      ))}
      <option value="library">Add from library…</option>
    </select>
  );
}

function Body({ snap, t, tab }: { snap: Snapshot; t: Toolpath; tab: OpTab }) {
  const params = useParams(t);
  const schema = useSchema(t.kind).data;
  const detail = useDetail(snap, t).data;
  const tool = useTools(snap).data?.find((q) => q.id === t.tool_id) ?? null;
  const tall = useTall();
  const p = params.data;
  if (params.error && !p) {
    return (
      <section>
        <Message tone="bad">{params.error}</Message>
      </section>
    );
  }
  if (!p || !schema) {
    return (
      <section className="late">
        <Message icon="busy">The values load</Message>
      </section>
    );
  }
  if (tab === 'geometry') return <GeometryTab snap={snap} t={t} p={p} schema={schema} />;
  if (tab === 'heights') return <HeightsTab snap={snap} t={t} p={p} schema={schema} detail={detail} tall={tall} />;
  if (tab === 'linking') return <LinkingTab t={t} p={p} schema={schema} detail={detail} tool={tool} tall={tall} />;
  return <PassesTab snap={snap} t={t} p={p} schema={schema} detail={detail} tall={tall} />;
}
