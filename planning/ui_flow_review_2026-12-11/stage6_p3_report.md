# Stage 6 P3 report: the inspector map rows and the two header eyes

Date: 2026-12-15. Implementer: `rs-cam-implementer`. Nothing is committed.
Design: `STAGE6_DESIGN.md` (§2.2, §2.3, the P3 row, §E5). No advisor tool
exists in this session, so the agent did not call one.

## What P3 builds

One kit `PropRow` for each map. The label is the map name. The value is
the reading, or the state word when no reading exists. The ONE action
shows or hides the map, or starts its compute. A reason is a hover. Every
click goes through the overlay registry (`set_overlay`,
`panel::request_compute`, `panel::run_recovery`). No new flag.

The shared code is `src/ui/properties/map_row.rs`: `MapView` (one row,
its `RowState` and its click), `draw_map_row`, and `ToolpathMaps` (the
three maps of the toolpath page). The host reads the views before the
draw and applies the clicks after the draw.

| Row | Where | Op kinds | Value | Action |
|---|---|---|---|---|
| Reach | Geometry tab, the existing row | ops with `supports_reach_map()` | the reach reading (unchanged) | Show on model / Hide |
| Rest | Passes tab, above the rest disclosure | every op (registry row `rest_heatmap`) | "deeper than X.XX mm" (`rest_grid.threshold`), else the state word | "Compute rest…" (opens the confirm) / Show on model / Hide |
| Regions | Passes tab, after the editor and diagram | 3D Rough with `RegionOrdering::ByArea` only | `regions_phrase(n)`, else the state word | "Generate" / Show on model / Hide |
| Tiers | Multi-tool planner, under the TERRITORY heading | the planner preview | "N tiers" | Show on model / Hide |
| Pin ghost | Stock page, in the Alignment pins block | a stock with two or more pins | the state word | Show on model / Hide |

State words (`MapView::state_text`): "off", "shown", "shown, stale",
"no map", `COMPUTING_WORD`, "not drawn", `FAILED_WORD`. A stale or a
failed map takes the Caution role. A failed map offers "Retry"; a
computing or blocked map offers no action.

The two header eyes:

- `obstacles.eye` on the Obstacles header of the setup page. It reads the
  `obstacles` row and pushes `ViewAction::ToggleOverlay("obstacles")`.
- `pins.eye` on the "Alignment pins" header of the stock page. It reads
  the `alignment_pins` row and pushes `ToggleOverlay("alignment_pins")`.
- Each eye paints Shown, Hidden, or the dim face when the row is on but
  its precondition does not hold.

`SectionHeader` gets `show_with(ui, trailing)`: a closure draws at the
right end of the header. `show(ui)` keeps its old layout.

## Ids

`<scope>.<row id>.show_on_model` for each action:
`geometry.reach_map.show_on_model`, `passes.rest_heatmap.show_on_model`,
`passes.area_regions.show_on_model`, `planner.tier_map.show_on_model`,
`stock.pins.pin_ghost.show_on_model`. The `PropRow` field ids are
`geometry.reach`, `passes.rest`, `passes.regions`, `planner.tier_map`,
`stock.pins.pin_ghost`. The eyes: `obstacles.eye`, `pins.eye`.

## Visible changes

| Before | After |
|---|---|
| Reach row action "Show"/"Hide" through `ReachView` | "Show on model"/"Hide" through `MapView` |
| No Rest row; the heatmap only in the overlay dock | Rest row on the Passes tab |
| No Regions row in the inspector | Regions row for a ByArea 3D Rough |
| No Tiers row in the planner | Tiers row under TERRITORY |
| "Alignment pins" bold label, no eye | `SectionHeader` with the eye, plus the Pin ghost row |
| Obstacles header, no eye | the header with the eye |

## Injection

Drop the `RegionOrdering::ByArea` guard in `draw_area_regions_row`.
`the_regions_row_shows_only_for_by_area_e6` goes red: "a Global 3D Rough
cannot make the region map, but its Passes tab draws the Regions row".
Restore with `command cp -f` from the scratchpad copy; `git diff` shows
the guard back (three `RegionOrdering::ByArea` hits). Green again.

## Moved pins and texts

- `pin_section_fixes_in_place_r2.rs::the_pin_block_is_one_line_and_one_button`:
  - two pins: old `["Alignment pins", status, warning, "Edit pins…"]`;
    new adds `EYE_SHOWN` after the title and `"Pin ghost", "shown", "Hide"`
    before the button. Why: the header eye and the ghost row.
  - no pins: old `["Alignment pins", "No pins", "Set up pins…"]`; new adds
    `EYE_SHOWN` (the dim face) after the title.
- `REACH_ROW_HOVER` names "Show on model".
- The state word "not computed" became "no map" (see Deviations).

## Widenings and mechanical edits (no ruling needed)

- `operations/mod.rs`: `draw_area_regions_row` in the `surface_3d` re-export.
- `toolpath_panel.rs`: `ReachView` goes; the panel takes `&mut ToolpathMaps`.
- `properties/tests.rs`: 3 `draw_toolpath_panel` calls take
  `ToolpathMaps::default()`; 5 `draw_geometry_tab` calls take `None`;
  2 `draw_passes_tab` calls take `ToolpathMaps::default()`.
- `stock.rs`: `draw` takes `pin_view: &mut PinView` and passes it through.
- `properties/mod.rs`: `draw_stock_selection` takes `events`.
- `pin_section_fixes_in_place_r2.rs`: the `pins::draw` call takes
  `&mut PinView::default()`.
- `the_inspector_text_is_bounded_ic1.rs`: the four caps (see Gates).

## Breaks

- `toolpath_panel::ReachView` and `geometry::ReachView` are gone.
- `pins::draw(ui, &PinSummary)` is now `pins::draw(ui, &PinSummary, &mut PinView)`.
- `stock::draw` takes one more argument.
- `draw_geometry_tab` takes `Option<&mut MapView>`; `draw_passes_tab`
  takes `&mut ToolpathMaps`.

## Deviations

1. The state word for a map with no compute is "no map", not "not
   computed". The long word truncated beside "Compute rest…" at 340 pt
   (`no_field_text_truncates_at_340_w3g`, 17 Pocket and 3D cases).
2. The Tiers row shows only when the planner preview is Ready. The
   map does not exist before that.
3. The Pin ghost row shows only with two or more pins (one pin cannot
   key or fail to key).
4. The Rest row shows for every op kind: the registry row
   `rest_heatmap` has no op-kind gate, and any op can attach a rest grid.

## Lead rulings applied

1 (`toolpath_panel.rs` is mine, no `Cell` flag), 2 (`tests.rs` rename),
3 (ONE row per map, labels and actions), 4 (`draw_area_regions_row` in
`surface_3d.rs`, called after `draw_editor_and_diagram`), 5 (ids),
6 (the pin signature and the header), 7 (the re-export).

## Gates

STOP RULE HIT. One gate is red; the tree stays as it is.

- `the_inspector_text_is_bounded_ic1`: `test result: FAILED. 6 passed; 1 failed`.
  The only failure: "Pocket / Passes @240: "no map" paints 11.0 points
  past its clip rectangle" (also 3D Rough and 3D Finish @240). In the
  240-point rail the Rest row has no room for "no map" beside "Compute
  rest…". The line caps pass after the cap moves below.
- First red and the one fix: `the_inspector_bad_states_w0`
  `no_field_text_truncates_at_340_w3g` failed with "not computed"
  truncated to "not comp…" at 340 pt (17 cases). The fix: the word
  "no map". After the fix: `test result: ok. 3 passed` (340 pt is clean).
- ic1 caps moved (the brief permits it; dated comments in the test):
  Pocket Passes 43 -> 44, 3D Rough Passes 39 -> 40, 3D Finish Passes
  31 -> 32, `the_face_line_is_bounded_ic1` 39 -> 40. The row that adds
  the line: the "Rest" map row.
- Green, `--test` each (`test result: ok`):
  `a_map_row_sits_beside_its_setting_e6` 4, `every_object_has_one_eye_e6`
  5, `reach_overlay_p5`, `area_regions_overlay_by_area` 4,
  `component_contracts_up2` 27, `inspector_header_wraps_g_reachwrap` 5,
  `pin_section_fixes_in_place_r2` 4, `the_inspector_bad_states_w0` 3,
  `the_inspector_draws_only_kit_rows_w6` (no `RAW_ALLOWED` growth),
  `ui_string_hygiene`, and the touched set: `apply_contract_a3`,
  `connector_reads_edge_state_g_connector`, `freshness_surfaces_g_freshrender`,
  `inspector_width_is_tab_independent_up4`, `loose_executor_is_not_named_in_viz_wp12`,
  `operations_registry_ui05`, `overlays_registry`, `panel_drafts_leave_egui_memory_ui09`,
  `panels_read_the_token_module_up1`, `rail_row_menus_stage2`,
  `the_geometry_rows_fit_the_inspector_f22`, `the_gui_can_set_a_feed_g_fscontrol`,
  `the_inspector_nests_once_dc5`, `the_issue_stack_is_capped_w6`,
  `the_recommendation_explains_each_row_g_whyrow`, `the_template_has_one_door_s7_8`,
  `the_toolpath_card_is_five_elements_dc1`, `viewport_draws_selected_only_wp27`,
  `workspace_menu_complete_g_wsmenu`, `a_gesture_gives_events_not_writes_v9`,
  `pin_editor_and_viewport_p7`, `the_obstacle_form_adds_on_apply_only_m10`
  (28 binaries ok in the last run, 1 failed).
- NOT RUN (stop rule): `cargo test -p rs_cam_viz --lib` (this holds the
  `properties/tests.rs` and `multitool_planner.rs` inline tests) and
  `clippy -p rs_cam_viz --all-targets`. `cargo check -p rs_cam_viz --tests`
  was clean before the last edits.
- `rustfmt --edition 2024 --check`: clean on every changed file.
- Logs: `/tmp/claude-1001/s/100122345410/scratchpad/g2.log`, `g3.log`,
  `g4.log`, `inj.log`.

## Open points

- The overlay dock still carries the same rows (P6 removes them).
- The @240 clip of the Rest row needs a lead decision. Options: a shorter
  compute label (for example "Compute…"), an empty value while the row
  offers its compute action, or a value column rule in `PropRow` for the
  rail width.
- The `--lib` tests and clippy are still to run.
- The Tiers row has no test of its own (the planner preview needs a
  Ready state).

## Lead closure (2026-12-16)

- The @240 clip is a kit fault, not a word fault: in the 240-point rail a
  row with an action left 6 points for its value. `PropRow` `layout` has a
  new rule: a row with an action that is not numeric keeps a well of
  `INSPECTOR_COMBO_WIDTH`; the label column gives up the width its text
  does not use. At 340 points nothing moves. Lib test
  `a_row_with_an_action_keeps_its_well_in_the_narrow_rail_e6` (injection:
  the rule off gives a well of 8.4 points, red).
- The Rest compute action reads "Compute…" (the label "Rest" names the map).
- Two `indexing_slicing` lint errors in the new tests are fixed.
- Gates after these edits: 93 test files green (the P3 list and every
  source-scan file), viz `--lib` 747 passed, clippy clean.
