import { useState } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { num } from '../lib/format';
import { edgeLine } from '../lib/words';
import { act } from '../state/act';
import { placeOf } from '../state/server';
import { openDialog } from '../state/ui';
import { Fold, IconButton, Message, Section, Segments } from '../ui/controls';
import { useTools } from '../tools/tools';
import { CutChart, cutText, type Pick } from './CutChart';
import { CutDrawing, drawnParams } from './CutDrawing';
import type { Detail } from './detail';
import { useProgram } from './emitted';
import { type Envelope, useEnvelope, useRationale } from './feeds';
import { FeedsSection } from './Feeds';
import { defsAt, ParamCells } from './fields';
import type { OperationSchema, Params } from './params';

const TITLES: Record<Envelope['axes']['kind'], string> = { plane: 'Safe cut', radial_bar: 'Safe width', axial_bar: 'Safe depth', fixed: 'Depth of the cut' };

export function PassesTab({ snap, t, p, schema, detail, tall }: { snap: Snapshot; t: Toolpath; p: Params; schema: OperationSchema; detail: Detail | null; tall: boolean }) {
  const env = useEnvelope(snap, t);
  const advice = useRationale(snap, t).data;
  const tool = useTools(snap).data?.find((q) => q.id === t.tool_id) ?? null;
  const program = useProgram(snap, t.id);
  const draws = drawnParams(p);
  const drawing = tool !== null && (draws.side !== null || draws.down !== null);
  const inDrawing = drawing ? [draws.side, draws.down].filter((n) => n !== null) : [];
  const cut = defsAt(schema, p, 'cut', inDrawing);
  const more = defsAt(schema, p, 'more');
  return (
    <>
      <Section title="Cut">
        {drawing && <CutDrawing t={t} p={p} defs={schema.params} tool={tool} stated={env.data?.stated ?? null} height={tall ? 158 : 132} />}
        <ParamCells t={t} p={p} defs={cut} />
        <Sources snap={snap} t={t} detail={detail} />
        {more.length > 0 && (
          <Fold name="more" title="More settings" summary={`${more.length}`}>
            {() => <ParamCells t={t} p={p} defs={more} />}
          </Fold>
        )}
      </Section>
      {env.data ? <SafeCut t={t} env={env.data} tall={tall} /> : env.error ? <Section title="Safe cut"><Message>{env.error}</Message></Section> : null}
      <FeedsSection snap={snap} t={t} p={p} defs={defsAt(schema, p, 'feeds')} tool={tool} env={env.data} advice={advice} program={program} tall={tall} />
    </>
  );
}

function SafeCut({ t, env, tall }: { t: Toolpath; env: Envelope; tall: boolean }) {
  const [pick, setPick] = useState<Pick | null>(null);
  const { kind } = env.axes;
  const free = kind !== 'fixed';
  const sug = env.proposal?.value;
  const d = env.boundary.find((l) => l.kind === 'diameter')?.edge;
  const dia = d && 'mm' in d ? d.mm : null;
  const same = !sug || !env.stated || (Math.abs((sug.ae_mm ?? 0) - (env.stated.ae_mm ?? 0)) < 0.005 && Math.abs((sug.ap_mm ?? 0) - (env.stated.ap_mm ?? 0)) < 0.005);
  const point = pick && { ae_mm: pick.ae, ap_mm: pick.ap };
  const use = () => {
    const what = point ? { point } : 'proposal';
    void act('apply_feeds', { toolpath_id: t.id, args: { pick: what } }).then((r) => r.ok && setPick(null));
  };
  return (
    <Section
      title={TITLES[kind]}
      extra={
        free && (
          <>
            {pick && <IconButton icon="x" small label="Drop the picked cut" onClick={() => setPick(null)} />}
            <IconButton icon="big" small label="Larger chart" onClick={() => openDialog({ kind: 'large', what: 'cut' })} />
            <button
              type="button"
              className={pick ? 'quiet s pick' : 'quiet s'}
              disabled={!pick && same}
              data-tip={`${cutText(point ?? sug ?? { ae_mm: null, ap_mm: null }, dia)}\nIt also writes the speeds for this cut.`}
              onClick={use}
            >
              {pick ? 'Use picked cut' : same ? 'Matches the suggestion' : 'Use suggested'}
            </button>
          </>
        )
      }
    >
      <CutChart env={env} pick={pick} onPick={setPick} height={tall ? 186 : 160} />
      {pick && <Message>Picked: {cutText({ ae_mm: pick.ae, ap_mm: pick.ap }, dia).toLowerCase()}</Message>}
      {!pick && env.operator?.kind === 'outside' && <Message tone="warn">The cut is outside a limit</Message>}
      {env.notes.map((n) => (
        <Message key={n.face} tip={n.text}>
          {n.face}
        </Message>
      ))}
    </Section>
  );
}

function Sources({ snap, t, detail }: { snap: Snapshot; t: Toolpath; detail: Detail | null }) {
  const edges = snap.edges.filter((e) => e.from === t.id);
  const words = edges.map((e) => (e.kind === 'stock' ? `After ${placeOf(snap, e.to)}` : `Regions of ${placeOf(snap, e.to)}`));
  const source = detail?.stock_source;
  return (
    <Fold name="source" title="Stock it reads" summary={words.join(', ') || 'Full stock'}>
      {() => (
        <>
          {source && (
            <div className="cells one1">
              <div className="cell">
                <span className="lb">Starts from</span>
                <Segments
                  label="Stock that the operation starts from"
                  value={source}
                  choices={[
                    { value: 'fresh', label: 'Full stock', tip: 'Starts from the raw stock.' },
                    { value: 'from_remaining_stock', label: 'What is left', tip: 'Starts from the material that the operations before it leave.' },
                  ]}
                  onChange={(v) => void act('set_stock_source', { toolpath_id: t.id, args: { source: v } })}
                />
              </div>
            </div>
          )}
          {edges.map((e) => (
            <Message key={`${e.kind}${e.to}`} tone={e.state === 'ready' ? undefined : 'warn'}>
              {edgeLine(snap, e)}
            </Message>
          ))}
          <Fresh t={t} />
        </>
      )}
    </Fold>
  );
}

interface FreshAnswer {
  fresh_path_length_mm?: number;
  rest_path_length_mm?: number;
  [key: string]: unknown;
}

/** Compares the path with the one from a full stock. It takes a run of the engine, so a person starts it. */
function Fresh({ t }: { t: Toolpath }) {
  const [answer, setAnswer] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const ask = async () => {
    setBusy(true);
    const r = await act<FreshAnswer>('compare_rest_with_fresh', { toolpath_id: t.id });
    setBusy(false);
    if (r.ok) setAnswer(summaryOf(r.result));
  };
  return (
    <div className="cell">
      <span className="lb">Against a full stock</span>
      <span className="rg">
        <span>{answer ?? 'Not compared'}</span>
        <button type="button" className="lnk" disabled={busy} onClick={() => void ask()}>
          {busy ? 'Works' : 'Compare'}
        </button>
      </span>
    </div>
  );
}

function summaryOf(a: FreshAnswer): string {
  const line = a.summary ?? a.statement ?? a.message;
  if (typeof line === 'string') return line;
  const { fresh_path_length_mm: full, rest_path_length_mm: rest } = a;
  return typeof full === 'number' && typeof rest === 'number' && full > 0 ? `${num(((full - rest) / full) * 100, 1)} % shorter path` : 'Compared';
}
