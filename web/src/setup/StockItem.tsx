/** The stock: its size, its corner, its material and the state of the alignment pins. */

import { useMemo, useState } from 'react';
import type { Snapshot } from '../api/types';
import { num } from '../lib/format';
import { act } from '../state/act';
import { ui } from '../state/ui';
import { Cell, Cells, Message, Rows, Section, State, Switch } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import { useMaterials, useModelInfo, useStock, partBox, type StockInfo } from './data';
import { Head } from './Head';
import { axisOf, Plan } from './Plan';
import { pinVerdict } from './pins';

const write = (args: Record<string, unknown>) => void act('set_stock_config', { args });

export function sizeText(size: readonly number[]): string {
  return `${size.map((v) => num(v, 2)).join(' × ')} mm`;
}

export function StockItem({ snap }: { snap: Snapshot }) {
  const read = useStock(snap);
  const stock = read.data;
  if (!stock) {
    return (
      <>
        <Head name="Stock" sub="" />
        <section>
          <Message icon={read.error ? 'bad' : 'busy'}>{read.error ?? 'The stock loads'}</Message>
        </section>
      </>
    );
  }
  const { x, y, z } = stock.dimensions;
  return (
    <>
      <Head name="Stock" sub={`${sizeText([x, y, z])}, ${stock.material}`} />
      <Size snap={snap} stock={stock} />
      <Section title="Stock corner">
        <Cells>
          {(['x', 'y', 'z'] as const).map((k) => (
            <Cell key={k} label={k.toUpperCase()} {...(k === 'z' ? { tip: 'The bottom of the stock in the frame of the model.' } : {})}>
              <NumberField label={`Stock corner ${k.toUpperCase()}`} unit="mm" step={0.5} value={stock.origin[k]} onCommit={(v) => write({ [`origin_${k}`]: v })} />
            </Cell>
          ))}
          <Cell label="Top" tip="The top of the stock in the frame of the model.">
            <span className="ro">{num(stock.origin.z + z, 2)} mm</span>
          </Cell>
        </Cells>
      </Section>
      <MaterialSection value={stock.material} />
      <PinSummary stock={stock} />
    </>
  );
}

function Size({ snap, stock }: { snap: Snapshot; stock: StockInfo }) {
  const models = useModelInfo(snap).data ?? [];
  const { x, y, z } = stock.dimensions;
  const boxes = models.flatMap((m) => {
    const b = m.triangle_count ? partBox(m, stock) : null;
    return b ? [{ ...b, key: String(m.id), css: 'part', tip: `${m.name}\nX ${num(b.x, 2)} to ${num(b.x + b.w, 2)}, Y ${num(b.y, 2)} to ${num(b.y + b.d, 2)} mm from the stock corner` }] : [];
  });
  const size = (k: 'x' | 'y' | 'z', label: string) => (
    <Cell label={label}>
      <NumberField label={`Stock ${label}`} unit="mm" step={0.5} min={0} openMin value={stock.dimensions[k]} onCommit={(v) => write({ [k]: v })} />
    </Cell>
  );
  return (
    <Section title="Size">
      <div className="dg">
        <Plan size={[x, y]} height={170} label={`The stock from above, ${sizeText([x, y, z])}`} boxes={boxes} />
      </div>
      <Cells>
        {size('x', 'X')}
        {size('y', 'Y')}
        {size('z', 'Thickness')}
        <Cell label="Padding" tip="The wood on each side of the model when Auto from model is on.">
          <NumberField label="Padding" unit="mm" step={0.5} min={0} value={stock.padding} onCommit={(v) => write({ padding: v })} />
        </Cell>
        <Cell label="Auto from model" tip="The stock follows the size of the models. An edit of a size or of the corner turns it off.">
          <Switch label="Auto from model" on={stock.auto_from_model} onChange={(on) => write({ auto_from_model: on })} />
        </Cell>
      </Cells>
    </Section>
  );
}

function MaterialSection({ value }: { value: string }) {
  const list = useMaterials().data;
  const now = list?.find((m) => m.name === value) ?? null;
  const [text, setText] = useState<string | null>(null);
  const groups = useMemo(() => [...new Set(list?.map((m) => m.group) ?? [])], [list]);
  const write = (material: string) => material && material !== value && void act('set_stock_config', { args: { material } }).then(() => setText(null));
  return (
    <Section title="Material">
      <Cells one>
        <Cell label="Material" tip="Each recommended feed rate and each power value reads the material.">
          {list ? (
            <select className="dd" aria-label="Material" value={value} onChange={(e) => write(e.target.value)}>
              {!now && <option value={value}>{value}</option>}
              {groups.map((g) => (
                <optgroup key={g} label={g}>
                  {list
                    .filter((m) => m.group === g)
                    .map((m) => (
                      <option key={m.name}>{m.name}</option>
                    ))}
                </optgroup>
              ))}
            </select>
          ) : (
            <input
              className="tx"
              aria-label="Material"
              value={text ?? value}
              onChange={(e) => setText(e.target.value)}
              onBlur={() => text !== null && write(text.trim())}
              onKeyDown={(e) => {
                e.stopPropagation();
                if (e.key === 'Enter') e.currentTarget.blur();
                if (e.key === 'Escape') setText(null);
              }}
            />
          )}
        </Cell>
      </Cells>
      {now && (
        <Rows
          rows={[
            ['Hardness, Janka', now.janka_lbf === null ? 'no value' : `${num(now.janka_lbf, 0)} lbf`],
            ['Hardness index', now.hardness_index === null ? 'no value' : num(now.hardness_index, 2), 'A higher value lowers the recommended feed rate and depth.'],
            ['Force line', now.ks_n_mm2 === null || now.f_edge_n_mm === null ? 'no value' : `${num(now.ks_n_mm2, 1)} N/mm², ${num(now.f_edge_n_mm, 2)} N/mm`, 'Ks and F_edge. The cutting force for each mm of depth is Ks × chip + F_edge.'],
          ]}
        />
      )}
    </Section>
  );
}

function PinSummary({ stock }: { stock: StockInfo }) {
  const { tone, word } = pinVerdict(stock.pin_report);
  const some = stock.alignment_pins.length > 0;
  return (
    <Section title="Alignment pins">
      <div className="lr1">
        <State tone={tone}>{word}</State>
        <button type="button" className="quiet s" onClick={() => ui.set({ item: { kind: 'pins' } })}>
          {some ? 'Edit pins' : 'Set up pins'}
        </button>
      </div>
      {some && (
        <div className="dg">
          <Plan
            size={[stock.dimensions.x, stock.dimensions.y]}
            height={130}
            label={`${stock.alignment_pins.length} pins`}
            axis={axisOf(stock.flip_axis)}
            pins={stock.alignment_pins.map((p, i) => ({ ...p, tip: `Pin ${i + 1}, Ø ${num(p.diameter, 2)} mm\nX ${num(p.x, 2)}, Y ${num(p.y, 2)} mm` }))}
          />
        </div>
      )}
    </Section>
  );
}
