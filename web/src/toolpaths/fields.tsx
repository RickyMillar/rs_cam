/** The generic form: one control for each parameter of an operation, from the schema of the engine. */

import type { Snapshot, Toolpath } from '../api/types';
import { plural } from '../lib/format';
import { useSnap } from '../state/server';
import { Cell, Select, Switch } from '../ui/controls';
import { IconButton } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import { type OperationSchema, type ParamDef, type Params, type ParamValue, setParam } from './params';
import { choiceLabel, labelOf, type Place, placeOfParam, stepOf, unitOf } from './vocab';

export interface FieldProps {
  t: Toolpath;
  def: ParamDef;
  value: ParamValue | undefined;
  onDraft?: ((v: number | null) => void) | undefined;
}

const NUMBER = /^(option<)?(f64|u32|usize)>?$/;

export function isNumber(def: ParamDef): boolean {
  return NUMBER.test(def.type) && !/_(tool|model)_id$/.test(def.name);
}

/** What the engine says about a parameter, for the hover text. */
export function tipOf(def: ParamDef): string {
  const { range } = def;
  const unit = unitOf(def.name);
  const low = range?.min ?? null;
  const high = range?.max ?? null;
  const span =
    low !== null && high !== null
      ? `${low} to ${high} ${unit}`
      : low !== null
        ? range?.min_exclusive
          ? `More than ${low} ${unit}`
          : `${low} ${unit} or more`
        : '';
  return [labelOf(def.name), def.description ?? '', span.trim()].filter(Boolean).join('\n');
}

export function ParamNumber({ t, def, value, onDraft }: FieldProps) {
  const integer = !def.type.includes('f64');
  return (
    <NumberField
      name={def.name}
      label={labelOf(def.name)}
      unit={unitOf(def.name)}
      step={integer ? Math.max(1, stepOf(def.name)) : stepOf(def.name)}
      integer={integer}
      min={def.range?.min ?? (integer ? 0 : null)}
      max={def.range?.max ?? null}
      openMin={def.range?.min_exclusive ?? false}
      value={typeof value === 'number' ? value : null}
      clearable={def.type.startsWith('option')}
      {...(onDraft ? { onDraft } : {})}
      onCommit={(v) => void setParam(t, def.name, v)}
    />
  );
}

function refer(snap: Snapshot, def: ParamDef): { value: string; label: string }[] {
  const items = def.name.endsWith('_tool_id') ? snap.tools.map((q) => ({ value: `${q.id}`, label: `T${q.number} ${q.name}` })) : snap.models.map((m) => ({ value: `${m.id}`, label: m.name }));
  return [{ value: '', label: 'None' }, ...items];
}

export function ParamControl(props: FieldProps) {
  const { t, def, value } = props;
  const snap = useSnap();
  const write = (v: ParamValue) => void setParam(t, def.name, v);
  if (def.type === 'bool') return <Switch label={labelOf(def.name)} on={value === true} onChange={write} />;
  if (def.type.startsWith('enum:')) {
    const choices = def.type
      .slice(5)
      .split('|')
      .map((v) => ({ value: v, label: choiceLabel(v) }));
    return <Select label={labelOf(def.name)} value={String(value ?? '')} choices={choices} onChange={write} />;
  }
  if (isNumber(def)) return <ParamNumber {...props} />;
  if (/_(tool|model)_id$/.test(def.name)) {
    return <Select label={labelOf(def.name)} value={value === null || value === undefined ? '' : `${String(value)}`} choices={refer(snap, def)} onChange={(v) => write(v === '' ? null : Number(v))} />;
  }
  if (Array.isArray(value)) {
    return (
      <span className="rg">
        <span>{value.length ? plural(value.length, 'point') : 'None'}</span>
        {value.length > 0 && <IconButton icon="x" small label={`Clear ${labelOf(def.name)}`} onClick={() => write([])} />}
      </span>
    );
  }
  return <span className="ro">{value === null || value === undefined ? 'Not set' : JSON.stringify(value)}</span>;
}

export function ParamCell(props: FieldProps & { label?: string }) {
  return (
    <Cell label={props.label ?? labelOf(props.def.name)} tip={tipOf(props.def)}>
      <ParamControl {...props} />
    </Cell>
  );
}

/** The parameters that the operation has at a place of the inspector. */
export function defsAt(schema: OperationSchema, p: Params, place: Place, skip: readonly string[] = []): ParamDef[] {
  return schema.params.filter((d) => d.name in p.operation.params && placeOfParam(d.name) === place && !skip.includes(d.name));
}

export function ParamCells({ t, p, defs }: { t: Toolpath; p: Params; defs: readonly ParamDef[] }) {
  // Two columns when each name is short, else one.
  const one = defs.some((d) => labelOf(d.name).length > 15 || (d.type.startsWith('enum:') && d.type.length > 32) || /_(tool|model)_id$/.test(d.name));
  return (
    <div className={one ? 'cells one1' : 'cells'}>
      {defs.map((d) => (
        <ParamCell key={d.name} t={t} def={d} value={p.operation.params[d.name]} />
      ))}
    </div>
  );
}
