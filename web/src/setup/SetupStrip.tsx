/** The strip of the Setup workspace: the setups, and the parts of the project. */

import { type ReactNode, useEffect, useRef } from 'react';
import type { Setup, Snapshot } from '../api/types';
import { classes, num, upperFirst } from '../lib/format';
import { act } from '../state/act';
import { openDialog, type SetupItem as Item, ui } from '../state/ui';
import { IconButton, State } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { paint } from '../view/Thumb';
import { askSetupPicture, onPictures, setupPictureKey, setupPictureOf } from '../view/thumbs';
import { useMachineData, useOutput, useStock } from './data';
import { pinVerdict } from './pins';
import { idOf, setupState } from './SetupItem';

const same = (a: Item, b: Item) => JSON.stringify(a) === JSON.stringify(b);
const open = (item: Item) => ui.set({ item });

function Row(props: { item: Item; now: Item; name: ReactNode; note?: ReactNode; tone?: string | undefined; tip?: string | undefined; children?: ReactNode }) {
  return (
    <div className={classes('pr', same(props.item, props.now) && 'on')}>
      <button type="button" data-tip={props.tip} onClick={() => open(props.item)}>
        <b>{props.name}</b>
        {props.note !== undefined && <span className={props.tone && `t-${props.tone}`}>{props.note}</span>}
      </button>
      {props.children}
    </div>
  );
}

function SetupPicture({ snap, setup }: { snap: Snapshot; setup: Setup }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const key = setupPictureKey(snap, setup);
  useEffect(() => {
    askSetupPicture(snap, setup);
    const draw = () => paint(ref.current, setupPictureOf(key, setup.id));
    draw();
    const stop = onPictures(draw);
    const size = new ResizeObserver(draw);
    if (ref.current) size.observe(ref.current);
    return () => {
      stop();
      size.disconnect();
    };
  }, [key]);
  return <canvas ref={ref} />;
}

function SetupCard({ snap, setup, on }: { snap: Snapshot; setup: Setup; on: boolean }) {
  const s = setupState(snap, setup);
  return (
    <button type="button" className={classes('it su', on && 'on')} aria-pressed={on} data-tip={s.word} onClick={() => ui.set({ item: { kind: 'setup', id: setup.id }, setup: setup.id })}>
      <SetupPicture snap={snap} setup={setup} />
      <i className="n">{setup.index + 1}</i>
      <b>{setup.name}</b>
      <State tone={s.tone}>{`${upperFirst(setup.face_up)} up${setup.z_rotation === '0' ? '' : `, ${setup.z_rotation}°`}`}</State>
    </button>
  );
}

async function addSetup(snap: Snapshot) {
  const r = await act('add_setup');
  if (!r.ok) return;
  const id = idOf(r.result, snap.setups);
  ui.set({ item: { kind: 'setup', id }, setup: id });
}

export function SetupStrip({ snap, item, setup }: { snap: Snapshot; item: Item; setup: Setup | null }) {
  const stock = useStock(snap).data;
  const machine = useMachineData(snap).data;
  const output = useOutput(snap).data;
  const pins = pinVerdict(stock?.pin_report ?? null);
  const size = snap.project.stock;
  return (
    <div id="setupp" className="p">
      <div className="sr">
        <div className="sc">
          {snap.setups.map((s) => (
            <SetupCard key={s.id} snap={snap} setup={s} on={s.id === setup?.id} />
          ))}
        </div>
        <button type="button" className="plus2" aria-label="Add a setup" data-tip="Add a setup" onClick={() => void addSetup(snap)}>
          <Icon name="plus" />
        </button>
        <div className="col">
          <h3>Project</h3>
          <div className="cl">
            <Row item={{ kind: 'stock' }} now={item} name="Stock" note={size.map((v) => num(v, 1)).join(' × ')} />
            <Row item={{ kind: 'pins' }} now={item} name="Pins" note={pins.word} tone={pins.tone === 'warn' || pins.tone === 'bad' ? pins.tone : undefined} />
            <Row item={{ kind: 'machine' }} now={item} name="Machine" note={machine ? `${num(machine.max_feed_mm_min, 0)} mm/min` : ''} tip={machine?.name} />
            {output && <Row item={{ kind: 'output' }} now={item} name="Output" note={output.formats.find((f) => f.value === output.format)?.label} />}
          </div>
        </div>
        <div className="col wd">
          <h3>
            Models
            <IconButton icon="plus" small label="Import a model" onClick={() => openDialog({ kind: 'import' })} />
          </h3>
          <div className="cl">
            {snap.models.map((m) => (
              <Row key={m.id} item={{ kind: 'model', id: m.id }} now={item} name={m.name} note={m.error ? 'not loaded' : m.has_mesh ? '3D' : '2D'} tone={m.error ? 'bad' : undefined} />
            ))}
            {snap.models.length === 0 && <p className="mut em">None</p>}
          </div>
        </div>
        <div className="col wd">
          <h3>
            Tools
            <IconButton icon="plus" small label="Add a tool" onClick={() => openDialog({ kind: 'library' })} />
          </h3>
          <div className="cl">
            {snap.tools.map((t) => (
              <Row key={t.id} item={{ kind: 'tool', id: t.id }} now={item} tip={t.name} name={<><i>{`T${t.number}`}</i>{t.name}</>} note={`Ø${num(t.diameter, 2)}`} />
            ))}
            {snap.tools.length === 0 && <p className="mut em">None</p>}
          </div>
        </div>
      </div>
    </div>
  );
}
