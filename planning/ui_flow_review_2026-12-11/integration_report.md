# GUI fix plan: integration report

Date: 2026-12-12. Agent: integration (rs-cam-implementer).

## HEAD discrepancy

The brief names HEAD `e2c810719`. The real HEAD is `6310dcd14`. Both
commits carry the message "viz, core, mcp: GUI fix plan stages 0, 1 and
the Stage 2 kit". The work below is against `6310dcd14` plus the
uncommitted tree of the five implementers.

## First gate (viz, whole crate)

Command: `scripts/cargo_lane.sh test -p rs_cam_viz -q -j 4 --no-fail-fast -- --test-threads 2`.
lib: `test result: ok. 739 passed; 0 failed; 2 ignored`.

Red binaries (first failure each):

| Binary | First failure | Cause | Pre-existing at HEAD |
|---|---|---|---|
| `a_click_on_the_card_name_selects_the_toolpath_g_cardclick` | no painted `Pocket` label | the card paints `op_label` `#1 Pocket` (P4) | no |
| `a_tool_size_reads_diameter_and_radius_g_toolsize` | no `Tip Ø:` label | the kit drops the colon (P3) | no |
| `component_contracts_up2` | `stock.rs` allowed 1, holds 0 | P3 moved rows to the kit | no |
| `effects_are_stamped_wp19` (2 tests) | resolver excluded 47 > 43 | test children added after the bar (W3j) | yes |
| `folder_maps_name_real_files_f140` | `ui/verdict.rs` on no map | S1C added the file | yes |
| `non_egui_sites_write_through_commands_wp6b` | `AdoptPlanStock` cli Reached, no CLI construct | sim perf P2 (`5dba09fff`) | yes |
| `production_writes_go_through_apply_wp15a` (2 tests) | `adopt_plan_stock` Reached not built; 5 Skip rows built by `variants.rs` | `c073291da`, `5dba09fff` | yes |
| `panel_drafts_leave_egui_memory_ui09` (2 tests) | `automation.rs` allowed 4 holds 1; `drop_down.rs` 2 (allowed 0) | Stage 0 / Stage 2 kit | yes |
| `pin_editor_and_viewport_p7` | the drag did not move the draft pins | known item 2 | no |
| `one_place_per_diagnostic_w2b` | header paints no run-state word | known item 4 (verdict words) | no |
| `setup_deletion_routes_wp28` | anchor `response.context_menu(` gone | known item 3 | no |
| `the_help_key_is_the_param_name_ui04` | `trim_end_matches(':')` at `tool.rs:228` | P3 | no |

| `the_geometry_rows_fit_the_inspector_f22` | "Not ready" does not paint | S1C: the header paints the verdict word "Blocked" | no |
| `the_selection_section_writes_edits_only_p4_3` | "Not ready" does not paint | as f22 | no |
| `the_inspector_bad_states_w0` (2 tests) | "Failed" paints 0 times; Pocket Passes "⚠ Assumes chips clear, no wear model" truncates | S1C verdict word; the truncation: see Open | no / unknown |
| `the_inspector_text_is_bounded_ic1` | "Failed" does not paint | S1C verdict word "Blocked" | no |
| `the_setup_rail_is_one_weight_dc4` | 1 of 6 `add_space` calls is not `tokens::` | P4 `ui.add_space(MENU_SLOT)` | no |
| `the_toolpath_card_is_five_elements_dc1` (2 tests) | anchor "Regenerate setup only" gone | P4 RowMenu | no |

First gate: 201 `test result` lines, 18 red binaries, 23 red tests. The lib
passed: `test result: ok. 739 passed`. Log:
`/tmp/claude-1001/s/026041039113/scratchpad/logs/viz1.log`.

## Items

Status: done, except the items of section "Open".

1. ui10 allowance (`tests/component_contracts_up2.rs`).
   `RAW_DRAG_VALUE_ALLOWANCE` moves DOWN: the stock, setup and post rows go
   (0 raw sites each). The machine_panel row is 1 (junction deviation needs
   `max_decimals(4)`; the kit number field has no dial for it). The tool.rs
   row keeps its count with the reason "custom formatter and parser (inch
   entry)". No row goes up. The floor `MIN_VALUE_ROWS = 30` stays. The
   floor scan counts each kit numeric row door (`ValueRow::new(`,
   `.number(`, `.optional_number(`): W3 moved 55 of the 56 `ValueRow::new`
   sites of HEAD onto `PropRow::number`, so the old scan found 1.
2. p7 drag (`src/ui/components/number.rs::add_right_aligned`). The minimum
   interact width is now the width of the area (`interact_size.x =
   size.x`), not 0. The `DragValue` button fills the well, and the
   right-to-left layout keeps the text at the right edge. The "rest"
   click rectangle is deleted: the widget is the full well. The edit is
   in the kit, not in the test. The layout takes `with_main_align(Max)`:
   egui aligns the button text and the `TextEdit` text by the layout
   align, and `right_to_left` alone gives `Center`. The lib sentry
   `numbers_end_at_one_x_whatever_the_unit_w3g` went red without it
   ("the numbers end at 174.48438 and 187.82813") and is green with it.
   The written value does not change: the drag reads the same
   `DragValue` speed and range.
3. "Delete" in every place.
   - `src/ui/properties/setup.rs`: "Delete setup\u{2026}" (2 buttons), hover
     "The last remaining setup cannot be deleted."
   - `src/ui/shortcuts_window.rs`: `("Delete", "Delete toolpath")`.
   - `tests/setup_deletion_routes_wp28.rs`: test 1 anchors on the new
     button text. Test 2 is renamed to
     `setup_card_row_menu_requests_the_shared_confirmation` (BREAK: test
     name). It asserts that the card calls `setup_row_menu(` with
     `can_delete,`, holds no `.context_menu(`, and that the row menu sends
     `AppEvent::RequestRemoveSetup` and never `RemoveSetup` direct.
   - `tests/a_click_on_the_card_name_selects_the_toolpath_g_cardclick.rs`:
     the label is `op_label_at(1, NAME)`.
   - `tests/the_toolpath_card_is_five_elements_dc1.rs` arm 3b: the header
     holds one `ui.horizontal(` with `add_toolpath_menu(` before
     `setup_menu(`; `setup_menu` holds `setup_row_menu(` and no raw button;
     `setup_row_menu` holds one `RowMenuItem` ("Generate setup",
     `.enabled(busy.is_none())`, `.hover(busy`), `.rename(`, `.delete(`,
     no `.duplicate(`; `row_menu.rs` holds `on_disabled_hover_text(`.
   - `tests/the_setup_rail_is_one_weight_dc4.rs`: the menu arm anchors on
     `automation::menu_button(` and `ELLIPSIS` (the Stage 0 door).
     `src/ui/setup_panel.rs`: `const MENU_SLOT` is deleted; the call is
     `ui.add_space(tokens::ROW_DENSE + tokens::SPACE_3 + tokens::SPACE_1)`.
4. ic1 and w2b: the header paints `OpVerdict::word()`.
   - ic1, w0, f22, p4_3: the expected word is "Blocked" (was "Failed" or
     "Not ready").
   - w2b: `header_word` is replaced by `verdict_of` (the serde name of the
     MCP `verdict` field) and `verdicts_of_run_state`. The test asserts the
     MCP run state, that the verdict agrees with it, and that the header
     paints `verdict.word()` and no other verdict word. The scan stops at
     the "Geometry" tab label: the Geometry body paints the boundary
     choice "Off", the same text as `OpVerdict::Off`.
5. `ui_string_hygiene`: green at the first gate and after the edits.
6. RowMenu disabled hover (`src/ui/components/row_menu.rs:109-120`):
   `Item::show` calls `.on_disabled_hover_text(hover)` beside
   `.on_hover_text(hover)`. Sentry:
   `tests/rail_row_menus_stage2.rs::a_disabled_row_menu_item_shows_its_reason_on_hover`
   (tooltip delay 0, the pointer on `probe.more.locked`).
7. Rename focus: `take_name_focus` on the Name row of the tool panel
   (`properties/tool.rs`), the setup panel (`properties/setup.rs`) and the
   toolpath panel (`properties/toolpath_panel.rs`), with
   `state.panels.focus_name`. `setup::draw` takes
   `#[expect(clippy::too_many_arguments, reason = ..)]` (8 parameters).
   BREAK: `draw_tool_fields(.., focus_name:
   Option<&mut bool>)`, `setup::draw(.., focus_name: &mut bool)`,
   `draw_toolpath_panel(.., focus_name: &mut bool)`.
8. `collect_diagnostics`: STOP. See Open.
9. `setup_label` (`rs_cam_core/src/session/mod.rs`): an unknown id gives
   "Setup ?" (was "Setup 0"). The unit test pins it. The controller
   duplicate `fn setup_label` is deleted; `Activity::Simulating` reads the
   core one. BREAK: the text for an unknown id.
10. Automation ids of the stock material list: `DropDown::groups` enters
    `Scope::child(slug(group))` for the items of each group, so an item
    records as `material.<group>.<item>` (for example
    `material.softwood.pine`). Sentry: `a_drop_down_text_has_no_arrow_glyph_s2`
    asserts four ids. The filter text of the picker moved from
    `properties/stock.rs` into `components/drop_down.rs`; the ui09
    allowance row moves with it at the same count 2 (no raise).
11. Holder clearance: left. See Open.
12. `session/mod.rs`: the `pub use diagnostics_types` line has the
    rustfmt form.

Other fixes of the first gate:

- `compute/tool_config.rs::diameter_field_label`: "Tip Ø", "Diameter Ø"
  (no colon); `properties/tool.rs` and `tool_library_modal.rs` drop
  `trim_end_matches(':')` (ui04, g_toolsize). BREAK: the label text.
- `session/command.rs` registry, cli column: RemoveToolpath, RemoveTool,
  ReplaceTool, ReorderToolpath and ReplaceToolpathConfig are `Reached`
  (`rs_cam_cli variants`, `variants.rs`, `c073291da`); AdoptPlanStock is
  `Skip` (the CLI carves through `carve_plan_stock`). BREAK: the cli
  column. `tests/replace_toolpath_config_gates_on_the_signature.rs`
  follows.
- `effects_are_stamped_wp19.rs`: `MAX_EXCLUDED_FILES` 43 to 47. The four
  new files are W3j test children; the doc names them.
- `folder_maps_name_real_files_f140`: `ui/CLAUDE.md` names `verdict.rs`.
- `panel_drafts_leave_egui_memory_ui09.rs`: `ui/automation.rs` 4 to 1
  (down).

### Automation id families (Stage 0) and where they record now

| Family | Records at |
|---|---|
| `menu.*` | `ui/menu_bar.rs:38` |
| `tab.workspace.*` | `ui/workspace_bar.rs:136` |
| `rail.setup.*` | `ui/setup_panel.rs:93/171/331`, the `RowMenu` (`<scope>.more.<item>`) |
| `rail.toolpaths.*` | `ui/toolpath_panel.rs:311/464/571` |
| `rail.sim.*` | `ui/sim_op_list.rs:184/404` |
| `sim.inspector.tab` | `ui/sim_diagnostics.rs:80` |
| dock | `ui/viewport_overlay.rs:307/338/500` |
| catalogue | `ui/overlays/panel.rs:925` |
| `modal.*` | `ui/automation.rs:492` |
| wizards | `ui/pin_wizard.rs:273/308`, `ui/export_wizard.rs:49` |
| `stock.material.<group>.<item>` | `components/drop_down.rs::groups` (restored) |

### Injections (each sentry red without its fix)

| Sentry | Red without the fix | Green with the fix |
|---|---|---|
| `rail_row_menus_stage2::a_disabled_row_menu_item_shows_its_reason_on_hover` | the reason did not paint (`["Probe row", "…", "Locked", ..]`) | yes |
| `component_contracts_up2::a_drop_down_text_has_no_arrow_glyph_s2` (ids) | records `material.pine`, not `material.softwood.pine` | yes |
| `pin_editor_and_viewport_p7::a_pattern_drag_keeps_the_preset_and_the_session` | the drag did not move the draft pins | yes |
| `the_toolpath_card_is_five_elements_dc1` (row menu reason) | "a disabled row-menu item does not state its reason" | yes |
| `number::tests::numbers_end_at_one_x_whatever_the_unit_w3g` (lib) | 174.48 against 187.83 with `Center` | yes, with `Max` |

## Final results

- viz lib, filter `numbers_end_at_one_x components::`:
  `test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 695 filtered out`.
- viz `pin_editor_and_viewport_p7`, `mcp_wire_surface_pin`: `ok. 2 passed`,
  `ok. 5 passed`. The wire snapshot did not move.
- `rs_cam_mcp -q`: `ok. 42 passed`; `ok. 0 passed`.
- `rs_cam_cli -q`: every binary ok (lib `ok. 88 passed`), rc 0.
- core `--lib -- session:: compute::tool_config`:
  `test result: ok. 250 passed; 0 failed; 1 ignored; 0 measured; 2767 filtered out`.
- core `--test` replace_toolpath_config_gates_on_the_signature,
  command_registry_completeness, the_batch_verdict_holds_each_export_row_s1c,
  a_job_with_each_finding_exports_and_names_it_k6,
  one_run_state_for_every_surface_w1, air_cut_denominators_lh1,
  diagnostics_json_keys_ses01,
  the_simulation_names_the_widths_its_cell_cannot_grade_p18: all ok, rc 0.
- Whole viz (`test -p rs_cam_viz -q -j 4 --no-fail-fast -- --test-threads 2`):
  200 `test result` lines. Two targets failed:
  - `the_inspector_bad_states_w0`: `test result: FAILED. 2 passed; 1 failed`
    (`no_field_text_truncates_at_340_w3g`, see Open).
  - `render_pipelines_headless_g_pipesmoke`: SIGSEGV (signal 11) in the
    headless wgpu run. A re-run alone gives
    `test result: ok. 8 passed; 0 failed`. It is a driver crash, not a
    text or layout fault; it was green in the first gate.
- Workspace clippy (`--workspace --all-targets --features
  rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support
  -- -D warnings`): rc 0, no warning of the workspace. The first run
  found `too_many_arguments` on `setup::draw`; the `#[expect]` fixes it.
- `rustfmt --edition 2024 --check`: 74 changed or new `.rs` files, all
  clean. `properties/tool.rs` and `tests/rail_row_menus_stage2.rs` took a
  hand fix.
- The format fix of `tool.rs` and `rail_row_menus_stage2.rs` and the
  `#[expect]` on `setup::draw` came after the whole-viz run. They change
  no behaviour; clippy compiled them.

## Breaks

- Test fn renamed: `setup_deletion_routes_wp28` test 2 is now
  `setup_card_row_menu_requests_the_shared_confirmation`.
- Signatures: `draw_tool_fields(.., focus_name: Option<&mut bool>)`,
  `properties::setup::draw(.., focus_name: &mut bool, ..)`,
  `draw_toolpath_panel(.., focus_name: &mut bool, ..)`.
- Core `setup_label` of an unknown id: "Setup ?" (was "Setup 0").
- Core `diameter_field_label`: "Tip Ø" / "Diameter Ø" (no colon).
- Command registry cli column: five rows to `Reached`, `AdoptPlanStock`
  to `Skip`.
- The controller `fn setup_label` is deleted.
- `components::number::add_right_aligned`: the widget fills the well; the
  "rest" click rectangle is gone.

## Open

- Item 8 (`collect_diagnostics`): stop. `panel_diagnostics`
  (`properties/toolpath_panel/issues.rs:13-43`) feeds GUI-only inputs
  (stale defaults, heights, preconditions, model refs, Suggest warnings,
  load verdict, flute reach, core contact, shoe finding) that the door
  does not compute, and `placement::place` needs the full `Diagnostic`
  (anchor, fixes). A move needs a new computation outside the door.
- Item 11 (holder clearance "not checked"): left. No single owner of the
  facts exists (`stage1c_followup_report.md:64-71`).
- `the_inspector_bad_states_w0::no_field_text_truncates_at_340_w3g`
  stays red: the Pocket Passes `Details` row "⚠ Assumes chips clear, no
  wear model" (`COMPUTED_WIDTH_ASSUMPTIONS_FACE`, `ui/feeds/why.rs:1169`)
  truncates to "…no w…" in 6 Pocket states. It was red in the first gate,
  before any edit of mine. `ui/feeds`, `ui/components/data_table.rs`
  (widths) and `core feeds` hold no change against HEAD. Two tries found
  no cause in the uncommitted tree. The lead's baseline log of HEAD
  decides if HEAD is red too. I did not shorten the text or move the
  test.
- `draw_toolpath_panel` takes `focus_name` as a parameter, beside
  `card_limits_open`. `ui/properties/CLAUDE.md` says "add a field there,
  not a parameter" (`ToolpathPanelInputs`). The inputs hold read-only
  data, and the flag is written, so I copied the `card_limits_open`
  pattern. The lead decides.
- `render_pipelines_headless_g_pipesmoke` crashed once (SIGSEGV) in the
  whole run and passed alone.

