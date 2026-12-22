# Web front end: the architecture map

Date: 2026-12-22. Base: HEAD `e3da54be0`. Status: PROPOSAL with three operator
rulings: the browser interface replaces egui, one user and one AI, local use
only. `DECISIONS.md` lists the rulings and the open rows. No code exists.

Marks: **[F]** a fact from the audit (`areas/A01` to `A12`). **[P]** a
proposal of the lead. **[U]** not proven; section 12 names the proof.

## 1. The result in short

1. [F] The hard part is not the drawing of the panels. The GUI crate owns
   562 of the 589 audited rules, and a web client must not copy them.
2. [P] The central work is a new **engine host** without egui. It sits between
   `rs_cam_core` and every client. egui, MCP, the CLI and the browser use it.
3. [F] Most of that code exists. `controller/`, `compute/`, `state/` and `io/`
   hold about 18,500 code lines without tests, with few egui types.
4. [P] The macro registry stays the base of the API. It needs a `web` column,
   a read registry and a change event.
5. [P] Build the host first, with egui as its first client. The browser is the
   second client. This keeps one path at all times.

Rows can repeat between areas, so the row counts are not exact totals.

## 2. The layers [P]

| Layer | Owns | Must not own |
|---|---|---|
| `rs_cam_core` | project data, `apply(Command)`, generation, simulation, verdicts, operation schema | clients, clocks, sockets |
| engine host (new crate) | one open project: session, jobs, plan, automatic regeneration, undo, display results, change events | egui types, windows, file dialogs |
| wire crate (new) | data types for the network, generated TypeScript types | rules |
| adapters: local web server, MCP, CLI, egui (until it is removed) | transport, local files | rules, project state |
| desktop shell (Tauri or similar) | window, file dialogs, start and stop of the host | rules, a second interface |
| browser client | layout, drafts, camera, selection display, playhead, drawing | project rules, safety verdicts |

The browser and the shell load the same client files and use the same local
connection. The shell adds native dialogs through one small interface. In a
plain browser, the host lists the local folders instead.

One host runs one open project on one thread, as the GUI thread does today. It
has its own clock. Workers send it a wake message. No work waits for a frame.

[F] Today these need a painted frame: `handle_events` (`app.rs:1432`), the
panel side effects, the feeds memo and the inspector undo snapshot.

## 3. The API: four registries

| Registry | Today [F] | Needed [P] |
|---|---|---|
| Command | 77 rows in `for_each_command!` | add the `web` column |
| Job | 6 rows, and composite jobs outside it | add generate all, simulate, checks, export; each job has an id, progress and cancel |
| Read | 6 core rows; the GUI calls 121 session reads directly | one row for each view model |
| Client act | 69 view rows | mark each row `client` (camera, tabs) or `host` (result adoption, checks) |

Rules for the wire [P]:

- **Stable ids, not indices.** [F] 53 of the 89 core rows take an index. An
  index can point to a different item after another client edits. The wire
  sends an id, and the host resolves it in the same step as the write.
- **View models, not 121 endpoints.** One read serves one panel, for example
  `toolpath_inspector(id)`. The host composes it. [F] 60 of the 121 answers do
  not derive `Serialize`.
- **Internal rows stay internal.** [F] 8 rows carry job results or `Arc` data.
  Their `web` value is `Skip("engine internal")`.
- **Types are generated.** The browser types come from the Rust types, so a
  changed field stops the client build.
- [F] The new column makes 158 literals fail to compile, which is the aim. The
  sentries that list three columns by hand must change in the same commit.
- [F] 29 of 108 MCP tools are outside both registries. Each needs a row.

## 4. Live updates

[F] `Effects.stale` holds toolpath indices only. No change message exists for
progress, job completion, a new simulation, notices or a project load.

[P] The host sends one ordered event stream:

| Event | Content |
|---|---|
| `changed` | sequence number, project revision, author, changed subjects (ids and kinds), stale toolpaths |
| `job` | job id, author, phase, progress if known, end state |
| `result` | which result moved, its revision, content keys of its binary data |
| `notice` | severity, text, subject, the act that fixes it |
| `project` | load, new, save, unsaved state |

A client that finds a gap in the sequence reads its view models again. The
same path serves reconnection. The author is the user or the AI. A client compares revisions, not pointers. [F]
Several caches use `Arc` addresses as keys today.

## 5. The edit contract

[F] The inspector rebuilds a draft in each frame and compares `Debug` text. It
then sends the whole toolpath config, also for each frame of a drag. With two
clients, a whole-config write can replace a newer value.

[P]
1. The browser holds the draft of the focused field.
2. A write names the subject id, the changed fields and the base revision.
3. The host applies it to the present config. It refuses the write only if
   another client changed the same field after that revision.
4. A drag has a gesture id. The browser shows the local value. The host gets
   the last value, and one gesture is one undo step.
5. The answer holds the accepted value, the findings and the ready state. [F]
   Core accepts an edit with a missing model and refuses at generation.
6. Pin, obstacle, stock change and import drafts have one form: begin, preview,
   commit, cancel. Cancel leaves no change.

## 6. Undo [P]

- The host records undo for **each** command, with the author and gesture id.
- [F] Today 10 edit kinds have undo. Add, delete and reorder have none. No MCP
  write makes an undo step.
- [F] The inspector snapshot opens and closes in paint code. The host replaces
  it with the gesture id.
- [F] A step holds full copies and has no byte limit. Undo of a deleted item
  must also restore its place, its references and, if possible, its result.

## 7. Who owns which state [P]

| State | Owner | Saved |
|---|---|---|
| Project, undo, results, simulation display data, checks, plan | host, one per project | project file; results are not saved today |
| Export options (work offset, units, safe Z, dry run, tool change) | project | [F] not saved today, and they change the G-code |
| Automatic regeneration, lock | project | [F] not saved today |
| Playhead | host, one for the project | no |
| Workspace, tab, selection, camera, overlays | browser window | no |
| Preferences, recent projects, key bindings | user | user settings |
| Tool and machine libraries | user | versioned entries. [F] Today a save rewrites the whole file |

An MCP act that moves the view must name the window that it controls. [F] Today
each MCP write moves the focus and workspace of the one GUI.

## 8. Bulk data and the 3D view

Bulk data uses binary messages with a content key. The browser keeps each part
until its key changes. It never travels as JSON.

| Data | Sent [P] | Made in the browser [P] |
|---|---|---|
| Models | positions, triangles, face and edge ids | normals, pick index, highlight |
| Toolpaths | moves, kinds, feeds, span ids | lines, colours, scrub range |
| Final stock | positions, triangles, material slots, deviations | colours, normals |
| Playback stock | height grid of the entry direction | surface |
| Charts | binned series, limits and markers for one zoom range | marks, hover |
| Colour scales | stops, limits, labels, units | legend |

[F] The GPU vertex is 36 bytes today, and 24 of them are the normal and the
colour. The browser can calculate both.

**Picking.** [F] Each hover frame casts rays on core data, and hover asks core
what a click does. [P] The browser finds the triangle or line under the
pointer. A table from triangle to core item arrives with the model. The host
decides the meaning of a click (`click_edit`), because core owns the selection
rules. The mouse order in `areas/A08_viewport.md` is a requirement. **[U]**

**Drawing.** About half of the view is standard. Custom shaders remain for face
state, wide lines, edges and the outline. WebGL has no fragment storage buffer,
so face state moves to a texture. **[U]**

## 9. Playback

[F] The GUI thread moves the playhead, cuts the stock, meshes it and uploads
it, at most each 50 ms. Workers do only the run, the holder check and a fresh
stock for a backward scrub.

[P] The host holds the one playhead. The browser moves the tool between the
host positions, so the motion stays smooth. The host cuts
the stock and sends the height grid. On pause it sends the full mesh. The
browser shows the newest grid and drops old ones.

- [F] One dexel cell costs 17 bytes, and the grid limit is 16 M cells. So one
  live stock costs up to about 272 MB (16 M x 17 B). One
  shared playhead keeps one live stock.
- [F] The recorded peak for wanaka is 9.4 to 18.3 GB. The browser cannot hold
  the simulation.
- The grid stream over the local connection is not proven. **[U]**

## 10. Where each rule goes [P]

| Rule kind | Rows | Place |
|---|---|---|
| derivation | 99 | core if it is CAM; host if it joins results |
| validation, refusal | 137 | core, with a typed cause and one text |
| default | 82 | core; the host adds "follow the selection" |
| freshness, undo | 56 | host |
| order | 65 | host for jobs; browser for lists; check each row |
| view, format | 132 | browser; shared number formats and words come from core |
| other | 18 | check each row |

[F] Of 163 rules in the engine and API areas, 142 need no egui.

**Operation forms.** [F] 25 operations have hand-written forms. The core schema
has name, type, default, range and part of the help. [P] Add the label, unit,
step, group, order, visibility rule and empty-field text to `#[param(..)]`.
Heights, linking and boundary need the same schema. One generic form then
serves the browser. Special editors, such as the height diagram, attach by name.

**Safety verdicts.** [F] The GUI collects the evidence for the core triage and
mirrors the core group builder. [P] The host does both, one time, for each
client. A client only shows the verdict.

**One export path.** [F] Menu export, wizard export, MCP and the CLI differ in
checks and in files. [P] One host job makes a manifest: program bytes, setup
sheet, run book, findings and the settings used. An adapter saves or downloads
it.

## 11. Files and local access [P]

- [F] A project refers to model files by path and reads them again on load,
  rescale and relink. This stays. The API names a model by id, and only the
  host knows the path.
- Export and save run in the host, which writes local files as today.
- The host listens on this PC only and needs a session token, because any web
  page can send requests to a local port.
- A closed window does not stop a job.
- The cloud is out of scope. Three rules keep it possible at no added cost: no
  client reads the host memory, no client holds a path, and each message has a
  wire type.

## 12. What must be proven before the design is final

| Proof | Question | Pass condition |
|---|---|---|
| P1 host | Can egui and MCP run on the host with no window? | rivmap100 loads, generates, simulates and exports headless; the G-code bytes equal the present output |
| P2 edit | Does the edit contract hold? | a browser drag and an MCP write on one toolpath lose no value; undo returns both |
| P3 view | Can the browser draw and pick as egui does? Is WebKitGTK (Tauri) as good as Chromium? | the same model, clicks and expected items give the same selection; measured frame time in both engines on this PC |
| P4 playback | Is the grid stream good enough? | measured refresh rate, delay and memory on rivmap100 and wanaka; the operator judges it |
| P5 form | Can one generic form serve the operations? | the fields and conditions of 3 different operations match the present form |

## 13. The order of work [P]

1. Repair the safety defects in `DEFECTS.md`.
2. Move the host out of the GUI crate, with egui as its client (P1).
3. Add ids, change events, undo and the edit contract to the host (P2).
4. Add the read registry, wire types and the `web` column.
5. Move the form data into the core schema (P5).
6. Make the proofs for the 3D view and playback (P3, P4).
7. Then choose the MVP. It can omit features. It cannot omit sections 2 to 7.

Steps 1 to 5 also improve egui and MCP. They keep their value if the browser
client stops.

## 14. What stays and what is lost

- Stay: core, the registries, 57 test files with no egui need, the design
  tokens, the action table, the component rules.
- Write again: panels, charts, 3D drawing, 97 interface behaviour tests.
- Lost: 25 egui layout tests, `get_ui_widgets`, `ui_input`. Browser automation
  replaces these tools.

## 15. Limits of the audit

- No agent ran the GUI. The facts come from the code.
- The lead checked selected claims, not each row.
- Test modules and seven source files are not covered. `mcp_server.rs`,
  `mcp_lifecycle.rs` and `rs_cam_mcp/src/server.rs` are read in part.
- Connection cost, browser memory and drawing speed are not measured.
- This map gives no effort estimate.
