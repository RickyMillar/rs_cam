/** One model or drawing: its size, its scale, and the repair of its open lines. */

import { useState } from 'react';
import type { Model, Snapshot } from '../api/types';
import { fileName, num, plural } from '../lib/format';
import { act } from '../state/act';
import { edit } from '../state/edits';
import { openDialog, ui } from '../state/ui';
import { Cell, Cells, IconButton, Message, Rows, Section, Select } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { NumberField } from '../ui/NumberField';
import { type ModelInfo, type OpenShape, useModelInfo } from './data';
import { ActRow, Head } from './Head';
import { sizeText } from './StockItem';

const UNITS = [
  { value: 'millimeters', label: 'mm' },
  { value: 'inches', label: 'inches' },
  { value: 'centimeters', label: 'cm' },
  { value: 'meters', label: 'm' },
];

/** The read gives the short word, and the write takes the long one. */
const unitOf = (u: string) => UNITS.find((q) => q.value === u || q.label === u || (q.value === 'inches' && /^in/.test(u)))?.value ?? u;

export function ModelItem({ snap, model }: { snap: Snapshot; model: Model }) {
  const read = useModelInfo(snap);
  const info = read.data?.find((m) => m.id === model.id) ?? null;
  const users = snap.toolpaths.filter((t) => t.model_id === model.id);
  const error = model.error ?? info?.load_error;
  const size = info?.dimensions ? [info.dimensions.x, info.dimensions.y, info.dimensions.z] : info?.polygons ? [info.polygons.bbox_2d.max[0] - info.polygons.bbox_2d.min[0], info.polygons.bbox_2d.max[1] - info.polygons.bbox_2d.min[1]] : null;
  const from = info?.bbox?.min ?? info?.polygons?.bbox_2d.min;
  return (
    <>
      <Head
        name={model.name}
        sub={<span className="path">{model.path}</span>}
        right={
          <button type="button" className="quiet" onClick={() => void edit({ edit: 'reload_model', id: model.id })}>
            Load again
          </button>
        }
      />
      <Section title="Model">
        {error && <Message tone="bad">{error}</Message>}
        {!info && !error && <Message icon="busy">The model loads</Message>}
        {info && (
          <Rows
            rows={[
              size ? ['Size', sizeText(size)] : null,
              from ? ['Lowest corner', `${from.map((v) => num(v, 2)).join(', ')} mm`, 'In the frame of the model file.'] : null,
              info.triangle_count ? ['Triangles', num(info.triangle_count, 0)] : null,
              info.triangle_count ? null : ['Shapes', info.items?.summary ?? 'none'],
              ['Used by', users.length ? users.map((t) => t.name).join(', ') : 'no toolpath'],
            ]}
          />
        )}
      </Section>
      {info && !model.has_mesh && <Import key={model.id} info={info} />}
      <section className="fds">
        <ActRow icon={<Icon name="right" />} label="Use another file" tip="The toolpaths keep their settings and read the new file." onClick={() => openDialog({ kind: 'import', relink: model.id })} />
        <ActRow
          icon={<Icon name="x" />}
          label="Delete model"
          onClick={() => {
            const run = () => void edit({ edit: 'remove_model', id: model.id }).then((r) => r.ok && ui.set({ item: { kind: 'stock' } }));
            if (!users.length) return run();
            openDialog({ kind: 'ask', title: `Delete ${fileName(model.name)}?`, text: `${plural(users.length, 'toolpath')} ${users.length === 1 ? 'reads' : 'read'} it. Ctrl Z puts it back.`, accept: 'Delete model', run });
          }}
        />
      </section>
    </>
  );
}

function Import({ info }: { info: ModelInfo }) {
  const write = (args: Record<string, unknown>) => void act('set_model_import_options', { args: { model_id: info.id, ...args } });
  const add = (e: unknown) => void act('edit_model_drawing', { args: { model_id: info.id, edit: { add: e } } });
  const [picked, setPicked] = useState<number | null>(null);
  const units = unitOf(info.units);
  return (
    <Section title="Drawing">
      <Cells one>
        <Cell label="Units of the file">
          <Select label="Units of the file" value={units} choices={UNITS.some((u) => u.value === units) ? UNITS : [...UNITS, { value: units, label: units }]} onChange={(v) => v !== units && write({ units: { kind: v } })} />
        </Cell>
        <Cell label="Join lines closer than" tip="The import joins two ends that are nearer than this distance.">
          <NumberField label="Join distance" unit="mm" step={0.01} min={0} value={info.import_options?.join_tolerance_mm ?? null} onCommit={(join_tolerance_mm) => write({ join_tolerance_mm })} />
        </Cell>
      </Cells>
      {info.open_shapes.length > 0 ? (
        <>
          <h3>Open lines</h3>
          <ul className="shp">
            {info.open_shapes.map((s) => (
              <Open
                key={s.index}
                shape={s}
                on={picked === s.index}
                picked={info.open_shapes.find((q) => q.index === picked) ?? null}
                onPick={() => setPicked(picked === s.index ? null : s.index)}
                add={(e) => {
                  setPicked(null);
                  add(e);
                }}
              />
            ))}
          </ul>
        </>
      ) : (
        <p className="hint">{info.import_report?.summary ?? 'No open lines'}</p>
      )}
      {info.drawing_edits.length > 0 && (
        <>
          <h3>Changes to the drawing</h3>
          {info.drawing_edits.map((e) => (
            <div className="ir" key={e.index}>
              <span className="nm1" data-tip={e.reason}>
                <b>{e.label}</b>
                {e.outcome === 'lost' && <span className="t-warn">does not apply now</span>}
              </span>
              <IconButton icon="x" small label="Remove this change" onClick={() => void act('edit_model_drawing', { args: { model_id: info.id, edit: { remove: e.index } } })} />
            </div>
          ))}
        </>
      )}
    </Section>
  );
}

function Open(props: { shape: OpenShape; on: boolean; picked: OpenShape | null; onPick: () => void; add: (e: unknown) => void }) {
  const { shape, on, picked, add } = props;
  return (
    <li className={on ? 'on' : ''}>
      <button type="button" aria-pressed={on} onClick={props.onPick}>
        {`Line ${shape.index + 1}`}
        <span>{`${num(shape.length_mm, 1)} mm long, gap ${num(shape.gap_mm, 2)} mm`}</span>
      </button>
      {picked && !on ? (
        <button type="button" className="lnk" onClick={() => add({ join_two: { a: picked.key, b: shape.key } })}>
          Join
        </button>
      ) : (
        <>
          <button type="button" className="lnk" disabled={!shape.can_close_with_line} onClick={() => add({ close_with_line: { path: shape.key } })}>
            Close
          </button>
          <button type="button" className="lnk" disabled={!shape.can_move_ends_together} data-tip="Moves the two ends to one point" onClick={() => add({ move_ends_together: { path: shape.key } })}>
            Meet
          </button>
        </>
      )}
    </li>
  );
}
