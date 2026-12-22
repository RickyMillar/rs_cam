/** The machine: its limits, its motion and the parts above the tool. */

import { useState } from 'react';
import type { Snapshot } from '../api/types';
import { Chart } from '../charts/Chart';
import { num } from '../lib/format';
import { act } from '../state/act';
import { edit } from '../state/edits';
import { openDialog, say } from '../state/ui';
import { Cell, Cells, Fold, IconButton, Message, Rows, Section, Segments } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import { type HeadPart, type MachineData, useMachineData } from './data';
import { Head } from './Head';

const motion = (args: Record<string, unknown>) => void act('set_machine_kinematics', { args });
const head = (args: Record<string, unknown>) => void act('set_machine_head', { args });

export function MachineItem({ snap }: { snap: Snapshot }) {
  const read = useMachineData(snap);
  const m = read.data;
  return (
    <>
      <Head
        name="Machine"
        sub={m?.name ?? ''}
        right={
          <button type="button" className="quiet" onClick={() => openDialog({ kind: 'machines' })}>
            Change machine
          </button>
        }
      />
      {m ? (
        <Body m={m} />
      ) : (
        <section>
          <Message icon={read.error ? 'bad' : 'busy'}>{read.error ?? 'The machine loads'}</Message>
        </section>
      )}
    </>
  );
}

function Body({ m }: { m: MachineData }) {
  const { spindle, power, rigidity, kinematics: k } = m;
  const axes = ['X', 'Y', 'Z'] as const;
  return (
    <>
      <Section title="Limits">
        <Cells one>
          <Cell label="Feed rate, highest" tip="The travel rate of the machine. The cut has its own limit.">
            <NumberField label="Highest feed rate" unit="mm/min" step={50} min={0} openMin value={m.max_feed_mm_min} onCommit={(v) => v !== null && void edit({ edit: 'machine_limits', max_feed_mm_min: v })} />
          </Cell>
          <Cell label="Shank, largest">
            <NumberField label="Largest shank" unit="mm" step={0.1} min={0} openMin value={m.max_shank_mm} onCommit={(v) => v !== null && void edit({ edit: 'machine_limits', max_shank_mm: v })} />
          </Cell>
        </Cells>
        <Rows
          rows={[
            spindle.min_rpm !== undefined && spindle.max_rpm !== undefined ? ['Spindle', `${num(spindle.min_rpm, 0)} to ${num(spindle.max_rpm, 0)} rpm`] : null,
            power.rated_power_kw === undefined ? null : ['Spindle power', `${num(power.rated_power_kw, 2)} kW${power.rated_rpm ? ` at ${num(power.rated_rpm, 0)} rpm` : ''}`],
            ['Stiffness', rigidity.class, rigidity.basis],
            rigidity.force_budget_n === null ? null : ['Force that the machine holds', `${num(rigidity.force_budget_n, 0)} N`, rigidity.basis],
          ]}
        />
      </Section>
      <Section title="Motion">
        {!k.configured && <Message tone="warn">The motion values are not set. The times are estimates.</Message>}
        <table className="xyz">
          <thead>
            <tr>
              <th />
              {axes.map((a) => (
                <th key={a}>{a}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {(
              [
                ['Acceleration, mm/s²', 'Acceleration', 'mm/s²', k.acceleration_xyz_mm_s2, 'acceleration', 'mm_s2', 10],
                ['Highest rate, mm/min', 'Highest rate', 'mm/min', k.max_rate_xyz_mm_min, 'max_rate', 'mm_min', 100],
              ] as const
            ).map(([label, name, , v, key, unit, step]) => (
              <tr key={key}>
                <th>{label}</th>
                {axes.map((a, i) => (
                  <td key={a}>
                    <NumberField label={`${name} ${a}`} step={step} min={0} openMin value={v?.[i] ?? null} onCommit={(q) => motion({ [`${key}_${a.toLowerCase()}_${unit}`]: q })} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
        <Cells>
          <Cell label="Corner deviation" tip="Junction deviation, $11. A larger value gives faster corners.">
            <NumberField label="Corner deviation" unit="mm" step={0.005} min={0} openMin value={k.junction_deviation_mm} onCommit={(v) => motion({ junction_deviation_mm: v })} />
          </Cell>
          <Cell label="Jerk" tip="How fast the acceleration changes.">
            <NumberField label="Jerk" unit="mm/s³" step={100} min={0} openMin value={k.jerk_mm_s3} onCommit={(v) => motion({ jerk_mm_s3: v })} />
          </Cell>
        </Cells>
      </Section>
      <Section title="Head">
        <div className="dg">
          <HeadDrawing m={m} />
        </div>
        <Cells one>
          <Cell label="Above the tool" tip={'Collet: the collet nut and the spindle.\nDust shoe: the collet, the brush and the plate.'}>
            <Segments
              label="Above the tool"
              value={m.head.shoe ? 'dust_shoe' : m.head.parts.length > 1 ? 'bare_collet' : 'unmodelled'}
              choices={[
                { value: 'bare_collet', label: 'Collet' },
                { value: 'dust_shoe', label: 'Dust shoe' },
                { value: 'unmodelled', label: 'Simple' },
              ]}
              onChange={(preset) => head({ preset })}
            />
          </Cell>
        </Cells>
        <Cells>
          <Cell label="Mount" tip="From the holder face up to the first part.">
            <NumberField label="Mount" unit="mm" step={0.5} min={0} value={m.head.mount_mm} onCommit={(mount_mm) => head({ mount_mm })} />
          </Cell>
          {m.head.shoe && (
            <Cell label="Brush gap" tip="The lowest gap from the tip of the tool up to the brush.">
              <NumberField label="Brush gap" unit="mm" step={1} min={0} value={m.head.shoe.normal_gap_mm} onCommit={(normal_gap_mm) => head({ normal_gap_mm })} />
            </Cell>
          )}
        </Cells>
        <Parts title="Fixed parts" parts={m.head.parts} write={(parts) => head({ parts })} />
        {m.head.shoe && <Parts title="Dust shoe, from the brush up" parts={m.head.shoe.parts} write={(shoe_parts) => head({ shoe_parts })} />}
      </Section>
      <section className="fds">
        <Fold name="machine-dump" title="Read the controller settings" summary="$$">
          {() => <Dump />}
        </Fold>
      </section>
    </>
  );
}

function Parts({ title, parts, write }: { title: string; parts: HeadPart[]; write: (p: HeadPart[]) => void }) {
  const put = (i: number, change: Partial<HeadPart>) => write(parts.map((p, at) => (at === i ? { ...p, ...change } : p)));
  return (
    <>
      <h3>{title}</h3>
      <table className="xyz">
        <thead>
          <tr>
            <th />
            <th>Ø mm</th>
            <th>Height mm</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {parts.map((p, i) => (
            <tr key={p.name + String(i)}>
              <th data-tip={p.kind === 'hard' ? 'Hard. It must not hit the stock.' : 'Soft. It can touch the stock.'}>
                {p.name}
                <i>{p.kind === 'soft' ? 'soft' : ''}</i>
              </th>
              <td>{p.diameter_mm === undefined ? <span className="mut">wide</span> : <NumberField label={`${p.name} diameter`} step={1} min={0} openMin value={p.diameter_mm} onCommit={(v) => v !== null && put(i, { diameter_mm: v })} />}</td>
              <td>{p.diameter_mm === undefined ? null : <NumberField label={`${p.name} height`} step={1} min={0} value={p.height_mm} onCommit={(v) => v !== null && put(i, { height_mm: v })} />}</td>
              <td className="act">{parts.length > 1 && <IconButton icon="x" small label={`Remove ${p.name}`} onClick={() => write(parts.filter((_, at) => at !== i))} />}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <AddPart parts={parts} write={write} />
    </>
  );
}

/** A new part goes to the top, but below a shelf. The person gives its two sizes. */
function AddPart({ parts, write }: { parts: HeadPart[]; write: (p: HeadPart[]) => void }) {
  const [d, setD] = useState<{ diameter: number | null; height: number | null; soft: boolean } | null>(null);
  if (!d) {
    return (
      <button type="button" className="lnk" onClick={() => setD({ diameter: null, height: null, soft: false })}>
        Add a part
      </button>
    );
  }
  const add = () => {
    if (d.diameter === null || d.height === null) return;
    const shelf = parts.findIndex((p) => p.diameter_mm === undefined);
    const at = shelf < 0 ? parts.length : shelf;
    write([...parts.slice(0, at), { name: `Part ${parts.length + 1}`, kind: d.soft ? 'soft' : 'hard', diameter_mm: d.diameter, height_mm: d.height }, ...parts.slice(at)]);
    setD(null);
  };
  return (
    <div className="newp">
      <Cells>
        <Cell label="Diameter">
          <NumberField label="Diameter of the new part" unit="mm" step={1} min={0} openMin value={d.diameter} onCommit={(diameter) => setD({ ...d, diameter })} />
        </Cell>
        <Cell label="Height">
          <NumberField label="Height of the new part" unit="mm" step={1} min={0} openMin value={d.height} onCommit={(height) => setD({ ...d, height })} />
        </Cell>
      </Cells>
      <Segments label="Kind of the new part" value={d.soft ? 'soft' : 'hard'} choices={[{ value: 'hard', label: 'Hard' }, { value: 'soft', label: 'Soft' }]} onChange={(v) => setD({ ...d, soft: v === 'soft' })} />
      <button type="button" className="quiet" disabled={d.diameter === null || d.height === null} onClick={add}>
        Add
      </button>
      <button type="button" className="lnk" onClick={() => setD(null)}>
        Cancel
      </button>
    </div>
  );
}

function HeadDrawing({ m }: { m: MachineData }) {
  const { head: h } = m;
  const fixed = h.parts;
  const shoe = h.shoe;
  const width = Math.max(...[...fixed, ...(shoe?.parts ?? [])].map((p) => p.diameter_mm ?? 0), 1);
  const tall = Math.max(h.mount_mm + fixed.reduce((a, p) => a + p.height_mm, 0), shoe?.parts.reduce((a, p) => a + p.height_mm, 0) ?? 0, 1);
  const height = 170;
  return (
    <Chart height={height} label={`The parts of the head ${h.name}`}>
      {(w) => {
        const k = Math.min((height - 40) / tall, (w * 0.4) / width);
        const stack = (parts: HeadPart[], from: number, cx: number, foot: string) => {
          let z = from;
          return (
            <g>
              <path className="tab" d={`M${cx - (width / 2) * k - 10} ${height - 22}h${width * k + 20}`} />
              <text className="ln" x={cx} y={height - 6} textAnchor="middle">
                {foot}
              </text>
              {parts.map((p, i) => {
                const y = height - 22 - z * k;
                z += p.height_mm;
                const tip = `${p.name}${p.diameter_mm === undefined ? ', wider than the drawing' : `, Ø ${num(p.diameter_mm, 1)}, ${num(p.height_mm, 1)} mm high`}`;
                return p.diameter_mm === undefined ? (
                  <path key={i} className="shelf" data-tip={tip} d={`M${cx - (width / 2) * k - 10} ${y}h${width * k + 20}`} />
                ) : (
                  <rect key={i} className={p.kind === 'soft' ? 'hpart soft' : 'hpart'} data-tip={tip} x={cx - (p.diameter_mm / 2) * k} y={y - p.height_mm * k} width={p.diameter_mm * k} height={Math.max(1, p.height_mm * k)} />
                );
              })}
            </g>
          );
        };
        return (
          <>
            {stack(fixed, h.mount_mm, shoe ? w * 0.27 : w / 2, 'Holder face')}
            {shoe && stack(shoe.parts, 0, w * 0.73, 'Brush end')}
          </>
        );
      }}
    </Chart>
  );
}

function Dump() {
  const [text, setText] = useState('');
  const read = async () => {
    const r = await act('import_machine_settings', { args: { dump: text } });
    if (!r.ok) return;
    setText('');
    say('The machine has the values of the controller.', 'ok');
  };
  return (
    <>
      <textarea className="nt mono" rows={5} aria-label="Controller settings" placeholder="Paste the answer of $$ here" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />
      <button type="button" className="quiet" disabled={!text.trim()} onClick={() => void read()}>
        Read the settings
      </button>
    </>
  );
}
