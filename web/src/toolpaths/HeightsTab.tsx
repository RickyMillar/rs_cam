import { useEffect } from 'react';
import { callTool } from '../api/client';
import type { Snapshot, Toolpath } from '../api/types';
import { plain } from '../lib/words';
import { act } from '../state/act';
import { useRead } from '../state/reads';
import { drafts } from '../view/drafts';
import { Cell, Cells, Message, Section, Segments, Select } from '../ui/controls';
import { NumberField } from '../ui/NumberField';
import type { Detail } from './detail';
import { HeightsDrawing } from './HeightsDrawing';
import type { Floor, OperationSchema, Params } from './params';

interface FloorVariant {
  from: string;
  field: string;
  label: string;
  description: string;
  key: boolean;
  range?: { min?: number; min_exclusive?: boolean; max?: number } | null;
}

export function HeightsTab({ snap, t, p, schema, detail, tall }: { snap: Snapshot; t: Toolpath; p: Params; schema: OperationSchema; detail: Detail | null; tall: boolean }) {
  const setup = snap.setups.find((s) => s.id === t.setup_id);
  const thick = setup?.stock[2] ?? snap.project.stock[2];
  // The engine says where the top comes from. Then the stock bottom is known also without the detail read.
  const bottom = detail?.stock_bottom_z ?? (p.heights.top_from === 'auto: stock top' && p.heights.top_z !== null ? p.heights.top_z - thick : null);
  useEffect(() => () => drafts.set({ planes: [] }), [t.id]);
  const floor = schema.floor as { variants?: FloorVariant[] } | null | undefined;
  return (
    <>
      <Section title="Heights">
        <HeightsDrawing t={t} p={p} detail={detail} bottom={bottom} thick={thick} height={tall ? 320 : 250} />
        {p.heights.top_from && <Message>{`Top: ${p.heights.top_from.replace('auto: ', 'auto, ')}`}</Message>}
        {p.heights.floor_refusal && <Message tone="warn">{plain(p.heights.floor_refusal)}</Message>}
      </Section>
      {p.heights.floor && floor?.variants && <FloorSection t={t} floor={p.heights.floor} variants={floor.variants} label={p.heights.floor_label} />}
      <Shoe snap={snap} t={t} detail={detail} />
    </>
  );
}

function FloorSection({ t, floor, variants, label }: { t: Toolpath; floor: Floor; variants: FloorVariant[]; label: string | null }) {
  const now = variants.find((v) => v.from === floor.from);
  const value = now ? (floor as unknown as Record<string, unknown>)[now.field] : null;
  const write = (f: Record<string, unknown>) => void act('set_toolpath_floor', { toolpath_id: t.id, args: { floor: f } });
  // A floor that names an item needs a pick, so it is in the list only when it is the floor now.
  const open = variants.filter((v) => !v.key || v.from === floor.from);
  return (
    <Section title="Floor of the cut">
      <Cells one>
        <Cell label="Measured from" tip={now?.description}>
          <Select
            label="Floor measured from"
            value={floor.from}
            choices={open.map((v) => ({ value: v.from, label: v.label }))}
            onChange={(from) => {
              const next = variants.find((v) => v.from === from);
              if (next) write({ from, [next.field]: typeof value === 'number' ? value : 0 });
            }}
          />
        </Cell>
        {now && typeof value === 'number' && (
          <Cell label={now.field === 'depth' ? 'Depth below it' : 'Height'} tip={now.description}>
            <NumberField
              name="floor"
              label="Floor depth"
              unit="mm"
              step={0.5}
              value={value}
              min={now.range?.min ?? null}
              openMin={now.range?.min_exclusive ?? false}
              onCommit={(v) => v !== null && write({ ...floor, [now.field]: v })}
            />
          </Cell>
        )}
      </Cells>
      {label && <Message>{label}</Message>}
    </Section>
  );
}

interface ShoePlan {
  toolpath_index: number;
  setting: { mode: 'auto' | 'gap' | 'raised' | 'off'; gap_mm?: number | null };
  needed_gap_mm: number | null;
  gap_too_low: boolean;
  resolved: unknown;
}

function Shoe({ snap, t, detail }: { snap: Snapshot; t: Toolpath; detail: Detail | null }) {
  const plan = useRead('machine/shoe', `${snap.project.revision}/${snap.sim.key}`, () =>
    callTool<{ shoe_plan?: ShoePlan[]; head?: { shoe?: unknown } }>('inspect_machine'),
  ).data;
  const row = plan?.shoe_plan?.find((s) => s.toolpath_index === t.index);
  if (!plan?.head?.shoe || !row) return null;
  const setting = detail?.shoe ?? row.setting;
  const write = (args: Record<string, unknown>) => void act('set_toolpath_shoe', { toolpath_id: t.id, args });
  return (
    <Section title="Dust shoe">
      <div className="lr1">
        <Segments
          label="Dust shoe"
          value={setting.mode}
          choices={[
            { value: 'auto', label: 'Auto', tip: 'The engine sets the gap.' },
            { value: 'gap', label: 'Gap', tip: 'You set the gap.' },
            { value: 'raised', label: 'Raised' },
            { value: 'off', label: 'Off' },
          ]}
          onChange={(mode) => write(mode === 'gap' ? { mode, gap_mm: setting.gap_mm ?? row.needed_gap_mm ?? 0 } : { mode })}
        />
        {setting.mode === 'gap' && (
          <NumberField label="Shoe gap" unit="mm" step={0.5} value={setting.gap_mm ?? null} onCommit={(v) => v !== null && write({ mode: 'gap', gap_mm: v })} />
        )}
      </div>
      {row.gap_too_low && <Message tone="warn">The gap is less than the {row.needed_gap_mm} mm that the cut needs</Message>}
    </Section>
  );
}
