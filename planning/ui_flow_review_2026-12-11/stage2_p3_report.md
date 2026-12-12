# Stage 2 P3 report: the Setup-side panels move to the kit

Date: 2026-12-12. Agent: rs-cam-implementer. No commit. Design:
`STAGE2_DESIGN.md` part P3, with the lead rulings of the brief.

## 1. What moved, per file

"Raw DV" is the count of `egui::DragValue::new(` (HEAD → now).

| File | Moved to the kit | Raw DV |
|---|---|---|
| `ui/properties/post.rs` | Format: `choice::pick` (4 values, so a `DropDown`; id `format` stays). Spindle Speed, Safe Z, High Feed: `PropRow::number`. | 1 → 0 |
| `ui/properties/tool.rs` | Header line reads `ToolConfig::label()` (was `summary()`). Name, Vendor, Product ID: `PropRow`. Type (5), Cut Dir (4): `pick` → `DropDown`. Size in, Material: `pick` (2, segmented). Cuts at centre: `DropDown` in a `PropRow` (see 3). 10 number rows (Cutting Length, Flutes, Corner Radius, Included Angle, Taper, Upper shaft, Centre core, Blade protrusion, Shank, Stickout) and Helix: `PropRow::number`. V-bit "Tip Ø": `optional_number` with the action "Clear". The tip radius: `PropRow::note`. Save to library: one `PropRow` with the action "Save". | 1 → 1 |
| `ui/properties/obstacles.rs` | The inline "Remove" button goes. The row has a `RowMenu` (`setup.obstacles.<id>`: Edit, then Delete → `RemoveObstacle`). The editor fields: `PropRow` and `pick`. | 0 → 0 |
| `ui/properties/stock_changes.rs` | `RowMenu` with Move up, Move down, Delete. No Edit item (no `AppEvent` exists). Model: `DropDown` in a row (id `model` stays). Custom material: `PropRow`. | 0 → 0 |
| `ui/properties/stock.rs` | Material: ONE `DropDown` with groups and a filter (`.automation("material")`), groups ranked Softwood, other wood, the rest (`group_rank`); `draw_wood_subcategory` is deleted. Hardness Index, Force line: `show_read_only`. X, Y (scope `size`), Stock corner X, Y, Z (scope `corner`), Padding: `PropRow::number`. Z: `optional_number` with the empty text "set the thickness". | 1 → 0 |
| `ui/properties/setup.rs` | Name, Notes: `PropRow::show_widget`. Face Up, XY Method, Z Method: `DropDown` in a row. Z Rotation: `pick` (4 values → `DropDown`). Z Offset: `PropRow::number`. | 1 → 0 |
| `ui/properties/head.rs` | Preset label, the name rows: `PropRow`. Mount, Normal gap, Travel min/max, Diameter, Height: `PropRow::number` (unit mm, `HeadDimension::ui_range`). Width, Kind: `pick` (2 values). | 0 → 0 |
| `ui/properties/machine_panel.rs` | Library: `DropDown` "Import…" in a row (`.automation("import_from_library")`); "Manage…" is the last list item after a separator. Save as: `PropRow` with the action "Save". Machine preset, Collet: `DropDown` in a row. RPM Range, Power: `show_read_only`. Max Feed, Max Shank, Accel X/Y/Z, Jerk: `PropRow::number`. Jerk limit: `PropRow::checkbox`. Rigidity grid → `DataTable` (`DataRow::measured` + `Source::Setting`). `param_grid` and `SAVE_BUTTON_WIDTH` go. | 2 → 1 |
| `ui/pin_wizard.rs` | Pattern: `pick`. 7 `ValueRow` → `PropRow::number` (same speed, range, hover). | 0 → 0 |
| `ui/preferences.rs` | `text_row` → `PropRow`. `switch_row`, `token_row`, Memory limit, overlay rows, Present mode (M20): `pick`. New `read_row` (`show_read_only`; `None` → `NOT_MEASURED_TEXT` with a hover) for 8 read rows. | 0 → 0 |
| `ui/pick_bar.rs` | The circle grid → 2 `PropRow::number` rows. | 0 → 0 |
| `ui/import_modal.rs` | `committed_number` → `PropRow::number`. Scale: `DropDown` in a row. Stock thickness: `optional_number`. | 0 → 0 |
| `ui/tool_library_modal.rs` | Move to: `DropDown` in a row; Move button on its own line. The detail grid → `PropRow::show_read_only`. | 0 → 0 |
| `ui/multitool_planner.rs` | Strategy and Feeds combos → free `DropDown` (`.label("Strategy")`, `.label("Feeds")`, so the ids `strategy` and `feeds` stay), bounded to `tokens::NUMBER_WELL_WIDTH` by `grid_cell`. M21 (see 4). | 8 → 8 |

## 2. Words on screen (old → new)

- Stock: "Dimensions:" → "Dimensions"; "Origin:" → "Stock corner" (lead ruling).
- Setup: "  Z Offset:" → "Z Offset". Every "X:" form of a row label loses its colon.
- Tool: "Cross-Section Preview:" → "Cross-Section Preview"; "Save to library:" → "Save to library"; Cuts at centre "?" → "Not known".
- Machine: "Library:" → "Library"; "Preset:" → "Machine preset"; a custom machine reads "<name> (edited)" (was "Custom"); "Max Feed:", "Max Shank:", "Accel X:" … lose their colons.
- Head: "Preset:" → "Preset".
- Stock changes: "Move Up" → "Move up", "Move Down" → "Move down", "Outlines:" → "Outlines".
- Pin wizard: window title "Pin setup" → "Alignment pins"; "Sizes:" → "Sizes".
- Pick bar: "Circle Ø:" → "Circle Ø", "Tolerance ±:" → "Tolerance ±".
- Import: "Stock thickness:" → "Stock thickness".
- Tool library: "Move to:" → "Move to".
- Planner header: "Model: X   ·   setup #N" → "Model: X   ·   <setup label>"; with no setup at the index, "Model: X".

## 3. Sites that did not move, and deviations

- Tool Diameter: a raw `DragValue` in `PropRow::show`. The kit number field has no entry formatter (inch text and the length parser).
- Machine Junction dev: a raw `DragValue` (`max_decimals(4)`; `NumberSpec::decimals` is fixed decimals).
- Preferences Stock opacity: a raw slider row with `LABEL_WIDTH`. The kit has no slider.
- Planner: the tool and tier grids and the 8 dial `DragValue`s stay.
- Head: the "Remove" (shoe) and "Remove part" buttons stay.
- Setup: "Remove Setup" stays. `tests/setup_deletion_routes_wp28.rs:70,74` pins `ui.button("Remove Setup")` and its text.
- Pin wizard: the step title "1. Dowels" stays. `tests/pin_wizard_apply_cancel_r4.rs:258` pins it.
- Deviation: Cuts at centre is a `DropDown`, not `pick`. The three segments do not fit at the rail width; the `ChoiceRow` broke onto a second line and the Tool panel went to 19 visible rows (cap 18, `the_inspector_text_is_bounded_ic1`).
- Deviation: "Manage…" moved into the Library list. On its own line it put the Machine panel at 20 rows (cap 19).
- Deviation: the tool Material is segmented now (2 values); it was a combo.
- Deviation: Z Rotation is a `DropDown` now (4 values); it was a 4-button row.
- Deviation: the material submenu ids ("wood", the category menus, softwood/hardwood) are gone. The list records as `material` with `dropdown_item` entries.
- Deviation: the Save buttons (tool library, machine library) are no longer disabled with an empty name; the click does nothing. The kit action has no disabled state.
- Written values: no control writes a different value. Each number keeps its speed, range and clamp rule (`keep_out_of_range` where the old row had `keep_existing` or `clamp_existing_to_range(false)`).

## 4. M21 (the planner tip radius)

`state/runtime.rs` ~1154 is `reach_scale_note` (the reach legend), not the planner. `runtime.rs` is not changed. The fix is in `ui/multitool_planner.rs`:

- `PlannerNames::of(state)` reads `ToolConfig::label()` for each tool, and a tip flag: ball and tapered ball yes, bull nose yes when `corner_radius > 0`, end mill and V-bit no (named arms, no wildcard).
- The tool column prints the label. The tip column prints `R… mm` only for a tool with a tip. Else it prints "—" with a hover that gives the ladder radius.
- The setup label comes from `ProjectSession::setup_label` of `list_setups()[setup_index]`. No "#0" prints.

## 5. Automation count

`rg -c 'automation::' crates/rs_cam_viz/src/ui` total: **239 before, 204 after**. The P3 files: 71 → 42. The other 6 are in files of other parts.

The brief asks that the total does not drop. It drops because the kit doors (`PropRow`, `DropDown`, `ChoiceRow`, `RowMenu`) record inside `ui/components/`, so a panel no longer names `automation::`. The ids stay:

| Old site | Kit door now | Id |
|---|---|---|
| `automation::combo` "Format" | `pick` → `DropDown` in row | `format` |
| stock material menu | `DropDown.automation("material")` | `material` (submenu ids gone) |
| machine import combo | `DropDown.automation("import_from_library")` | `import_from_library` |
| machine preset combo | `DropDown.automation("preset")` | `preset` |
| stock-change model combo | `DropDown` in row "Model" | `model` |
| planner Strategy / Feeds | `DropDown.label(..)` | `strategy`, `feeds` |
| field rows (`ValueRow`, raw) | `PropRow` | `slug(label)`; stock X/Y/Z in scopes `size`, `corner` |
| `ChoiceRow` / raw selectables | `pick` | `slug(label)` |

The lead decides whether the literal count rule holds. A literal count is not met without dead references.

## 6. Proof

- Injection: `("X:", &mut stock.x, …)` in `stock.rs`.
  - `stock_panel_edit_clears_auto_from_model_r12`: GREEN (`test result: ok. 6 passed`). The test does not draw the panel, so the colon assert does not run. It is not a sentry for this injection.
  - `the_inspector_text_is_bounded_ic1`: RED (`panicked at crates/rs_cam_viz/src/ui/components/prop_row.rs:189:9`, the colon assert).
  - Restored with `command cp -f` from the scratchpad copy; `cmp` equal.
- Gate (`--no-fail-fast`, `-j 2 -- --test-threads 2`), final run:
  - `component_contracts_up2`: `FAILED. 26 passed; 1 failed` — `the_raw_drag_value_allowance_is_not_vacuous_ui10` (expected; table in 7).
  - `panels_read_the_token_module_up1`: `ok. 10 passed`.
  - `pin_editor_and_viewport_p7`: `FAILED. 4 passed; 1 failed` — `a_pattern_drag_keeps_the_preset_and_the_session` (see 7).
  - `pin_wizard_apply_cancel_r4`: `ok. 4 passed`.
  - `setup_deletion_routes_wp28`: `FAILED. 2 passed; 1 failed` — anchor `response.context_menu(|ui| {` missing from `src/ui/setup_panel.rs` (P4 file, not P3).
  - `stock_panel_edit_clears_auto_from_model_r12`: `ok. 6 passed`.
  - `the_head_and_shoe_rows_fit_the_rail_h2`: `ok. 4 passed`.
  - `the_inspector_draws_only_kit_rows_w6`: `ok. 3 passed`.
  - `the_inspector_text_is_bounded_ic1`: `FAILED. 6 passed; 1 failed` — `a_generate_refusal_takes_one_line_g_e` (the toolpath header "state word", Agent F's surface). The P3 panels pass the row caps.
  - `the_obstacle_form_adds_on_apply_only_m10`: `ok. 2 passed`.
  - `ui_string_hygiene`: `ok. 2 passed`.
- `--lib ui::`: `test result: ok. 165 passed; 0 failed`.
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: exit 0, no warning.
- `rustfmt --edition 2024 --check`: clean on the 14 files.

## 7. Changes that other parts must make

1. `tests/component_contracts_up2.rs` `RAW_DRAG_VALUE_ALLOWANCE`: remove the rows `ui/properties/stock.rs`, `ui/properties/setup.rs`, `ui/properties/post.rs`. Set `ui/properties/machine_panel.rs` to 1 with the reason "junction deviation needs `max_decimals(4)`". Set the `ui/properties/tool.rs` reason to "the diameter entry has the inch formatter and the length parser" (count 1).
2. `tests/pin_editor_and_viewport_p7.rs:300-303`: the press point `label.left() + LABEL_COL_WIDTH + 24` falls in the empty left part of the well. The kit right-aligns the digits (`number.rs::add_right_aligned`), and the empty part senses a click only. Either press on the value text rect, or change `add_right_aligned` to sense `click_and_drag` on the rest area. No written value changes.
3. `tests/setup_deletion_routes_wp28.rs:70,74`: change the text to "Delete Setup" when the lead moves the word; then `setup.rs` changes the button.
4. Core `ProjectSession::setup_label` (`rs_cam_core/src/session/mod.rs:2658`) prints `Setup {raw}` for an unknown id. The ruling says an unknown id never prints "Setup 0". S4/core owns it.
5. `components/value_row.rs` and `kv_row.rs` stay: callers remain in `components/precedence.rs`, `components/data_table.rs`, `components/mod.rs`, `tests/apply_contract_a3.rs`, `tests/component_contracts_up2.rs` (`MIN_VALUE_ROWS`, the `KeyValueRow` tests), and `ValueRow` callers in files of other parts. The COMPAT line of `components/CLAUDE.md` stays.
6. `the_inspector_draws_only_kit_rows_w6` `FILES`: the lead can add the P3 inspector files (`tool.rs`, `stock.rs`, `setup.rs`, `head.rs`, `machine_panel.rs`, `post.rs`, `obstacles.rs`, `stock_changes.rs`) once the raw rows of section 3 have an allowance.

## 8. Changed line ranges (git diff, new side)

- `properties/tool.rs`: 2, 7, 41, 96-109, 153-540 (many hunks).
- `properties/stock.rs`: 6, 96-348.
- `properties/setup.rs`: 4, 42-221.
- `properties/head.rs`: 21, 160-410.
- `properties/machine_panel.rs`: 14, 30-288, 411-487.
- `properties/post.rs`: 2, 10-32, 71-75.
- `properties/obstacles.rs`: 25-27, 233-378.
- `properties/stock_changes.rs`: 24-26, 311-638.
- `pin_wizard.rs`: 30-32, 223, 388-589.
- `preferences.rs`: 49-64, 528-819, 941-947, 1043-1142.
- `pick_bar.rs`: 31, 607-616.
- `import_modal.rs`: 17, 58-97, 263-275.
- `tool_library_modal.rs`: 21, 436-524.
- `multitool_planner.rs`: 45-160, 191-343.

## 9. Open points

- The literal automation count rule (section 5).
- The p7 drag test (section 7.2) is red until the test or the kit changes.
- The planner `PlannerToolRow` has no tool type; the dialog reads the session for the tip flag. A tool that the session does not hold shows its row name and no tip radius.
