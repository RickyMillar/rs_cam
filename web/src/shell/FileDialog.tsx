/** The folders and files of the PC of the engine. The host lists them. */

import { useEffect, useState } from 'react';
import { host } from '../api/client';
import type { FileKind } from '../api/types';
import { act } from '../state/act';
import { edit } from '../state/edits';
import { openProject, saveProject } from '../state/project';
import { useRead } from '../state/reads';
import { useSnap } from '../state/server';
import { closeDialog, ui } from '../state/ui';
import { fileName } from '../lib/format';
import { Message } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { Icon } from '../ui/Icon';

function size(bytes: number): string {
  return bytes < 1e6 ? `${Math.max(1, Math.round(bytes / 1e3))} KB` : `${(bytes / 1e6).toFixed(1)} MB`;
}

export function Browser(props: { kind: FileKind; dir: string | undefined; onDir: (dir: string) => void; onPick?: (path: string) => void }) {
  const { kind, dir, onDir, onPick } = props;
  const { data, error, loading } = useRead(`files/${kind}/${dir ?? ''}`, String(ui.get().dialog?.kind), () => host.files(kind, dir));
  // Without a folder the engine gives its own. The dialog must know it, because its button writes there.
  const first = dir === undefined ? data?.dir : undefined;
  useEffect(() => {
    if (first !== undefined) onDir(first);
  }, [first]);
  if (error) return <Message tone="bad">{error}</Message>;
  if (!data) return <Message icon="busy">{loading ? 'The folder loads' : 'No folder'}</Message>;
  const list = [...data.entries].sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name));
  return (
    <>
      <p className="dirp" data-tip={data.dir}>
        <bdi>{data.dir}</bdi>
      </p>
      <div className="flst" role="listbox" aria-label="Files">
        {data.parent && (
          <button type="button" onClick={() => onDir(data.parent as string)}>
            <Icon name="left" />
            <b>Parent folder</b>
          </button>
        )}
        {list.map((e) => (
          <button type="button" key={e.path} onClick={() => (e.dir ? onDir(e.path) : onPick?.(e.path))}>
            <Icon name={e.dir ? 'right' : 'block'} />
            <b>{e.name}</b>
            {!e.dir && <span>{size(e.size)}</span>}
          </button>
        ))}
        {list.length === 0 && <p className="hint">{kind === 'folder' ? 'This folder holds no other folder.' : 'This folder has no file of this kind.'}</p>}
      </div>
    </>
  );
}

function folderOf(path: string | null): string | undefined {
  return path ? path.slice(0, path.lastIndexOf('/')) || '/' : undefined;
}

export function OpenDialog() {
  const [dir, setDir] = useState<string>();
  return (
    <Dialog title="Open a project">
      <Browser kind="project" dir={dir} onDir={setDir} onPick={openProject} />
    </Dialog>
  );
}

/** Reads a new model, or gives the model `relink` another file. */
export function ImportDialog({ relink }: { relink?: number | undefined }) {
  const [dir, setDir] = useState<string>();
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const pick = async (path: string) => {
    setBusy(path);
    setError('');
    if (relink !== undefined) {
      const r = await edit({ edit: 'relink_model', id: relink, path });
      setBusy('');
      return r.ok ? closeDialog() : setError(r.error);
    }
    const r = await act<{ model_id?: number; id?: number }>('import_model', { args: { path } }, true);
    setBusy('');
    if (!r.ok) return setError(r.error);
    closeDialog();
    const id = r.result?.model_id ?? r.result?.id;
    ui.set({ ws: 'setup', ...(id === undefined ? {} : { item: { kind: 'model' as const, id } }) });
  };
  return (
    <Dialog title={relink === undefined ? 'Import a model' : 'Use another file'}>
      {error && <Message tone="bad">{error}</Message>}
      {busy ? (
        <Message icon="busy">{`${fileName(busy)} loads`}</Message>
      ) : (
        <Browser kind="model" dir={dir} onDir={setDir} onPick={(p) => void pick(p)} />
      )}
    </Dialog>
  );
}

export function SaveAsDialog({ then }: { then?: (() => void) | undefined }) {
  const { project } = useSnap();
  const [dir, setDir] = useState(folderOf(project.path));
  const [name, setName] = useState(project.path ? fileName(project.path) : `${project.name || 'project'}.toml`);
  const { data } = useRead(`files/project/${dir ?? ''}`, 'save-as', () => host.files('project', dir));
  const file = name.trim().endsWith('.toml') ? name.trim() : `${name.trim()}.toml`;
  const folder = data?.dir ?? dir;
  const path = folder ? `${folder.replace(/\/$/, '')}/${file}` : '';
  const replaces = data?.entries.some((e) => e.name === file && e.path !== project.path) ?? false;
  const ok = name.trim() !== '' && !name.includes('/') && path !== '';
  const save = async () => {
    if (!ok || !(await saveProject(path))) return;
    closeDialog();
    then?.();
  };
  return (
    <Dialog
      title="Save the project as"
      foot={
        <>
          <span className="sp" />
          <button type="button" className="quiet" onClick={closeDialog}>
            Cancel
          </button>
          <button type="button" className="pri" disabled={!ok} onClick={() => void save()}>
            {replaces ? 'Replace' : 'Save'}
          </button>
        </>
      }
    >
      <label className="cell">
        <span className="lb">Name</span>
        <input
          className="tx"
          data-first
          aria-label="Name of the file"
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && void save()}
        />
      </label>
      {replaces && <Message tone="warn">{`${file} is there already. This save replaces it.`}</Message>}
      <Browser kind="project" dir={dir} onDir={setDir} onPick={(p) => setName(fileName(p))} />
    </Dialog>
  );
}
