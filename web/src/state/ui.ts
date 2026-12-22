/** The state of the page itself: selection, tabs, view options and drafts. The host does not know it. */

import { createStore, useStore } from './store';

export type Workspace = 'setup' | 'toolpaths' | 'simulation' | 'readiness';
export type OpTab = 'geometry' | 'passes' | 'heights' | 'linking';
export type SimTab = 'metrics' | 'findings' | 'navigate' | 'run';
export type Look = 'finished' | 'after' | 'before' | 'model';
export type Colour = 'wood' | 'deviation' | 'height';

/** The item that the Setup inspector shows. */
export type SetupItem =
  | { kind: 'stock' }
  | { kind: 'setup'; id: number }
  | { kind: 'pins' }
  | { kind: 'output' }
  | { kind: 'obstacle'; setup: number; id: number }
  | { kind: 'change'; setup: number; id: number }
  | { kind: 'model'; id: number }
  | { kind: 'tool'; id: number }
  | { kind: 'machine' };

export interface Toast {
  id: number;
  tone: 'info' | 'ok' | 'warn' | 'bad';
  text: string;
  act?: { label: string; run: () => void };
}

export interface Ui {
  ws: Workspace;
  sel: number | null;
  tab: OpTab;
  simTab: SimTab;
  /** The setup that the 3D view shows in the Setup workspace. */
  setup: number | null;
  item: SetupItem;
  look: Look;
  paths: 'selected' | 'all';
  rapids: boolean;
  colour: Colour;
  section: number;
  /** What the Setup workspace shows. */
  stockLook: 'clear' | 'solid' | 'off';
  noShow: string[];
  clean: boolean;
  hidden: number[];
  folds: Record<string, boolean>;
  /** The Simulation panel stays on this toolpath and does not follow the playhead. */
  pin: number | null;
  /** The marks of the timeline that a person turned off. */
  noMarks: string[];
  /** The charts that show the load over the time. */
  overTime: string[];
  dialog: Dialog | null;
  toasts: Toast[];
  /** The AI marks that the operator accepted, by undo step. */
  kept: number[];
}

export type Dialog =
  | { kind: 'open' }
  | { kind: 'save-as'; then?: (() => void) | undefined }
  | { kind: 'import'; relink?: number }
  | { kind: 'unsaved'; what: string; then: (discard: boolean) => void }
  | { kind: 'keys' }
  | { kind: 'warnings' }
  | { kind: 'large'; what: string }
  | { kind: 'library' }
  | { kind: 'machines' }
  | { kind: 'plan' }
  | { kind: 'export' }
  | { kind: 'ask'; title: string; text: string; accept: string; run: () => void };

const FIRST: Ui = {
  ws: 'toolpaths',
  sel: null,
  tab: 'passes',
  simTab: 'metrics',
  setup: null,
  item: { kind: 'stock' },
  look: 'after',
  paths: 'selected',
  rapids: true,
  colour: 'wood',
  section: 0,
  stockLook: 'clear',
  noShow: [],
  clean: false,
  hidden: [],
  folds: {},
  pin: null,
  noMarks: [],
  overTime: [],
  dialog: null,
  toasts: [],
  kept: [],
};

const KEEP = ['ws', 'sel', 'tab', 'simTab', 'setup', 'item', 'look', 'paths', 'rapids', 'colour', 'section', 'stockLook', 'noShow', 'folds', 'pin', 'noMarks', 'overTime'] as const;
const STORE = 'rs_cam.ui';

function restore(): Ui {
  try {
    const kept = JSON.parse(sessionStorage.getItem(STORE) ?? '{}') as Partial<Ui>;
    return { ...FIRST, ...kept };
  } catch {
    return FIRST;
  }
}

export const ui = createStore<Ui>(restore());

ui.subscribe(() => {
  const s = ui.get();
  sessionStorage.setItem(STORE, JSON.stringify(Object.fromEntries(KEEP.map((k) => [k, s[k]]))));
});

export function useUi<R>(pick: (s: Ui) => R): R {
  return useStore(ui, pick);
}

let toastId = 0;

/** Shows one line at the bottom of the page. The same text shows only once. */
export function say(text: string, tone: Toast['tone'] = 'info', act?: Toast['act']): void {
  const id = ++toastId;
  const toast: Toast = act ? { id, tone, text, act } : { id, tone, text };
  ui.set((s) => ({ toasts: [...s.toasts.filter((t) => t.text !== text).slice(-2), toast] }));
  setTimeout(() => unsay(id), tone === 'bad' || act ? 9000 : 4500);
}

export function unsay(id: number): void {
  ui.set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
}

export function openDialog(dialog: Dialog): void {
  ui.set({ dialog });
}

export function closeDialog(): void {
  ui.set({ dialog: null });
}

export function select(id: number): void {
  ui.set({ sel: id });
}

export function toggleFold(key: string): void {
  ui.set((s) => ({ folds: { ...s.folds, [key]: !s.folds[key] } }));
}

export function toggleHidden(id: number): void {
  ui.set((s) => ({ hidden: s.hidden.includes(id) ? s.hidden.filter((h) => h !== id) : [...s.hidden, id] }));
}
