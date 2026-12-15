# Stage 3 P2 report: the one action table and the menu bar

Date: 2026-12-15. Agent: rs-cam-implementer. Nothing is committed.

## What I built

- `crates/rs_cam_viz/src/ui/actions.rs` (new). It holds:
  - `ActionId`, `MenuId`, `KeyScope`, `Target`, `ActionRow` and `ACTIONS`.
  - The functions `enabled`, `event`, `shortcut_text`, `menu_items`, `menu_item`, `row_item` and `dispatch_keys`.
  - `ViewAction` and `apply_view_action`.
- `ui/menu_bar.rs` holds the 8 `automation::menu_button` calls and no item. Each menu calls `actions::menu_items`. The Workspace menu iterates `Workspace::ALL` and calls `actions::menu_item`, so G-WSMENU keeps its source anchor.
- `ui/mod.rs`: `pub mod actions;` and the new variants `AppEvent::NewProject`, `AppEvent::SaveProjectAs` and `AppEvent::View(actions::ViewAction)`.
- `ui/components/row_menu.rs`: `pub const RENAME`, `DUPLICATE`, `DELETE`. `fill` and the table read them.

## The table rows (menu order)

| Menu | Rows (key) |
|---|---|
| File | New project; Open project… (Ctrl+O); Open recent; Save project (Ctrl+S); Save project as…; — Import…; Export… (Ctrl+Shift+E); Direct export (skip wizard) ▸; Export setup sheet…; Export SVG preview…; — Preferences… (hover "Display, mouse, simulation, memory and file settings"); — Quit |
| Direct export ▸ | All toolpaths (Ctrl+Alt+E); Combined (M0 pauses); — Setup: {name} for each setup. Combined and the setup items show only with 2 or more setups, as before. |
| Edit | Undo (Ctrl+Z); Redo (Ctrl+Shift+Z); — Delete (Del, Backspace) |
| Toolpath | Add toolpath ▸; Generate (G); Generate all (Shift+G); Duplicate; Enabled (toggle); — Plan multi-tool finishing… |
| Tools | Tool library… |
| Workspace | Setup, Toolpaths, Simulation, Readiness (the current one selected) |
| Simulation | Run simulation; Reset simulation; Check holder clearance; — Play or pause (Space); Step back (Left); Step forward (Right); Jump to start (Home); Jump to end (End); Slower ([); Faster (]) |
| View | Reset view; Fit selection (F); — Top (1); Front (2); Right (3); Isometric (4); Bottom; Back; Left; — Show all toolpaths; Hide or show the selected toolpath (H); — Viewport options (O); Stock — box (S); Cutting moves (P); Rapids (R); Collisions (X); Next model colour (,); Next stock colour (.) |
| Help | Keyboard shortcuts… |
| No menu | Go to Simulation (Space, Authoring); End the pick mode (Escape), Next candidate (Tab), Select all (Ctrl+A) (PickMode; no event: `app/input.rs` keeps that logic) |

Enable rules:
- Generate, Duplicate and Enabled are off with "Select a toolpath first.".
- Delete is off with "Select a toolpath or a tool first.".
- Add toolpath is off with "Add a setup first.". The add menu targets the setup of the selected toolpath, else the selected setup, else the first setup.
- Plan multi-tool finishing has three reasons: a running job, fewer than two tools, no 3D model.
- Run simulation reads `simulation_request_is_buildable` and keeps the old reason.
- The playback rows and Go to Simulation need simulation results.
- The overlay rows are off in Readiness. An overlay that is off and cannot draw is off with the reason of its registry precondition.
- Hide or show needs a toolpath and Show all toolpaths.

## Where the code differs from the design

1. `ActionRow::label()` is a method, not a field. A Workspace row reads `Workspace::label`, and an overlay row reads the label of its registry row. One owner for each label.
2. `enabled` returns `Result<(), Cow<'static, str>>`. The overlay precondition reason is a `String`.
3. `MenuId::DirectExport` is a menu of its own, and `Target::Setup(SetupId)` is new. The setup items need them.
4. The `,` and `.` rows are "Next model colour" and "Next stock colour", not "Previous surface" and "Next surface". The keys step the model colour source and the stock colour source (`registry::COMMA_SURFACE`, `PERIOD_SURFACE`). The design words do not say that.
5. `row_item` returns `Option<row_menu::Item<'static>>`. It is `None` when the action has no event for the target.
6. `AppEvent::View(ViewAction)` is new. No `UiCommand` row exists for the overlay keys or the speed keys, and a new row changes the MCP pin.
7. **A file outside the brief:** `controller/events/mod.rs`. Its `match` on `AppEvent` is exhaustive, so each new variant needs an arm:
   - `AppEvent::NewProject | AppEvent::SaveProjectAs` join the pass-through arm, with a `// P3:` comment. `app/input.rs` needs no arm, because its `other =>` arm forwards the event.
   - `AppEvent::View(action) => crate::ui::actions::apply_view_action(&mut self.state, action)`.

## The P3 and P5 seams

- P3: `actions::recent_projects` returns `&[]`. Open recent is off with "No recent projects.". P3 fills the function and the submenu. P3 also replaces the pass-through arm of `NewProject` and `SaveProjectAs`.
- P5: `dispatch_keys` dispatches the `Global` scope only, from `menu_bar::draw`. The table holds the keys of the other scopes. `app/input.rs` still reads them. Until P5 deletes those arms, the overlay toggle and the speed step exist two times (`app/input.rs` and `apply_view_action`). The speed constants `PLAYBACK_SPEED_STEP` (2), `PLAYBACK_SPEED_MIN` (10) and `PLAYBACK_SPEED_MAX` (50000) cite the `[` and `]` arms of `app/input.rs`.
- The old key block in `menu_bar.rs` is gone. Its six keys (Ctrl+Z, Ctrl+Shift+Z, Ctrl+S, Ctrl+O, Ctrl+Shift+E, Ctrl+Alt+E) now go through `actions::dispatch_keys(KeyScope::Global)`, from the same place in `menu_bar::draw`.

## Breaks (behaviour)

- A global key does nothing while a widget has focus. Ctrl+Z in a text field now undoes only the text, and Ctrl+S does not save from a text field.
- A global key matches only with its exact modifiers, and the dispatch consumes it.
- File ▸ Import STL…, Import SVG…, Import DXF… and Import STEP… are now one item, Import…, with one filter (`MODEL_FILE_EXTENSIONS`).
- The Preferences hover text changes from "The memory budget of the app" to the design text.

## Id renames (`automation::` record)

| Before | After |
|---|---|
| `menu.file.import_stl`, `.import_svg`, `.import_dxf`, `.import_step` | `menu.file.import` |
| `menu.file.open_job_ctrl_o` | `menu.file.open_project` |
| `menu.file.save_job` | `menu.file.save_project` |
| `menu.file.export_g_code` | `menu.file.export` |
| — | `menu.file.new_project`, `.open_recent`, `.save_project_as` |
| `menu.edit.delete_selected` | `menu.edit.delete` |
| `menu.toolpath.generate_all` | `menu.toolpath.generate_all` (same) |
| — | `menu.toolpath.add_toolpath`, `.generate`, `.duplicate`, `.enabled` |
| `menu.tools.tool_library` | `menu.tools.tool_library` (same) |
| `menu.simulation.*` (3 items) | the same 3 ids, and `.play_or_pause`, `.step_back`, `.step_forward`, `.jump_to_start`, `.jump_to_end`, `.slower`, `.faster` |
| `menu.view.*` (9 items) | the same 9 ids, and `.show_all_toolpaths`, `.hide_or_show_the_selected_toolpath`, `.viewport_options`, `.stock_box`, `.cutting_moves`, `.rapids`, `.collisions`, `.next_model_colour`, `.next_stock_colour` |

The other Stage 0 ids stay: the 8 top menus, `direct_export_skip_wizard` and its `all_toolpaths` and `combined_m0_pauses` items, `export_setup_sheet`, `export_svg_preview`, `preferences`, `quit`, `undo`, `redo`, `plan_multi_tool_finishing`, `keyboard_shortcuts` and the `menu.workspace.*` items. `ui/automation/tests.rs` reads the new File ids.

Moved text: `FEATURE_CATALOG.md` line 249, "View ▸ Fit Selection" becomes "View ▸ Fit selection". No other catalog line names a renamed item.

## The sentry and the injections

`tests/the_menus_read_one_action_table_s3.rs` holds 4 tests:
1. Each top menu of the real menu bar records exactly the slugs of its `ACTIONS` rows, and the reverse.
2. The Direct export submenu records its rows, with one `setup_*` item for each setup.
3. A source scan of `menu_bar.rs` (comments stripped) finds no `.button(`, `Button::`, `key_pressed`, `consume_shortcut` or `consume_key`. The anchor is 8 `automation::menu_button(` calls.
4. Ctrl+S sends `SaveJob` once. Ctrl+Shift+Z sends `Redo` and not `Undo`. Ctrl+Z sends `Undo`. A focused widget keeps Ctrl+Z.

Injections (each restored with `command cp -f` from a copy in the scratchpad; `diff` showed no difference after the restore):
- Injection 1: an `Import STL…` button in the File menu of `menu_bar.rs`. Result: red, 2 failed. Test 1 found `import_stl` in `menu.file`. Test 3 found `.button(`.
- Injection 2 (mine): the focus return of `dispatch_keys` removed. Result: red, 1 failed ("a focused widget keeps Ctrl+Z: [Undo]").

Unit tests in `actions.rs`: the Workspace rows equal `Workspace::ALL`; each overlay row names a registry row; each action has one row and a label; no two rows of one scope share a key; the speed steps stay in their range.

## Gates

- `the_menus_read_one_action_table_s3`: `test result: ok. 4 passed`.
- The six gate sentries in one run (s3, `workspace_menu_complete_g_wsmenu`, `command_surface_completeness`, `mcp_wire_surface_pin`, `chrome_reads_the_kit_up3`, `ui_string_hygiene`): `ok. 5 passed`, `ok. 17 passed`, `ok. 2 passed`, `ok. 4 passed`, `ok. 2 passed`, `ok. 10 passed`.
- `cargo test -p rs_cam_viz -q --lib`: `test result: ok. 744 passed; 0 failed; 2 ignored`.
- The full clippy line: exit 0 (one fix: an index in the new test became `.get`).
- `rustfmt --edition 2024 --check`: clean on each changed file.

## Open points

1. Two sentries outside my files are now red, because the code moved from `menu_bar.rs` to `actions.rs`:
   - `file_dialogs_run_off_the_frame_f218` (`the_helper_holds_the_one_dialog_construction_f218`, line 149). Its anchor list requires `FileDialogRequest::` in `ui/menu_bar.rs`. Import… now goes through `setup_panel::import_model_from_disk`, which `ui/setup_panel.rs` already anchors. Fix: remove `ui/menu_bar.rs` from the list.
   - `the_simulation_page_is_summary_first_dc6` (`off_workspace_run_producers_hold_their_recorded_ruling_ur3`, line 396). It requires 1 `AppEvent::RunSimulation` producer in `ui/menu_bar.rs`. `ui/actions.rs` holds exactly 1. Fix: change the path to `ui/actions.rs`.
2. `mcp_server.rs:638` gives `menu.file.save_job` as an example id, and `mcp_server.rs:2094` says "File > Import..., Open Job, Save Job". Both are stale. That file is not mine.
3. `shortcuts_window.rs` (P5) still describes `,` and `.` in its own words.
4. The comment at `app/input.rs:627` names `ui/menu_bar.rs` as the owner of Ctrl+O and Ctrl+S. The owner is now `ui/actions.rs` (P5 file).
