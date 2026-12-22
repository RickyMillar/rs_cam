import { Select, Switch } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import type { DressupField } from './detail';
import type { ParamValue } from './params';
import { choiceLabel, labelOf, stepOf, unitOf } from './vocab';

export function DressupControl({ field, onChange }: { field: DressupField; onChange: (v: ParamValue) => void }) {
  const label = labelOf(field.name);
  if (field.type === 'bool') return <Switch label={label} on={field.value === true} onChange={onChange} />;
  if (field.type.startsWith('enum:')) {
    const choices = field.type
      .slice(5)
      .split('|')
      .map((v) => ({ value: v, label: choiceLabel(v) }));
    return <Select label={label} value={String(field.value ?? '')} choices={choices} onChange={onChange} />;
  }
  // The engine takes `off`, `auto` (the depth that the vendor gives) or a depth.
  if (field.name === 'max_depth_of_cut' && typeof field.value !== 'number') {
    return (
      <Select
        label={label}
        value={field.value === 'auto' ? 'auto' : 'off'}
        choices={[
          { value: 'off', label: 'Off' },
          { value: 'auto', label: 'From the vendor' },
          { value: 'set', label: 'Set a depth' },
        ]}
        onChange={(v) => onChange(v === 'set' ? 1 : v)}
      />
    );
  }
  return (
    <NumberField
      name={field.name}
      label={label}
      unit={unitOf(field.name)}
      step={stepOf(field.name)}
      min={field.range?.min ?? null}
      max={field.range?.max ?? null}
      openMin={field.range?.min_exclusive ?? false}
      value={typeof field.value === 'number' ? field.value : null}
      empty={typeof field.value === 'string' ? choiceLabel(field.value) : 'Auto'}
      clearable={field.optional}
      onCommit={onChange}
    />
  );
}
