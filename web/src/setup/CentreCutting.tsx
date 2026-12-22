/** Does the tool cut at its centre? The engine asks for this fact before an operation that plunges. */

import { useState } from 'react';
import { Cell, Cells, Select } from '../ui/controls';
import { NumberField } from '../ui/NumberField';

interface Centre {
  centre_core_diameter_mm: number;
  blade_protrusion_mm: number;
}

/** The project file wraps the fact in how it is known: `{stated: "yes"}`, or `{catalogue: {value, source}}`. */
export function centreOf(fact: unknown): 'yes' | Centre | null {
  if (fact === 'yes') return 'yes';
  if (!fact || typeof fact !== 'object') return null;
  if ('centre_core_diameter_mm' in fact) return fact as Centre;
  for (const v of Object.values(fact)) {
    const found = centreOf(v);
    if (found) return found;
  }
  return null;
}

export function CentreCutting({ fact, write }: { fact: unknown; write: (value: 'yes' | Centre | null) => void }) {
  const now = centreOf(fact);
  const [asks, setAsks] = useState(false);
  const [core, setCore] = useState<number | null>(null);
  const [blade, setBlade] = useState<number | null>(null);
  const known = now !== null && now !== 'yes' ? now : null;
  const no = asks || known !== null;
  // The engine takes the two measured sizes together, so the first one waits for the second.
  const size = (c: number | null, b: number | null) => {
    setCore(c);
    setBlade(b);
    if (c === null || b === null) return;
    setAsks(false);
    write({ centre_core_diameter_mm: c, blade_protrusion_mm: b });
  };
  const shownCore = known?.centre_core_diameter_mm ?? core;
  const shownBlade = known?.blade_protrusion_mm ?? blade;
  return (
    <Cells one>
      <Cell label="Cuts at its centre" tip="An operation that plunges needs this fact.">
        <Select
          label="Cuts at its centre"
          value={no ? 'no' : (now ?? 'unknown') === 'yes' ? 'yes' : 'unknown'}
          choices={[
            { value: 'unknown', label: 'Not known' },
            { value: 'yes', label: 'Yes' },
            { value: 'no', label: 'No' },
          ]}
          onChange={(v) => {
            setAsks(v === 'no');
            if (v !== 'no') write(v === 'yes' ? 'yes' : null);
          }}
        />
      </Cell>
      {no && (
        <>
          <Cell label="Centre core diameter">
            <NumberField label="Centre core diameter" unit="mm" step={0.05} min={0} openMin empty="Set it" value={shownCore} onCommit={(v) => size(v, shownBlade)} />
          </Cell>
          <Cell label="Blade protrusion">
            <NumberField label="Blade protrusion" unit="mm" step={0.05} min={0} openMin empty="Set it" value={shownBlade} onCommit={(v) => size(shownCore, v)} />
          </Cell>
        </>
      )}
    </Cells>
  );
}
