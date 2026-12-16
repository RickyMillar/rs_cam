# Stage 5 P6a report: ItemRow, ButtonRow, the setup lists

Design: `STAGE5_P6_DESIGN.md` §2.1, §2.2, §2.4 (P6a rows), §3 (P6a), §4.
Base: HEAD `77ea5d7ec`. The implementer did not commit.

## The change per file

- `crates/rs_cam_viz/src/ui/components/item_row.rs` (new): `ItemRow`,
  `ItemRowResponse`, `Lead` (`None`, `Toggle`, `Dot`, `Custom`). The row is
  one click scope with the fill of the old rail `list_row`. The toggle
  records `<id>.enabled` (`WidgetKind::Field`); the row records `<id>`
  (`WidgetKind::Row`). The name width leaves the "…" square of `ROW_DENSE`
  free (`menu_room`, on by default). `click_toggles` makes a row click flip
  the toggle (checklist rows). `trailing_text`, `trailing_ui`, `summary`
  (a caption line under the name, at the name indent). Unit tests:
  `an_item_row_records_its_row_and_its_toggle_p6`,
  `an_item_row_keeps_the_menu_square_free_p6`.
- `crates/rs_cam_viz/src/ui/components/button.rs`: `ButtonRow` (wraps with
  `horizontal_wrapped`, `SPACE_2` gap, optional lead text, each button with
  its hover, returns the index of the click). Unit test:
  `a_button_row_wraps_in_a_narrow_panel_p6`.
- `crates/rs_cam_viz/src/ui/components/mod.rs`: `pub mod item_row;`,
  exports `ButtonRow`, `ItemRow`, `ItemRowResponse`, `Lead`.
- `crates/rs_cam_viz/src/ui/components/CLAUDE.md`: names `item_row.rs` and
  `ButtonRow`. 3,991 to 3,984 bytes. Trimmed text: "facade",
  "the hover explains", "(the style bar)", "`groups`, `filter`",
  "in a text", "open" (in `show_held`).
- `crates/rs_cam_viz/src/ui/setup_panel.rs`: the rail model rows and tool
  rows are `ItemRow` (model eye as `Lead::Custom`). `fn list_row` is
  deleted.
- `crates/rs_cam_viz/src/ui/properties/obstacles.rs`, `stock_changes.rs`,
  `setup.rs`: kit-only (sites below).
- `crates/rs_cam_viz/tests/the_inspector_draws_only_kit_rows_w6.rs`: three
  `FILES` entries; doc lines rewritten; the failure text names `ItemRow`
  and `ButtonRow`. `RAW_ALLOWED` stays empty.
- `crates/rs_cam_viz/tests/the_setup_lists_are_kit_rows_p6.rs` (new).

## Converted sites

| File | Old call | Kit call |
|---|---|---|
| `setup_panel.rs` | `list_row` (model, tool) | `ItemRow` (`selected`, `Lead::Custom` eye) |
| `obstacles.rs` `draw_row` | scope + `ui.horizontal` + `ui.checkbox` + `selectable_label` | `ItemRow` + `Lead::Toggle` (`ENABLE_HOVER`) + `name_hover` |
| `obstacles.rs` `draw_row` | summary `ui.horizontal` + `ui.label` | `ItemRow::summary` |
| `obstacles.rs` editor | `ui.horizontal` Apply / Cancel / Delete | `ButtonRow` (same hovers; Delete only when stored) |
| `stock_changes.rs` `draw_row` | scope + checkbox + `selectable_label` + volume `ui.label` | `ItemRow` + `Lead::Toggle` + `trailing_text(volume, VOLUME_HOVER)` |
| `stock_changes.rs` `draw_row` | summary `ui.label` | `ItemRow::summary` |
| `stock_changes.rs` editor title | `ui.label` strong | `SectionHeader` |
| `stock_changes.rs` frame caption | `ui.label` + hover | `OneLine::detail(FRAME_HOVER)` |
| `stock_changes.rs` editor | `ui.horizontal` Apply / Cancel | `ButtonRow` (same hovers) |
| `stock_changes.rs` `draw_mesh_pick` | empty `ui.label` | `OneLine` |
| `stock_changes.rs` `draw_outline_pick` | "Outlines" `ui.label`, empty `ui.label`, `ui.checkbox` | `SectionHeader::small_caps().hover`, `OneLine`, `ItemRow` checklist (`menu_room(false)`, `click_toggles`) |
| `setup.rs` model list | `ui.checkbox(name)` | `ItemRow` checklist, id = model id; L17 lead comment deleted |

The events stay the same: the obstacle toggle sends
`AppEvent::SetObstacleEnabled`; the stock change toggle sends
`StockChangeIntent::SetEnabled`; the model list keeps the list logic (an
empty list = all models). The Danger `Banner` of each row and the
refusal `Banner` of each editor stay.

## Automation ids

- New: `setup.models.<model id>`, `setup.models.<model id>.enabled`;
  `setup.obstacles.<id>` (Row), `setup.obstacles.<id>.enabled`;
  `setup.stock_changes.<id>` (Row), `setup.stock_changes.<id>.enabled`;
  `obstacle_editor.outlines.<model id>` and `.enabled`;
  `stock_change_editor.outlines.<model id>` and `.enabled`.
- Kept: `rail.setup.models.<index>`, `rail.setup.tools.<index>` (L21);
  `setup.obstacles.<id>.more` / `.context`,
  `setup.stock_changes.<id>.more` / `.context`.
- Gone: none. The old raw checkboxes recorded no id.

## Gates (each `test result:` line)

Step 1 (`--lib -- components::`): `ok. 55 passed; 0 failed; 712 filtered out`
(first run `FAILED. 54 passed; 1 failed`: `Button` paints a transparent
native label; the test now skips `TRANSPARENT` text).

Step 2 (rail): dc4 `6 passed`; `setup_rail_rows` s4 `5 passed (2 ignored)`;
`rail_row_menus_stage2` `3 passed`; panelfit `7 passed`; dc1 `6 passed`;
e6 `5 passed`; f218 `6 passed`. All ok.

Final (`-j 2 -- --test-threads 2`):

| Test | Result |
|---|---|
| the_inspector_draws_only_kit_rows_w6 | ok. 3 passed |
| the_setup_lists_are_kit_rows_p6 | ok. 1 passed |
| the_help_key_is_the_param_name_ui04 | ok. 5 passed |
| folder_maps_name_real_files_f140 | ok. 4 passed |
| component_contracts_up2 | ok. 27 passed |
| chrome_reads_the_kit_up3 | ok. 5 passed |
| panels_read_the_token_module_up1 | ok. 10 passed |
| ui_string_hygiene | ok. 2 passed |
| the_inspector_text_is_bounded_ic1 | ok. 8 passed (87.79 s) |
| the_setup_rail_is_one_weight_dc4 | ok. 6 passed |
| setup_deletion_routes_wp28 | ok. 3 passed |
| the_viewport_dock_reaches_every_option_g_vpdock | ok. 12 passed |
| every_object_has_one_eye_e6 | ok. 6 passed |
| command_surface_completeness | ok. 17 passed |
| mcp_wire_surface_pin | ok. 2 passed |
| the_obstacle_form_adds_on_apply_only_m10 | ok. 2 passed |
| the_inspector_bad_states_w0 | ok. 7 passed (166.03 s) |

`--lib` and clippy: see the end of this file.

IC1: the IC1 sentry passes. The implementer did not take an IC1 width
table; the p6 sentry measures the setup page at 240 and 340 points
(content excess <= 0.5, each `setup.*` record ends inside the panel).

## Injections (each red, then restored with `command cp -f`)

1. `ui.label("x");` in `obstacles.rs` `draw_row`: w6 red,
   "obstacles.rs: `ui.label(` 1 times; draw the row with the kit (...)".
2. The `<id>.enabled` record renamed to `<id>.enabledX` (the record of
   `.enabled` goes): `an_item_row_records_its_row_and_its_toggle_p6`
   FAILED (unwrap of `t.9.enabled`).
3. `- menu` removed from the name width and the summary width:
   `an_item_row_keeps_the_menu_square_free_p6` FAILED, "a text ends at 228
   and the menu square starts at 218 at 240".
4. The setup model row keyed by the loop index: p6 sentry red,
   "at 240: no record setup.models.2".
7. `horizontal_wrapped` changed to `horizontal` in `ButtonRow::show`:
   `a_button_row_wraps_in_a_narrow_panel_p6` FAILED, "the row is 300.1875
   wide in a 120-point panel".

## Deviations

- p6 fixture ids: core `add_model_impl` mints the model id in sequence, so
  the fixture cannot make ids 7 and 3. The fixture adds three models and
  removes the first: ids 1 and 2 are at the indices 0 and 1. The sentry
  expects `setup.models.1` before `setup.models.2` and no
  `setup.models.0`. The obstacle id is 4 and the change id is 5.
- Injection 2 renames the record id instead of a deletion of the line.
  The effect on the record is the same.
- A click anywhere on an obstacle or stock change row (not the toggle,
  not the "…") now selects the obstacle or opens the change editor. Before,
  only the name label did that. The row is one click target (design §2.1).
- The summary line indents to the name start, not to `SPACE_5`.
- The stock change editor title is a `SectionHeader`, not a muted strong
  label (a visible style change).
- New hover texts: the model toggle "On: this setup reads this model. Off:
  it does not."; the outline toggle "On: the closed outlines of this model
  are in the set.".
- The brief asked for one advisor call; this session has no advisor tool.

## Breaks

- `draw_outline_pick` takes a new `salt: &str` (second parameter).
- `fn list_row` in `setup_panel.rs` is gone (private).

## Open points

- The lead takes the captures (setup page at 240 and 340, the rail).
- `ui/properties/CLAUDE.md` is unchanged (3,979 bytes); the p6 sentry is
  not on a sentry list.

## `--lib` and clippy

- `test -p rs_cam_viz -q --lib -- --test-threads 2`: `test result: ok. 765
  passed; 0 failed; 2 ignored; 0 measured; 0 filtered out`.
- `clippy -q -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`:
  the first run refused three `expect()` calls in the p6 sentry. The fix
  adds `clippy::expect_used` to the module `#![expect]`. The second run:
  exit 0, no warning. The p6 sentry after the fix: `ok. 1 passed`.
- `rustfmt --edition 2024 --check`: ok on each changed `.rs` file.

## Lead closure (2026-12-17)

- Reviewed by path: `item_row.rs` (`show`, the toggle record, the name
  width), `obstacles.rs` (the toggle sends `SetObstacleEnabled` only on
  its own click; the row click selects), `setup.rs` (the model list logic
  is the same; the id is the model id).
- Lead gates: 122 viz test files green (the source-scan files, f140, the
  new p6 test, dc4, e6, vpdock, up3); viz `--lib` 765 passed;
  `rs_cam_mcp` 43 passed; clippy clean; release build.
- Captures (release build, dome fixture, 1400 x 700):
  `s5_p6a_setup_lists.png` (the model row and the obstacle row as kit
  rows; the summary "box · clearance 3.0 mm" under the name) and
  `s5_p6a_obstacle_editor.png` (the editor, opened by a click on the
  summary line; the button row Apply, Cancel, Delete). Cancel closed the
  editor and the project took no edit (`load_project` was not refused).
- Seen in the capture: the "…" button of a row with a summary sits at the
  middle of the two lines, not on the name line. Accepted.
- The fixture has no stock change, so no capture shows that list or its
  editor; the harness test `the_setup_lists_are_kit_rows_p6` holds it.
