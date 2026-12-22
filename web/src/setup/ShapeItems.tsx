/** The panels of an obstacle and of a stock change. */

import { useEffect, useState } from 'react';
import type { Setup, Snapshot } from '../api/types';
import { ui } from '../state/ui';
import { Cell, Cells, Message, Section, Segments, Select, Switch } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { NumberField } from '../ui/NumberField';
import { type ChangeShape, type Obstacle, type ObstacleShape, onSetup, type StockChange, useMaterials, useSetupDetail, useStock, type Vec3 } from './data';
import { ActRow, BackTo, Head } from './Head';
import { Plan } from './Plan';
import type { SetupDetail } from './doors';
import { boxOf, modelIds, moved, shownBox, stockText } from './shapes';
import { changesOf, firstBox, obstaclesOf } from './SetupItem';
import { setLive } from './scene';

const AXES = [
  ['X', 0],
  ['Y', 1],
  ['Z', 2],
] as const;

/** The models that a shape can read. A mesh gives a body, and a drawing gives outlines. */
function ModelPick(props: { snap: Snapshot; mesh: boolean; value: number[]; onPick: (ids: number[]) => void }) {
  const list = props.snap.models.filter((m) => m.has_mesh === props.mesh);
  if (!list.length) return <Message tone="warn">{props.mesh ? 'The project has no 3D model.' : 'The project has no drawing.'}</Message>;
  if (props.mesh) {
    return (
      <Cells one>
        <Cell label="Model">
          <Select label="Model" value={String(props.value[0] ?? '')} choices={[...(props.value.length ? [] : [{ value: '', label: 'Choose' }]), ...list.map((m) => ({ value: String(m.id), label: m.name }))]} onChange={(v) => v && props.onPick([Number(v)])} />
        </Cell>
      </Cells>
    );
  }
  return (
    <>
      <h3>Outlines from</h3>
      {list.map((m) => {
        const on = props.value.includes(m.id);
        return (
          <label className="ck rw" key={m.id}>
            <input type="checkbox" checked={on} disabled={on && props.value.length === 1} onChange={() => props.onPick(on ? props.value.filter((v) => v !== m.id) : [...props.value, m.id])} />
            <span>{m.name}</span>
          </label>
        );
      })}
    </>
  );
}

export function ObstacleItem({ snap, setup, id }: { snap: Snapshot; setup: Setup; id: number }) {
  const o = obstaclesOf(useStock(snap).data, setup).find((q) => q.id === id);
  const detail = useSetupDetail(snap, setup.id).data;
  if (!o) return null;
  return <ObstacleBody key={id} snap={snap} setup={setup} o={o} detail={detail} />;
}

function ObstacleBody({ snap, setup, o, detail }: { snap: Snapshot; setup: Setup; o: Obstacle; detail: SetupDetail | null }) {
  const write = (args: Record<string, unknown>) => onSetup(setup, 'edit_obstacle', { obstacle_id: o.id, ...args });
  const g = o.geometry;
  const box = boxOf(g);
  const [draft, setDraft] = useState<{ min: Vec3; max: Vec3 } | null>(null);
  useEffect(() => {
    setLive(draft && detail && { kind: 'obstacle', id: o.id, ...moved(draft, detail.shift) });
    return () => setLive(null);
  }, [draft, o.id, detail]);
  const now = draft ?? box;
  const view = detail && (draft ? moved(draft, detail.shift) : shownBox(o, detail.obstacles, detail.shift));
  const place = (dx: number, dy: number, done: boolean | null) => {
    if (!box) return;
    if (done === null) return setDraft(null);
    const at = (p: Vec3): Vec3 => [Math.round((p[0] + dx) * 2) / 2, Math.round((p[1] + dy) * 2) / 2, p[2]];
    const min = at(box.min);
    const max: Vec3 = [min[0] + box.max[0] - box.min[0], min[1] + box.max[1] - box.min[1], box.max[2]];
    setDraft({ min, max });
    if (done) void write({ min, max }).then(() => setDraft(null));
  };
  const side = (which: 'min' | 'max', i: 0 | 1 | 2, v: number | null, commit: boolean) => {
    if (!box) return;
    if (v === null) return setDraft(null);
    const next = { min: [...box.min] as Vec3, max: [...box.max] as Vec3 };
    next[which][i] = v;
    setDraft(next);
    if (commit) void write({ [which]: next[which] }).then(() => setDraft(null));
  };
  const shape = (kind: ObstacleShape['kind']) => {
    if (kind === g.kind || !detail) return;
    const low = -detail.shift[2];
    const ids = snap.models.filter((m) => m.has_mesh === (kind === 'model')).map((m) => m.id);
    if (kind === 'box') return void write({ kind, ...firstBox(setup, detail.shift) });
    if (ids[0] === undefined) return;
    void write(kind === 'model' ? { kind, model_ids: [ids[0]] } : { kind, model_ids: [ids[0]], z_bottom: low, z_top: low + setup.stock[2] });
  };
  const has = (mesh: boolean) => snap.models.some((m) => m.has_mesh === mesh);
  const inside = view && setup.stock.every((size, i) => (view.min[i] ?? 0) < size && (view.max[i] ?? 0) > 0);
  return (
    <>
      <Head name={o.name} sub={`Obstacle, ${setup.name}`} onRename={(name) => void write({ name })} right={<BackTo setup={setup.id} />} />
      <Section title="Shape">
        {view && (
          <div className="dg">
            <Plan
              size={[setup.stock[0], setup.stock[1]]}
              height={190}
              label={`${o.name} from above`}
              boxes={[{ key: 'o', x: view.min[0], y: view.min[1], w: view.max[0] - view.min[0], d: view.max[1] - view.min[1], css: 'obsr', clear: o.clearance, ...(box ? { tip: 'Drag it to its place.', onMove: place } : { tip: o.name }) }]}
            />
          </div>
        )}
        <Cells one>
          <Cell label="Geometry">
            <Segments
              label="Geometry"
              value={g.kind}
              choices={[
                { value: 'box', label: 'Box' },
                { value: 'outline_extrude', label: 'Outline', tip: 'A drawing with a height', disabled: !has(false) },
                { value: 'model', label: 'Model', tip: 'A 3D model', disabled: !has(true) },
              ]}
              onChange={shape}
            />
          </Cell>
        </Cells>
        {now && (
          <Cells>
            {AXES.flatMap(([name, i]) =>
              (['min', 'max'] as const).map((which) => (
                <Cell key={name + which} label={`${name} ${which === 'min' ? 'from' : 'to'}`}>
                  <NumberField label={`${name} ${which === 'min' ? 'from' : 'to'}`} unit="mm" step={0.5} value={(box ?? now)[which][i]} onDraft={(v) => side(which, i, v, false)} onCommit={(v) => side(which, i, v, true)} />
                </Cell>
              )),
            )}
          </Cells>
        )}
        {g.kind !== 'box' && <ModelPick snap={snap} mesh={g.kind === 'model'} value={modelIds(g)} onPick={(model_ids) => void write({ model_ids })} />}
        {g.kind === 'outline_extrude' && (
          <Cells>
            <Cell label="Z from">
              <NumberField label="Z from" unit="mm" step={0.5} value={g.z_bottom} onCommit={(z_bottom) => void write({ z_bottom })} />
            </Cell>
            <Cell label="Z to">
              <NumberField label="Z to" unit="mm" step={0.5} value={g.z_top} onCommit={(z_top) => void write({ z_top })} />
            </Cell>
          </Cells>
        )}
        <Cells>
          <Cell label="Clearance" tip="The tool stays this distance away from the obstacle.">
            <NumberField label="Clearance" unit="mm" step={0.5} min={0} value={o.clearance} onCommit={(clearance) => void write({ clearance })} />
          </Cell>
          <Cell label="In use">
            <Switch label="In use" on={o.enabled} onChange={(enabled) => void write({ enabled })} />
          </Cell>
        </Cells>
        {inside && <Message>A part of the obstacle is in the stock.</Message>}
      </Section>
      {detail && <p className="hint pd">The stock is at {stockText(setup.stock, detail.shift)} mm.</p>}
      <section className="fds">
        <ActRow
          icon={<Icon name="x" />}
          label="Delete obstacle"
          onClick={() => void onSetup(setup, 'remove_obstacle', { obstacle_id: o.id }).then((r) => r.ok && ui.set({ item: { kind: 'setup', id: setup.id } }))}
        />
      </section>
    </>
  );
}

export function ChangeItem({ snap, setup, id }: { snap: Snapshot; setup: Setup; id: number }) {
  const all = changesOf(useStock(snap).data, setup);
  const at = all.findIndex((q) => q.id === id);
  const c = all[at];
  const detail = useSetupDetail(snap, setup.id).data;
  if (!c) return null;
  return <ChangeBody snap={snap} setup={setup} c={c} at={at} count={all.length} detail={detail} />;
}

function ChangeBody({ snap, setup, c, at, count, detail }: { snap: Snapshot; setup: Setup; c: StockChange; at: number; count: number; detail: SetupDetail | null }) {
  const materials = useMaterials().data;
  const write = (args: Record<string, unknown>) => void onSetup(setup, 'edit_stock_change', { change_id: c.id, ...args });
  const g = c.geometry;
  const low = -(detail?.shift[2] ?? 0);
  const has = (mesh: boolean) => snap.models.some((m) => m.has_mesh === mesh);
  const shape = (kind: ChangeShape['kind']) => {
    if (kind === g.kind || !detail) return;
    const same = modelIds(g).filter((id) => snap.models.find((m) => m.id === id)?.has_mesh === (kind === 'model'));
    const first = snap.models.find((m) => m.has_mesh === (kind === 'model'))?.id;
    const model_ids = same.length ? same : first === undefined ? [] : [first];
    write(kind === 'model' ? { kind, model_ids } : kind === 'outline_fill' ? { kind, model_ids, level_z: low + setup.stock[2] } : { kind, model_ids, z_bottom: low, z_top: low + setup.stock[2] });
  };
  const move = (to: number) => void onSetup(setup, 'move_stock_change', { change_id: c.id, to_position: to });
  return (
    <>
      <Head name={c.name} sub={`Stock change ${at + 1} of ${count}, ${setup.name}`} onRename={(name) => write({ name })} right={<BackTo setup={setup.id} />} />
      <Section title="Change">
        <Cells one>
          <Cell label="Change">
            <Segments
              label="Change"
              value={c.op}
              choices={[
                { value: 'add', label: 'Add' },
                { value: 'remove', label: 'Remove' },
              ]}
              onChange={(op) => write({ op })}
            />
          </Cell>
          <Cell label="Geometry">
            <Segments
              label="Geometry"
              value={g.kind}
              choices={[
                { value: 'model', label: 'Model', disabled: !has(true) },
                { value: 'outline_fill', label: 'Fill', tip: 'Fills the hollow in an outline to a level', disabled: !has(false) },
                { value: 'outline_extrude', label: 'Outline', tip: 'A drawing with a height', disabled: !has(false) },
              ]}
              onChange={shape}
            />
          </Cell>
        </Cells>
        <ModelPick snap={snap} mesh={g.kind === 'model'} value={modelIds(g)} onPick={(model_ids) => write({ model_ids })} />
        <Cells>
          {g.kind === 'outline_fill' && (
            <Cell label="Level Z">
              <NumberField label="Level Z" unit="mm" step={0.5} value={g.level_z} onCommit={(level_z) => write({ level_z })} />
            </Cell>
          )}
          {g.kind === 'outline_extrude' && (
            <>
              <Cell label="Z from">
                <NumberField label="Z from" unit="mm" step={0.5} value={g.z_bottom} onCommit={(z_bottom) => write({ z_bottom })} />
              </Cell>
              <Cell label="Z to">
                <NumberField label="Z to" unit="mm" step={0.5} value={g.z_top} onCommit={(z_top) => write({ z_top })} />
              </Cell>
            </>
          )}
          <Cell label="In use">
            <Switch label="In use" on={c.enabled} onChange={(enabled) => write({ enabled })} />
          </Cell>
        </Cells>
        {c.op === 'add' && (
          <Cells one>
            <Cell label="Material">
              {materials ? (
                <select className="dd" aria-label="Material" value={c.material ?? ''} onChange={(e) => write({ material: e.target.value })}>
                  {!materials.some((m) => m.name === c.material) && <option value={c.material ?? ''}>{c.material ?? 'Stock'}</option>}
                  {materials.map((m) => (
                    <option key={m.name}>{m.name}</option>
                  ))}
                </select>
              ) : (
                <span className="ro">{c.material ?? 'Stock'}</span>
              )}
            </Cell>
            <Cell label="Cut as" tip={'Stock: the load checks cut the added material as the stock.\nOwn material: they read its own material.'}>
              <Segments
                label="Cut as"
                value={c.cut_as}
                choices={[
                  { value: 'stock_material', label: 'Stock' },
                  { value: 'own_material', label: 'Own material' },
                ]}
                onChange={(cut_as) => write({ cut_as })}
              />
            </Cell>
          </Cells>
        )}
        {c.enabled && c.volume_label && <Message tip="The simulation measures the volume.">{`Volume: ${c.volume_label}`}</Message>}
      </Section>
      {detail && <p className="hint pd">The stock is at {stockText(setup.stock, detail.shift)} mm.</p>}
      <section className="fds">
        {count > 1 && <ActRow icon={<Icon name="left" className="su-up" />} label="Apply it earlier" disabled={at === 0} onClick={() => move(at - 1)} />}
        {count > 1 && <ActRow icon={<Icon name="right" className="su-up" />} label="Apply it later" disabled={at === count - 1} onClick={() => move(at + 1)} />}
        <ActRow icon={<Icon name="x" />} label="Delete change" onClick={() => void onSetup(setup, 'remove_stock_change', { change_id: c.id }).then((r) => r.ok && ui.set({ item: { kind: 'setup', id: setup.id } }))} />
      </section>
    </>
  );
}
