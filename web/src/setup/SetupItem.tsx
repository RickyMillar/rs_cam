/** One setup: the face that points up, the work zero, the obstacles and the stock changes. */

import type { Setup, Snapshot } from '../api/types';
import type { SetupDetail } from './doors';
import { plural, upperFirst } from '../lib/format';
import { start } from '../state/act';
import { edit } from '../state/edits';
import { isBusy, toolpathOf } from '../state/server';
import { openDialog, say, type SetupItem as Item, ui } from '../state/ui';
import { Cell, Cells, Fold, IconButton, Message, Section, Segments, Select, State, Switch } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { NumberField } from '../ui/NumberField';
import { type Obstacle, onSetup, type StockChange, type StockInfo, useSetupDetail, useStock, type Vec3 } from './data';
import { FacePicker } from './FaceCube';
import { ActRow, Head } from './Head';
import { Plan } from './Plan';
import { back, type Box, moved, shownBox } from './shapes';
import { sizeText } from './StockItem';
import { changeLine, obstacleLine, ZERO_XY, ZERO_Z } from './words';

/** How many toolpaths of the setup have a current result. */
export function setupState(snap: Snapshot, setup: Setup): { tone: 'ok' | 'warn' | 'unk'; word: string } {
  const list = setup.toolpath_ids.map((id) => toolpathOf(snap, id)).filter((t) => t?.enabled);
  const done = list.filter((t) => t?.state === 'done').length;
  if (!list.length) return { tone: 'unk', word: 'No toolpaths' };
  if (done === list.length) return { tone: 'ok', word: `All ${done} toolpaths current` };
  return { tone: done ? 'warn' : 'unk', word: `${done} of ${list.length} toolpaths current` };
}

export function SetupItem({ snap, setup }: { snap: Snapshot; setup: Setup }) {
  const stock = useStock(snap).data;
  const detail = useSetupDetail(snap, setup.id).data;
  const { tone, word } = setupState(snap, setup);
  const list = setup.toolpath_ids.map((id) => toolpathOf(snap, id)).filter((t) => t?.enabled);
  const generate = () => {
    for (const t of list) if (t && t.state !== 'done') void start('generate_toolpath', { toolpath_id: t.id });
  };
  const size = snap.project.stock;
  const turned = setup.stock.some((v, i) => Math.abs(v - (size[i] ?? v)) > 1e-6);
  return (
    <>
      <Head
        name={setup.name}
        sub={detail?.flip ?? `${upperFirst(setup.face_up)} face up${setup.z_rotation === '0' ? '' : `, turned ${setup.z_rotation}°`}`}
        onRename={(name) => void edit({ edit: 'rename_setup', id: setup.id, name })}
        right={
          <button type="button" className="quiet" disabled={isBusy(snap) || !list.some((t) => t?.state !== 'done')} onClick={generate}>
            Generate setup
          </button>
        }
        state={<State tone={tone}>{word}</State>}
      />
      <Section title="Face up">
        <FacePicker value={setup.face_up} onPick={(face_up) => void onSetup(setup, 'set_setup_face', { face_up })} />
        <Cells one>
          <Cell label="Z rotation" tip="It turns the stock on the table.">
            <Segments
              label="Z rotation"
              value={setup.z_rotation}
              choices={['0', '90', '180', '270'].map((v) => ({ value: v, label: `${v}°` }))}
              onChange={(z_rotation) => void onSetup(setup, 'set_setup_rotation', { z_rotation })}
            />
          </Cell>
        </Cells>
        {turned && <p className="hint">The stock lies {sizeText(setup.stock)} in this setup.</p>}
      </Section>
      {detail && <WorkZero key={setup.id} setup={setup} detail={detail} pins={stock?.alignment_pins.length ?? 0} />}
      <Obstacles setup={setup} stock={stock} detail={detail} />
      <Changes snap={snap} setup={setup} stock={stock} detail={detail} />
      <section className="fds">
        {detail && <Models snap={snap} setup={setup} detail={detail} />}
        {snap.setups.length === 1 && (
          <ActRow icon={<Icon name="plus" />} label="Make the job two-sided" tip="Adds a setup with the bottom face up." onClick={() => void edit({ edit: 'setup_two_sided' })} />
        )}
        {snap.setups.length > 1 && <ActRow icon={<Icon name="x" />} label="Delete setup" onClick={() => removeSetup(setup)} />}
      </section>
    </>
  );
}

function removeSetup(setup: Setup) {
  const n = setup.toolpath_ids.length;
  const run = () => {
    void edit({ edit: 'remove_setup', id: setup.id }).then((r) => {
      if (r.ok) ui.set({ item: { kind: 'stock' }, setup: null });
    });
  };
  if (!n) return run();
  openDialog({ kind: 'ask', title: `Delete ${setup.name}?`, text: `${n === 1 ? 'Its toolpath goes' : `Its ${n} toolpaths go`} also. Ctrl Z puts it back.`, accept: 'Delete setup', run });
}

function WorkZero({ setup, detail, pins }: { setup: Setup; detail: SetupDetail; pins: number }) {
  const { datum } = detail;
  const [kind, offset] = datum.z.split(':');
  const write = (change: Partial<SetupDetail['datum']>) => void edit({ edit: 'setup_datum', id: setup.id, ...datum, ...change });
  const [w, d] = setup.stock;
  const corners: [string, number, number][] = [
    ['corner_fl', 0, 0],
    ['corner_fr', w, 0],
    ['corner_bl', 0, d],
    ['corner_br', w, d],
    ['center', w / 2, d / 2],
  ];
  return (
    <Section title="Work zero">
      <div className="dg">
        <Plan
          size={[w, d]}
          height={150}
          label="The work zero on the stock, from above"
          pins={datum.xy === 'pins' ? detail.pins.map((p, i) => ({ ...p, tip: `Pin ${i + 1}` })) : []}
        >
          {(s) => (
            <>
              {corners.map(([value, x, y]) => (
                <circle
                  key={value}
                  className={value === datum.xy ? 'zd on' : 'zd'}
                  cx={s.X(x)}
                  cy={s.Y(y)}
                  r={6}
                  data-tip={`${ZERO_XY.find((z) => z.value === value)?.label}\nClick to put X0 Y0 here.`}
                  onClick={() => write({ xy: value })}
                />
              ))}
              {detail.zero && <path className="zln" d={`M${s.X(detail.zero[0])} ${s.Y(detail.zero[1])}h26m-5-4l5 4-5 4M${s.X(detail.zero[0])} ${s.Y(detail.zero[1])}v-26m-4 5l4-5 4 5`} />}
            </>
          )}
        </Plan>
      </div>
      <Cells one>
        <Cell label="X and Y">
          <Select label="X and Y of the work zero" value={datum.xy} choices={ZERO_XY} onChange={(xy) => write({ xy })} />
        </Cell>
        <Cell label="Z">
          <Select label="Z of the work zero" value={kind ?? ''} choices={ZERO_Z} onChange={(z) => write({ z: z === 'offset' ? 'offset:0' : z })} />
        </Cell>
        {kind === 'offset' && (
          <Cell label="Z offset">
            <NumberField label="Z offset" unit="mm" step={0.1} value={Number(offset)} onCommit={(v) => write({ z: `offset:${v}` })} />
          </Cell>
        )}
      </Cells>
      {datum.xy === 'pins' && pins === 0 && <Message tone="bad">The work zero reads the alignment pins, and the project has none.</Message>}
      <Notes value={datum.notes} onCommit={(notes) => write({ notes })} label="Notes" placeholder="Notes for the setup sheet" />
    </Section>
  );
}

function Notes(props: { value: string; label: string; placeholder: string; onCommit: (v: string) => void }) {
  return (
    <textarea
      key={props.value}
      className="nt"
      rows={2}
      aria-label={props.label}
      placeholder={props.placeholder}
      defaultValue={props.value}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'Escape') {
          e.currentTarget.value = props.value;
          e.currentTarget.blur();
        }
      }}
      onBlur={(e) => e.target.value.trim() !== props.value && props.onCommit(e.target.value.trim())}
    />
  );
}

function ItemRow(props: { item: Item; name: string; line: string; on: boolean; onToggle: (on: boolean) => void; onDelete: () => void }) {
  return (
    <div className={props.on ? 'ir' : 'ir off'}>
      <Switch label={`${props.name} in use`} text="" on={props.on} onChange={props.onToggle} />
      <button type="button" className="nm1" onClick={() => ui.set({ item: props.item })}>
        <b>{props.name}</b>
        <span>{props.line}</span>
      </button>
      <IconButton icon="x" small label={`Delete ${props.name}`} onClick={props.onDelete} />
    </div>
  );
}

export function obstaclesOf(stock: StockInfo | null, setup: Setup): Obstacle[] {
  return stock?.obstacles.find((s) => s.setup_id === setup.id)?.obstacles ?? [];
}

export function changesOf(stock: StockInfo | null, setup: Setup): StockChange[] {
  return stock?.stock_changes.filter((c) => c.setup_id === setup.id) ?? [];
}

/** A box beside the stock. The person gives it the size of the real clamp. */
export function firstBox(setup: Setup, shift: Vec3): Box {
  const [, d, h] = setup.stock;
  return moved({ min: [-40, d / 2 - 20, 0], max: [-10, d / 2 + 20, h] }, back(shift));
}

async function addObstacle(setup: Setup, shift: Vec3, known: Obstacle[]) {
  const r = await onSetup(setup, 'add_obstacle', { kind: 'box', ...firstBox(setup, shift) });
  if (r.ok) ui.set({ item: { kind: 'obstacle', setup: setup.id, id: idOf(r.result, known) } });
}

/** The id that the tool gives, else the next one. */
export function idOf(result: unknown, known: readonly { id: number }[]): number {
  const whole = result as Record<string, unknown> | null;
  const r = { ...whole, ...(whole?.['applied'] as object | null) } as Record<string, unknown>;
  for (const key of ['obstacle_id', 'change_id', 'id']) if (typeof r[key] === 'number') return r[key] as number;
  return Math.max(-1, ...known.map((k) => k.id)) + 1;
}

function Obstacles({ setup, stock, detail }: { setup: Setup; stock: StockInfo | null; detail: SetupDetail | null }) {
  const list = obstaclesOf(stock, setup);
  const boxes = list.flatMap((o) => {
    const b = detail && shownBox(o, detail.obstacles, detail.shift);
    return b ? [{ key: String(o.id), x: b.min[0], y: b.min[1], w: b.max[0] - b.min[0], d: b.max[1] - b.min[1], css: o.enabled ? 'obsr' : 'obsl', tip: o.name, clear: o.enabled ? o.clearance : 0 }] : [];
  });
  return (
    <Section
      title="Obstacles"
      extra={
        <button type="button" className="lnk ad" disabled={!detail} onClick={() => detail && void addObstacle(setup, detail.shift, list)}>
          <Icon name="plus" />
          Add
        </button>
      }
    >
      {boxes.length > 0 && (
        <div className="dg">
          <Plan size={[setup.stock[0], setup.stock[1]]} height={130} label="The obstacles from above" boxes={boxes} />
        </div>
      )}
      {list.map((o) => (
        <ItemRow
          key={o.id}
          item={{ kind: 'obstacle', setup: setup.id, id: o.id }}
          name={o.name}
          line={obstacleLine(o)}
          on={o.enabled}
          onToggle={(enabled) => void onSetup(setup, 'edit_obstacle', { obstacle_id: o.id, enabled })}
          onDelete={() => void onSetup(setup, 'remove_obstacle', { obstacle_id: o.id })}
        />
      ))}
      {list.length === 0 && <p className="mut em">None</p>}
    </Section>
  );
}

async function addChange(snap: Snapshot, setup: Setup, shift: Vec3, known: StockChange[]) {
  const flat = snap.models.find((m) => !m.has_mesh && !m.error);
  const mesh = snap.models.find((m) => m.has_mesh);
  if (!flat && !mesh) return say('A stock change needs a model or a drawing. Import one first.', 'warn');
  const shape = flat ? { kind: 'outline_extrude', model_ids: [flat.id], z_bottom: -shift[2], z_top: setup.stock[2] - shift[2] } : { kind: 'model', model_ids: [mesh?.id] };
  // It starts off, so that the stock stays the same until the shape is correct.
  const r = await onSetup(setup, 'add_stock_change', { op: 'add', enabled: false, ...shape });
  if (r.ok) ui.set({ item: { kind: 'change', setup: setup.id, id: idOf(r.result, known) } });
}

function Changes({ snap, setup, stock, detail }: { snap: Snapshot; setup: Setup; stock: StockInfo | null; detail: SetupDetail | null }) {
  const list = changesOf(stock, setup);
  return (
    <Section
      title="Stock changes"
      extra={
        <button type="button" className="lnk ad" disabled={!detail} data-tip="Wood or resin that you add or remove before this setup" onClick={() => detail && void addChange(snap, setup, detail.shift, list)}>
          <Icon name="plus" />
          Add
        </button>
      }
    >
      {list.map((c) => (
        <ItemRow
          key={c.id}
          item={{ kind: 'change', setup: setup.id, id: c.id }}
          name={c.name}
          line={changeLine(c)}
          on={c.enabled}
          onToggle={(enabled) => void onSetup(setup, 'edit_stock_change', { change_id: c.id, enabled })}
          onDelete={() => void onSetup(setup, 'remove_stock_change', { change_id: c.id })}
        />
      ))}
      {list.length === 0 && <p className="mut em">None</p>}
    </Section>
  );
}

function Models({ snap, setup, detail }: { snap: Snapshot; setup: Setup; detail: SetupDetail }) {
  const all = snap.models.map((m) => m.id);
  const own = detail.models ?? all;
  const flip = (id: number) => void edit({ edit: 'setup_models', id: setup.id, models: own.includes(id) ? own.filter((m) => m !== id) : [...own, id] });
  return (
    <Fold name="setup-models" title="Models" summary={own.length === all.length ? 'All models' : `${own.length} of ${plural(all.length, 'model')}`}>
      {() =>
        snap.models.map((m) => (
          <label className="ck rw" key={m.id}>
            <input type="checkbox" checked={own.includes(m.id)} onChange={() => flip(m.id)} />
            <span>{m.name}</span>
          </label>
        ))
      }
    </Fold>
  );
}

