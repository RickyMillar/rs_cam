# The wire between the host and the browser

Base address `http://127.0.0.1:8770`. Same origin in the built program; in
development, Vite proxies `/api` and `/mcp` to it. Ids are stable; an `index` is
only a position and can change. The browser sends ids.

## 1. State (small, always complete)

`GET /api/state` gives a `Snapshot`. `GET /api/events` (SSE) sends the same
type as event `state` after each change, and at most each 100 ms. The type is
generated: `GET /api/schema` gives its JSON Schema.

```ts
interface Snapshot {
  seq: number;                       // grows by one for each event
  project: { name: string; path: string | null; dirty: boolean; revision: number;
             load_warnings: string[];
             stock_origin: [x, y, z] };
  undo: { can_undo: boolean; can_redo: boolean; undo_label: string | null; redo_label: string | null;
          steps: { id: number; label: string; author: 'user' | 'ai'; toolpath_id: number | null }[] }; // newest last
  setups: { id: number; index: number; name: string; toolpath_ids: number[]; face_up: string; z_rotation: string }[];
  toolpaths: { id: number; index: number; setup_id: number; name: string; kind: string; kind_label: string; enabled: boolean;
    tool_id: number | null; model_id: number;
    state: 'disabled'|'not_ready'|'ready'|'generating'|'done'|'out_of_date'|'failed'|'waiting';
    reason: string | null; waits_on: number[]; next_action: string;
    result_key: string | null;       // changes when the path changes: use it as the cache key
    revision: number;                // changes when an input changes: read the details again
    locked: boolean; auto_regen: boolean; time_s: number | null }[];
  edges: { from: number; to: number; kind: string }[];     // the dependency lines, core rule
  tools: { id: number; number: number; name: string; kind: string; diameter: number }[];
  models: { id: number; name: string; kind: string | null; key: string; has_mesh: boolean; error: string | null }[];
  jobs: { lanes: { lane: string; active: boolean; job: string | null; queued: number; elapsed_s: number | null }[];
          plan: { done: number; total: number; label: string; toolpath_id: number | null; phase: 'generating'|'simulating' } | null;
          confirm: { message: string; accept_label: string } | null };
  sim: { key: string | null; fresh: boolean; status: string; total_moves: number; total_s: number | null; playhead: number };
  notices: { id: number; severity: 'info'|'warning'|'error'; text: string }[];
}
```

## 2. Reads and writes: one door

`POST /api/tool/{name}` with `{ args?: object, toolpath_id?: number, gesture?: string, detach?: boolean }`.

- `name` is an MCP tool name. The 108 tools and their input schemas are at
  `GET /api/tools`. The AI uses the same tools, so the numbers agree.
- `toolpath_id`: the host finds the present `index` and puts it in `args`.
- `gesture`: writes with the same text are one undo step (a drag).
- `detach`: answer at once with `202`. Use it for `generate_all`,
  `generate_toolpath`, `run_simulation`, `collision_check`. The progress and
  the end come in the state events.
- Answer: `{ ok: true, result: any }` or `{ ok: false, error: string }`.
  `result` is the parsed JSON of the tool. Real samples of each form are in
  `../web_ui_design_2026-12-22/data/`.

`POST /api/undo`, `POST /api/redo`. `POST /api/confirm {accept: boolean}`
answers `jobs.confirm`. `POST /api/notice/{id}/dismiss`.
`POST /api/toolpath/{id}/flags {locked?, auto_regen?}`.
`POST /api/project/new {discard?: boolean}`.
`GET /api/files?dir=…&kind=project|model|folder` lists a local folder:
`{dir, parent, entries:[{name, path, dir:boolean, size}]}`; no `dir` gives the
folder of the project. `GET /api/recent` gives `[path]`.

`POST /api/edit {edit: "<name>", …}`: the project commands that no MCP tool has.
Each is one undo step. A refusal is a 409 with `{ok:false, error}`.

| `edit` | Fields |
|---|---|
| `rename_toolpath`, `rename_setup` | `id`, `name` |
| `duplicate_toolpath`, `duplicate_tool`, `remove_setup`, `remove_model`, `reload_model` | `id` |
| `setup_two_sided` | |
| `setup_models` | `id`, `models: number[]` |
| `setup_pause_message` | `id`, `message: string \| null` |
| `setup_datum` | `id`, `xy` (`corner_fl`, `corner_fr`, `corner_bl`, `corner_br`, `center`, `pins`, `manual`), `z` (`stock_top`, `table`, `manual`, `offset:3.5`), `notes` |
| `machine_collet` | `collet: {system, nut} \| null` |
| `pin_part_models` | `models: number[] \| null` |
| `tool` | `id`, `name?`, `number?`, `tool_type?` (a new type takes its missing geometry from its defaults) |
| `relink_model` | `id`, `path` (a file of the same kind) |
| `machine_limits` | `max_feed_mm_min?`, `max_shank_mm?` |
| `machine_preset`, `save_machine` | `name` |
| `save_tool` | `id`, `catalog` |
| `post` | `format?`, `safe_z?`, `spindle_rpm?`, `high_feedrate_mode?`, `high_feedrate?` |
| `controller_option` | `option` (`waits_for_spindle`, `mist_output`, `native_drill_cycles`), `value: boolean \| null` |

`GET /api/setup-sheet` gives the setup sheet as an HTML page.

Reads of one thing (404 for an unknown id):

| Address | Answer |
|---|---|
| `GET /api/toolpath/{id}` | `{stock_source, dressups: [{name, description, type, optional, value, range, owner}], heights_set, shoe, stock_bottom_z}`. A field that the operation cannot use is not in the list |
| `GET /api/setup/{id}` | datum, obstacles, stock changes and pins in the view frame of the setup |
| `GET /api/project-tool/{id}` | the full record of a tool |
| `GET /api/materials`, `/api/machine-presets`, `/api/output` | the lists of the Setup page, and the controller block |
| `POST /api/finish-plan` | the numbers and the picture of `preview_tier_map` |

Export (`export.rs`). A finding never refuses an export:

| Address | Use |
|---|---|
| `GET /api/export`, `POST /api/export` | the files, the warnings and the options. `key` names this state |
| `GET /api/export/text/{n}?key=` | the text of file `n` |
| `POST /api/export/save` | `{key, folder, replace?, run_book?}` writes the files |
| `GET /api/export/svg` | the paths as SVG |
| `GET /api/run-book/{n}` | the run book as HTML. 404 until it is ready |

The `Snapshot` has some more fields than section 1 shows: `project.stock` and
`setups[].stock` (`[x, y, z]` in mm), `toolpaths[].time_basis`, `edges[].state`,
`tools[].kind_label`, `models[].path`, `models[].items`, `models[].lines` (`drawing`, `edges` or null), `project.pauses`, `lanes[].phase`,
`lanes[].toolpath_id`, `sim.missing_toolpath_id`. `sim.status` is `no_run`,
`running`, `released`, `current`, `out_of_date` or `not_generated`.

## 3. Bulk data (binary)

`application/x-rscam`: `u32 magic 0x31435352`, `u32 n`, `n` bytes of UTF-8 JSON
(padded with spaces to a multiple of 4), then the arrays. Little endian. The JSON is
`{ meta: {...}, arrays: { name: { type: 'f32'|'u32'|'u8', offset, len } } }`;
`offset` is in bytes from the first byte after the JSON, `len` counts elements.
Each array starts on a multiple of 4. All positions are millimetres in the view frame of
the setup (Z up, the stock corner at 0,0,0).

| Address | Arrays | meta |
|---|---|---|
| `GET /api/bulk/model/{id}?setup={id}` | `position` f32x3, `index` u32 | `bounds` |
| `GET /api/bulk/path/{toolpath_id}` | `position` f32x3 (line vertices, arcs are divided), `move` u32 per vertex, `kind` u8 per vertex (0 rapid, 1 cut, 2 entry or link), `feed` f32 per vertex | `moves` |
| `GET /api/bulk/stock/start?setup={id}` | `position`, `index` | |
| `GET /api/bulk/stock/final?setup={id}` | `position`, `index`, `color` u8x3, `deviation` f32 (may be absent) | `key` |
| `GET /api/bulk/stock/after/{toolpath_id}` | `position`, `index`, `color`: the stock of the run after this toolpath, in the frame of its setup | |
| `&fineness=view\|picture` on each `stock` door | The engine samples the stock on a coarser grid when it has more cells than the view (2 million) or the picture (60,000) needs. The simulation, the numbers and the G-code do not change. | |
| `GET /api/bulk/drawing/{model_id}?setup={id}` | `position` f32x3 (two vertices for each line), `item` u32 per vertex. A solid also gives `face_position` (three corners for each triangle) and `face` (the `brep` of a key) | `keys`: the key of each item. Compare the numbers of a key after a round to 4 decimals |
| `GET /api/bulk/load/{toolpath_id}?buckets=` | `s`, `move`, and for `chip`, `power`, `deflection`, `force`: the peak of each time step (NaN in air), `{m}_edge`, `{m}_time`, `{m}_move`; `heat`, `heat_move` | the limits, the verdicts, the force lines, the cuts over the budget |
| `GET /api/bulk/time` | `seconds` f32: the time at the end of each move of the run | |

A 404 with `{error}` means that the data does not exist yet.

## 4. Playback

`GET /api/sim/run` gives the order of the run: `{ key, total_moves, total_s,
spans: [{ toolpath_id, setup_id, start_move, end_move, start_s, end_s }],
marks: [{ kind, toolpath_id, move, s, label }] }`.
`POST /api/playback {move, moving?}` moves the one playhead and answers with the stock at that move as
bulk data: `position`, `index`, `color`; with `moving: true` the mesh is a fast top surface: use it while the person plays or drags, and ask once without it at the end; meta `{ move, waiting, tool: { x, y, z, radius, kind,
stickout, cutting_length, toolpath_id } | null, setup_id }`. `waiting: true` has no arrays: ask again.
Send the next request after the answer to the last one. The browser moves the tool
itself between two answers, from the path data and `/api/bulk/time`.

## 5. Lost connection

SSE closes. The browser shows `No connection`, keeps the page, refuses writes and
connects again. The first event after it is complete, so no gap handling is needed.
