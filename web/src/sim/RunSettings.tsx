/** The settings of the next simulation. */

import type { Snapshot } from '../api/types';
import { act } from '../state/act';
import { Cell, Cells, Section, Segments } from '../ui/controls';
import { NumberField } from '../ui/NumberField';

export function RunSettings({ snap }: { snap: Snapshot }) {
  const { feed_modulation: mode, sim_resolution_mm: cell } = snap.project;
  if (mode === undefined && cell === undefined) return null;
  return (
    <Section title="Settings of the run">
      <Cells one>
        {cell !== undefined && (
          <Cell label="Cell size" tip={'A smaller cell shows finer detail and takes more time and memory.\nEmpty: the engine chooses it from the tools.'}>
            <NumberField label="Cell size" unit="mm" step={0.05} value={cell} empty="Auto" clearable onCommit={(v) => void act('set_simulation_resolution', { args: v === null ? {} : { resolution_mm: v } })} />
          </Cell>
        )}
        {mode !== undefined && (
          <Cell label="Feed from the simulation">
            <Segments
              label="Feed from the simulation"
              value={mode}
              choices={[
                { value: 'off', label: 'Off', tip: 'No simulation changes a feed rate.' },
                { value: 'cap_only', label: 'Lower only', tip: 'A simulation lowers a feed rate where a limit is exceeded.' },
                { value: 'full', label: 'Full', tip: 'A simulation sets each move to the highest feed rate that every limit allows.' },
              ]}
              onChange={(v) => void act('set_feed_modulation', { args: { mode: v } })}
            />
          </Cell>
        )}
      </Cells>
    </Section>
  );
}
