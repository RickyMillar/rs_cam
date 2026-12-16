# Stage 7 part P0 report (S7-L9, S7-L10)

Date: 2026-12-17. Agent: rs-cam-implementer. No commit.

## History

1. First pass: the agent stopped before deletion. Obligation 1 found two
   behaviours with no live equivalent: the tool position readout and the
   per-operation move counter.
2. Lead ruling S7-L10: move the move counter to "Now playing"
   (`sim_diagnostics.rs` `draw_now_playing`); delete the tool position
   table; keep `current_toolpath_progress`; move the `overlays_registry`
   claim to `toolpath_panel::move_visibility_items`.
3. Second pass: this report.

## The dead claim (verified with rg)

- `app.rs:1321` dispatches `Workspace::Simulation` to
  `draw_simulation_layout` (`app.rs:818`). It draws `sim_timeline::draw`,
  `sim_op_list::draw` and `sim_diagnostics::draw`. It does not call
  `properties::draw`.
- `properties::draw` callers in `src/`: `app.rs:631`
  (`draw_setup_layout`), `app.rs:774` (`draw_toolpath_layout`),
  `app/mcp/commands/stock_changes.rs:637` (a test fixture),
  `controller/tests/mod.rs:377`, `ui/feeds/explore_tests.rs:163`. The
  others are under `tests/`. Only
  `tests/the_sim_boundary_row_is_an_item_row_p6c.rs` reached the
  Simulation branch.
- `toolpath_row_controls::{draw, WIDTH}` had one caller:
  `model_sim_panels.rs:584-585`.

## Behaviour table (`model_sim_panels.rs:528-642` at HEAD, `toolpath_row_controls.rs`)

| Dead behaviour | Live equivalent |
|---|---|
| Title "Simulation", section "Included Toolpaths" | Cosmetic. The left rail `sim_op_list` is the list. |
| Row per boundary: palette dot, name, tool name, selected fill on the current boundary | `sim_op_list.rs:~404-470`: row `rail.sim.<index>`, `draw_row_body` (swatch, `is_focused`, op label, tool label). |
| Eye, sends `UiCommand::ToggleToolpathVisibility`; hovers "Hide this toolpath in the 3D viewport. Simulation still includes it." / "Show this toolpath again in the 3D viewport." | `sim_op_list.rs:434-450`, same command, hovers "Hide/Show this toolpath in the 3D viewport.". Difference: the live eye draws only when `viewport.show_all_toolpaths` is set. Also `toolpath_panel.rs` `draw_eye`. |
| C button: direct UI write of `toolpath_move_visibility[tp].show_cutting`; disabled hover "Cutting moves is off (legend ▸ Moves). ..." | `toolpath_panel::move_visibility_items` ("Cutting moves", same disabled hover) in the `sim_op_list` row menu; sends `AppEvent::SetToolpathMoveVisibility`. The direct UI write path is gone. |
| R button: same for rapids | Same function ("Rapid moves"). |
| Per-boundary progress bar | `sim_timeline.rs:484-491`, the per-boundary fill. |
| "Jump to start": `current_move = start_move`, `playing = false` | `sim_op_list` row click and row menu send `SimJumpToOpStart`; `controller/events/simulation.rs:113-121` also sets `playing = false`. Also `sim_diagnostics` "Now playing" "Jump to start". |
| "Tool Position" X, Y, Z table | None. Deleted by ruling S7-L10. |
| "Current Operation": Operation | `sim_diagnostics` `draw_now_playing` "Operation". |
| "Current Operation": Tool | The `sim_op_list` row tool label. |
| "Current Operation": Move `<within> / <total>` | MOVED (S7-L10): `sim_diagnostics` `draw_now_playing`, row "Move", same format `"{within} / {total}"`. |

## What changed

| File | +/- | Change |
|---|---|---|
| `crates/rs_cam_viz/src/ui/sim_diagnostics.rs` | +4 -0 | "Now playing" gets the row "Move", `"{within} / {total}"` from `sim.current_toolpath_progress()`, in the boundary branch only. |
| `crates/rs_cam_viz/src/ui/properties/model_sim_panels.rs` | +2 -118 | `draw_simulation_panel` deleted; module doc now names the model panel only. No import was used only by the deleted fn. |
| `crates/rs_cam_viz/src/ui/properties/mod.rs` | +1 -7 | The import and the Simulation branch of `draw` deleted. |
| `crates/rs_cam_viz/src/ui/toolpath_row_controls.rs` | deleted (113) | |
| `crates/rs_cam_viz/src/ui/mod.rs` | -1 | `pub mod toolpath_row_controls;` deleted. |
| `crates/rs_cam_viz/tests/the_sim_boundary_row_is_an_item_row_p6c.rs` | deleted (238) | |
| `crates/rs_cam_viz/tests/now_playing_names_the_move_s7.rs` | new (142) | The S7-L10 sentry. |
| `crates/rs_cam_viz/tests/overlays_registry.rs` | +11 -2 | Claim moved (see below). |
| `crates/rs_cam_viz/tests/viewport_draws_selected_only_wp27.rs` | +2 -5 | "shared controls" entry dropped, with a comment. |
| `crates/rs_cam_viz/tests/the_inspector_draws_only_kit_rows_w6.rs` | +3 -3 | Anchor moved. |
| `crates/rs_cam_viz/tests/generate_all_skips_disabled_g_genalldisabled.rs` | +1 -1 | Doc comment. |
| `crates/rs_cam_viz/src/ui/overlays/registry.rs` | +3 -2 | Doc comment points at `toolpath_panel.rs` `move_visibility_items`. |
| `crates/rs_cam_viz/src/ui/CLAUDE.md` | +1 -1 | File list drops `toolpath_row_controls.rs`; 3972 characters (cap 4000). |

`rg -n 'draw_simulation_panel|toolpath_row_controls|inspector\.simulation' crates/`
returns nothing.

## Moved pins and texts

- `overlays_registry.rs` `the_retired_controls_have_no_second_home`:
  old `properties.contains("toolpath_row_controls::draw")`; new: the
  source of `toolpath_panel.rs` holds `fn move_visibility_items<` and
  `view.extend(move_visibility_items(` (the toolpath card menu), and
  `sim_op_list.rs` holds `toolpath_panel::move_visibility_items(` (the
  Simulation row menu). Why: the one home of the per-toolpath move filters
  is now `move_visibility_items`. The `"Cut")` assert stays.
- `viewport_draws_selected_only_wp27.rs` `ur5_has_no_isolate_routes`:
  the "shared controls" entry (`toolpath_row_controls.rs`,
  anchor `ToggleToolpathVisibility`) is dropped. The file is deleted. The
  entries "toolpath panel" (`toolpath_panel.rs`, anchor
  `ToggleToolpathVisibility`) and "simulation rows" (`sim_op_list.rs`,
  anchor `show_all_toolpaths`) stay in the table and hold the live eye
  routes; injection 3 shows the "simulation rows" entry still scans.
- `the_inspector_draws_only_kit_rows_w6.rs`: anchor of
  `model_sim_panels.rs` old `fn draw_simulation_panel`, new
  `fn draw_model_properties`.
- Text: `the_sim_boundary_row_is_an_item_row_p6c` tested the dead panel
  only; it is deleted with it.

## Deviation from the ruling

S7-L10 asks the new test to "run a small sim". The test builds
`SimulationResults` by hand with two boundaries (moves 0..10 and 10..20),
the pattern of the deleted p6c test, and sets the playhead to 16. The
"Move" row reads only the boundaries and `playback.current_move`, so a
real sim adds run time and no coverage. The test draws the real
`sim_diagnostics::draw` on the Navigate tab.

## Injections (each restored with `command cp -f` and `cmp`)

1. `sim_diagnostics.rs`: the "Move" row deleted. Red:
   `"Now playing" has no "Move" row.` (`now_playing_names_the_move_s7.rs:136`),
   `test result: FAILED. 0 passed; 1 failed`.
2. `toolpath_panel.rs`: `view.extend(move_visibility_items(` changed to
   `view.extend(self::move_visibility_items(`. Red:
   `the toolpath card menu no longer uses the one move-filter home`
   (`overlays_registry.rs:861`), `test result: FAILED. 35 passed; 1 failed`.
3. `sim_op_list.rs`: `pub fn draw_isolate_toolpath_probe() {}` added.
   Red: `UR5 retired isolate routes; simulation rows still contains
   \`isolate_toolpath\`` (`viewport_draws_selected_only_wp27.rs:358`),
   `test result: FAILED. 12 passed; 1 failed`.
4. `model_sim_panels.rs`: `ui.label("x");` added in
   `draw_model_properties`. Red: `model_sim_panels.rs: \`ui.label(\` 1
   times; draw the row with the kit ...`
   (`the_inspector_draws_only_kit_rows_w6.rs:413`),
   `test result: FAILED. 2 passed; 1 failed`.

## Gates

All through `scripts/cargo_lane.sh`, each in `timeout`.

- Sentries (`--no-fail-fast --test overlays_registry --test
  viewport_draws_selected_only_wp27 --test
  the_inspector_draws_only_kit_rows_w6 --test every_object_has_one_eye_e6
  --test now_playing_names_the_move_s7`): five binaries,
  `ok. 6 passed`, `ok. 1 passed`, `ok. 36 passed`, `ok. 3 passed`,
  `ok. 13 passed`; 0 failed. (The first run was red on my own anchor
  `fn move_visibility_items(`; the source reads
  `fn move_visibility_items<'a>(`. The fix: anchor `fn move_visibility_items<`.)
- `test -p rs_cam_viz -q --lib -- --test-threads 2`:
  `test result: ok. 769 passed; 0 failed; 2 ignored`.
- `test -p rs_cam_mcp -q`: `test result: ok. 43 passed; 0 failed`
  (and `ok. 0 passed` for the doc tests).
- Whole viz crate alone, `test -p rs_cam_viz -q --no-fail-fast -j 4 --
  --test-threads 2` (timeout 2400): exit 0, 219 `test result: ok` lines,
  no FAILED line; sum 1779 passed, 0 failed, 8 ignored.
- `clippy -p rs_cam_viz --all-targets -j 4 -- -D warnings`: exit 0. The
  only warning is the future-incompat note for the dependencies
  `nom v3.2.1` and `quick-xml v0.22.0`.
- `rustfmt --edition 2024 --check` on each changed `.rs` file: clean. No
  rustfmt cascade (`git status --short -- crates` lists only the files
  in this report).

## Breaks

- `rs_cam_viz::ui::toolpath_row_controls` (`draw`, `WIDTH`) is gone.
- The widget ids `inspector.simulation.toolpaths.<raw>` and `….eye` are
  gone. The app never drew them; only the deleted p6c test read them.
- The tool position X, Y, Z table is gone (S7-L10).

## Open points

- The live Simulation eye draws only under `show_all_toolpaths`; the dead
  one drew always. A known difference, not a gap.

## Lead closure (2026-12-17)

- Reviewed by path: the `properties::draw` branch, the "Move" row in
  `draw_now_playing`, the `overlays_registry` claim on
  `move_visibility_items`, the `wp27` entry, the w6 anchor, the prose.
- Accepted the deviation: the new test builds boundaries by hand; the row
  reads only boundaries and the playhead.
- The "Move" row on screen: `s7_p1_after_run_at_end.png` ("985 / 985").
