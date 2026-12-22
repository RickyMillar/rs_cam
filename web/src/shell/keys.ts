/** The keyboard of the page. This table is the owner: the window lists it, and the listener runs it. */

import { cancelRun, generate, generateAll, redo, saveProject, setEnabled, undo } from '../state/project';
import { isBusy, snapshot, toolpathOf } from '../state/server';
import { openDialog, toggleHidden, ui, type Workspace } from '../state/ui';
import { playback } from '../sim/playback';
import { views } from '../view/camera';

interface Key {
  keys: string;
  does: string;
  ws?: Workspace[];
  /** Runs from a text field also. */
  always?: boolean;
  run?: () => void;
}

const selected = () => toolpathOf(snapshot(), ui.get().sel);
const withSelected = (f: (t: NonNullable<ReturnType<typeof selected>>) => void) => () => {
  const t = selected();
  if (t) f(t);
};

export const KEYS: { title: string; keys: Key[] }[] = [
  {
    title: 'Project',
    keys: [
      { keys: 'Ctrl O', does: 'Open', always: true, run: () => openDialog({ kind: 'open' }) },
      { keys: 'Ctrl S', does: 'Save', always: true, run: () => void saveProject() },
      { keys: 'Ctrl Shift E', does: 'Export', always: true, run: () => openDialog({ kind: 'export' }) },
      { keys: 'Ctrl Z', does: 'Undo', run: undo },
      { keys: 'Ctrl Shift Z', does: 'Redo', run: redo },
      { keys: '?', does: 'This window', run: () => openDialog({ kind: 'keys' }) },
    ],
  },
  {
    title: 'View',
    keys: [
      { keys: 'F', does: 'Fit', run: () => views.fit() },
      { keys: '1', does: 'Top', run: () => views.turn('top') },
      { keys: '2', does: 'Front', run: () => views.turn('front') },
      { keys: '3', does: 'Right', run: () => views.turn('right') },
      { keys: '4', does: 'Corner', run: () => views.turn('corner') },
      { keys: 'H', does: 'Hide the panels', run: () => ui.set((s) => ({ clean: !s.clean })) },
    ],
  },
  {
    title: 'Toolpaths',
    keys: [
      { keys: 'G', does: 'Generate this one', run: withSelected((t) => !isBusy(snapshot()) && generate(t)) },
      { keys: 'Shift G', does: 'Generate All', run: () => !isBusy(snapshot()) && generateAll() },
      { keys: 'V', does: 'Show or hide the toolpath', run: withSelected((t) => toggleHidden(t.id)) },
      { keys: 'O', does: 'Turn it on or off', run: withSelected((t) => setEnabled(t, !t.enabled)) },
      { keys: 'Ctrl .', does: 'Cancel the run', run: cancelRun },
    ],
  },
  {
    title: 'On a card',
    keys: [
      { keys: '← →', does: 'Next card' },
      { keys: 'Enter', does: 'Select it' },
      { keys: 'Alt ← →', does: 'Move the card' },
      { keys: 'Delete', does: 'Delete the toolpath' },
    ],
  },
  {
    title: 'Simulation',
    keys: [
      { keys: 'Space', does: 'Play or pause', ws: ['simulation'], run: () => playback.toggle() },
      { keys: 'ArrowLeft', does: 'One move back', ws: ['simulation'], run: () => playback.step(-1) },
      { keys: 'ArrowRight', does: 'One move on', ws: ['simulation'], run: () => playback.step(1) },
      { keys: 'Home', does: 'Start', ws: ['simulation'], run: () => playback.seek(0) },
      { keys: 'End', does: 'End', ws: ['simulation'], run: () => playback.seek(Infinity) },
      { keys: '[', does: 'Slower', ws: ['simulation'], run: () => playback.faster(0.5) },
      { keys: ']', does: 'Faster', ws: ['simulation'], run: () => playback.faster(2) },
    ],
  },
  {
    title: 'Numbers',
    keys: [
      { keys: 'Drag', does: 'Change it' },
      { keys: 'Enter', does: 'Type it' },
      { keys: '↑ ↓', does: 'One step' },
      { keys: 'Esc', does: 'Keep the old value' },
    ],
  },
  {
    title: 'Mouse in the view',
    keys: [
      { keys: 'Drag', does: 'Turn' },
      { keys: 'Shift drag', does: 'Move the view' },
      { keys: 'Right drag', does: 'Move the view' },
      { keys: 'Wheel', does: 'Zoom' },
    ],
  },
];

function nameOf(e: KeyboardEvent): string {
  const key = e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  const letter = /^[A-Z]$/.test(key);
  return `${e.ctrlKey || e.metaKey ? 'Ctrl ' : ''}${e.shiftKey && (letter || key.length > 1) ? 'Shift ' : ''}${key}`;
}

export function installKeys(): () => void {
  const all = KEYS.flatMap((g) => g.keys).filter((k) => k.run);
  let tabbed = false;
  const pressed = () => (tabbed = false);
  const listen = (e: KeyboardEvent) => {
    if (e.key === 'Tab') tabbed = true;
    if (e.defaultPrevented || e.altKey) return;
    if (e.key === 'Escape' && ui.get().clean) return ui.set({ clean: false });
    const typing = e.target instanceof HTMLElement && e.target.matches('input:not([type=checkbox]):not([type=range]),select,textarea');
    const name = nameOf(e);
    const key = all.find((k) => k.keys === name && (!k.ws || k.ws.includes(ui.get().ws)));
    if (!key?.run || (typing && !key.always)) return;
    // Space presses the button that the Tab key chose. A click leaves its button behind.
    if (name === 'Space' && tabbed && e.target instanceof HTMLButtonElement) return;
    if (ui.get().dialog && !key.always) return;
    e.preventDefault();
    key.run();
  };
  addEventListener('keydown', listen);
  addEventListener('pointerdown', pressed, true);
  return () => {
    removeEventListener('keydown', listen);
    removeEventListener('pointerdown', pressed, true);
  };
}
