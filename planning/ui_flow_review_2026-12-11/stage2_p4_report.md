# Stage 2 P4 (rails): report

Date: 2026-12-12. Agent: rs-cam-implementer. Design: `STAGE2_DESIGN.md`, part P4.
Lead rulings: R-A (the Simulation row has no edit items), R-B (the kit omits an item with no command).

## 0. Kit bug (P1, `ui/components/row_menu.rs`). Read this first.

`Item::show` calls only `on_hover_text`. egui 0.36.2 shows no `on_hover_text` on a disabled widget. Thus a disabled item never shows its reason.

P1 fix: in `Item::show`, also call `.on_disabled_hover_text(hover)` with the same text.

Today this bug drops two hovers:

- the busy reason on "Generate setup" (the Toolpaths setup header, while a plan runs);
- the global-switch reason on "Cutting moves" and "Rapid moves" (while the global move switch is off).

## 1. Menus before and after (in order)

"…" is the row menu button. A right click on the row opens the SAME body (the sentry proves the two lists are equal).

| Rail row | Before | After |
|---|---|---|
| Toolpaths card `rail.toolpaths.{i}` | "…": Generate, [Inspect in Simulation], [Hide/Show], Cutting moves (checkbox), Rapid moves (checkbox), Disable/Enable, Duplicate, Move Up, Move Down, Delete. Right click: a second, hand-built body. | Generate, [Inspect in Simulation] / [Hide/Show], Cutting moves, Rapid moves / Disable/Enable, Move up, Move down, Move to setup ▸ / Rename, Duplicate / Delete |
| Toolpaths setup header `rail.toolpaths.setup.{n}` | "…": Regenerate setup only | Generate setup / Rename / Delete setup… |
| Setup card `rail.setup.setup.{i}` | right click only: "Remove Setup…", or the label "The last remaining setup cannot be removed." | Generate setup / Rename / Delete setup… (no Delete on the last setup) |
| Model row `rail.setup.models.{i}` | right click only: Reload from disk, Remove | Reload from disk / Delete |
| Tool row `rail.setup.tools.{i}` | right click only: Duplicate, Remove | Rename, Duplicate / Delete |
| Simulation row `rail.sim.{i}` | "…": Cutting moves, Rapid moves (checkboxes) | Jump to start, Show in Toolpaths / Cutting moves, Rapid moves |

"[..]" is an item that shows only in a state: "Inspect in Simulation" with a result, "Hide/Show" when `show_all_toolpaths` is on. "/" is a separator.

The Tools header "…" (Manage library, Add tool) is not a row menu. It does not change.

## 2. Changed words

| Where | Old | New |
|---|---|---|
| setup header menu | Regenerate setup only | Generate setup |
| setup card, model row, tool row | Remove Setup… / Remove | Delete setup… / Delete |
| card menu | Move Up, Move Down | Move up, Move down |
| `setup_deletion_modal.rs` | Remove setup? / Remove '{name}' … / Remove | Delete setup? / Delete '{label}' and all toolpaths it contains? / Delete setup |
| `sim_op_list.rs` heading | Verification | Simulation |
| `sim_op_list.rs` drawer | Setup & run | Run order |
| setup rows (both rails, the modal, the sim divider) | the raw name, or "Setup {id}" | `setup_label` (a guard on `find_setup_by_id`; an unknown id keeps the recorded name) |
| toolpath card, sim row | the name | `op_label` ("#N name") |
| tool row, library item, card tool line, sim tool line | `name — size`, `short_label()`, summary | `ToolConfig::label()` |

## 3. Missing commands (ruling R-B: the kit omits the item)

- Setup Duplicate: no core command duplicates a setup.
- Model Rename: no core command renames a model.
- Model Duplicate: no core command duplicates a model.

## 4. New events (viz only; no new core command)

- `AppEvent::RenameRow(Selection)`: the controller focuses the row and sets `PanelDrafts::focus_name`. The inspector name field takes the focus through `take_name_focus` (see section 10).
- `AppEvent::ShowInToolpaths(ToolpathId)`: focus the toolpath, then `UiCommand::SwitchWorkspace(Toolpaths)`.
- `AppEvent::SetToolpathMoveVisibility(ToolpathId, ToolpathMoveVisibility)`: write the per-toolpath filter. The old checkboxes wrote this same map in place.

## 5. Automation count

`rg -c 'automation::' crates/rs_cam_viz/src/ui`, total: 239 before, 204 after. Most of the drop is in files of other agents (P3).

| File | Before | After | Why |
|---|---|---|---|
| `setup_panel.rs` | 12 | 11 | the kit records the menus |
| `toolpath_panel.rs` | 13 | 10 | the kit records the "…" button and items |
| `sim_op_list.rs` | 7 | 5 | the kit records the "…" button and items |
| `setup_deletion_modal.rs` | 1 | 1 | — |

Every id that a rail recorded before stays, except `rail.toolpaths.setup.{n}.more.regenerate_setup_only` (now `.more.generate_setup`, a break). The baseline dump is the scratch file `ids_before.txt`; the sentry pins the new lists.

New ids: `rail.toolpaths.setup.{n}` (Row), `rail.setup.{setup|models|tools}.{i}.more`, `rail.sim.{i}.more.{jump_to_start|show_in_toolpaths}`, `.more.rename`, `.more.move_to_setup`, and `<row>.context` (the open right-click menu).

## 6. Files and line ranges (after)

- `crates/rs_cam_viz/src/ui/setup_panel.rs`: `MENU_SLOT` 71; model `RowMenu` 190; tool `RowMenu` 344; `list_row` 360; `setup_row_menu` 414-440; `draw_setup_card` 541.
- `crates/rs_cam_viz/src/ui/toolpath_panel.rs`: setup header 311-330; `draw_toolpath_card` 559; `CardFacts` 974; `card_menu` 985; `move_visibility_items` 1062; `setup_menu` 1244.
- `crates/rs_cam_viz/src/ui/sim_op_list.rs`: heading 43; "Run order" 97, 187, 291; `draw_toolpath_rows` 338-520 (row 420-480, `RowMenu` 495); `RowBody` 581; `draw_row_body` 590.
- `crates/rs_cam_viz/src/ui/setup_deletion_modal.rs`: the words and the label.
- `crates/rs_cam_viz/src/ui/mod.rs`: the three `AppEvent` variants 239-246.
- `crates/rs_cam_viz/src/state/panels.rs`: `PanelDrafts::focus_name` 220.
- `crates/rs_cam_viz/src/controller/events/mod.rs`: the three arms 486-505.
- New: `crates/rs_cam_viz/tests/rail_row_menus_stage2.rs`.

Kept as is in `sim_op_list.rs`: `draw_verdict_chip`, `draw_unsimulated_rows`, `op_row_word`, the `verdict_report` call.

## 7. Where the code differs from the design

- The sim row was wider than the rail (302 px in a 240 px panel), so the "…" button was outside the clip. The row now draws right to left: the menu square, the eye, the verdict chip, then the name and tool in the remaining width. A long name keeps at most 3/5 of the width. The order of the click routes in the source does not change.
- The sim row name label no longer senses a click. The whole row takes the click (a larger hit area, the same action: Select, then Jump).
- The harness of the sentry builds its own context. `limits_fixture::ctx()` sets `everything_is_visible`, and egui then reports every popup open.

## 8. Injections (each restored with `command cp -f`; `cmp` confirms)

| # | Injection | Red line |
|---|---|---|
| 1 | a raw `row.context_menu(.. "Delete" ..)` on the sim row | `ui/sim_op_list.rs draws a raw right-click menu; a row menu is RowMenu (Stage 2 P4)`; also `no right click on rail.sim.0 opens a context menu` |
| 2 | `.delete("Delete", RemoveToolpath(..))` in the sim `RowMenu` | `the Simulation row menu (ruling R-A ..)`: left has `"delete"` |
| 3 | a raw `response.context_menu(.. "Remove Setup" ..)` beside the setup card kit menu | `ui/setup_panel.rs draws a raw right-click menu`; `no right click on rail.setup.setup.0 opens a context menu` (2 arms) |

## 9. Proof commands

All through `CARGO_LANE_SLOTS=1 timeout .. scripts/cargo_lane.sh`.

- `test -p rs_cam_viz --test rail_row_menus_stage2 -j 2 -- --test-threads 2`: `test result: ok. 6 passed; 0 failed`.
- The sentries and rail tests (one run, `--no-fail-fast`):
  - `component_contracts_up2`: `FAILED. 26 passed; 1 failed`. Red in a P3 file (see below).
  - `one_verdict_on_every_surface_s1c`: `ok. 2 passed`.
  - `workspace_menu_complete_g_wsmenu`: `ok. 10 passed`.
  - `ui_string_hygiene`: `FAILED. 1 passed; 1 failed`. Red in a P3 file.
  - `viewport_draws_selected_only_wp27`: `ok. 13 passed`.
  - `a_click_on_the_card_name_selects_the_toolpath_g_cardclick`: `FAILED. 0 passed; 1 failed`. Expected red.
  - `an_empty_queue_offers_add_toolpath_g_emptyadd`: `ok. 2 passed`.
  - `every_side_panel_fits_its_width_g_panelfit`: `ok. 4 passed; 2 ignored`.
  - `connector_reads_edge_state_g_connector`: `ok. 11 passed`.
  - `the_toolpath_card_is_five_elements_dc1`: `FAILED. 4 passed; 2 failed`. Expected red.
  - `setup_deletion_routes_wp28`: `FAILED. 2 passed; 1 failed`. Expected red.
  - `the_sim_row_offers_its_visibility_control_ur3`: `ok. 2 passed`.
  - `the_simulation_page_is_summary_first_dc6`: `ok. 8 passed`.
- `test -p rs_cam_viz --lib -j 2 -- --test-threads 2 ui:: controller::`: `test result: ok. 421 passed; 0 failed; 1 ignored; 319 filtered out`.
- `clippy -p rs_cam_viz --all-targets -j 4 -- -D warnings`: the first 3 runs were red in P3 files only (`properties/stock.rs:297,309,324`, `properties/tool.rs:96,97`). One P4 lint (`needless_pass_by_value` on `RowBody`) is fixed with `#[derive(Clone, Copy)]`. After the P3 agent edited its files (10:56), the 4th run passes: exit 0, no warning.
- `rustfmt --edition 2024 --check`: clean on all 8 files. `git status --short -- crates/` shows no new sibling change.

### Expected red (a test pins the old source shape)

- `a_click_on_the_card_name_selects_the_toolpath_g_cardclick:195`: it looks for a painted label `Pocket`. The card paints `#1 Pocket` (the `op_label` ruling).
- `setup_deletion_routes_wp28:52`: the anchor `response.context_menu(|ui| {` is gone from `setup_panel.rs`.
- `the_toolpath_card_is_five_elements_dc1:328` (`the_scan_read_a_real_panel_dc1`): the anchor "Regenerate setup only" is gone.
- `the_toolpath_card_is_five_elements_dc1:271` (`the_setup_header_holds_two_controls_and_one_menu_item_dc1`): the 900-char window after `if multi_setup {` no longer holds `setup_menu(`. The header now is a `scope_builder` row, and the menu attaches after it.

### Red in files of other agents (not P4)

- `component_contracts_up2` `the_raw_drag_value_allowance_is_not_vacuous_ui10`: `ui/properties/stock.rs is allowed 1 raw DragValue sites and holds 0` (P3).
- `ui_string_hygiene`: `ui/multitool_planner.rs:150: …Model: {}   {00B7}   {setup}…` (P3).

### Unexpected red (a behaviour changed): 0

## 10. Breaks

- The id `rail.toolpaths.setup.{n}.more.regenerate_setup_only` is now `rail.toolpaths.setup.{n}.more.generate_setup`.
- "Move Up" and "Move Down" are now "Move up" and "Move down". The ids do not change.
- "Cutting moves" and "Rapid moves" are toggles now, not checkboxes. They send `SetToolpathMoveVisibility`; they do not write the map in the frame.
- `toolpath_panel::draw_move_visibility_items` is gone. `move_visibility_items` returns the kit items.
- `toolpath_panel::setup_menu` has a new signature (scope, the header response, `PanelContext`).
- The setup card has no "last setup" message. The menu omits Delete.
- The Toolpaths setup header is now recorded as a Row (a new id).
- The sim row name is no longer a separate click target.

## 11. Changes needed in files that are not mine

1. P1, `ui/components/row_menu.rs` `Item::show`: add `.on_disabled_hover_text(hover)` (section 0).
2. The `take_name_focus` callers: each name field calls `take_name_focus(ui, &mut panels.focus_name, &response)` (or the kit form) so that `RenameRow` moves the keyboard focus:
   - `ui/properties/setup.rs:42-48`;
   - `ui/properties/tool.rs:155-157`;
   - `ui/properties/toolpath_panel.rs:109` (agent F);
   - `ui/properties/obstacles.rs:294`, `ui/properties/stock_changes.rs:426` (only if those rows get Rename).
3. `ui/properties/setup.rs:52,54`: "Remove Setup" → "Delete setup…" (and `setup_deletion_routes_wp28:70` pins this text).
4. `ui/sim_diagnostics.rs:1821`: the text "Setup & run ▸ Resolution" → "Run order ▸ Resolution" (P5).
5. P2, `tests/the_inspector_draws_only_kit_rows_w6.rs`: the `FILES` list, if it must scan the rails.
6. `app.rs`: pass the plan busy state to `setup_panel::draw`, so the setup card "Generate setup" item shows the busy reason. Today the card passes `None`, and the controller refuses while busy.
7. Expected-red tests to move to the new shape:
   - `tests/a_click_on_the_card_name_selects_the_toolpath_g_cardclick.rs`: `NAME` → `"#1 Pocket"`.
   - `tests/setup_deletion_routes_wp28.rs`: the anchor → `setup_row_menu(` and `AppEvent::RequestRemoveSetup(setup_id)` in `setup_panel.rs`; the last-setup check → `can_delete`.
   - `tests/the_toolpath_card_is_five_elements_dc1.rs`: the anchor → "Generate setup"; the header window → the `scope_builder` header that calls `add_toolpath_menu(` and then `setup_menu(`.

## 12. Open points

- Clippy passes (section 9). The gates of section 9 ran before the P3 edit of 10:56; the lead can run them again on the current tree.
- The two P3 reds (`component_contracts_up2`, `ui_string_hygiene`) are outside P4.
