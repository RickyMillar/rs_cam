/** The larger picture of a toolpath, with its chain in words. */

import { useLayoutEffect, useRef } from 'react';
import type { Snapshot, Toolpath } from '../api/types';
import { duration, ranges } from '../lib/format';
import { STATE_WORDS, stateLine } from '../lib/words';
import { follows, needs } from '../state/chain';
import { placeOf, useSnap } from '../state/server';
import { setEnabled } from '../state/project';
import { toggleHidden, useUi } from '../state/ui';
import { IconButton, State } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { Thumb } from '../view/Thumb';
import { useParams } from '../toolpaths/params';
import { rowsOfCard } from '../toolpaths/summary';

function Chain({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const up = [...needs(snap.edges, t.id)].map((id) => placeOf(snap, id));
  const down = [...follows(snap.edges, t.id)].map((id) => placeOf(snap, id));
  const broken = snap.edges.filter((e) => e.from === t.id && e.state === 'broken');
  if (!up.length && !down.length) return null;
  return (
    <div className="chn">
      {broken.map((e) => (
        <p className="t-bad" key={e.kind}>
          <Icon name="x" />
          <span>{`${placeOf(snap, e.to)} cannot give its ${e.kind === 'stock' ? 'stock' : 'rest regions'}`}</span>
        </p>
      ))}
      {up.length > 0 && (
        <p>
          <i className="m-up" />
          <span>{`Needs ${ranges(up)}`}</span>
        </p>
      )}
      {down.length > 0 && (
        <p>
          <i className="m-dn" />
          <span>{`${ranges(down)} ${down.length === 1 ? 'needs' : 'need'} it`}</span>
        </p>
      )}
    </div>
  );
}

/** The acts are here and not on the small picture: a click on a small picture must always select it. */
function Acts({ t }: { t: Toolpath }) {
  const hidden = useUi((s) => s.hidden.includes(t.id));
  return (
    <span className="hca">
      <IconButton icon="power" small pressed={t.enabled} label={t.enabled ? 'Turn off' : 'Turn on'} tip={`Turn the toolpath ${t.enabled ? 'off' : 'on'} (O)`} onClick={() => setEnabled(t, !t.enabled)} />
      <IconButton icon={hidden ? 'eyeoff' : 'eye'} small pressed={!hidden} label={hidden ? 'Show the toolpath' : 'Hide the toolpath'} tip={`${hidden ? 'Show' : 'Hide'} the toolpath (V)`} onClick={() => toggleHidden(t.id)} />
    </span>
  );
}

export function HoverCard({ t, at, onEnter, onLeave }: { t: Toolpath; at: Element; onEnter: () => void; onLeave: () => void }) {
  const snap = useSnap();
  const ref = useRef<HTMLDivElement>(null);
  const params = useParams(t);
  const toolName = snap.tools.find((q) => q.id === t.tool_id);
  const word = STATE_WORDS[t.state];

  useLayoutEffect(() => {
    const e = ref.current;
    if (!e) return;
    const a = at.getBoundingClientRect();
    const band = (at.closest('.p') ?? at).getBoundingClientRect();
    const w = e.offsetWidth;
    const x = Math.max(8, Math.min(innerWidth - w - 8, a.left + a.width / 2 - w / 2));
    e.style.left = `${x}px`;
    e.style.bottom = `${innerHeight - band.top + 7}px`;
    e.style.setProperty('--ax', `${Math.max(14, Math.min(w - 14, a.left + a.width / 2 - x))}px`);
  });

  return (
    <div id="card" className="on" role="dialog" aria-label={t.name} ref={ref} onPointerEnter={onEnter} onPointerLeave={onLeave}>
      <div className="pic">
        <Thumb t={t} />
      </div>
      <div className="ct">
        <h2>
          <i>{placeOf(snap, t.id)}</i>
          {t.name}
          <Acts t={t} />
        </h2>
        <p>{toolName ? `T${toolName.number}, ${toolName.name}` : 'No tool'}</p>
        <State tone={word.tone} icon={word.icon}>
          {stateLine(snap, t)}
        </State>
        <dl>
          {t.time_s !== null && (
            <>
              <dt>Time</dt>
              <dd>{duration(t.time_s)}</dd>
            </>
          )}
          {params.data &&
            rowsOfCard(params.data).map((r) => (
              <div className="crow" key={r.label}>
                <dt>{r.label}</dt>
                <dd>{r.text}</dd>
              </div>
            ))}
        </dl>
        <Chain snap={snap} t={t} />
      </div>
    </div>
  );
}
