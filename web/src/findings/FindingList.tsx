/** Findings by kind. A row opens to its text and its places. */

import type { Snapshot } from '../api/types';
import { classes, num, plural } from '../lib/format';
import { placeOf, toolpathOf } from '../state/server';
import { ui, useUi } from '../state/ui';
import type { Tone } from '../ui/controls';
import { goTo } from '../sim/playback';
import { Icon } from '../ui/Icon';
import type { FindingRow } from './diagnostics';

export const TONE_OF: Record<string, Tone> = { severe: 'bad', critical: 'bad', caution: 'warn', hint: 'mut', info: 'mut' };
const RANK = ['info', 'hint', 'caution', 'critical', 'severe'];
const MOST = 6;

export function worstTone(rows: readonly FindingRow[]): Tone {
  const [first] = byKind(rows);
  return TONE_OF[first?.severity ?? ''] ?? 'mut';
}

interface Kind {
  id: string;
  face: string;
  severity: string;
  rows: FindingRow[];
}

/** One entry for each kind, the most severe first. */
export function byKind(rows: readonly FindingRow[]): Kind[] {
  const kinds = new Map<string, Kind>();
  for (const r of rows) {
    const { id, face, severity } = r.diagnostic;
    const key = `${id}/${face}`;
    const kind = kinds.get(key);
    if (!kind) kinds.set(key, { id: key, face, severity, rows: [r] });
    else {
      kind.rows.push(r);
      if (RANK.indexOf(severity) > RANK.indexOf(kind.severity)) kind.severity = severity;
    }
  }
  return [...kinds.values()].sort((a, b) => RANK.indexOf(b.severity) - RANK.indexOf(a.severity));
}

/** Opens the field or the place that a finding is about. */
export function show(r: FindingRow): void {
  const { scope, anchor } = r.diagnostic;
  const id = scope.kind === 'toolpath' ? scope.id : undefined;
  if (id === undefined) return;
  if (anchor.kind === 'field') {
    ui.set({ ws: 'toolpaths', sel: id, tab: TAB_OF[anchor.key ?? ''] ?? 'passes' });
    return;
  }
  ui.set({ ws: 'simulation', sel: id });
  goTo(id, r.worst?.move_index ?? 0);
}

const TAB_OF: Record<string, 'linking' | 'heights' | 'geometry'> = {
  entry_style: 'linking',
  ramp_angle: 'linking',
  helix_radius: 'linking',
  helix_pitch: 'linking',
  heights: 'heights',
  bottom_z: 'heights',
  top_z: 'heights',
  boundary: 'geometry',
};

export function FindingList({ snap, rows, names, prefix }: { snap: Snapshot; rows: readonly FindingRow[]; names?: boolean; prefix: string }) {
  return (
    <ul className="fdl">
      {byKind(rows).map((k) => (
        <KindRow key={k.id} snap={snap} kind={k} names={names ?? false} name={`${prefix}/${k.id}`} />
      ))}
    </ul>
  );
}

function KindRow({ snap, kind, names, name }: { snap: Snapshot; kind: Kind; names: boolean; name: string }) {
  const open = useUi((s) => s.folds[name] ?? false);
  const tone = TONE_OF[kind.severity] ?? 'mut';
  const ids = [...new Set(kind.rows.map((r) => r.diagnostic.scope.id).filter((id) => id !== undefined))];
  const about = names && ids.length ? ids.map((id) => placeOf(snap, id)).join(', ') : kind.rows.length > 1 ? plural(kind.rows.length, 'place') : '';
  return (
    <li>
      <button type="button" className={classes('fdk', `t-${tone}`)} aria-expanded={open} onClick={() => ui.set((s) => ({ folds: { ...s.folds, [name]: !open } }))}>
        <Icon name={tone === 'mut' ? 'unk' : 'bad'} />
        <span>{kind.face}</span>
        <em data-tip={names && ids.length ? ids.map((id) => toolpathOf(snap, id)?.name).join('\n') : undefined}>{about}</em>
        <Icon name={open ? 'down' : 'right'} className="chv" />
      </button>
      {open && (
        <div className="fdb">
          {kind.rows.slice(0, MOST).map((r, i) => (
            <Place key={i} snap={snap} r={r} names={names} />
          ))}
          {kind.rows.length > MOST && <p className="hint">and {kind.rows.length - MOST} more</p>}
        </div>
      )}
    </li>
  );
}

function Place({ snap, r, names }: { snap: Snapshot; r: FindingRow; names: boolean }) {
  const { scope, anchor, message } = r.diagnostic;
  const t = scope.kind === 'toolpath' ? toolpathOf(snap, scope.id ?? null) : null;
  const field = anchor.kind === 'field';
  const place = !field && snap.sim.key !== null && Boolean(r.worst?.move_index);
  return (
    <div className="fpl">
      {names && t && (
        <b>
          {placeOf(snap, t.id)} {t.name}
        </b>
      )}
      <p>{message}</p>
      {t && (field || place) && (
        <button type="button" className="lnk" onClick={() => show(r)}>
          {field ? 'Go to the setting' : `Go to move ${num(r.worst?.move_index ?? 0)}`}
        </button>
      )}
    </div>
  );
}
