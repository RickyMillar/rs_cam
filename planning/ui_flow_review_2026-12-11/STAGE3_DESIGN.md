# Stage 3 design: the menu bar, the add-operation picker and the keys

Date: 2026-12-15. Author: rs-cam-designer. Status: for the lead.
Sources: `FIX_PLAN.md` (R1, R2, R4, R5, Stage 3 items 1-7, state 2026-12-15),
`IA_FINDINGS.md` (M01, M02, M05, M06, M19, M20), `FINDINGS.md` (F26),
`STAGE2_DESIGN.md` (format), `ATLAS_PROCEDURE.md`, `stage0_report.md`.
Tags: [C] read in the code, [M] measured in a campaign file, [I] inferred.

## 1. Recommendation

1. Add ONE action table, `ui/actions.rs`. The menu bar, the toolpath row menu, the shortcut window and the key dispatch read it. Delete the key block in `menu_bar.rs` and the hand grids in `shortcuts_window.rs`.
2. Do not extend `for_each_ui_command!`. It stays the MCP wire registry; the table sends the same `AppEvent`s, so MCP reach does not change.
3. Keep the partial `OpGroup` work. Change the op labels in `registry.rs` to noun-first sentence case with no "Finish" (R2). Shorten three long descriptions.
4. Delete the Simulation Escape arm (`app/input.rs:770`). Escape closes one surface and never changes the workspace (R5).
5. Five parts with disjoint files. Each part ends with its sentries, `rs_cam_viz --lib` and clippy.

## 2. The decided design

### 2.1 The action table (`crates/rs_cam_viz/src/ui/actions.rs`, new)

```rust
pub enum ActionId { /* one variant per row of §2.3; Workspace(Workspace) for the 4 workspace rows */ }
pub enum MenuId { File, Edit, Toolpath, Tools, Workspace, Simulation, View, Help, None }
pub enum KeyScope { Global, Authoring, Viewport, Simulation, PickMode }
pub struct ActionRow {
    pub id: ActionId,
    pub menu: MenuId,          // MenuId::None: a key with no menu item (pick mode)
    pub label: &'static str,   // the menu text; the automation id is slug(label)
    pub keys: &'static [egui::KeyboardShortcut], // the first is the menu text
    pub scope: KeyScope,
}
pub const ACTIONS: &[ActionRow];
pub enum Target { Selection, Toolpath(ToolpathId) }
pub fn enabled(id: ActionId, state: &AppState, target: Target) -> Result<(), &'static str>;
pub fn event(id: ActionId, state: &AppState, target: Target) -> Option<AppEvent>;
pub fn shortcut_text(ctx: &egui::Context, row: &ActionRow) -> Option<String>; // ctx.format_shortcut
pub fn menu_items(ui: &mut egui::Ui, menu: MenuId, state: &AppState, events: &mut Vec<AppEvent>);
pub fn row_item<'a>(id: ActionId, state: &AppState, target: Target) -> RowMenuItem<'a>;
pub fn dispatch_keys(ctx: &egui::Context, state: &AppState, scope: KeyScope, events: &mut Vec<AppEvent>);
```

Owners (one each):

| Rule | Owner |
|---|---|
| Label, key, menu of a command | `ACTIONS` row |
| When a command is off, and the reason | `actions::enabled` (an exhaustive `match`, no wildcard) |
| The event a command sends | `actions::event` |
| Key text | `egui::Context::format_shortcut` of `keys[0]`; no key text in a label |
| MCP reach | `ui_command.rs` `for_each_ui_command!` and core `for_each_command!`, unchanged |
| Overlay toggle labels (S, P, R, X) | `ui/overlays/registry::row(..)`; `actions` reads them [C `app/input.rs` `handle_overlay_shortcuts`] |
| Mouse rows of the shortcut window | `interaction::input::rows(scheme)`, unchanged [C] |
| Kit words Rename, Duplicate, Delete | `components/row_menu.rs`; the table rows for Duplicate and Delete use the same constants (P2 makes them `pub const`) |

Rules:
- A disabled menu item shows the `Err` reason on hover (`on_disabled_hover_text`). No hand-typed reason in `menu_bar.rs`.
- `dispatch_keys` returns at once when a widget has focus (as `handle_keyboard_shortcuts` does today [C `app/input.rs:441`]). It consumes the key (`consume_shortcut`) and pushes `event(..)` only when `enabled(..)` is `Ok`.
- Pick mode keeps its own logic (`cancel_box`, the Tab cycle, Ctrl+A) in `app/input.rs`. It reads its keys from the `KeyScope::PickMode` rows. The keys stay listed once.
- A key is unique inside each scope set that one workspace runs. Setup and Toolpaths run Global, Authoring, Viewport, PickMode. Readiness runs Global and Authoring. Simulation runs Global, Viewport and Simulation. Space is "Go to Simulation" in Authoring and "Play or pause" in Simulation; that is legal because no workspace runs both scopes.
- WP23: `actions.rs` is a production view file, so the `UiCommand` constructors that move there still count [C `tests/command_surface_completeness.rs:14-18`, the walk of `src`].

### 2.2 Why not `ui_command.rs`

- `for_each_ui_command!` rows are view commands that never enter the session; the census checks that no view handler writes `ProjectSession` [C `command_surface_completeness.rs:19`]. Undo, Generate, Delete and Save are session or app events, so they do not fit [C `ui/mod.rs:137-252` `AppEvent`].
- A row there changes the MCP wire pin (`mcp_wire_surface_pin`). Stage 3 changes no wire name.
- The table records no reach. Reach stays where it is read today; a copy is a second owner.

### 2.3 The menus (rows of `ACTIONS`, in menu order)

`(k)` = key text from `keys[0]`. New key bindings: none. Each key below exists today [C `menu_bar.rs` key block, `app/input.rs:533-640,716-800`].

| Menu | Items |
|---|---|
| File | New project; Open project… (Ctrl+O); Open recent ▸; Save project (Ctrl+S); Save project as…; — ; Import…; Export… (Ctrl+Shift+E); Direct export (skip wizard) ▸ [All toolpaths (Ctrl+Alt+E), Combined (M0 pauses), Setup: {name}]; Export setup sheet…; Export SVG preview…; — ; Preferences…; Quit |
| Edit | Undo (Ctrl+Z); Redo (Ctrl+Shift+Z); Delete (Del) |
| Toolpath | Add toolpath ▸ (the picker, §2.4); Generate (G); Generate all (Shift+G); Duplicate; Enabled (toggle); — ; Plan multi-tool finishing… |
| Tools | Tool library… |
| Workspace | Setup, Toolpaths, Simulation, Readiness; the current one shows selected |
| Simulation | Run simulation; Reset simulation; Check holder clearance; — ; Play or pause (Space); Step back (Left); Step forward (Right); Jump to start (Home); Jump to end (End); Slower ([); Faster (]) |
| View | Reset view; Fit selection (F); Top (1); Front (2); Right (3); Isometric (4); Bottom; Back; Left; — ; Show all toolpaths; Hide or show the selected toolpath (H); — ; Viewport options (O); Stock box (S); Cutting moves (P); Rapids (R); Collisions (X); Previous surface (,); Next surface (.) |
| Help | Keyboard shortcuts… |
| none (PickMode) | Cancel the box or end picking (Escape); Next candidate (Tab); Select all (Ctrl+A) |
| none (Authoring) | Go to Simulation (Space) |

Moves and renames (before -> after; R1 "project"):

| Before | After | Automation id change |
|---|---|---|
| Import STL… / SVG… / DXF… / STEP… (4) | Import… (one dialog; filters stl, svg, dxf, step, stp; `AfterPick::ImportModel` already dispatches by path [C `app/file_dialog.rs:311` `after_pick`]) | `menu.file.import_stl/_svg/_dxf/_step` -> `menu.file.import` |
| Open Job...  Ctrl+O | Open project… | `open_job_ctrl_o` -> `open_project` |
| Save Job | Save project | `save_job` -> `save_project` |
| none | New project, Save project as…, Open recent | new: `new_project`, `save_project_as`, `open_recent` |
| Export G-code... | Export… | `export_g_code` -> `export` |
| Export Setup Sheet... / Export SVG Preview... | Export setup sheet… / Export SVG preview… | ids unchanged (slug ignores case) |
| Preferences hover "The memory budget of the app" | "Display, mouse, simulation, memory and file settings" (F26) | unchanged |
| Edit: Delete Selected | Edit: Delete | `delete_selected` -> `delete` |
| Toolpath: Generate All | Generate all | unchanged |
| View items, no key text | key text from the table | unchanged |
| Viewport keys O, S, P, R, X, `,`, `.` (no menu) | View menu items | new ids |
| Sim keys (no menu) | Simulation menu items | new ids |

Decisions inside the table:
- "Direct export (skip wizard)" keeps its rows and words. R4 belongs to Stage 8 (`FIX_PLAN.md` R4). Stage 3 moves the rows into the table only.
- "Delete" is ONE row in Edit. It acts on the selected toolpath or tool, as the Del key does today [C `app/input.rs:533`]. The Toolpath menu does not repeat it (one row, one menu). This differs from item 3; see Ruling 1.
- "Enabled" is a toggle with a fixed label, so its id does not change with the state. The row menu keeps "Enable" / "Disable" (Stage 2 kit); see Ruling 2.
- Toolpath actions in the menu bar use `Target::Selection`. Off with no selected toolpath: reason "Select a toolpath first."
- The 8 top menu ids stay (`TOP_MENUS` [C `ui/automation/tests.rs:50-57`]).
- New project and Save project as need two new events, `AppEvent::NewProject` and `AppEvent::SaveProjectAs`, handled in `app/input.rs` next to `SaveJob` and `OpenJob` [C `app/input.rs:268-293`]. New project goes through the unsaved guard: add `UnsavedGuard::NewProject` [C `app.rs:33-38`]. Save project as opens `FileDialogRequest::save_file()` with `AfterPick::SaveJob` always. The identifiers `SaveJob`, `OpenJob` stay (R1 is a surface word rule; an identifier rename is outside Stage 3).
- Open recent: core `settings::PathSettings` gains `recent_projects: Vec<PathBuf>` [C `rs_cam_core/src/settings/mod.rs:322`], TOML key `[paths] recent`. The open and the save paths push the path to the front and remove a repeat. The list length is the number of rows that fit the 700 pt window with the File menu open: the implementer derives it from `tokens::ROW_ACTION` and writes the derivation in the doc comment. An empty list shows "Open recent" off with the reason "No recent projects."

### 2.4 The picker (`ui/toolpath_panel.rs` `add_menu_items`)

- One function `add_menu_items(ui, setup_id, state, events)` draws the list for the three doors: the rail "+ Add toolpath" button, the empty state "Add toolpath" button, and the Toolpath menu "Add toolpath ▸". The menu door uses the selected setup, else the first setup. Make `add_menu_items` `pub(crate)`; `actions::menu_items` calls it for `ActionId::AddToolpath`.
- Groups: `OpGroup::ALL` order, a header per group, the Geodesic template first in Roughing [partial work, C].
- A greyed item: `add_menu_offers(session, op)` false -> the item is off; the hover is the reason only: "Needs a drawing (SVG or DXF) or STEP faces", "Needs a mesh (STL or STEP)", "Needs a drawing and a mesh on one model". The description is not repeated in the disabled hover.
- Hover of an active item: `spec.description`, one sentence, at most 60 characters (test-pinned). The picker sets the tooltip delay to zero inside its `ScrollArea` only (`ui.style_mut().interaction.tooltip_delay`; field name [I], verify in egui).
- The `ScrollArea` caps the height to the content rect minus `2 * SPACE_7` [partial work, C]. At 700 pt the list scrolls.
- Labels (R2; `registry.rs` is the one owner; default toolpath names and core messages read the same label):

| Group | Labels (before -> after where changed) |
|---|---|
| Roughing | Geodesic body + edges (template); 3D Adaptive -> Adaptive 3D |
| Finishing | Parallel finish -> Parallel; Waterline; Pencil Finish -> Pencil; Scallop Finish -> Scallop; Unified Finish -> Unified; Steep/Shallow -> Steep and shallow; Ramp Finish -> Ramp; Spiral Finish -> Spiral; Radial Finish -> Radial; Horizontal Finish -> Horizontal |
| 2D cuts | Face; Pocket; Profile; 2D Adaptive -> Adaptive 2D; Zigzag; Chamfer |
| Holes | Drill; Bore |
| Engraving and inlay | VCarve -> V-carve; Inlay pocket (V walls) -> Inlay pocket; Inlay plug (male) -> Inlay plug; Trace; Project Curve -> Project curve |
| System only | Pin Drill -> Pin drill |

Descriptions to shorten (over 60 characters [C `registry.rs` lines 632, 709, 1154]): Drill -> "Drill holes at drawn points and circle centres"; Bore -> "Mill a circle to size with a helix"; Unified -> "Waterline, scallop or raster by surface slope".

Stored names do not change: a saved toolpath keeps its name string [I; fixtures hold names, not labels].

### 2.5 The shortcut window (`ui/shortcuts_window.rs`)

- Sections in menu order; each section lists the `ACTIONS` rows that have a key, then the PickMode rows, then the mouse rows from `interaction::input::rows(scheme)`.
- Each key shows once. The hand rows F, Ctrl+A, Tab (twice today, M05) and "I Toggle isolation" go away. No handler reads `Key::I` [C `rg 'Key::I\b' src` finds none], so that row is false today.
- F12 Screenshot stays as a Global row with `MenuId::None`; its handler stays in `app.rs:987` and reads the row's key.
- The window body is a `ScrollArea::vertical()` with `max_height` = the screen content height minus the title bar; the window is `resizable(false)` today [C]; keep it, and set `max_height` so it fits 700 pt.
- Escape closes the window (§2.6).

### 2.6 Escape (R5)

Current handlers [C]:

| Site | What it does | Setup / Toolpaths | Readiness | Simulation |
|---|---|---|---|---|
| `app/input.rs:697` `escape_closes_a_viewport_surface` | consumes; closes rest confirm, then popover, then catalogue | yes | no | yes |
| `app/input.rs:455` pick mode | consumes; cancels the box, else `EndViewportMode` | yes | yes | no handler |
| `interaction/intent.rs:151-160` | `ViewKey::Escape` -> `EndViewportMode` in pick mode | yes | yes | n/a |
| `app/input.rs:770` `handle_simulation_shortcuts` | `key_pressed` (not consumed) -> `SwitchWorkspace(Toolpaths)` | no | no | **yes (M19)** |
| `ui/preferences.rs:560` | consumes; closes Preferences | yes | yes | yes, but after :770 ran, so one press does both [I] |
| `app/viewport.rs:1552` | closes `panels.drawing_popover` | yes | yes | yes |
| `ui/feeds/envelope.rs:975` | consumes; drops the envelope candidate | yes | yes | yes |
| `ui/overlays/panel.rs:738`, `:951` | rest confirm close; search clear | yes | no | yes |
| modals: `generation_resolution_modal.rs:47`, `sim_trace_modal.rs:168`, `load_refusal_modal.rs:139`, `setup_deletion_modal.rs:36`, `import_modal.rs:182`, `app.rs:1337` | close or cancel | yes | yes | yes |

The rule: one Escape press closes or cancels the top open surface. It never sends `SwitchWorkspace`. Changes:
1. Delete the arm at `app/input.rs:770`. Do not move it.
2. `shortcuts_window.rs` closes on Escape (consume, clear `state.show_shortcuts`). It is the only open surface with no explicit handler today [C; M05 saw a close that no handler explains, I].
3. The row "Escape: Back to Toolpaths" goes away; the PickMode row "Escape: Cancel the box or end picking" stays.
4. `ATLAS_PROCEDURE.md` "The Escape rule": every workspace closes the popup with Escape; delete the Simulation line and the second-click workaround.

## 3. Edit list (in order)

Gate after each step: (a) the named sentries, (b) `scripts/cargo_lane.sh test -p rs_cam_viz -q --lib`, (c) clippy on the touched crates. Wrap each in `timeout`. P1 also runs `cargo test -p rs_cam_core -q --lib`, `-p rs_cam_mcp -q` and `-p rs_cam_cli -q`.

1. **P1 core names and groups.** Keep the `OpGroup` diff. Edit the labels and three descriptions in `registry.rs`. Extend `every_op_has_one_picker_group_r2` with the label list of §2.4, the rule "no label in Finishing ends with Finish", and "description <= 60 chars, no newline". Gate: `every_op_has_one_picker_group_r2`, core lib, mcp, cli.
2. **P2 the table and the menu bar.** Add `ui/actions.rs`; register it in `ui/mod.rs`. Rewrite `menu_bar.rs` as 8 `automation::menu_button` calls that each call `actions::menu_items`; delete its key block. Make `row_menu.rs` word constants `pub`. Add `AppEvent::NewProject`, `SaveProjectAs` in `ui/mod.rs`. Update the id list of `ui/automation/tests.rs`. Gate: `the_menus_read_one_action_table_s3` (new), `workspace_menu_complete_g_wsmenu`, `command_surface_completeness`, `mcp_wire_surface_pin`, `chrome_reads_the_kit_up3`, `ui_string_hygiene`.
3. **P3 the file events and recent list.** Handle `NewProject`, `SaveProjectAs` in `app/input.rs`, `UnsavedGuard::NewProject` in `app.rs`, `recent_projects` in core `settings/mod.rs` (reader and writer). Gate: `file_dialogs_run_off_the_frame_f218`, `new_and_save_as_keep_the_guard_s3` (new), core settings tests (`--lib settings`).
4. **P4 the picker.** `toolpath_panel.rs` per §2.4; `toolpath_row_controls.rs` / `card_menu` reads `actions::row_item` for Generate, Duplicate, Delete. Update the emptyadd test. Gate: `the_picker_has_five_groups_and_fits_700_s3` (new), `an_empty_queue_offers_add_toolpath_g_emptyadd`, `the_add_menu_offers_what_one_model_serves_m10`, `every_add_door_takes_one_model_and_tool_q7`, `one_draft_for_every_add_door_s11`, `add_toolpath_via_gui_g_guiadd`, `rail_row_menus_stage2`, `the_inspector_draws_only_kit_rows_w6`.
5. **P5 the keys and Escape.** `app/input.rs` calls `actions::dispatch_keys` per workspace and deletes the plain-key arms it replaces (G, Shift+G, Delete, Space, H, 1-4, F, O, S, P, R, X, `,`, `.`, sim arrows, Home, End, Space, `[`, `]`) and the arm at :770. Rewrite `shortcuts_window.rs`. Update `ATLAS_PROCEDURE.md`, `ui/CLAUDE.md` (file map line, sentries), `app/CLAUDE.md` if a line moves. Gate: `escape_never_changes_the_workspace_r5` (new), `the_shortcut_window_scrolls_and_lists_each_key_once_s3` (new), `pick_mode_picks_by_kind_p4_5`, `mcp_escape_hatches`, `the_sim_chart_seeks_on_a_dot_p17`, `viewport_draws_selected_only_wp27`.

Note: P3 and P5 both edit `app/input.rs`. They run in sequence, P3 first, one implementer each; P5 starts from the committed P3. The uniqueness check below counts `app/input.rs` once per part on purpose and lists it as the one shared file.

| Part | Owns | Size [I] | Proof |
|---|---|---|---|
| P1 | `rs_cam_core/src/compute/catalog.rs`, `catalog/tests.rs`, `catalog/registry.rs` | +60 / -40 | step 1 gate |
| P2 | `ui/actions.rs` (new), `ui/menu_bar.rs`, `ui/mod.rs`, `ui/components/row_menu.rs`, `ui/automation/tests.rs`, `tests/the_menus_read_one_action_table_s3.rs` (new) | +550 / -330 | step 2 gate |
| P3 | `app/input.rs` (file arms), `app.rs`, `rs_cam_core/src/settings/mod.rs`, `tests/new_and_save_as_keep_the_guard_s3.rs` (new) | +150 / -10 | step 3 gate |
| P4 | `ui/toolpath_panel.rs`, `ui/toolpath_row_controls.rs`, `tests/an_empty_queue_offers_add_toolpath_g_emptyadd.rs`, `tests/the_picker_has_five_groups_and_fits_700_s3.rs` (new) | +200 / -120 | step 4 gate |
| P5 | `app/input.rs` (key arms), `ui/shortcuts_window.rs`, `ui/CLAUDE.md`, `app/CLAUDE.md`, `planning/ui_flow_review_2026-12-11/ATLAS_PROCEDURE.md`, `tests/escape_never_changes_the_workspace_r5.rs`, `tests/the_shortcut_window_scrolls_and_lists_each_key_once_s3.rs` (new) | +250 / -300 | step 5 gate |

Uniqueness check: 25 file lines; `sort | uniq -d` gives one line, `app/input.rs` (P3, P5 in sequence). No other file is in two parts.

Product docs: the commit of P2 states the renamed labels and ids of §2.3; the commit of P1 states the op labels of §2.4. Update `FEATURE_CATALOG.md` where it names a menu item or an op label [I; the implementer checks with `rg`].

## 4. Sentries and injections

New tests:
- `the_menus_read_one_action_table_s3`: renders `menu_bar::draw` with each menu open (the automation harness [C `ui/automation/tests.rs:36`]); every recorded `menu.*` item id equals `slug(row.label)` of an `ACTIONS` row of that menu, and the reverse. A source scan of `menu_bar.rs` finds no `.button(`, no `key_pressed`, no `consume_shortcut` (non-vacuity anchor: the 8 `menu_button` calls).
- `the_picker_has_five_groups_and_fits_700_s3`: a 1400 x 700 harness opens "+ Add toolpath"; the popup rect bottom is inside the screen; the 5 group headers draw in `OpGroup::ALL` order; with one STL and no drawing, every `Cuts2d` item is off and its hover holds the reason.
- `escape_never_changes_the_workspace_r5`: for each `Workspace`, a frame with Escape keeps `state.workspace`; with Preferences open in Simulation, one Escape closes Preferences and keeps Simulation; with the shortcut window open, Escape clears `show_shortcuts`.
- `the_shortcut_window_scrolls_and_lists_each_key_once_s3`: each `KeyboardShortcut` is unique within each workspace scope set (§2.1); the window body holds a `ScrollArea`; each listed line maps to an `ACTIONS` row or a mouse row.
- `new_and_save_as_keep_the_guard_s3`: a dirty project + `NewProject` sets `UnsavedGuard::NewProject` and leaves the project; `SaveProjectAs` opens a save dialog even with a stored path.
- Extended: `every_op_has_one_picker_group_r2` (P1).

Injections that must go red:
1. Add `ui.button("Import STL…")` to `menu_bar.rs` -> `the_menus_read_one_action_table_s3` fails.
2. Re-add `if i.key_pressed(egui::Key::Escape) { events.push(SwitchWorkspace(Toolpaths)) }` in `handle_simulation_shortcuts` -> `escape_never_changes_the_workspace_r5` fails.
3. Remove the `ScrollArea` in `add_menu_items` -> `the_picker_has_five_groups_and_fits_700_s3` fails.
4. Rename "Pencil" back to "Pencil Finish" in `registry.rs` -> `every_op_has_one_picker_group_r2` fails.
5. Move `Chamfer` to `EngravingInlay` in the `for_each_op!` row -> `every_op_has_one_picker_group_r2` fails.
6. Give "Step forward" the key `F` in `ACTIONS` (clash with Fit selection in Simulation) -> `the_shortcut_window_scrolls_and_lists_each_key_once_s3` fails.
7. Remove the `UnsavedGuard` check from the `NewProject` arm -> `new_and_save_as_keep_the_guard_s3` fails.

## 5. Stop rules

Stop and report to the lead when:
- A part needs a file that another part owns (§3 table).
- A wire name, a `Reach` value or a row of `for_each_ui_command!` or `for_each_command!` must change (`mcp_wire_surface_pin` red).
- A top menu id of `TOP_MENUS` goes away.
- `ui/CLAUDE.md` goes over 4,000 characters.
- The direct-export rows need more than a move into the table (R4 is Stage 8).
- `model_import_event` refuses an extension that one of the four old import items accepted.
- A test outside the §3 gate list pins an old op label or an old menu item id.
- An `automation::` id of the Stage 0 atlas other than those in the §2.3 rename table changes.

## Rulings needed (the lead decides)

Lead rulings 2026-12-15: 1 Edit only; 2 keep both (fixed toggle label keeps the id); 3 as listed; 4 yes, in P3. Also: the shortcut window lists no key that no handler reads (the "I" isolation line goes, P5).


1. Delete lives in Edit only (one row), not also in Toolpath (item 3 lists it there). Default: Edit only.
2. The menu "Enabled" toggle and the row menu "Enable" / "Disable" use different words. Default: keep both; the row menu is Stage 2 work.
3. The op labels of §2.4 ("Unified", "Horizontal", "Steep and shallow", "V-carve"). Default: as listed.
4. Open recent in Stage 3 (needs a core settings field). Default: yes, in P3.

## Evidence (for the lead)

### E1 Premise

- M01 [M `IA_FINDINGS.md`]: eight menus with 35 items; Toolpath 2 items; View 9 camera items with no key text. Still true [C `menu_bar.rs` read in full, 374 lines].
- M05 [M]: the shortcut window has no scroll and lists F, Ctrl+A, Tab twice. Still true [C `shortcuts_window.rs`, 124 lines, no `ScrollArea`].
- M19 [M]: Escape in Simulation switches to Toolpaths. Still true [C `app/input.rs:770`].
- M06 [M]: 25 ops, two headers, 800 pt. The partial work adds groups and a `ScrollArea` [C diff], labels still mixed [C `registry.rs`].
- The premise holds. No item is already closed.

### E2 Second key handlers today [C]

- `menu_bar.rs` top: Ctrl+Z, Ctrl+Shift+Z, Ctrl+S, Ctrl+Shift+E, Ctrl+Alt+E, Ctrl+O.
- `app/input.rs` `handle_keyboard_shortcuts` :441 (pick mode :455-509, plain keys :533-607), `handle_overlay_shortcuts` :630, `handle_simulation_shortcuts` :716.
- `app.rs:987` F12.
- `shortcuts_window.rs` types all of them again by hand, plus an "I" row with no handler.

### E3 Review of the uncommitted partial work

| Piece | Verdict | Reason |
|---|---|---|
| `OpGroup` enum, `ALL`, `label()` in `catalog.rs` | keep | one group per op, held by the `for_each_op!` row; CLI and MCP can read it |
| Group column in `for_each_op!` | keep | groups match R2 [C diff]: Finishing 10, Holes Drill, Bore, AlignmentPinDrill |
| `every_op_has_one_picker_group_r2` | keep, extend | add the label list and the description rule (§3 step 1) |
| `ADD_TOOLPATH_MENU = "+ Add toolpath"`, id stays `add` | keep | item 5; `rail.toolpaths.add` id kept |
| `ScrollArea` with `id_salt("add_toolpath_picker")` | keep | fits 700 pt |
| Geodesic template first in Roughing | keep | operator ruling 2026-10-28 [C doc comment] |
| `.recorded(WidgetKind::MenuItem, ..)` on items | keep | atlas reach of picker items |
| Disabled hover = description + reason | change | reason only, plain words (§2.4) |
| `MENU_2D_REQUIRES` text "Requires a drawing (SVG/DXF) or a STEP model with faces" | change | "Needs a drawing (SVG or DXF) or STEP faces" |
| Hover = `spec.description` with no delay change | change | zero delay inside the picker; three descriptions shortened |
| `add_menu_items` private | change | `pub(crate)` for the Toolpath menu door |
| emptyadd test edits | keep | they use the constant and the group words |

R2 check of each op against the current labels [C `registry.rs`]: Finishing has 8 labels with "Finish" (Parallel finish, Pencil Finish, Scallop Finish, Unified Finish, Ramp Finish, Spiral Finish, Radial Finish, Horizontal Finish); "3D Adaptive" and "2D Adaptive" are not noun first; "Steep/Shallow" uses a slash; "VCarve", "Project Curve", "Pin Drill" use title case. All other groups are correct.

### E4 Label users [C rg]

`op.label()` feeds default names (`rs_cam_cli/src/run.rs:169`, `app/mcp/commands.rs:834`), the CLI op list (`run.rs:276`) and core messages (`execute/prologue.rs`, `rough_3d.rs`, `clearing_2d.rs`). No test pins a label string. Stored names in fixtures stay as saved.

### E5 Automation ids

- Total `automation::` call sites in `src`: 215 [C `rg -c`]. `menu_bar.rs` 11, `toolpath_panel.rs` 10, `shortcuts_window.rs` 1.
- The Stage 2 rule "the count must not drop" does not fit Stage 3: a loop over `ACTIONS` replaces about 40 hand calls in `menu_bar.rs` with one. The recorded ids are the metric: `the_menus_read_one_action_table_s3` and `ui/automation/tests.rs` pin them.
- The atlas walks by kind; no script under `scripts/` holds an item id [C `ls scripts`]. The renamed ids are a stated break (§2.3).
- W6 `RAW_ALLOWED` is empty [C `tests/the_inspector_draws_only_kit_rows_w6.rs:122`]; the Stage 2 entry for the "+" `menu_button` is already gone.

### E6 Alternatives rejected

| Alternative | Why not |
|---|---|
| Rows in `for_each_ui_command!` | wire registry; session events do not fit; changes the MCP pin |
| Keep key handling in `menu_bar.rs` and copy the key text into labels | two owners; the M05 duplicates come from this |
| A new `OpSpec.hint` field for the picker tooltip | a second text per op; a 60-character description serves both |
| Move the Simulation Escape to another key | R5 says Escape closes only; the Workspace menu and the tabs switch the workspace |
| Rename `AppEvent::SaveJob` / `OpenJob` | identifier churn across controller and tests; R1 is a surface word rule |
