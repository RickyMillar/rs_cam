import { useState } from 'react';
import { host } from '../api/client';
import { fileName, plural } from '../lib/format';
import { newProject, openProject, redo, saveProject, undo } from '../state/project';
import { useSnap } from '../state/server';
import { openDialog } from '../state/ui';
import { IconButton } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { type Anchor, anchorOf, Menu, type MenuItem } from '../ui/Popover';

const RECENT = 4;

export function ProjectMenu() {
  const snap = useSnap();
  const [at, setAt] = useState<Anchor | null>(null);
  const [recent, setRecent] = useState<string[]>([]);
  const { project, undo: steps } = snap;
  const name = project.path ? fileName(project.path).replace(/\.toml$/, '') : project.name || 'Untitled';
  const warnings = project.load_warnings.length;

  const open = (e: Element) => {
    setAt(anchorOf(e));
    host.recent().then(setRecent, () => setRecent([]));
  };

  const items: (MenuItem | 'line')[] = [
    { label: 'New project', run: newProject },
    { label: 'Open…', keys: 'Ctrl O', run: () => openDialog({ kind: 'open' }) },
    ...recent
      .filter((p) => p !== project.path)
      .slice(0, RECENT)
      .map((p) => ({ label: fileName(p), note: p, run: () => openProject(p) })),
    'line',
    { label: 'Save', keys: 'Ctrl S', run: () => void saveProject() },
    { label: 'Save as…', run: () => openDialog({ kind: 'save-as' }) },
    'line',
    { label: 'Import a model…', run: () => openDialog({ kind: 'import' }) },
    { label: 'Export…', keys: 'Ctrl Shift E', run: () => openDialog({ kind: 'export' }), disabled: snap.toolpaths.length === 0 },
    'line',
    { label: 'Undo', keys: 'Ctrl Z', run: undo, disabled: !steps.can_undo, note: steps.undo_label ?? undefined },
    { label: 'Redo', keys: 'Ctrl Shift Z', run: redo, disabled: !steps.can_redo, note: steps.redo_label ?? undefined },
    'line',
    { label: 'Keyboard and mouse', keys: '?', run: () => openDialog({ kind: 'keys' }) },
  ];

  return (
    <>
      <button
        type="button"
        className="prj"
        aria-haspopup="menu"
        aria-label={`Project ${name}${project.dirty ? ', not saved' : ''}`}
        data-tip={`${project.path ?? name}${project.dirty ? '\nIt has changes that are not saved.' : ''}`}
        onClick={(e) => open(e.currentTarget)}
      >
        <Icon name="menu" />
        <b>{name}</b>
        {project.dirty && <i className="dty" />}
      </button>
      {warnings > 0 && (
        <IconButton
          icon="warn"
          small
          className="lwn t-warn"
          label={`${plural(warnings, 'warning')} of the project file`}
          onClick={() => openDialog({ kind: 'warnings' })}
        />
      )}
      {at && <Menu at={at} items={items} label="Project" onClose={() => setAt(null)} />}
    </>
  );
}
