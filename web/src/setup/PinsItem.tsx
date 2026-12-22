/** The alignment pins. A change stays a draft until Apply. The host places the patterns and checks the result. */

import { useEffect, useState } from 'react';
import type { Snapshot } from '../api/types';
import { num } from '../lib/format';
import { act, type Outcome } from '../state/act';
import { edit } from '../state/edits';
import { ui } from '../state/ui';
import { Cell, Cells, Fold, IconButton, Message, Rows, Section, Segments, State } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { NumberField } from '../ui/NumberField';
import { type ModelInfo, partBox, type Pin, type PinReport, type Preset, type StockInfo, useModelInfo, useStock } from './data';
import { Head } from './Head';
import { findingText, pinVerdict } from './pins';
import { axisOf, Plan } from './Plan';
import { setLivePins } from './scene';

type Pattern = Exclude<Preset['name'], 'custom'>;
type Kind = Pattern | 'free';
type Numbers = Record<string, number | null>;

const PATTERN: Record<Pattern, { key: string; label: string; tip?: string }[]> = {
  axis_plus_mirror_pair: [
    { key: 'diameter', label: 'Dowel diameter' },
    { key: 'axis_along', label: 'Axis pin, along', tip: 'From the first end of the flip axis.' },
    { key: 'pair_along', label: 'Pair, along', tip: 'From the first end of the flip axis.' },
    { key: 'pair_across', label: 'Pair, across', tip: 'From the flip axis to each pin of the pair.' },
  ],
  two_mixed_diameters: [
    { key: 'small_diameter', label: 'Small dowel' },
    { key: 'small_along', label: 'Small, along', tip: 'From the first end of the flip axis.' },
    { key: 'large_diameter', label: 'Large dowel' },
    { key: 'large_along', label: 'Large, along', tip: 'From the first end of the flip axis.' },
  ],
};

/** Only the numbers that the project holds. A field without a value stays empty. */
function numbersOf(preset: Preset | null): Numbers {
  const out: Numbers = {};
  for (const [k, v] of Object.entries(preset ?? {})) if (typeof v === 'number') out[k] = v;
  return out;
}

export function PinsItem({ snap }: { snap: Snapshot }) {
  const stock = useStock(snap).data;
  const models = useModelInfo(snap).data;
  if (!stock) return <Head name="Alignment pins" sub="" />;
  // An undo or an edit from the AI gives new pins, and the draft then starts again.
  const key = JSON.stringify([stock.alignment_pins, stock.pin_report?.preset ?? null]);
  return <Body key={key} snap={snap} stock={stock} models={models ?? []} />;
}

function Body({ snap, stock, models }: { snap: Snapshot; stock: StockInfo; models: ModelInfo[] }) {
  const r = stock.pin_report;
  const saved = stock.alignment_pins;
  const made = r?.preset?.name;
  const start: Kind = made && made !== 'custom' ? made : saved.length ? 'free' : 'axis_plus_mirror_pair';
  const [kind, setKind] = useState<Kind>(start);
  const [numbers, setNumbers] = useState<Numbers>(() => numbersOf(r?.preset ?? null));
  const [pins, setPins] = useState<Pin[] | null>(null);
  const [busy, setBusy] = useState(false);
  const verdict = pinVerdict(r);
  const free = kind === 'free';
  const list = pins ?? saved;
  const dirty = pins !== null || kind !== start || (!free && JSON.stringify(numbers) !== JSON.stringify(numbersOf(r?.preset ?? null)));
  const complete = free || PATTERN[kind].every((f) => typeof numbers[f.key] === 'number');

  useEffect(() => {
    setLivePins(pins);
    return () => setLivePins(null);
  }, [pins]);

  const reset = () => {
    setKind(start);
    setNumbers(numbersOf(r?.preset ?? null));
    setPins(null);
  };
  const run = async (job: Promise<Outcome<unknown>>) => {
    setBusy(true);
    const done = await job;
    setBusy(false);
    if (done.ok) reset();
  };
  const apply = () => run(free ? act('set_alignment_pins', { args: { pins: list } }) : act('place_alignment_pattern', { args: { preset: kind, ...numbers } }));
  const put = (i: number, change: Partial<Pin>) => {
    setKind('free');
    setPins(list.map((p, at) => (at === i ? { ...p, ...change } : p)));
  };
  return (
    <>
      <Head
        name="Alignment pins"
        sub="Dowels that put the part back in its place after the flip"
        right={
          <button type="button" className="quiet" onClick={() => ui.set({ item: { kind: 'stock' } })}>
            Back to the stock
          </button>
        }
        state={<State tone={verdict.tone}>{verdict.word}</State>}
      />
      <Section title="1. Dowels">
        <Cells one>
          <Cell label="Pattern">
            <Segments<Kind>
              label="Pattern"
              value={kind}
              choices={[
                { value: 'axis_plus_mirror_pair', label: 'Axis and pair', tip: 'One pin on the flip axis and a pair at its sides. One diameter.' },
                { value: 'two_mixed_diameters', label: 'Two sizes', tip: 'Two pins of different diameters on the flip axis.' },
                { value: 'free', label: 'Free', tip: 'You place each pin.' },
              ]}
              onChange={(k) => {
                setKind(k);
                if (k !== 'free') setPins(null);
              }}
            />
          </Cell>
        </Cells>
        {!free && (
          <Cells>
            {PATTERN[kind].map((f) => (
              <Cell key={f.key} label={f.label} {...(f.tip ? { tip: f.tip } : {})}>
                <NumberField label={f.label} unit="mm" step={0.5} min={0} openMin={/diameter|across/.test(f.key)} value={numbers[f.key] ?? null} onCommit={(v) => setNumbers({ ...numbers, [f.key]: v })} />
              </Cell>
            ))}
          </Cells>
        )}
        {!free && !stock.flip_axis && <Message tone="warn">A pattern needs a setup with the bottom face up. The project has none.</Message>}
      </Section>
      <Section title="2. Place">
        <PinPlan stock={stock} models={models} report={r} pins={list} draft={pins !== null} onMove={(i, x, y) => put(i, { x, y })} />
        {free &&
          list.map((p, i) => (
            <div className="pinr" key={i}>
              <b>{i + 1}</b>
              {(['x', 'y', 'diameter'] as const).map((k) => (
                <span key={k}>
                  <i>{k === 'diameter' ? 'Ø' : k.toUpperCase()}</i>
                  <NumberField label={`Pin ${i + 1} ${k}`} unit="mm" step={0.5} min={k === 'diameter' ? 0 : null} openMin value={p[k]} onCommit={(v) => v !== null && put(i, { [k]: v })} />
                </span>
              ))}
              <IconButton icon="x" small label={`Delete pin ${i + 1}`} onClick={() => setPins(list.filter((_, at) => at !== i))} />
            </div>
          ))}
        {free && list.length > 0 && (
          <ActRowSmall
            label="Add a pin"
            onClick={() => setPins([...list, { x: stock.dimensions.x / 2, y: stock.dimensions.y / 2, diameter: list.at(-1)?.diameter ?? 0 }])}
          />
        )}
        {free && list.length === 0 && <FirstPin stock={stock} onAdd={(p) => setPins([p])} />}
      </Section>
      <div className="foot">
        <button type="button" className="pri" disabled={!dirty || !complete || busy} onClick={() => void apply()}>
          {free && list.length === 0 ? 'Apply, no pins' : 'Apply'}
        </button>
        <button type="button" className="quiet" disabled={!dirty || busy} onClick={reset}>
          Cancel
        </button>
        <span className="sp" />
        {saved.length > 0 && (
          <button type="button" className="quiet" disabled={busy} data-tip="Removes the pins and their drill toolpaths" onClick={() => void run(act('set_alignment_pins', { args: { pins: [] } }))}>
            Remove all pins
          </button>
        )}
      </div>
      {dirty && <p className="hint pd">The engine checks the pins after Apply.</p>}
      {r && r.pin_count > 0 && <Check r={r} old={dirty} />}
      {snap.models.length > 0 && <Parts snap={snap} r={r} />}
    </>
  );
}

function ActRowSmall({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button type="button" className="lnk ad" onClick={onClick}>
      <Icon name="plus" />
      {label}
    </button>
  );
}

/** A pin needs a diameter, and only the person knows the dowel. */
function FirstPin({ stock, onAdd }: { stock: StockInfo; onAdd: (p: Pin) => void }) {
  return (
    <Cells one>
      <Cell label="Diameter of the first pin">
        <NumberField label="Diameter of the first pin" unit="mm" step={0.5} min={0} openMin value={null} onCommit={(diameter) => diameter !== null && onAdd({ x: stock.dimensions.x / 2, y: stock.dimensions.y / 2, diameter })} />
      </Cell>
    </Cells>
  );
}

function PinPlan(props: { stock: StockInfo; models: ModelInfo[]; report: PinReport | null; pins: readonly Pin[]; draft: boolean; onMove: (i: number, x: number, y: number) => void }) {
  const { stock, models, report, pins } = props;
  const [hold, setHold] = useState<{ i: number; x: number; y: number } | null>(null);
  const parts = models.flatMap((m) => {
    const b = report?.part_models.includes(m.name) ? partBox(m, stock) : null;
    return b ? [{ ...b, key: `m${m.id}`, css: 'part', tip: m.name }] : [];
  });
  const at = (i: number) => (hold?.i === i ? { ...(pins[i] as Pin), x: hold.x, y: hold.y } : (pins[i] as Pin));
  return (
    <div className="dg">
      <Plan
        size={[stock.dimensions.x, stock.dimensions.y]}
        height={250}
        label={`${pins.length} pins on the stock, from above`}
        axis={axisOf(stock.flip_axis)}
        boxes={[
          ...parts,
          ...pins.map((_, i) => {
            const p = at(i);
            const from = pins[i] as Pin;
            const r = p.diameter / 2;
            return {
              key: `p${i}`,
              x: p.x - r,
              y: p.y - r,
              w: 2 * r,
              d: 2 * r,
              css: 'pinb',
              round: true,
              tip: `Pin ${i + 1}, Ø ${num(p.diameter, 2)} mm\nX ${num(p.x, 2)}, Y ${num(p.y, 2)} mm\nDrag it to its place.`,
              onMove: (dx: number, dy: number, done: boolean | null) => {
                if (done === null) return setHold(null);
                const to = { i, x: Math.round((from.x + dx) * 2) / 2, y: Math.round((from.y + dy) * 2) / 2 };
                setHold(done ? null : to);
                if (done) props.onMove(i, to.x, to.y);
              },
            };
          }),
        ]}
      >
        {(s) =>
          pins.map((_, i) => {
            const p = at(i);
            return (
              <text key={i} className="ln b" x={s.X(p.x)} y={s.Y(p.y) - (p.diameter / 2) * s.k - 6} textAnchor="middle" pointerEvents="none">
                {i + 1}
              </text>
            );
          })
        }
      </Plan>
    </div>
  );
}

const mm = (v: number | null) => (v === null ? 'no value' : `${num(v, 2)} mm`);

function Check({ r, old }: { r: PinReport; old: boolean }) {
  return (
    <Section title="Check" {...(old ? { extra: <span className="mut">of the saved pins</span> } : {})}>
      {r.findings.map((f, i) => (
        <Message tone="warn" key={i}>
          {findingText(f)}
        </Message>
      ))}
      <Rows
        rows={[
          ['The part seats after the flip', r.seats === null ? 'no flip to check' : r.seats ? 'yes' : `no, ${mm(r.seat_mismatch_mm)} off`],
          ['Keyed', r.keyed ? 'yes' : 'no', 'The part goes on the pins in one way only.'],
          r.keying_margin_mm === null ? null : ['Offset in the wrong position', `${mm(r.keying_margin_mm)}, need ${num(r.keying_bar_mm, 2)}`],
          ['Wall to the part', r.wall_to_part_mm === null ? 'no value' : `${mm(r.wall_to_part_mm)}, need ${num(r.wall_need_mm, 2)}`],
          ['Wall to the stock edge', r.wall_to_stock_edge_mm === null ? 'no value' : `${mm(r.wall_to_stock_edge_mm)}, need ${num(r.wall_need_mm, 2)}`],
          r.wall_to_keep_out_mm === null ? null : ['Wall to an obstacle', `${mm(r.wall_to_keep_out_mm)}, need ${num(r.wall_need_mm, 2)}`],
          ...r.pin_tools.map((t) => [`Drill for Ø ${num(t.pin_diameter_mm, 2)} mm`, t.blocker ?? t.toolpath_name ?? 'no toolpath'] as const),
        ]}
      />
    </Section>
  );
}

function Parts({ snap, r }: { snap: Snapshot; r: PinReport | null }) {
  const own = snap.models.filter((m) => r?.part_models.includes(m.name)).map((m) => m.id);
  const flip = (id: number) => void edit({ edit: 'pin_part_models', models: own.includes(id) ? own.filter((m) => m !== id) : [...own, id] });
  return (
    <section className="fds">
      <Fold name="pin-parts" title="The part" summary={own.length ? `${own.length} of ${snap.models.length} models` : 'none'}>
        {() => (
          <>
            {snap.models.map((m) => (
              <label className="ck rw" key={m.id}>
                <input type="checkbox" checked={own.includes(m.id)} onChange={() => flip(m.id)} />
                <span>{m.name}</span>
              </label>
            ))}
            <button type="button" className="lnk" onClick={() => void edit({ edit: 'pin_part_models', models: null })}>
              Let the engine choose
            </button>
          </>
        )}
      </Fold>
    </section>
  );
}
