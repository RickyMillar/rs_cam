# GUI fix plan Stage 5 P4 (F25): the 3D Rough entry rows are on Linking

Date: 2026-12-16. Base: HEAD `2e37f1877`. The agent made no commit.

## What changed

The 3D Rough (Adaptive3d) entry rows move from the Passes tab to the
"Entry & exit" section of the Linking tab. The rows are "Entry style",
then "Ramp angle" and "Entry clearance" (Ramp), or "Helix radius", "Helix
pitch" and "Entry clearance" (Helix). Keys, labels, hovers, units, speeds
and the MCP names do not change. Passes has no copy.

| File | Change |
|---|---|
| `crates/rs_cam_viz/src/ui/properties/operations/surface_3d.rs` | The entry rows leave `draw_adaptive3d_params`. The new fn `draw_adaptive3d_entry_rows(ui, op, material, fields)` holds them unchanged. The new const `A3D_ENTRY_KEYS` lists the 5 keys. `draw_adaptive3d_params` loses the `material` parameter and its `too_many_arguments` expectation. |
| `crates/rs_cam_viz/src/ui/properties/operations/registry.rs` | `OpUiRow` gets `entry: Option<EntryRowsFn>`: `Some(draw_adaptive3d_entry_rows)` for Adaptive3d, `None` for the other 24 rows. `OpDrawCtx::material` is deleted (only the 3D Rough editor read it). New test `the_entry_rows_follow_the_planner_contract_f25`. |
| `crates/rs_cam_viz/src/ui/properties/operations/mod.rs` | Re-exports `A3D_ENTRY_KEYS` and `draw_adaptive3d_entry_rows`. |
| `crates/rs_cam_viz/src/ui/properties/toolpath_panel/tabs/passes.rs` | The `OpDrawCtx` literal loses `material`. |
| `crates/rs_cam_viz/src/ui/properties/placement.rs` | `field_tab`: the 5 keys of `A3D_ENTRY_KEYS` give Linking for Adaptive3d (the old arm gave Passes for `entry_style`). Doc comment updated. The unit test `the_tab_of_a_field_follows_the_op_w3f` expects Linking for each of the 5 keys. |
| `crates/rs_cam_viz/src/ui/properties/linking_dressup.rs` | `draw_linking_params`, "Entry & exit": if `entry_applies`, the dressup rows as before; else if `registry::row(op).entry` is `Some(f)`, `f` draws the op rows; then "Lead-in / out" as before. UnifiedFinish has `entry: None`, so it draws no entry rows. |
| `crates/rs_cam_viz/src/ui/properties/tests.rs` | The w3e test `the_entry_style_row_hides_where_the_op_owns_the_entry_w3e` asserts one "Entry style" on 3D Rough Linking and none on 3D Rough Passes (anchor: "Stepover"). Two calls of `draw_adaptive3d_params` lose the `material` argument. |
| `crates/rs_cam_viz/tests/the_inspector_bad_states_w0.rs` | New behaviour test `the_3d_rough_entry_rows_are_on_linking_f25`. |
| `crates/rs_cam_viz/tests/the_inspector_text_is_bounded_ic1.rs` | Four caps move to their measures (see below). |

## Things to check

- (a) The entry rows read only their own field states (`fields.state(key)`)
  and the stock material (`ramp_rule_hint`). No row reads a Passes row
  (Depth/pass, Stepover, Strategy). The Linking tab has `material`.
  Before the change, `field_tab` gave Linking for Adaptive3d `helix_pitch`
  and `entry_clearance_mm` (the dressup name arm), but the rows painted on
  Passes. Now the tab and the row agree for all 5 keys.
- (b) No pill writes an entry field. `PillSuggestions` writes stepover and
  depth per pass. The "Use <strategy>" button writes `clearing_strategy`,
  which stays on Passes.
- (c) Viz text: only the `placement.rs` doc comment named the old place; it
  is updated. Core: no text says "on the Passes tab" for an entry field
  (`not_set.rs:160` is about feed data). Core anchors on `entry_style`
  (`PROJECT_PLUNGE_STRESS`, `PROJECT_ENTRY_LOAD`, `GEOM_RAMP_REACH_CLAMP`)
  now place on Linking for a 3D Rough through `field_tab`. No core edit.
- (d) No key, MCP name or schema change. `mcp_wire_surface_pin` (2 passed)
  and `command_surface_completeness` (17 passed) pin the wire.

## Injections (each restored with `command cp -f` from a copy outside the repository)

1. `placement.rs`: the old arm `"entry_style" if op == OperationType::Adaptive3d => ToolpathTab::Passes` put back.
   `--lib placement`: `the_tab_of_a_field_follows_the_op_w3f` panicked at placement.rs:555, `left: Some(Passes)`, `right: Some(Linking)`;
   `test result: FAILED. 3 passed; 1 failed; ...`
2. `registry.rs`: `ROW_ADAPTIVE3D` `entry: None`.
   `the_entry_rows_follow_the_planner_contract_f25` panicked at registry.rs:837 (`left: false`, `right: true`);
   `the_entry_style_row_hides_where_the_op_owns_the_entry_w3e` panicked at tests.rs:1940 (`left: 0`, `right: 1`);
   `test result: FAILED. 0 passed; 2 failed; ...`
3. The Passes copy left in place (`passes.rs` also calls `row(op).entry` after the editor).
   w3e panicked at tests.rs:1948: "the 3D Rough Passes tab draws an Entry style row: [... "Entry style", "Plunge", "Helix", "Ramp", ...]";
   `test result: FAILED. 0 passed; 1 failed; ...`

The behaviour test had no named injection. It is green: Linking paints
the 4 Helix rows, Passes paints none, the frame records
`linking.helix_radius` and not `passes.helix_radius`, and a pointer drag on
that rect lowers `helix_radius_factor` in the session config.

## IC1 measures (each cap is the measure, no margin)

The IC1 fixture has the entry style Plunge, so only "Entry style" moves.

| Cap | Old | New |
|---|---|---|
| 3D Rough Passes (`the_inspector_text_is_bounded_ic1`) | 41 | 40 |
| 3D Rough Linking | 15 | 16 |
| 3D Rough Passes, Charts closed (`the_closed_charts_drawer_is_bounded_ic1`) | 22 | 21 |
| Deep Rough Passes at 340 (`the_face_line_is_bounded_ic1`) | 41 | 40 |

At 240 points: 3D Rough Passes 40, Linking 17 (no cap at 240).

## Gates

- `--lib placement`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 754 filtered out`
- `--lib properties`: `test result: ok. 87 passed; 0 failed; 0 ignored; 0 measured; 671 filtered out`
- `the_inspector_text_is_bounded_ic1`: `ok. 8 passed; 0 failed`
- `the_inspector_bad_states_w0`: `ok. 7 passed; 0 failed`
- `the_inspector_draws_only_kit_rows_w6`: `ok. 3 passed; 0 failed`
- `the_issue_stack_is_capped_w6`: `ok. 3 passed; 0 failed`
- `the_charts_are_one_drawer_f09`: `ok. 3 passed; 0 failed`
- `one_place_per_diagnostic_w2b`: `ok. 4 passed; 0 failed`
- `apply_contract_a3`: `ok. 16 passed; 0 failed`
- `command_surface_completeness`: `ok. 17 passed; 0 failed`
- `mcp_wire_surface_pin`: `ok. 2 passed; 0 failed`
- `ui_string_hygiene`: `ok. 2 passed; 0 failed`
- `component_contracts_up2`: `ok. 27 passed; 0 failed`
- `the_card_shows_one_planned_row_and_a_drawer_p29_10`: `ok. 1 passed; 0 failed`
- `the_gui_reads_the_session_suggest_door_p29_9`: `ok. 2 passed; 0 failed`
- `the_help_key_is_the_param_name_ui04`: `ok. 5 passed; 0 failed`
- `the_card_names_every_entry_rule_g10`: `ok. 4 passed; 0 failed`
- No viz file named `*pillclamp*` exists.
- `--lib -- --test-threads 2`: run 1 hung on
  `compute::worker::tests::set_memory_budget_changes_the_next_job_and_not_a_running_guard`
  and `..::with_no_settings_the_budget_is_half_of_the_system_memory` (over 60 s), and
  `timeout 1800` stopped it. Run 2: `test result: ok. 756 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 73.50s`.
- `clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: run 1 failed on my
  new test helper (`wildcard_enum_match_arm` and `panic` in
  `the_inspector_bad_states_w0.rs`). The fix uses `let .. else { unreachable!() }`
  and `assert!` + `expect`. Run 2: exit 0, no warning. The w0 file reran green (7 passed).
- `rustfmt --edition 2024 --check`: each of the 9 changed files is clean.

## Breaks

- Automation ids of a 3D Rough: `passes.entry_style`, `passes.ramp_angle`,
  `passes.entry_clearance`, `passes.helix_radius`, `passes.helix_pitch`
  become `linking.*`. No op records `passes.entry_style` now.
- The tab of the 3D Rough entry rows: Passes becomes Linking. A finding
  anchored on one of the 5 keys places on Linking.
- `OpDrawCtx` has no `material`. `draw_adaptive3d_params` has no
  `material` parameter.

## Deviations

- `draw_adaptive3d_entry_rows`, `A3D_ENTRY_KEYS` and `OpUiRow::entry` are
  `pub(in crate::ui::properties)`, not `pub(crate)`: `Fields` is
  `pub(super)`, and a wider fn would leak a private type.
- `field_tab` moves all 5 keys, not only `entry_style`. The rows paint on
  Linking, and the w3f test `drawn_field_rows_match_the_painted_rows_w3f`
  compares the tab with the painted row.
- Two files outside the named list change: `operations/mod.rs` (the
  re-export) and `toolpath_panel/tabs/passes.rs` (the deleted
  `OpDrawCtx::material`). The compiler needs both.
- No advisor tool was available in this session.

## Open points

- Three texts give `passes.entry_style` as the example of a field id. That
  id no longer exists. The files are not in the brief, so the agent did not
  edit them. The lead can change each example to `linking.entry_style`:
  - `crates/rs_cam_viz/src/ui/automation.rs:10` (module doc);
  - `crates/rs_cam_viz/src/ui/properties/toolpath_panel.rs:230` (comment);
  - `crates/rs_cam_viz/src/mcp_server.rs:638` (the `get_ui_widgets`
    description, MCP wire text);
  - `planning/ui_flow_review_2026-12-11/stage0_report.md:69` (planning).
- The `compute::worker` budget tests hang on some runs (run 1 above). This
  is not in the P4 area.

## Lead closure (2026-12-16)

- Reviewed by path (`field_tab`, `A3D_ENTRY_KEYS`, `OpUiRow::entry`, the
  "Entry & exit" branch, the registry test that reads the core
  `EntryContract`).
- Lead edit: the four texts that gave `passes.entry_style` as the example
  id now give `linking.entry_style` (`ui/automation.rs`,
  `toolpath_panel.rs`, the `get_ui_widgets` description in
  `mcp_server.rs`, `stage0_report.md`). The wire snapshot holds no copy.
- Lead gates: 120 viz test files green; viz `--lib` 756 passed (no hang in
  this run); `rs_cam_mcp` 43 passed; clippy on viz and mcp clean; release
  build from this tree.
- Captures (release build, dome fixture, toolpath 0 with entry style Helix
  set over MCP and not saved; the operator's window is 1920 × 1165):
  `s5_p4_linking_entry_helix.png` ("Entry & exit": Entry style, Helix
  radius, Helix pitch, Entry clearance, then Lead-in / out) and
  `s5_p4_passes_no_entry.png` (Passes: Stepover, Depth/pass, Stock to
  leave, Strategy; no Entry style).
- The `--lib` hang: the cause is a lost notice in
  `ThreadedComputeBackend::drop` (the flag write and `notify_all` take no
  lane lock). The fix is its own commit.
