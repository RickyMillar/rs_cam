# Stage 5 P3 report (F09): the charts are one drawer

Implementer report, 2026-12-16. Base: `742ab98ff`. The design is
`STAGE5_DESIGN.md` section 2.3, the P3 block of section 3, rows 4.1-4.5 and
section 5. The lead rulings L2 (the drawer is open by default) and L12 (the
`Feeds` tab alias goes) apply. Nothing is committed.

## What the change does

On the Passes tab the daily fields come first. The SAFE CUT envelope plot and
the feed x rpm nomogram are in ONE drawer "Charts" after the feeds card. The
drawer is open by default. A closed drawer paints the envelope caution under
its header, so the caution never hides.

### Changes per file

- `crates/rs_cam_viz/src/state/panels.rs`: the new field
  `PanelDrafts::passes_charts_open: bool`. `PanelDrafts` now has a manual
  `Default` that sets it to `true` (L2). The derive of `Default` is gone.
  The only constructor is `state/mod.rs` `PanelDrafts::default()`.
- `crates/rs_cam_viz/src/ui/feeds/envelope.rs`: the private `note_text`
  gives the caution text, and the header and the new `pub fn draw_notes`
  both use it. The new `pub fn header_notes(env)` returns the notes that the
  header shows (none when the shape has no title), so the closed drawer shows
  the same caution as the open header.
- `crates/rs_cam_viz/src/ui/properties/toolpath_panel/tabs/passes.rs`: the
  new order. The old chart block at the top of the tab is deleted. A
  `Details::new("passes_charts").label("Charts").show_held(..)` follows
  `draw_feeds_recommendation`. The drawer holds `draw_envelope`, then
  `draw_feeds_chart` with the same candidate link as before. When the body
  does not draw (`body_returned.is_none()`), the tab calls `draw_notes` under
  the header. The module doc states the new order. New parameter
  `charts_open: &mut bool`.
- `crates/rs_cam_viz/src/ui/properties/toolpath_panel.rs`,
  `crates/rs_cam_viz/src/ui/properties/mod.rs`: these files thread
  `passes_charts_open` from `state.panels` and write it back, the same way
  as `card_limits_open`.
- `crates/rs_cam_viz/src/ui/properties/tests.rs`: the five calls of
  `draw_passes_tab` / `draw_toolpath_panel` get the new argument (`true`).
- `crates/rs_cam_mcp/src/server.rs` (hand edit; the two rustfmt diffs that
  were there before stay): `PropertiesTabParam::Feeds` is deleted (L12).
  `SetUiViewParam::passes_charts: Option<DrawerParam>` is new. The features
  list has the new token `passes_charts_view`. The test
  `set_ui_view_param_deserializes` refuses `properties_tab: "feeds"`. The new
  test `passes_charts_view` covers absent, `open`, `closed`, and `true`
  (refused).
- `crates/rs_cam_viz/src/ui_command.rs`, `crates/rs_cam_viz/src/app/mcp.rs`,
  `crates/rs_cam_viz/src/mcp_server.rs`: these files thread `passes_charts`.
  The tool description names the drawer and has no `'feeds'` tab.
- `crates/rs_cam_viz/src/app/mcp/view.rs`: the `Feeds` arm is deleted. The
  new free functions `drawer_open`, `apply_passes_drawers` and
  `passes_drawers_echo` write and echo `card_limits` and `passes_charts`.
  The reply echoes `"passes_charts": bool`. The new lib test is
  `set_ui_view_echoes_passes_charts_f09`.
- `crates/rs_cam_viz/tests/snapshots/mcp_wire_surface.json`: the file is
  written again through `mcp_wire_surface_pin` (`RS_CAM_UPDATE_WIRE_SNAPSHOT=1`).
  The diff adds `passes_charts` and removes `"feeds"` from `properties_tab`.
- `crates/rs_cam_viz/src/ui/feeds/CLAUDE.md`: line 7 "the nomogram, inline on
  Passes" is now "the nomogram, in the Passes "Charts" drawer" (3,992 bytes).
- New sentry `crates/rs_cam_viz/tests/the_charts_are_one_drawer_f09.rs`.
- Test reads moved: `the_inspector_text_is_bounded_ic1.rs`,
  `the_corridor_bounds_the_band_g_corridor.rs`,
  `every_limit_is_drawn_and_named_p5d.rs` (see "Moved pins").

## The new draw order (measured, 340 points, the F09 fixture)

The fixture is the roughing Pocket of `the_card_states_the_width_assumptions_p13c`
(6 mm end mill, generic softwood). Its envelope has the note
"Assumes chips clear, no wear model".

| Text | y open | y closed |
|---|---|---|
| Stepover | 235.0 | 235.0 |
| Feed | 465.0 | 465.0 |
| Vendor data… (end of the card) | 653.0 | — |
| Charts (drawer header) | 688.5 | 688.5 |
| SAFE CUT | 722.5 | does not paint |
| ⚠ Assumes chips clear, no wear model | 746.0 | first line under the header |
| FEED (mm/min) (nomogram) | 1049.2 | does not paint |

## The live link (step 4)

`draw_envelope` writes `candidates`, then `candidate_speeds` gives the
nomogram its candidate, in the same frame and in the same order as before.
The card (`draw_feeds_recommendation`) reads no candidate. Thus the move of
the card above the charts changes no frame order that the card reads. When
the drawer is closed, the nomogram does not draw and no candidate is read.
The candidate stays in `state.panels.envelope_candidates` until the drawer
opens again.

## Injections

Each injection was restored with `command cp -f` from a copy in the
scratchpad.

1. Skip `draw_notes` when closed (`&& false`): red.
   `the_closed_drawer_paints_the_caution_and_no_chart_f09` panicked at line
   304: "the closed drawer paints the caution once". `test result: FAILED. 2 passed; 1 failed`.
2. Draw the envelope before `draw_start_from`: red.
   `the_closed_drawer_paints_the_caution_and_no_chart_f09`: "the closed
   drawer paints no chart, but `SAFE CUT` paints";
   `the_open_drawer_holds_both_charts_below_the_card_f09`: "`SAFE CUT`
   paints 2 times, not once". `test result: FAILED. 1 passed; 2 failed`.
3. The caution in both places when open (`|| true`): red.
   `the_open_drawer_holds_both_charts_below_the_card_f09` panicked at line
   268: "the open drawer paints the caution once". `test result: FAILED. 2 passed; 1 failed`.
4. Drop the `passes_charts` echo key (`view.rs`, key renamed): red.
   `set_ui_view_echoes_passes_charts_f09` panicked at `view.rs:1092`,
   `left: None`. `test result: FAILED. 0 passed; 1 failed`.

## Moved pins and reads

- IC1 `the_inspector_text_is_bounded_ic1`, open drawer (the drawer header
  adds one line, measured): Pocket Passes 44 -> 45, 3D Rough Passes
  40 -> 41, 3D Finish Passes 32 -> 33.
- IC1 `the_face_line_is_bounded_ic1` at 340: 40 -> 41 (measured 41).
- IC1 new case `the_closed_charts_drawer_is_bounded_ic1` (measured, no
  margin): Pocket 26, 3D Rough 22, 3D Finish 21.
- `the_corridor_bounds_the_band_g_corridor`: `SCREEN` 1400 x 1000 ->
  1400 x 6000. The nomogram now paints below y 1000, outside the scroll
  viewport, and the test saw no line. No rule changed.
- `every_limit_is_drawn_and_named_p5d` `bands`: the nomogram title was the
  topmost "RPM". The "RPM" unit of the Spindle row now paints above the
  charts. The read is now the first "RPM" under the envelope width title,
  and the first `WIDTH_TITLE` under the SAFE CUT header. No rule changed.

## Gate results

`scripts/cargo_lane.sh test -p rs_cam_viz -q --test <name> -j 4 -- --test-threads 2`:

```
the_charts_are_one_drawer_f09 test result: ok. 3 passed; 0 failed
the_card_states_the_width_assumptions_p13c test result: ok. 1 passed; 0 failed
a_suggest_button_states_its_value_m14 test result: ok. 1 passed; 0 failed
the_nomogram_readout_abstains_g_hoverbound test result: ok. 5 passed; 0 failed
the_corridor_bounds_the_band_g_corridor test result: ok. 4 passed; 0 failed (after the SCREEN read)
the_feeds_lock_holds_one_field_w3k test result: ok. 1 passed; 0 failed
inspector_width_is_tab_independent_up4 test result: ok. 7 passed; 0 failed
the_inspector_text_is_bounded_ic1 test result: ok. 8 passed; 0 failed
the_inspector_draws_only_kit_rows_w6 test result: ok. 3 passed; 0 failed
the_inspector_bad_states_w0 test result: ok. 6 passed; 0 failed
mcp_wire_surface_pin test result: ok. 2 passed; 0 failed
command_surface_completeness test result: ok. 17 passed; 0 failed
the_feeds_modal_holds_one_scope_dc5a test result: ok. 8 passed; 0 failed
the_inspector_nests_once_dc5 test result: ok. 5 passed; 0 failed
the_card_shows_one_planned_row_and_a_drawer_p29_10 test result: ok. 1 passed; 0 failed
the_chart_kit_draws_the_envelope_p17 test result: ok. 3 passed; 0 failed
a_map_row_sits_beside_its_setting_e6 test result: ok. 4 passed; 0 failed
ui_string_hygiene test result: ok. 2 passed; 0 failed
component_contracts_up2 test result: ok. 27 passed; 0 failed
a_one_axis_op_draws_a_bar_k2b test result: ok. 1 passed; 0 failed
every_limit_is_drawn_and_named_p5d test result: ok. 4 passed; 0 failed (after the bands read)
p17_visual_snapshots test result: ok. 0 passed; 0 failed; 3 ignored
the_envelope_plot_marks_the_operator_and_the_proposal_k2b test result: ok. 1 passed; 0 failed
the_envelope_plot_shows_only_what_limits_the_cut_p5c test result: ok. 6 passed; 0 failed
```

The brief's grep also finds `app/mcp/generation.rs`, `simulation.rs` and
`tests.rs`. Their hits are the reply key `"feeds"`, not the tab. They run in
the `--lib` gate.

Crate gates:

```
rs_cam_viz --lib (-- --test-threads 2), run 1: hung at 737/757 on
  controller::tests::test_artifacts_stay_in_temp_g_testcache::a_test_built_controller_resolves_its_artifact_dir_under_temp_g_testcache
  (over 18 min, CPU falling). I stopped my own test process by pid.
rs_cam_viz --lib, run 2 (the one rerun): test result: ok. 755 passed; 0 failed; 2 ignored; finished in 114.79s
rs_cam_mcp: test result: ok. 43 passed; 0 failed
clippy -p rs_cam_viz -p rs_cam_mcp -p rs_cam_mcp_proxy --all-targets -- -D warnings: clean
  (first run: one `clippy::panic` in the new sentry; the file's `expect` list now names it)
```

The hang of run 1 is in the controller artifact folder test, not the known
flake `with_no_settings_the_budget_is_half_of_the_system_memory`. My change
does not touch that code. Run 2 passed it.

`rustfmt --edition 2024 --check` is clean on each changed `.rs` file except
`crates/rs_cam_mcp/src/server.rs`, which keeps its two rustfmt diffs from
before (lines 15 and 5616, not mine). No rustfmt cascade.

## Breaks

- `set_ui_view` takes the new optional field `passes_charts` (`open`,
  `closed`). The reply has the new key `passes_charts` (bool). The features
  list has the new token `passes_charts_view`.
- `set_ui_view` `properties_tab: "feeds"` is gone (L12). The server refuses
  it as an unknown variant. Use `"passes"`.
- The new automation id `passes.charts` (`WidgetKind::Drawer`). The chart
  ids inside it do not change.
- The Passes order: start stock, op rows, Speed rows, feeds card and its
  Limits row, the "Charts" drawer (envelope, then nomogram), Rest. The old
  chart place at the top of the tab is gone.

## Deviations from the design

- `ui/properties/tests.rs` is not in the brief's file list. The new
  parameter breaks its five calls, so it gets the new argument.
- The F09 fixture is the P13c Pocket, not a dome. The Pocket has an envelope
  note, which the caution tests need (non-vacuity).
- The closed-state caution is keyed on `body_returned.is_none()`, not on
  `*charts_open`. On the frame of a click the two can differ; the body
  result tells what painted, so the caution never paints twice.
- No advisor tool exists in this session, so no advisor call took place.
- The `Details` body is indented by `ui.spacing().indent`, so each chart is
  narrower by that indent. No chart test moved because of the indent.
- `drawer_open` in `view.rs` also serves `sim_cut_groups` (same mapping as
  before, one helper).

## Open points

- `ToolpathTab::parse` (`ui/properties/mod.rs`) still maps `"feeds"` and
  `"feeds_speeds"` to Passes. It is not on the MCP wire. Its callers are
  `controller/tests/smoke.rs` and `ui/properties/tests.rs`. The lead can
  remove the two words in a later stage.
- The lead takes the captures (open and closed drawer at 340).

## Lead closure (2026-12-16)

- Reviewed by path (the Passes order, `draw_notes`, `header_notes`, the
  `PanelDrafts` default, the MCP param and the deleted `Feeds` alias).
- Lead gates: 120 viz test files green (every source-scan file plus the
  P3 files); viz `--lib` 755 passed (no hang in this run); `rs_cam_mcp`
  43 passed; clippy on viz, mcp, mcp_proxy and cli clean; release build
  from this tree. The rebuilt GUI answers `set_ui_view` with the echo
  `"passes_charts": true`.
- CAPTURE OWED. The GUI window did not paint after the rebuild
  (`screenshot_gui REFUSED: this window is not rendering`; the session is
  not locked, so the window is hidden or occluded). The lead takes
  `s5_p3_passes_top.png` (open) and `s5_p3_charts_closed.png` when the
  window paints again. Until then the proof is the harness test
  `the_charts_are_one_drawer_f09` (y positions, both drawer states).
- The viz `--lib` hang came in the agent run on
  `a_test_built_controller_resolves_its_artifact_dir_under_temp_g_testcache`,
  not on the memory-budget test. The hang is not tied to one test.
- Open: `ToolpathTab::parse` still accepts "feeds" and "feeds_speeds";
  only tests call it.

## Captures (lead, 2026-12-16, after the operator put the window in view)

Release build of `2e37f1877`, dome fixture, toolpath 0, Passes, 1400 × 700:

- `s5_p3_passes_top.png`: the top of the tab. Stepover is at y 305 and
  Feed at y 535 (the header rows take the first 240 points).
- `s5_p3_charts_open.png`: scrolled; the feeds card, then the "Charts"
  drawer open with "SAFE CUT" and the nomogram below it.
- `s5_p3_charts_closed.png`: the drawer closed by a click on its header;
  the daily rows, the Speed rows, the card and the Rest row are on one
  screen. The dome op has no envelope caution, so none draws in either
  state; the harness test covers an op with a caution.
