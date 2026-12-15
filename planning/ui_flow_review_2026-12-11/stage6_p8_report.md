# Stage 6 P8 report: O2 (no pick mode on select) and L11 (a workspace keeps the operator's value)

Implementer agent, 2026-12-16, HEAD `641289aec`. No commit.

## What changed, per file

Part A (O2):

- `crates/rs_cam_viz/src/state/pick.rs`: `engage_pick_for_focus` is deleted. `end_pick_off_focus` replaces it. The new rule ends a mode (a pick or the tab editor) when the workspace is not Toolpaths or the focus is not the toolpath of the mode. A mode whose toolpath is the focused toolpath in Toolpaths stays. The rule starts no mode. The doc comment names the explicit doors.
- `crates/rs_cam_viz/src/controller/events/model.rs`: `AppController::set_focus` calls `end_pick_off_focus`. The comment states O2.
- `crates/rs_cam_viz/src/ui/overlays/registry.rs` (`switch_workspace`): calls `end_pick_off_focus`.
- `crates/rs_cam_viz/src/interaction/intent.rs`: the doc of `gesture_events` says that a click on another toolpath's path moves the focus and ends the pick mode.
- `crates/rs_cam_viz/src/state/CLAUDE.md` line 17: "THE auto rule `engage_pick_for_focus`" becomes "THE end rule `end_pick_off_focus` (O2: it ends a mode off the focus, starts none)". Size: 3681 bytes.
- `crates/rs_cam_viz/tests/a_gesture_gives_events_not_writes_v9.rs`: module doc item 6 only (it said that `Select(Toolpath)` "engages its pick mode"). No assertion changed.
- `crates/rs_cam_viz/tests/pick_mode_picks_by_kind_p4_5.rs`: `a_focused_toolpath_is_in_pick_mode_at_once_round4` is replaced by `a_focus_starts_no_pick_mode_and_ends_a_mode_off_it_o2`. It checks:
  - a focus on a toolpath in Toolpaths leaves `selection_ui.mode` empty;
  - a switch Setup → Toolpaths leaves it empty;
  - a mode from the explicit door (`SelectionUi::set_pick(Some(PickMode::new(..)))`, the same call as `geometry_tab.rs` and `selection_section.rs`) has every served kind on, and stays on a re-select of the same toolpath and on a switch to Toolpaths while in Toolpaths;
  - a focus change ends it, and the focus back starts none;
  - a switch to Setup ends it, and the switch back starts none;
  - a 3D op picks its boundary through the same door.

Check of the explicit starts (no flow lost its start):

- Geometry tab "Pick" (`geometry_tab.rs:280`) and the selection section "Pick" (`selection_section.rs:209`) call `set_pick` directly. They do not read the auto mode.
- MCP has no pick mode. The selection commands (`app/mcp/commands/selection.rs`) edit the selection by key or by point with no mode. No MCP code reads `selection_ui.mode`.
- The L-8 viewport click: `interaction/intent.rs` sends `TogglePick` for a model face of the focused toolpath with no mode (`pick_target(..).unwrap_or_else(SelectionTarget::for_face_pick)`). It does not need the auto mode.
- The hand-tab editor (`set_tab_edit`) is its own explicit start and is not changed.

Part B (L11):

- `crates/rs_cam_viz/src/state/overlays.rs`: `OverlayPanelState::kept: Vec<(Workspace, Vec<(&'static str, bool)>)>`, empty in `new()`. A `Vec` because `Workspace` derives no `Ord` or `Hash`.
- `crates/rs_cam_viz/src/ui/overlays/registry.rs`:
  - `keep_operator_values(state, workspace)` (private): it records each row with `effective_default(state, row, workspace) == Some(d)` and `(row.get)(state) != d`, with its current value. It replaces the old record of that workspace.
  - `switch_workspace` calls it for the workspace that the operator leaves, before `apply_workspace_defaults` restores `displaced`. The left workspace is `defaults_applied_for`, else `state.workspace`. Reason: before the first switch, `defaults_applied_for` is `None`. Without this fallback the first Toolpaths → Simulation trip records nothing and the fault stays for the first trip. The constructed state is the Toolpaths default column (the sentry holds this), so the fallback is exact.
  - `apply_workspace_defaults` keeps its order (restore `displaced`, apply the defaults, record `displaced`). Then it applies `kept[target]` through `set_overlay`. `set_overlay` has no refusal, so the code checks `row.precondition(state).is_ready()` for a kept "on" (the same rule as `apply_overlays`). A kept "on" that is not Ready is skipped and stays in `kept`. A kept "off" needs no precondition.
  - `forget_kept_for_new_defaults(state, next)` (`pub(crate)`): see the life of `kept` below.
- `crates/rs_cam_viz/src/controller/events/preferences.rs`: Preferences ▸ Apply calls `forget_kept_for_new_defaults` before it stores the new settings.
- `crates/rs_cam_viz/src/ui/overlays/CLAUDE.md`: one invariant line for the `kept` rule. Size: 3463 bytes.
- `crates/rs_cam_viz/tests/overlays_registry.rs`: four new tests (below). No present test changed.

No change to the `reach_map` default, to any row default, to `effective_default`, or to `is_preference_overlay`. `AppState::new` and `the_constructed_state_equals_the_toolpaths_default_column` do not change. No core edit.

## New tests (`tests/overlays_registry.rs`)

1. `a_workspace_keeps_the_operators_value`: Toolpaths, `reach_map`, `grid` and `rapids` off through `registry::toggle_overlay` (the legend and dock door). Two Simulation round trips. Each row keeps its off value. `non_default_count` is 3 after each trip. Reach itself is used: a switch OFF needs no precondition, so no fixture is necessary.
2. `a_kept_value_does_not_leak_into_another_workspace`: every row with a Toolpaths default goes away from it (an "on" only where Ready). In Simulation each row with a Simulation default shows it, and `non_default_count` is 0. Back in Toolpaths every row value equals the operator's values.
3. `a_row_the_operator_did_not_change_takes_its_default_on_each_entry`: only Reach changes. Over Simulation, Setup, Toolpaths, Simulation, Toolpaths, `grid`, `rapids` and `cutting_moves` take each default. Then the grid goes off and on again: the second exit replaces the record, and the grid comes back on.
4. `a_kept_value_never_breaks_exclusivity`: a small fixture (`focus_with_rest_grid`: a focus and a `ToolpathRun::Done` with a 2 × 2 rest grid) makes the rest heatmap Ready.
   - The operator picks the rest heatmap in place of Reach. After a round trip the rest heatmap is on, and the model surface holds one row.
   - A record of the rest heatmap only: the Toolpaths default puts Reach on, and the kept value clears it.
   - No rest grid: the kept value is skipped and stays in `kept`.

## Injections

| Injection | Result |
|---|---|
| Skip the `kept` apply (`kept.into_iter().take(0)`) | red: `test result: FAILED. 32 passed; 4 failed`. First: `a_workspace_keeps_the_operators_value` panicked at `tests/overlays_registry.rs:1292:13`; the other three new tests also fail. |
| Kept apply with `(row.set)(state, value)` in place of `set_overlay` | red: `test result: FAILED. 35 passed; 1 failed`. `a_kept_value_never_breaks_exclusivity` panicked at `tests/overlays_registry.rs:1453:5`. |
| Auto start back in `end_pick_off_focus` (a focused op with a selection gets `PickMode::new(.., Op, ..)`) | red: `test result: FAILED. 13 passed; 1 failed`. `a_focus_starts_no_pick_mode_and_ends_a_mode_off_it_o2` panicked at `tests/pick_mode_picks_by_kind_p4_5.rs:1291:5` ("a focus starts no pick mode"). |

Each file was restored with `command cp -f` from a copy in the scratchpad. `cmp` confirmed the restore.

## Gates

`scripts/cargo_lane.sh test -p rs_cam_viz -q --test <name> -j 2 -- --test-threads 2`:

- `overlays_registry`: `test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s`
- `pick_mode_picks_by_kind_p4_5`: `test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s`
- `the_dock_states_read_live_state_g_vpstate`: `test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.95s`
- `the_viewport_dock_reaches_every_option_g_vpdock`: `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.42s`
- `the_work_is_framed_in_the_free_area_e6`: `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.43s`
- `viewport_draws_selected_only_wp27`: `test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- `reach_overlay_p5`: `test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.36s`
- `a_legend_chip_is_its_switch_and_shows_its_scale_e6`: `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.46s`
- `a_map_row_sits_beside_its_setting_e6`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.02s`
- `escape_never_changes_the_workspace_r5`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.78s`
- `a_click_picks_the_drawn_item_p2_6`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- `a_box_picks_every_item_it_holds_sel4`: `test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `a_box_selects_visible_items_only_sel5`: `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s`
- `the_tab_editor_writes_one_step_per_act_p4_6`: `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `the_selection_section_writes_edits_only_p4_3`: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.42s`
- `mcp_wire_surface_pin`: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s`
- grep finds, also run: `a_ctrl_click_removes_the_item_sel3`: `test result: ok. 3 passed; 0 failed; ...`; `a_gesture_gives_events_not_writes_v9`: `test result: ok. 2 passed; 0 failed; ...`; `the_shortcut_window_scrolls_and_lists_each_key_once_s3`: `test result: ok. 4 passed; 0 failed; ...`

Other gates:

- `test -p rs_cam_viz -q --lib -- --test-threads 2`: `test result: ok. 752 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 71.53s` (no hang; one run).
- `test -p rs_cam_mcp -q`: `test result: ok. 42 passed; 0 failed; ...` and `test result: ok. 0 passed; ...` (doc tests).
- `clippy -q -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: exit 0, no output.
- `rustfmt --edition 2024 --check` on each changed `.rs` file: clean.

No test outside the named pick test relied on the auto mode. The gates found no other test that selects a toolpath and then expects a pick mode or a pick bar.

## The life of `kept`

- `displaced` and `defaults_applied_for` are reset in one place only: `OverlayPanelState::new()`, through `AppState::new()`. `kept` is reset there too.
- A project open and a new project (`controller/io.rs` `install_project`) replace the session and `gui`. They do not touch `state.overlays`. So `displaced` and `kept` both live for the process, across project loads. That is the same life.
- `apply_startup_settings` (`state/app_settings.rs:81`) calls `apply_workspace_defaults` before any switch, with `kept` empty, and records nothing. So the file's overlay values are not taken as operator values. `a_preference_overlay_value_is_the_default_of_every_viewport_workspace` stays green.
- Preferences ▸ Apply (`controller/events/preferences.rs`) does NOT re-apply the defaults. The new values take effect on the next workspace entry. Apply now drops from every `kept` entry each row whose `[display.overlays]` value changes, so the new default wins on the next entry.

## Readers of "differs from the default"

`non_default_count` is the only reader (no caller in `src/` outside the registry; tests use it). It compares the live value with `effective_default` of the current workspace. A kept value differs from the default, so it counts. Test 1 asserts this. No code change was necessary.

## Breaks

- A selected toolpath no longer starts pick mode, and a switch to Toolpaths no longer starts it. The operator presses "Pick" (Geometry tab or selection section). A click on another toolpath's path in pick mode moves the focus and ends the mode.
- MCP reply: the `selection.pick` field of the view echo (`app/mcp/view.rs:986`, `focus_summary`) is now `null` after a `set_ui_view` with `toolpath_index`, where it held the auto mode before. The wire schema does not change (`mcp_wire_surface_pin` is green). No automation id moves.
- A viewport option that the operator changed in a workspace keeps its value on a workspace round trip. Before, Toolpaths → Simulation → Toolpaths put Reach, the grid, the rapids and every other row with a default back to the default.
- `state::pick::engage_pick_for_focus` is deleted (no alias).

## Deviations

- The record of the left workspace sits in `switch_workspace`, not in `apply_workspace_defaults`. Reason: `apply_startup_settings` also calls `apply_workspace_defaults`, and a record there would take the pre-file values as operator values.
- The left workspace falls back to `state.workspace` when `defaults_applied_for` is `None` (see above).
- A kept "on" is checked with `precondition(..).is_ready()` because `set_overlay` has no refusal.
- `forget_kept_for_new_defaults` is a small addition in `controller/events/preferences.rs` (not named in the brief as a file; the brief asks how the Preferences case is handled).

## Open points

- Preferences ▸ Apply does not change the screen of the current workspace. If the operator sets a new default for a row that is visible now, the exit from the current workspace records the old on-screen value as a kept value (it now differs from the new default). The next entry then shows the old value, not the new default. A fix is a live apply of the changed preference rows in the current workspace at Apply. That is a behaviour change of Preferences; the lead decides.
- `kept` lives across a project open, as `displaced` does. A Reach that the operator hid stays hidden in the next project. This follows the brief ("the life of `displaced`").
- The lead takes the captures.

## Lead closure (2026-12-16)

- Reviewed by path. Lead edits on top of the agent work:
  - L12: `forget_kept_for_new_defaults` became
    `registry::adopt_new_defaults(state, before)`. It forgets the kept
    rows AND shows each moved default at once in the current workspace.
    Lib test `a_new_overlay_default_shows_at_once_and_is_not_kept_l12`
    (injection: no `set_overlay` write, red at "the new grid default
    shows at once").
  - L13: `map_row::SHOW` is "Show" (was "Show on model"); the two hovers
    and `a_map_row_sits_beside_its_setting_e6` follow.
- Lead gates: 110 viz test files green; viz `--lib` 753 passed;
  `rs_cam_mcp` 42 passed; clippy on viz and mcp clean; then, after L13,
  the map row, IC1, w0, w6, legend chip, reach overlay and string hygiene
  tests green, clippy on viz clean, release build.
- Checked in the release GUI (dome fixture, 1400 × 700):
  `s6_p8_select_no_pick_reach_on.png` (toolpath 2 selected: Reach shows,
  no pick bar, the "Pick" control is on the Surface row);
  `s6_p8_reach_hidden_after_round_trip.png` (Reach "Hide", then
  Toolpaths → Simulation → Toolpaths: the model is plain, the row reads
  "Unreachable 9 %" and "Show").
