/** The output of the project: the controller, and the values that each program uses. */

import type { Snapshot } from '../api/types';
import { num } from '../lib/format';
import { edit } from '../state/edits';
import { Cell, Cells, Message, Section, Select, Switch } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import { useOutput } from './data';
import { Head } from './Head';

export function OutputItem({ snap }: { snap: Snapshot }) {
  const read = useOutput(snap);
  const o = read.data;
  const label = o?.formats.find((f) => f.value === o.format)?.label;
  return (
    <>
      <Head name="Output" sub={label ?? ''} />
      {o ? (
        <Section title="Program">
          <Cells one>
            <Cell label="Controller">
              <Select label="Controller" value={o.format} choices={o.formats} onChange={(format) => void edit({ edit: 'post', format })} />
            </Cell>
            <Cell label="Safe Z" tip="The height of the rapid moves.">
              <NumberField label="Safe Z" unit="mm" step={0.5} min={0} openMin value={o.safe_z_mm} onCommit={(v) => v !== null && void edit({ edit: 'post', safe_z: v })} />
            </Cell>
            <Cell label="Spindle speed" tip="For an operation that states none.">
              <NumberField label="Spindle speed" unit="rpm" step={100} integer min={0} openMin value={o.spindle_rpm} onCommit={(v) => v !== null && void edit({ edit: 'post', spindle_rpm: v })} />
            </Cell>
            <Cell label="Rapid moves as G1" tip="The machine then moves in a straight line at the feed rate below.">
              <Switch label="Rapid moves as G1" on={o.safe_rapids} onChange={(on) => void edit({ edit: 'post', high_feedrate_mode: on })} />
            </Cell>
            {o.safe_rapids && (
              <Cell label="Feed rate of the rapid moves">
                <NumberField label="Feed rate of the rapid moves" unit="mm/min" step={100} min={0} openMin value={o.high_feed_mm_min} onCommit={(v) => v !== null && void edit({ edit: 'post', high_feedrate: v })} />
              </Cell>
            )}
          </Cells>
          {o.safe_z_in_use_mm !== o.safe_z_mm && <Message>{`The engine uses ${num(o.safe_z_in_use_mm, 2)} mm, because the safe Z is too near to the stock.`}</Message>}
        </Section>
      ) : (
        <section>
          <Message icon={read.error ? 'bad' : 'busy'}>{read.error ?? 'The output loads'}</Message>
        </section>
      )}
    </>
  );
}
