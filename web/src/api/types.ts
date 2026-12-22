/** The types of the wire. The owner is `planning/web_ui_build_2026-12-23/API.md`. */

export type ToolpathState =
  | 'disabled'
  | 'not_ready'
  | 'ready'
  | 'generating'
  | 'done'
  | 'out_of_date'
  | 'failed'
  | 'waiting';

export type NextAction = 'none' | 'choose_tool' | 'fix_inputs' | 'generate' | 'regenerate' | 'retry';

export interface Project {
  name: string;
  path: string | null;
  dirty: boolean;
  revision: number;
  load_warnings: string[];
  /** The size of the stock before any setup turn, in mm. */
  stock: [number, number, number];
  /** The corner of the stock in the frame of the models. */
  stock_origin: [number, number, number];
  spindle_strategy?: 'match_chart' | 'constant_chip';
  rpm_ceiling?: number | null;
  feed_modulation?: 'off' | 'cap_only' | 'full';
  /** Null means that the engine chooses the cell. */
  sim_resolution_mm?: number | null;
}

export interface UndoStep {
  id: number;
  label: string;
  author: 'user' | 'ai';
  toolpath_id: number | null;
}

export interface UndoState {
  can_undo: boolean;
  can_redo: boolean;
  undo_label: string | null;
  redo_label: string | null;
  steps: UndoStep[];
}

export interface Setup {
  id: number;
  index: number;
  name: string;
  toolpath_ids: number[];
  face_up: string;
  z_rotation: string;
  /** The size of the stock in the view frame of this setup, in mm. */
  stock: [number, number, number];
}

export interface Toolpath {
  id: number;
  index: number;
  setup_id: number | null;
  name: string;
  kind: string;
  kind_label: string;
  enabled: boolean;
  tool_id: number | null;
  model_id: number;
  state: ToolpathState;
  reason: string | null;
  waits_on: number[];
  next_action: NextAction;
  /** Changes when the path changes. It is the cache key of the path. */
  result_key: string | null;
  /** Changes when an input changes. */
  revision: number;
  locked: boolean;
  auto_regen: boolean;
  time_s: number | null;
  time_basis: string | null;
}

/** `from` needs `to`. */
export interface Edge {
  from: number;
  to: number;
  kind: 'stock' | 'regions';
  state: 'ready' | 'pending' | 'broken';
}

export interface Tool {
  id: number;
  number: number;
  name: string;
  kind: string;
  kind_label: string;
  diameter: number;
}

export interface Model {
  id: number;
  name: string;
  path: string;
  kind: string | null;
  key: string;
  has_mesh: boolean;
  items: number;
  /** `edges` are the edges of a solid. */
  lines: 'drawing' | 'edges' | null;
  error: string | null;
}

export interface Lane {
  lane: string;
  active: boolean;
  job: string | null;
  phase: string | null;
  queued: number;
  elapsed_s: number | null;
  toolpath_id: number | null;
}

export interface Plan {
  done: number;
  total: number;
  label: string;
  toolpath_id: number | null;
  phase: 'generating' | 'simulating';
}

export interface Jobs {
  lanes: Lane[];
  plan: Plan | null;
  confirm: { message: string; accept_label: string } | null;
}

export interface Sim {
  key: string | null;
  fresh: boolean;
  status: 'no_run' | 'running' | 'released' | 'current' | 'out_of_date' | 'not_generated';
  missing_toolpath_id: number | null;
  total_moves: number;
  total_s: number | null;
  playhead: number;
}

export interface Notice {
  id: number;
  severity: 'info' | 'warning' | 'error';
  text: string;
}

/** The complete small state. The host sends it after each change. */
export interface Snapshot {
  seq: number;
  project: Project;
  undo: UndoState;
  setups: Setup[];
  toolpaths: Toolpath[];
  edges: Edge[];
  tools: Tool[];
  models: Model[];
  jobs: Jobs;
  sim: Sim;
  notices: Notice[];
}

export interface FileEntry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
}

export interface FileList {
  dir: string;
  parent: string | null;
  entries: FileEntry[];
}

export type FileKind = 'project' | 'model' | 'folder';

export interface RunSpan {
  toolpath_id: number;
  setup_id: number;
  start_move: number;
  end_move: number;
  start_s: number;
  end_s: number;
}

export interface RunMark {
  kind: string;
  toolpath_id: number;
  move: number;
  s: number;
  label: string;
}

/** The order of the last simulation. */
export interface SimRun {
  key: string;
  total_moves: number;
  total_s: number;
  spans: RunSpan[];
  marks: RunMark[];
}

export type Layout = 'one' | 'setup' | 'toolpath';

/** The options of the export that no project file holds. Null takes the default of the controller or the project. */
export interface ExportOptions {
  layout: Layout | null;
  name: string;
  wcs: string | null;
  safe_z: number | null;
  warmup_s: number;
  dry_run: boolean;
  tool_change: 'pause' | 'm6' | 'suppress' | null;
}

export interface ExportFile {
  name: string;
  lines: number;
  bytes: number;
  findings: { severity: 'info' | 'warning' | 'error'; line: number; text: string }[];
  /** What the header of the file names. */
  warnings: { id: string; toolpath_id: number | null; danger: string; face: string; detail: string }[];
  cautions: string[];
}

export interface ExportView {
  /** Names the prepared text. A save with an old key writes nothing. */
  key: string;
  options: ExportOptions;
  layout: Layout;
  project: {
    post: string;
    posts: { value: string; label: string }[];
    safe_z: number;
    waits_for_spindle: boolean | null;
    mist_output: boolean | null;
    native_drill_cycles: boolean | null;
    setups: number;
    pauses: { setup_id: number; name: string; message: string | null }[];
  };
  folder: string | null;
  files: ExportFile[];
  error: string | null;
}

export type SaveResult =
  | { outcome: 'written'; paths: string[]; run_books: string[] }
  | { outcome: 'exists'; names: string[] };
