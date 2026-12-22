/** The choices of the 3D view. */

import { num } from '../lib/format';
import { ui, useUi } from '../state/ui';
import { Segments } from '../ui/controls';
import { DEVIATION_RANGE } from './bodies';
import type { BulkRead } from './bulkCache';

export function ViewBar({ stock, high }: { stock: BulkRead; high: number }) {
  const ws = useUi((s) => s.ws);
  const look = useUi((s) => s.look);
  const paths = useUi((s) => s.paths);
  const colour = useUi((s) => s.colour);
  const rapids = useUi((s) => s.rapids);
  const work = ws === 'toolpaths' || ws === 'readiness';
  const measured = stock.data?.has('deviation') ?? false;
  return (
    <div id="vb" className="p">
      <div className="vr">
        {work && (
          <span className="tg">
            Show
            <Segments
              label="Show"
              value={look}
              onChange={(v) => ui.set({ look: v })}
              choices={[
                { value: 'finished', label: 'Finished' },
                { value: 'after', label: 'After', tip: 'The stock after the selected toolpath' },
                { value: 'before', label: 'Before', tip: 'The stock before the selected toolpath' },
                { value: 'model', label: 'Model' },
              ]}
            />
          </span>
        )}
        {work && look !== 'finished' && (
          <span className="tg">
            Toolpaths
            <Segments
              label="Toolpaths"
              value={paths}
              onChange={(v) => ui.set({ paths: v })}
              choices={[
                { value: 'selected', label: 'Selected' },
                { value: 'all', label: 'All' },
              ]}
            />
          </span>
        )}
        {ws === 'setup' && <SetupChoices />}
        {ws !== 'setup' && (
          <span className="tg">
            Colour
            <Segments
              label="Colour"
              value={colour}
              onChange={(v) => ui.set({ colour: v })}
              choices={[
                { value: 'wood', label: 'Wood' },
                { value: 'deviation', label: 'Deviation' },
                { value: 'height', label: 'Height' },
              ]}
            />
          </span>
        )}
        {ws !== 'setup' && (
          <button type="button" className="hidep" aria-pressed={rapids} data-tip="Show or hide the rapid moves" onClick={() => ui.set({ rapids: !rapids })}>
            {rapids ? 'Hide rapids' : 'Show rapids'}
          </button>
        )}
        <button type="button" className="hidep" data-tip="Hide the panels" onClick={() => ui.set({ clean: true })}>
          Hide panels<kbd>H</kbd>
        </button>
      </div>
      {ws !== 'setup' && look !== 'model' && colour === 'deviation' && (
        <div className="lg">
          {measured ? (
            <>
              <span>{`−${DEVIATION_RANGE} mm, cut too deep`}</span>
              <i className="g-dev" />
              <span>{`+${DEVIATION_RANGE} mm, stock left`}</span>
            </>
          ) : (
            <span>The deviation is not measured for this stock.</span>
          )}
        </div>
      )}
      {ws !== 'setup' && look !== 'model' && colour === 'height' && (
        <div className="lg">
          <span>Z 0</span>
          <i className="g-h" />
          <span>{`Z ${num(high, 1)} mm`}</span>
        </div>
      )}
    </div>
  );
}

const KINDS = [
  { value: 'models', label: 'Models' },
  { value: 'obstacles', label: 'Obstacles' },
  { value: 'pins', label: 'Pins' },
  { value: 'changes', label: 'Stock changes' },
];

function SetupChoices() {
  const look = useUi((s) => s.stockLook);
  const off = useUi((s) => s.noShow);
  return (
    <>
      <span className="tg">
        Stock
        <Segments
          label="Stock"
          value={look}
          onChange={(v) => ui.set({ stockLook: v })}
          choices={[
            { value: 'clear', label: 'Clear' },
            { value: 'solid', label: 'Solid' },
            { value: 'off', label: 'Off' },
          ]}
        />
      </span>
      <span className="tg">
        Show
        <span className="seg" role="group" aria-label="Show">
          {KINDS.map((k) => (
            <button type="button" key={k.value} aria-pressed={!off.includes(k.value)} onClick={() => ui.set({ noShow: off.includes(k.value) ? off.filter((q) => q !== k.value) : [...off, k.value] })}>
              {k.label}
            </button>
          ))}
        </span>
      </span>
    </>
  );
}
