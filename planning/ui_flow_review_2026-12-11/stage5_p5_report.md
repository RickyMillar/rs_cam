# Stage 5 P5 report: `PanelTitle`, M13, w6 join (Setup side)

Base: `8fde1df89` (no code change after `9f57a2963`). No commit.

## Result in one line

`PanelTitle` replaces all 8 headings. M13 is done. `setup.rs`, `stock.rs`,
`post.rs` and `pins/` join w6. **`obstacles.rs` does NOT join w6: stop rule
"a conversion needs a new kit component" (see Stop).**

## Raw-call count before the work (w6 patterns, code only)

setup 4, stock 3, post 2, obstacles 5 (+1 heading), pins/* 0. Total 14
(the design said about 14). Each file also had one `ui.heading(`.

## Changes per file

- `components/panel_title.rs` (new): `PanelTitle::new(text).show(ui)`.
  One `egui::Label` in `RichText::heading()` (the `TextStyle::Heading`
  rung, `tokens.rs` "Panel title") in `TEXT_STRONG`, `.truncate()`, then
  `ui.separator()`. egui shows the whole text in the hover when the text
  truncates. Two unit tests: `a_panel_title_paints_its_text_p5`,
  `a_long_panel_title_stays_inside_the_width_p5` (240 pt column: one row,
  elided, painted end and response end inside 240 pt).
- `components/mod.rs`: `pub mod panel_title; pub use panel_title::PanelTitle;`.
- `components/CLAUDE.md`: one line for `PanelTitle`. Two phrases became
  shorter to stay under the cap ("Stage 2 P3 deletes them" removed from the
  COMPAT line; "History and reasons" -> "History"). 3996 bytes.
- `properties/setup.rs`, `stock.rs`, `post.rs`, `machine_panel.rs`,
  `tool.rs`, `model_sim_panels.rs` (2), `obstacles.rs`: the heading and
  its separator become one `PanelTitle` call.
  - `tool.rs`: the kind line (`tool.label()`) was between the heading and
    the separator. It is now under the separator. The raw `ui.label` stays
    (P6).
- `tests/the_inspector_draws_only_kit_rows_w6.rs`: `RAW` gains
  `"ui.heading("`. `FILES` gains `setup.rs` (`fn draw(`), `stock.rs`
  (`fn draw_hierarchical_material_picker`), `post.rs` (`fn draw(`).
  `FOLDERS` gains `pins` with anchors `pins/mod.rs` `fn keyed_pin_plan`,
  `drills.rs` `fn drill_rows`, `edit.rs` `fn move_along_axis`,
  `flip_view.rs` `fn cycle_progress`, `plan_view.rs` `fn scanline_spans`,
  `status.rs` `fn chip_words`. The module doc names the joined files.
  `RAW_ALLOWED` stays empty.
- `tests/setup_deletion_routes_wp28.rs:66`: anchor
  `ui.heading("Setup Properties")` -> `PanelTitle::new("Setup")`.
- `tests/the_machine_panel_names_the_rigidity_class_p11c.rs:83`:
  `t.contains("Machine Setup")` -> `t == "Machine"`.

Gate `rg -n "ui\.heading\(" crates/rs_cam_viz/src/ui/properties`: empty.

## Raw calls converted

| File | Old call | Kit call |
|---|---|---|
| setup.rs | `ui.label(RichText "{n} alignment pin(s) on stock" .small() OK)` | `OneLine::new(..).color(tokens::OK)` (tone kept) |
| setup.rs | `ui.label(RichText "No models loaded" italics TEXT_MUTED)` | `OneLine::new("No models loaded")` (muted; no italics) |
| setup.rs | `ui.label(RichText "All models (unconstrained)" INFO)` | `OneLine::new("All models").detail("Unconstrained: ...")` (TEXT_MUTED) |
| setup.rs | `ui.checkbox(&mut checked, model_name)` | `PropRow::new(model_name).checkbox(ui, &mut checked, "")` under `Scope::child("models")` |
| stock.rs | `ui.label("Dimensions")` | `SectionHeader::new("Dimensions")` |
| stock.rs | `ui.label("Stock corner")` | `SectionHeader::new("Stock corner")` |
| stock.rs | `ui.checkbox(auto_from_model, "Auto from model").on_hover_text(..)` | `PropRow::new("Auto from model").hover(..).checkbox(ui, .., "")` |
| post.rs | `ui.label(RichText "Effective: x mm" TEXT_DIM)` | `OneLine::new(..).color(theme::TEXT_DIM)` |
| post.rs | `ui.checkbox(high_feedrate_mode, "Safe Rapids (G0 → G1 at feed speed)")` | `PropRow::new("Safe Rapids").hover("G0 → G1 at feed speed. Replace rapids ...").checkbox(ui, .., "")` |
| obstacles.rs | `ui.label(RichText "Setup frame, fixed to the table. Stock: Z ..." muted).on_hover_text(FRAME_HOVER)` | `OneLine::new(..).detail(FRAME_HOVER)` |

No warning, refusal or limit text is dropped. The "Safe Z raised" warning
and the CAUTION pin line were already kit calls and do not change.
A model name that ends in ':' loses the colon in its row label
(`PropRow::new` refuses a colon label in a debug build).

## M13 at HEAD

Not done at HEAD; both parts done now.
- (a) The XY drop-down has no row label. It takes the full width
  (`DropDown::new("xy_datum", ..).label("XY datum").automation("xy_method")`).
  The closed text of a corner probe is `corner.label()` (ruling L7), for
  example "Front-Left". The open list keeps "Corner Probe (...)".
- (b) "All models" in `TEXT_MUTED`; "Unconstrained" is in the hover.

## Gates

- `--test the_inspector_draws_only_kit_rows_w6`: `test result: ok. 3 passed; 0 failed`
- `--test the_inspector_text_is_bounded_ic1`: `test result: ok. 8 passed; 0 failed` (93.66 s)
- `--test component_contracts_up2`: `ok. 27 passed; 0 failed`
- `--test panels_read_the_token_module_up1`: `ok. 10 passed; 0 failed`
- `--test ui_string_hygiene`: `ok. 2 passed; 0 failed`
- `--test the_inspector_bad_states_w0`: `ok. 7 passed; 0 failed` (184.20 s)
- `--test command_surface_completeness`: `ok. 17 passed; 0 failed`
- `--test mcp_wire_surface_pin`: `ok. 2 passed; 0 failed`
- `--test panel_drafts_leave_egui_memory_ui09`: `ok. 3 passed; 0 failed`
- `--test pin_section_fixes_in_place_r2`: `ok. 4 passed; 0 failed`
- `--test setup_deletion_routes_wp28`: `ok. 3 passed; 0 failed`
- `--test the_machine_panel_names_the_rigidity_class_p11c`: `ok. 2 passed; 0 failed`
- `--test the_setup_rail_is_one_weight_dc4`: `ok. 6 passed; 0 failed`
- `--test the_viewport_dock_reaches_every_option_g_vpdock`: `ok. 12 passed; 0 failed`
- `--test stock_panel_edit_clears_auto_from_model_r12`: `ok. 6 passed; 0 failed`
- `--test keyed_pin_panel_reads_the_real_strips_g_pinpanel`: `ok. 4 passed; 0 failed`
- `--test pin_editor_and_viewport_p7`: `ok. 5 passed; 0 failed`
- `--lib -- --test-threads 2`: `test result: ok. 759 passed; 0 failed; 2 ignored` (99.29 s, no hang)
- `--lib -- panel_title` (after the clippy fix): `ok. 2 passed; 0 failed`
- `clippy -q -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: clean
  (the first run found `expect_used` in the new test; fixed with
  `assert!` + `let .. else`).

## Injections

1. `ui.heading("Stock Setup");` put back in `stock.rs`, and
   `ui.label("x");` in `post.rs` (one run): w6 red,
   `test result: FAILED. 2 passed; 1 failed` with
   `stock.rs: \`ui.heading(\` 1 times; ...` and
   `post.rs: \`ui.label(\` 1 times; ...`. Restored with `command cp -f`.
2. `.truncate()` removed from `PanelTitle`: red,
   `a_long_panel_title_stays_inside_the_width_p5` panicked
   "the long title takes one line, left: 3". Restored.

## IC1 measures (cap = measure, no cap moved)

Stock 16 (cap 16), Setup 17 (17), Post 6 (6), Tool 17 (17), Machine 17
(17), Model 2D 4 (4), Model 3D 11 (11). The heading line becomes the title
line; the removed "XY Method" label shares the row with its box, so no
count moves.

## Breaks

- Title texts: "Setup Properties" -> "Setup", "Stock Setup" -> "Stock",
  "Machine Setup" -> "Machine", "Post Processor" -> "Post processor".
  Tool, model, "Simulation", "New obstacle"/"Obstacle" stay.
- New automation id `<scope>.title` per panel (`setup`, `stock`,
  `machine`, `post`, `tool`, `model`, `simulation`, and the obstacle
  editor scope). Kind `row` (see Deviations).
- New ids: `setup.models.<slug of model name>` (field, one per model);
  `stock.auto_from_model` (field); `post.safe_rapids` (field). A raw
  `ui.checkbox` recorded nothing before.
- `setup.xy_method` keeps its id (set with `.automation`). Its record label
  is now "XY datum" (not painted).
- Visible: "Safe Rapids (G0 → G1 at feed speed)" -> row "Safe Rapids"; the
  "G0 → G1" text is in the hover. "Dimensions" and "Stock corner" are now
  section headers with a rule. The model boxes now sit in the control
  column with the name in the label column (a long name truncates).

## Deviations

- `WidgetKind::Label` does not exist on the wire (`automation.rs:23-48`).
  I did not add a wire kind. `PanelTitle` records with
  `automation::record_in(.., "title", WidgetKind::Row, ..)`, the nearest
  existing kind. The lead can change it to no record.
- `obstacles.rs` is not in w6 `FILES` (Stop below).
- The obstacle editor title now has the separator inside `PanelTitle`
  (same as before in effect).

## Stop: `obstacles.rs` (stop rule "new kit component")

Three raw calls in `obstacles.rs` have no kit door:
- `draw_obstacle_row` (line ~265): `ui.horizontal` with a checkbox (the
  enabled toggle), a `selectable_label` (select) and a `RowMenu` attach.
  `list_row` has no toggle and no click on its text.
- line ~299: `ui.horizontal` + `ui.label` for the indented row summary
  (could become `OneLine`, but the row above it needs the new part first).
- line ~422: `ui.horizontal` for the Apply / Cancel / Delete buttons. The
  kit has no button row.
The file holds 4 raw calls after this part (3 `ui.horizontal(`, 1
`ui.label(`). Option: a kit list row with a leading toggle and a select
click, and a kit button row; then join `obstacles.rs` in P5b or P6.

## Text left alone

- `crates/rs_cam_viz/src/ui/setup_panel.rs:169`: doc comment "the Machine
  Setup panel" (a comment, not my file).
- `research/feeds_and_speeds_integration_plan.md` ("Machine Setup &
  Profiles", "Machine Setup wizard") and `research/08_ux_terminology.md`
  ("Post Processor" as the term): research text, not a panel title.
- Planning files under `planning/` that cite the old titles: history.

## Open points

- The lead takes the captures (Stock, Setup panels).
- The `title` record kind (`row`) waits for a lead ruling.
- Obstacles join waits for the two kit parts above.

## Lead closure (2026-12-16)

- Reviewed by path. Three lead edits (rulings L16 to L18 in
  `STAGE5_DESIGN.md`):
  - L16: `PanelTitle` records no automation widget (the agent recorded the
    kind `row`). No id `title` exists.
  - L17: the lead gate found `the_help_key_is_the_param_name_ui04` red on
    the model rows of `setup.rs` (`trim_end_matches(':')`, an id keyed on
    the model name). The model rows are a raw checkbox again; `setup.rs`
    leaves the w6 `FILES` until P6 has a kit list row with a toggle. No id
    `setup.models.*` exists.
  - L18: the XY datum row keeps its label "XY Method"; the closed text is
    the corner name.
- Lead gates: 119 of 120 viz test files green on the agent tree (the one
  red file is L17); after the edits ui04, w6, IC1 (8 passed, no cap
  moved), wp28, dc4, string hygiene, up1 and up2 green; viz `--lib` 759
  passed; `rs_cam_mcp` 43 passed; clippy clean; release build.
- Captures (release build, dome fixture, 1400 x 700):
  `s5_p5_setup_title_m13.png` (title "Setup", "XY Method: Front-Left",
  "All models" muted), `s5_p5_stock_title.png` (title "Stock", section
  headers "Dimensions" and "Stock corner", "Auto from model" as a row),
  `s5_p5_machine_title.png` (title "Machine"). No MCP route selects the
  Post panel; the harness tests hold it.
- For P6: `setup.rs`, `obstacles.rs`, `machine_panel.rs`, `tool.rs`,
  `stock_changes.rs`, `head.rs`, `model_sim_panels.rs` join w6. Two kit
  parts are needed: a list row with a toggle, and a button row.
