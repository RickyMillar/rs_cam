/** The acts on the project as a whole: open, save, generate, undo. */

import { host } from '../api/client';
import type { Toolpath } from '../api/types';
import { act, attempt, start } from './act';
import { snapshot } from './server';
import { openDialog, say, ui } from './ui';

/** Asks about unsaved changes, then runs the act. */
function guarded(what: string, run: (discard: boolean) => void): void {
  if (!snapshot().project.dirty) return run(true);
  openDialog({ kind: 'unsaved', what, then: run });
}

export function openProject(path: string): void {
  guarded('Open', (discard) => {
    void act('load_project', { args: { path, discard_unsaved: discard } }).then((r) => {
      if (r.ok) ui.set({ sel: null, setup: null, item: { kind: 'stock' }, hidden: [], dialog: null, look: 'after' });
    });
  });
}

export function newProject(): void {
  guarded('New project', (discard) => {
    void attempt(() => host.newProject(discard)).then((r) => {
      if (r.ok) ui.set({ ws: 'setup', sel: null, setup: null, item: { kind: 'stock' }, hidden: [], dialog: null });
    });
  });
}

export async function saveProject(path: string | null = snapshot().project.path): Promise<boolean> {
  if (!path) {
    openDialog({ kind: 'save-as' });
    return false;
  }
  const r = await act('save_project', { args: { path } });
  if (r.ok) say('The project is saved.', 'ok');
  return r.ok;
}

/** The engine knows the last change. The state of the page can be older than an edit that a person made just now. */
function step(run: () => Promise<{ label: string }>, done: string): void {
  void attempt(run, true).then((r) => (r.ok ? say(`${done}: ${r.result.label}`) : say(r.error)));
}

export function undo(): void {
  step(host.undo, 'Undone');
}

export function redo(): void {
  step(host.redo, 'Done again');
}

export function generateAll(): void {
  void start('generate_all');
}

export function generate(t: Toolpath): void {
  void start('generate_toolpath', { toolpath_id: t.id });
}

export function simulate(): void {
  void start('run_simulation', { args: {} });
}

export function cancelRun(): void {
  void act('cancel_generation');
}

export function setEnabled(t: Toolpath, enabled: boolean): void {
  void act('set_toolpath_enabled', { toolpath_id: t.id, args: { enabled } });
}

export function reorder(t: Toolpath, to: number): void {
  void act('reorder_toolpath', { args: { from_index: t.index, to_index: to } }).then(
    (r) => r.ok && say(`${t.name} moved.`, 'info', { label: 'Undo', run: undo }),
  );
}

export function removeToolpath(t: Toolpath): void {
  void act('remove_toolpath', { toolpath_id: t.id }).then(
    (r) => r.ok && say(`${t.name} is deleted.`, 'info', { label: 'Undo', run: undo }),
  );
}
