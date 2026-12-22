/** The save of the G-code. A finding warns here and never stops the export. */

import { useEffect, useState } from 'react';
import { host } from '../api/client';
import type { ExportView, SaveResult, Snapshot } from '../api/types';
import { toActOn, useDiagnostics } from '../findings/diagnostics';
import { byKind } from '../findings/FindingList';
import { fileName, plural } from '../lib/format';
import { attempt } from '../state/act';
import { placeOf, useSnap } from '../state/server';
import { closeDialog } from '../state/ui';
import { Browser } from '../shell/FileDialog';
import { Message, Switch, type Tone } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { refreshExport, useExport } from './data';
import { isCalm } from './ExportPanel';

const MOST = 6;

type Reason = [tone: Tone, text: string];

function useReasons(snap: Snapshot, view: ExportView | null): Reason[] {
  const rows = toActOn(useDiagnostics(snap).data);
  if (!view) return [];
  const on = snap.toolpaths.filter((t) => t.enabled);
  const left = on.filter((t) => t.next_action !== 'none');
  const out: Reason[] = [];
  if (left.length === on.length) out.push(['bad', 'No toolpath is current, so the program cuts nothing.']);
  else if (left.length) out.push(['warn', `Not in the files: ${left.map((t) => t.name).join(', ')}`]);
  if (snap.sim.status !== 'current') out.push(['warn', 'The simulation is not current, so the engine did not check the collisions.']);
  else
    for (const k of byKind(rows)) {
      const ids = [...new Set(k.rows.map((r) => r.diagnostic.scope.id).filter((id) => id !== undefined))];
      out.push(['bad', ids.length ? `${k.face}: ${ids.map((id) => placeOf(snap, id)).join(', ')}` : k.face]);
    }
  for (const f of view.files)
    for (const q of f.findings) if (q.severity !== 'info') out.push([q.severity === 'error' ? 'bad' : 'warn', `${f.name}, line ${q.line}: ${q.text}`]);
  if (view.options.dry_run) out.push(['warn', 'Dry run is on. The program cuts nothing.']);
  return out;
}

export function ExportDialog() {
  const snap = useSnap();
  const read = useExport(snap);
  const [dir, setDir] = useState<string>();
  const [book, setBook] = useState(true);
  const [there, setThere] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [done, setDone] = useState<Extract<SaveResult, { outcome: 'written' }> | null>(null);
  const view = read.data;
  const reasons = useReasons(snap, view);

  if (done) return <Done paths={done.paths} books={done.run_books} />;
  if (!view || read.old) {
    return (
      <Dialog title="Export G-code">
        <Message icon={read.error ? 'warn' : 'busy'}>{read.error ?? 'The engine prepares the program'}</Message>
      </Dialog>
    );
  }
  const folder = dir ?? view.folder ?? undefined;
  const calm = isCalm(snap, view, 0) && reasons.length === 0;
  const go = async () => {
    if (!folder) return;
    setBusy(true);
    setError('');
    const r = await attempt(() => host.exportSave({ key: view.key, folder, replace: there.length > 0, run_book: book && view.layout !== 'toolpath' }), true);
    setBusy(false);
    if (!r.ok) {
      setError(r.error);
      return refreshExport();
    }
    if (r.result.outcome === 'exists') return setThere(r.result.names);
    setDone(r.result);
  };
  const to = (next: string) => {
    setDir(next);
    setThere([]);
  };
  return (
    <Dialog
      title={view.files.length > 1 ? `Export ${view.files.length} files` : `Export ${view.files[0]?.name ?? 'G-code'}`}
      foot={
        <>
          {view.layout !== 'toolpath' && <Switch label="Write the run book" text="Run book" on={book} onChange={setBook} />}
          <span className="sp" />
          <button type="button" className="quiet" onClick={closeDialog}>
            Cancel
          </button>
          <button type="button" className={calm && !there.length ? 'pri' : 'dgr'} disabled={busy || !folder || view.files.length === 0} onClick={() => void go()}>
            {there.length ? 'Replace' : calm ? 'Export here' : 'Export here as it is'}
          </button>
        </>
      }
    >
      {view.error && <Message tone="bad">{view.error}</Message>}
      {reasons.length > 0 && (
        <div className="rq">
          {reasons.slice(0, MOST).map(([tone, text]) => (
            <Message tone={tone} key={text}>
              {text}
            </Message>
          ))}
          {reasons.length > MOST && <p className="hint">and {reasons.length - MOST} more in Readiness</p>}
        </div>
      )}
      {there.length > 0 && <Message tone="warn">{`${there.join(', ')} ${there.length === 1 ? 'is' : 'are'} there already. The export replaces ${there.length === 1 ? 'it' : 'them'}.`}</Message>}
      {error && <Message tone="bad">{error}</Message>}
      <Browser kind="folder" dir={folder} onDir={to} />
    </Dialog>
  );
}

/** The run books that are on the disk. The engine writes them after the G-code. */
function useWritten(count: number): number[] {
  const [ready, setReady] = useState<number[]>([]);
  useEffect(() => {
    if (ready.length === count) return;
    const look = setTimeout(async () => {
      const answers = await Promise.all(
        Array.from({ length: count }, (_, i) => fetch(`/api/run-book/${i}`, { method: 'HEAD' }).then((r) => r.ok, () => false)),
      );
      setReady(answers.flatMap((ok, i) => (ok ? [i] : [])));
    }, 400);
    return () => clearTimeout(look);
  });
  return ready;
}

function Done({ paths, books }: { paths: string[]; books: string[] }) {
  const ready = useWritten(books.length);
  return (
    <Dialog
      title={`${plural(paths.length, 'file')} exported`}
      foot={
        <>
          <span className="sp" />
          <button type="button" className="pri" data-first onClick={closeDialog}>
            Close
          </button>
        </>
      }
    >
      <table className="kv wrt">
        <tbody>
          {paths.map((p) => (
            <tr key={p}>
              <td colSpan={2}>{p}</td>
            </tr>
          ))}
          {books.map((p, i) => (
            <tr key={p}>
              <td>{fileName(p)}</td>
              <td>
                {!ready.includes(i) ? (
                  'the engine writes it'
                ) : (
                  <a className="lnk" href={`/api/run-book/${i}`} target="_blank" rel="noopener">
                    Open
                  </a>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </Dialog>
  );
}
