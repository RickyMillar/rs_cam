# O4 report: a project with no model opens in Setup

Operator ruling O4 (2026-12-16). Implementer stage report. HEAD at the start:
`448b3700d`. Nothing is committed.

## What changed, per file

- `crates/rs_cam_viz/src/ui/overlays/registry.rs`: two new functions beside
  `switch_workspace`. They own the ruling.
  - `workspace_at_open(session) -> Option<Workspace>`: `Some(Setup)` when
    `session.models()` is empty, else `None` (the open keeps the workspace).
  - `workspace_at_start(session) -> Workspace`: the `workspace_at_open`
    answer, else `Toolpaths` (the start workspace of a project with a model
    before the ruling).
- `crates/rs_cam_viz/src/controller/io.rs`: `install_project` (the one reset
  of File ▸ New project, File ▸ Open, Open Recent, MCP `load_project` and the
  `RS_CAM_JOB` start) ends with `workspace_at_open`, then
  `registry::switch_workspace` when the answer is `Some`.
- `crates/rs_cam_viz/src/state/mod.rs`: `AppState::new` sets
  `workspace: registry::workspace_at_start(&session)` for the empty session
  (that is, Setup). The start is correct by construction.
- `crates/rs_cam_viz/src/state/viewport.rs`: `ViewportState::new()` is now the
  Setup column of the default table. Seven values move:
  `show_stock_solid` false → true; `show_selection_states`,
  `show_selection_outline`, `show_cutting`, `show_rapids`,
  `show_entry_markers`, `show_reach_map` true → false. The doc comment names
  the Setup column and the ruling.
- `crates/rs_cam_viz/src/app.rs`:
  - The `RS_CAM_JOB` start: in the `Ok` arm of the load, the app applies
    `switch_workspace(workspace_at_start(session))`. A project with no model
    starts in Setup; a project with a model starts in Toolpaths, as before.
  - `RS_CAM_SCREENSHOT=toolpaths` now selects Toolpaths. Before, the value
    fell to the start workspace, which was Toolpaths.
- `crates/rs_cam_viz/src/controller/tests/workspace.rs`: four new lib tests
  (the doors). The old test `workspace_defaults_to_toolpaths` goes; it
  pinned the old start workspace.
- `crates/rs_cam_viz/tests/overlays_registry.rs`: the sentry
  `the_constructed_state_equals_the_toolpaths_default_column` is now
  `the_constructed_state_equals_the_start_default_column`, plus six followed
  tests (below).
- `crates/rs_cam_viz/src/controller/events/preferences.rs` and
  `crates/rs_cam_viz/tests/the_dock_states_read_live_state_g_vpstate.rs`:
  followed tests (below).

No core edit. `Progress::of` and the rule both read `session.models()`.

## Blast radius

I built the change and ran `--lib` plus 42 integration files (the brief
list and every file that the `grep` named). Tests red only because they
assumed the constructed workspace: **15** (25 or less, so the preferred
design stays).

| # | Test | Fix |
|---|---|---|
| 1 | lib `a_new_overlay_default_shows_at_once_and_is_not_kept_l12` (`controller/events/preferences.rs`) | `switch_workspace(.., Toolpaths)` after `AppState::new` |
| 2 | `overlays_registry::switching_an_overlay_off_is_applied_even_when_it_cannot_draw` | bare `state.workspace = Toolpaths` → `switch_workspace` |
| 3 | `overlays_registry::reach_owns_the_model_surface_default_and_the_rest_heatmap_is_off` | asserts Reach off at start (Setup), then on after the Toolpaths entry |
| 4 | `overlays_registry::the_moves_family_is_on_in_toolpaths_and_off_elsewhere` | `switch_workspace(.., Toolpaths)` |
| 5 | `overlays_registry::a_workspace_keeps_the_operators_value` | same |
| 6 | `overlays_registry::a_kept_value_does_not_leak_into_another_workspace` | same |
| 7 | `overlays_registry::a_row_the_operator_did_not_change_takes_its_default_on_each_entry` | same |
| 8 | `overlays_registry::a_kept_value_never_breaks_exclusivity` | same (first arm) |
| 9-14 | vpstate: `a_chip_click_opens_its_long_text_g_legend`, `a_result_for_an_old_target_does_not_take_over_g_vpstate`, `a_substitute_colour_is_named_on_the_rail_g_vpstate`, `every_active_encoding_has_a_real_legend_g_vpstate`, `every_chip_swatch_shows_every_colour_of_its_key_g_legend`, `the_capped_move_entry_shows_only_with_a_cap_g_b2` | one fixture line: `fresh_state` used a bare `state.workspace = Toolpaths`; now `switch_workspace` |
| 15 | `workspace_menu_complete_g_wsmenu::every_project_load_route_fits_the_camera` | not a test edit: the source scan finds the first `if loaded_a_job {`. My first draft put the start switch in a new `if loaded_a_job {` block. I moved it into the `Ok` arm of the load. |

Replaced (pinned the old start): lib `workspace_defaults_to_toolpaths`;
`overlays_registry::the_constructed_state_equals_the_toolpaths_default_column`.

## Check and report

- **MCP.** Replies that change on an empty project right after the start
  (or after `load_project` of a file with no model):
  - `get_ui_view`: `"workspace": "setup"` (was `"toolpaths"`). The overlay
    values follow the Setup column: `stock_solid` on; `cutting_moves`,
    `rapids`, `entry_markers`, `reach_map`, `selection_outline`,
    `selection_states` off. The non-default count stays 0.
  - `set_ui_view` with no `workspace` field: its reply reads
    `"workspace": "setup"` (`view.rs:924` falls back to `state.workspace`).
  - `screenshot_gui` shows the Setup layout (setup rail, inspector).
  - `add_toolpath`, `generate_toolpath` and the `mcp_bridge.rs` rows with
    `Some(Workspace::Toolpaths)` still switch to Toolpaths; their replies do
    not change.
  - `load_project` reply text does not change. Only the workspace after a
    load of a file with no model changes (Setup).
  - No MCP `new_project` tool exists.
- **The guide.** The guide draws in Setup. `app.rs` `draw_setup_layout`
  draws the right panel `"inspector"` with `ui::properties::draw`; with
  `Selection::None` it calls `draw_nothing_selected`, which draws
  `getting_started::draw` while `Progress::shows_list()`. Step 0 "Import a
  model" calls `setup_panel::import_model_from_disk(events)`; it reads no
  workspace. So the ruling holds with a workspace change alone.
- **The first import.** No import route calls `switch_workspace` or writes
  `state.workspace` (the callers of `switch_workspace` are `app.rs` start,
  `app/input.rs`, `app/mcp/view.rs`, `controller/io.rs` `install_project`,
  and tests). `install_project` runs on open and new only. The operator stays
  in Setup after an import.
- **`kept` and `defaults_applied_for`.** At the start
  `defaults_applied_for` is `None` and `kept` is empty. The constructed state
  equals the Setup column, so `switch_workspace` reads `left = Setup` and
  records nothing. The sentry
  `overlays_registry::the_constructed_state_equals_the_start_default_column`
  pins it: the start workspace is `workspace_at_start(new_empty) == Setup`,
  `AppState::new().workspace` equals it, `defaults_applied_for == None`,
  every row equals the Setup column, `non_default_count == 0`, and (not
  vacuous) at least one row of the Setup column differs from the Toolpaths
  column. The lib test `a_new_controller_starts_in_setup_o4` also checks
  `non_default_count == 0` on a new controller.

## Gates

- New tests (`--lib o4`): `test result: ok. 4 passed; 0 failed` (inside the
  lib run).
- `scripts/cargo_lane.sh test -p rs_cam_viz -q --lib -- --test-threads 2`:
  `test result: ok. 762 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 68.72s`
- 42 integration files in one run (`-j 2 --test-threads 2`): 42
  `test result: ok` lines, 308 passed, 0 failed, 2 ignored. Files:
  `a_box_picks_every_item_it_holds_sel4`,
  `a_claimed_row_states_its_claim_on_the_card_g_claimcard`,
  `a_click_picks_the_drawn_item_p2_6`, `a_ctrl_click_removes_the_item_sel3`,
  `a_gesture_gives_events_not_writes_v9`,
  `a_legend_chip_is_its_switch_and_shows_its_scale_e6`,
  `a_map_row_sits_beside_its_setting_e6`, `area_regions_overlay_by_area`,
  `cut_metric_cards_read_the_gate_g_cutcards`,
  `escape_never_changes_the_workspace_r5`,
  `every_depth_shows_its_reference_p3_7`, `every_object_has_one_eye_e6`,
  `every_side_panel_fits_its_width_g_panelfit`,
  `every_stage_that_moves_a_number_is_on_the_card_g_visible`,
  `inspector_width_is_tab_independent_up4`,
  `mcp_core_arm_describes_every_row`, `one_start_from_row_g_startfrom`,
  `one_verdict_on_every_surface_s1c`, `overlays_registry`,
  `pick_mode_picks_by_kind_p4_5`, `rail_row_menus_stage2`,
  `the_bottom_height_row_is_on_the_heights_tab_d6`,
  `the_card_names_every_entry_rule_g10`,
  `the_card_states_the_width_assumptions_p13c`,
  `the_chipload_verdict_is_one_row_g_chipverdict`,
  `the_dock_states_read_live_state_g_vpstate`,
  `the_feeds_modal_holds_one_scope_dc5a`,
  `the_inspector_text_is_bounded_ic1`, `the_menus_read_one_action_table_s3`,
  `the_power_row_names_its_force_line_b6`,
  `the_recommendation_explains_each_row_g_whyrow`,
  `the_selection_section_writes_edits_only_p4_3`,
  `the_setup_rail_rows_are_one_shape_s4`,
  `the_shortcut_window_scrolls_and_lists_each_key_once_s3`,
  `the_tab_editor_writes_one_step_per_act_p4_6`,
  `the_viewport_dock_reaches_every_option_g_vpdock`,
  `the_work_is_framed_in_the_free_area_e6`,
  `viewport_draws_selected_only_wp27`, `workspace_menu_complete_g_wsmenu`,
  `command_surface_completeness`, `mcp_wire_surface_pin`, `wizard_e2e`.
- `scripts/cargo_lane.sh test -p rs_cam_mcp -q`:
  `test result: ok. 43 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.42s`
  and `test result: ok. 0 passed; ...`.
- `scripts/cargo_lane.sh clippy -q -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: exit 0, no output.
- `rustfmt --edition 2024 --check` on the nine changed files: clean. No
  sibling file changed.

Not run: the other 169 viz integration files (the lead runs the whole
suite). A file that builds an `AppState::new()` or `AppController` and
reads a Toolpaths-only overlay, or a snapshot that draws the default
layout, can still be red there.

## Injections (`--lib o4`)

1. `workspace_at_open` returns `None` always: red
   `a_new_controller_starts_in_setup_o4` (workspace.rs:14),
   `a_new_project_opens_in_setup_o4` (:32),
   `a_project_file_with_no_model_opens_in_setup_o4` (:53).
   `test result: FAILED. 1 passed; 3 failed`.
   My first draft set `workspace: Workspace::Setup` as a literal in
   `AppState::new`; then (a) stayed green under this injection. I changed
   `AppState::new` to read `workspace_at_start`, and (a) is red.
2. `workspace_at_open` returns `Some(Setup)` always: red
   `a_project_file_with_a_model_keeps_the_workspace_o4` (:68).
   `test result: FAILED. 3 passed; 1 failed`.

The file was restored from a copy after each injection (`cmp` equal).

## Breaks

- The app start with no project file shows Setup (was Toolpaths). The first
  frame shows the Setup overlay column (solid stock on; moves, reach map,
  selection outline and selection states off).
- File ▸ New project, File ▸ Open, Open Recent and MCP `load_project` of a
  file with no model show Setup, from any workspace.
- MCP: `get_ui_view` and `set_ui_view` (with no `workspace`) read
  `"workspace": "setup"` on an empty project after the start; the overlay
  map follows the Setup column.
- `RS_CAM_SCREENSHOT=1` with no `RS_CAM_JOB` (or a job with no model)
  captures Setup. `RS_CAM_SCREENSHOT=toolpaths` is new and captures
  Toolpaths.

## Deviations

- The design has one rule function. I added a second, `workspace_at_start`,
  beside it. Reason: the app start has no "workspace before" to keep. With
  `AppState::new` in Setup, a `RS_CAM_JOB` project with a model would start
  in Setup, which changes what a project with a model does. The second
  function gives Toolpaths for that case. It calls `workspace_at_open`, so
  the ruling has one owner.
- `RS_CAM_SCREENSHOT=toolpaths` arm (app.rs): before, every value other than
  setup or simulation fell to the start workspace (Toolpaths). The new arm
  keeps a request for Toolpaths working.
- No product doc names the start workspace (`rg` of README.md,
  FEATURE_CATALOG.md, docs). No folder `CLAUDE.md` names it. No doc edit.
- No advisor tool is available in this session; I did not call one.

## Open points

- Nine bare `state.workspace = Workspace::Toolpaths` writes stay in tests
  (`area_regions_overlay_by_area`, `a_box_picks_every_item_it_holds_sel4`,
  `a_map_row_sits_beside_its_setting_e6`,
  `the_tab_editor_writes_one_step_per_act_p4_6`,
  `a_click_picks_the_drawn_item_p2_6`, `every_object_has_one_eye_e6`,
  `pick_mode_picks_by_kind_p4_5`, `a_ctrl_click_removes_the_item_sel3`,
  `overlays_registry` lines 330/406/468/1247/1266,
  `controller/workflow_tests.rs:1201`, `controller/tests/selection.rs:543`,
  `state/viewport.rs:493`, `app/mcp/commands/selection.rs:1811`). They pass,
  but they now hold the Setup overlay column inside Toolpaths. A later stage
  can move them to `switch_workspace`.
- The `RS_CAM_JOB` start route has no automated test: `RsCamApp::new` needs
  an `eframe::CreationContext`. The lead's capture covers it.
- An open of a project with a model from Setup stays in Setup (as before the
  ruling; the brief says the workspace does not change).

## Lead closure (2026-12-16)

- Lead ruling L24 (`STAGE5_DESIGN.md`): the workspace FOLLOWS the project
  at open: no model gives Setup, a model gives Toolpaths. The agent built
  "a project with a model keeps the workspace"; with the start in Setup
  that left start-then-open in Setup. Lead edits: `workspace_at_open`
  returns a `Workspace`; `workspace_at_start` and the start block in
  `app.rs` are deleted (`install_project` does it); test (d) is
  `a_project_file_with_a_model_opens_in_toolpaths_o4` (from Setup and from
  Simulation).
- The whole viz suite (214 targets, `-j 4`, `--test-threads 2`): 212
  green. Two red, both fixed:
  - `the_inspector_bad_states_w0`: its fixture sat in Toolpaths only by
    the old start default. The fixture now calls `switch_workspace(..,
    Toolpaths)` (`tests/inspector_bad_states/mod.rs`).
  - `folder_maps_name_real_files_f140`: `ui/properties/map_row.rs` (Stage
    6) was on no folder map. Not from O4. Named in
    `ui/properties/CLAUDE.md`; the sentry is in the lead gate list now.
- After the fixes: 121 gate files green, f140 and w0 green on their own,
  viz `--lib` 762, `rs_cam_mcp` 43, clippy clean, release build.
- Captures (release build): `o4_start_in_setup.png` (the app start: Setup,
  the guide with "Import a model" next, "+ Import model" in the rail) and
  `o4_open_with_model_in_toolpaths.png` (after `load_project` of the dome
  fixture: Toolpaths).
- Open: a test that builds `AppState::new()` with no workspace call now
  sits in Setup. Each such test passes, but a test that asserts an
  ABSENCE in Toolpaths can pass for the wrong reason. The nine bare
  `state.workspace = ..` writes that the agent listed are the first to
  move to `switch_workspace`.
- Open (not O4): at the app start the camera sits close to the empty
  100 x 100 stock, so the solid stock fills the lower half of the view.
