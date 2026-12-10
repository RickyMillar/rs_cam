# Core full gate triage (recovery8, 2026-12-10)

Input: `~/.cache/rs_cam_simperf/recovery8/01_core_full.log`. It has 76 failing
tests in 39 targets. The campaign range is `e2089b491..927153ddf`. The
first campaign code commit is `5fdc5b406`, and its `crates/` tree is equal to
`e2089b491`.

## 1. Recommendation

1. Fix 2 tests now. Both come from P2 `5dba09fff`: `carve_plan_stock` is a
   new `pub fn` with `&mut self`, and the two setter scans flag it.
2. Do not touch the 51 older reds. Each one was red before the campaign, or
   it reads code that the campaign did not change.
3. Run one baseline batch for the 23 undecided tests (section 4). It
   needs no code change.
4. Do not re-bless a golden until the batch gives its result.
5. A test-only edit fixes the campaign pair. The product code stays the same.

## 2. Decided design: the campaign pair

- [C] `crates/rs_cam_core/src/session/compute/simulation.rs:428`,
  `ProjectSession::carve_plan_stock`, `pub fn`, `&mut self`. Blame: line 428
  comes from `5dba09fff`.
- [C] The function writes the session only through
  `self.apply(Command::AdoptPlanStock(..))` (`simulation.rs:467`). Thus it
  is a compute door in the same way as `run_simulation_memoized`.
- [C] It has callers outside core: `crates/rs_cam_cli/src/project.rs:674`
  and two CLI tests. So `pub(crate)` does not compile. Do not choose it.
- Decision: add `"carve_plan_stock"` to `COMPUTE_DOORS` in both scans.
  Give it a comment: "P2: it carves the prior stock of a plan step and
  writes it through the `AdoptPlanStock` row; the CLI calls it."
  - `crates/rs_cam_core/tests/setters_are_crate_private_wp15b.rs`,
    `const COMPUTE_DOORS` (lines 95-105).
  - `crates/rs_cam_core/tests/setters_have_rows_wp15a.rs`,
    `const COMPUTE_DOORS` (lines 98-105).
  - Change "four" to "five" in the doc comment above each list and in
    the module doc of `setters_have_rows_wp15a.rs` (line 25).
- One owner: each list is the exemption rule of its own scan. Change the
  two lists together. Do not add a second list.
- The lead can choose a different design: a `Command` row that calls the
  carve. That moves a compute job into `apply`, and `run_simulation` does
  not do that. I do not recommend it.

## 3. Edit list

1. Edit `setters_are_crate_private_wp15b.rs` as in section 2.
   Gate: `cargo test -p rs_cam_core -q --test setters_are_crate_private_wp15b`.
2. Edit `setters_have_rows_wp15a.rs` as in section 2.
   Gate: `cargo test -p rs_cam_core -q --test setters_have_rows_wp15a`.
3. Gate: `cargo fmt --all -- --check`, then the full clippy line of root
   `CLAUDE.md`.

## 4. The deciding batch for the 23 undecided tests

- CAUTION: ask the operator before the run. The batch holds heavy binaries.
  Read `df` first: `STATUS.md` records 39 GiB written in 3 minutes by a
  heavy core build.
- Run the 15 target binaries of the undecided list (the three lists) on a tree
  whose `crates/` is equal to `e2089b491`. Use the same features as the
  gate: `--features heavy-tests,research,test-support`.
- Use the method of `CEILING_REPORT.md` step C. Copy each file that changed
  since `e2089b491` to a scratch folder. Write `git show e2089b491:<file>`
  over it. The set includes `tests/` files (the `4753548b8` signature
  edits), not only `src/`. Run the batch. Copy the files back with
  `command cp -f`, then `touch` and `cmp` each one. Do not use a worktree (the shared `target/`
  trap). Announce the run with `lane notice`. Nothing else may build or
  edit `crates/` during the run.
- Runner: `~/.cache/rs_cam_simperf/ceiling/base_HEAD/run.sh`, with a new
  `list.txt` and a new output folder. Add the features to its cargo line.
- Verdict rule for each test:
  - red with the same panic text (same numbers) at `e2089b491`: older;
  - green at `e2089b491`, or red with different numbers: campaign-caused.
    Then bisect `5fdc5b406..5dba09fff` (see the next point).
- [M] `ceiling/base_HEAD/summary.txt` (crates = `a70118968`, after P2,
  default features) already shows 7 of the 15 binaries red with the same
  test names (plus `simulation_issue_channel_m1`, now older). Thus a campaign cause can only be K0, K2, K1, A-evidence, P0,
  P1, D, W2.1, W2.2, A or P2, not a later step. Exception: the signature
  edits of `4753548b8`.

## 5. Sentry and injections

The sentry is the pair `setters_are_crate_private_wp15b` and
`setters_have_rows_wp15a`. Each injection must go red:

1. Add a new `pub fn set_probe(&mut self)` to `impl ProjectSession` in
   `session/mod.rs`. Both scans name it.
2. Remove `"carve_plan_stock"` from one list only. That scan names
   `simulation.rs:428` again.
3. Change a `pub(crate) fn` with `&mut self` of `impl ProjectSession` to
   `pub fn`, for example `bind_items` (`session/mod.rs:1061`).
   `setters_are_crate_private_wp15b` names it. (The scans have no check
   that each `COMPUTE_DOORS` name exists [C]; do not rely on one.)

## 6. Stop rules

- Stop if a fix needs a product-code change. Report to the lead.
- Stop if the baseline batch finds a test green at `e2089b491`. Report the
  test and the number. Do not re-bless.
- Do not re-bless G-OPGOLDEN, FM1, `perf_golden_*` or
  `transform_provenance_fingerprints` because of this triage.
- Stop if `cmp` after the restore shows any difference.

## The three lists

### Campaign-caused, must fix (2)

- `setters_are_crate_private_wp15b::every_session_setter_is_declared_crate_private`
  (P2 `5dba09fff`).
- `setters_have_rows_wp15a::every_public_setter_has_a_command_row`
  (P2 `5dba09fff`).

### Older, not ours (51)

- Core lib (7): `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`,
  `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`, the four
  `planner_sim_dexel_parity_*`,
  `column_deviations_pointwise_against_flat_model`.
- NotSet refusals (31): `derived_stepover_pr6a` (4),
  `drill_material_plumbing_f016` (3), `identity_setup_emission_frame_audit`
  (2), `lateral_setup_end_to_end` (3), `pencil_tip_float_channel_d1` (4),
  `pindrill_emission_frame_g_pindrill` (1),
  `safe_z_emission_frame_g_safez_local` (2),
  `unified_finish_dropped_band_finding_d1` (3),
  `unified_finish_tapered_end_to_end_m21` (7),
  `simulation_issue_channel_m1` (2).
- Goldens and pins (5): `every_op_keeps_its_toolpath`,
  `the_sim_subset_is_the_committed_csv_fm1`, `three_pass_full_dressups_fingerprint`,
  `arc_raster_full_dressups_fingerprint`,
  `production_unified_finish_output_is_byte_identical`.
- Same panic numbers in a pre-campaign record (2):
  `a_rapid_leaves_cut_depth_straight_up` (move 6930, 0.24951132908296492),
  `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` (12.544 mm).
- Feeds and LUT (3): `vendor_lut_sub_1mm` (2),
  `ipe_pocket_ships_its_computed_feed_above_the_floor_after_r4`.
- Other (3): `no_product_file_names_a_test_door`,
  `the_arms_are_actually_different` (scallop m4),
  `check6_every_schema_default_round_trips_and_every_driver_field_is_refused`.

### Undecided, with the deciding command (23)

The deciding command for all 23 is the one batch of section 4.

- `a_body_zone_meets_the_stock_p22_0c` (1)
- `a_buried_project_curve_is_named_w6_5` (1)
- `a_clearing_cut_holds_the_pass_load_g_adaptpassload` (1)
- `a_geodesic_arc_end_reads_the_stock_p22f2` (1)
- `a_larger_rest_consumer_tool_refuses_d53` (2)
- `a_rest_entry_does_not_peck_through_cleared_air_d55` (1)
- `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels` (1)
- `a_sample_states_its_cut_kind_p29_3` (2)
- `adaptive3d_emission_byte_parity` (5)
- `adaptive_plans_every_inset_piece_g_adaptpieces` (1)
- `every_wide_step_has_a_named_source_p22a` (1)
- `geodesic_adaptive_keeps_the_research_geometry_s7_4` (1)
- `layered_framework_owns_the_ladder_w3` (2)
- `perf_golden_depth_level_geometry` (1)
- `perf_golden_sim_metrics` (2)

The evidence leans to "older" for most of them, but it does not decide:

- [C] The campaign changed no file of `ops/`, `finish/`, `feeds/` or
  `dressup/` (code). It changed `session/compute.rs` (the prior-stock read
  and the transient-grid cap; see the evidence).
- [M] G-OPGOLDEN shows 36 rows identical to the pre-campaign log.
- [M] The job identity is `IDENTICAL` at each step.
- [C] The adaptive and adaptive3d planners and the rest-stock read
  (`session/rest_stock.rs`, P2) read the dexel stock. The campaign changed
  that stock.

## Evidence (for the lead)

### Sources

- [M] Failures: `recovery8/01_core_full.log`, extracted to one line each.
  Lines 4697-4721 hold the setter panics.
- [M] Pre-campaign lib reds:
  `~/.cache/rs_cam_simperf/base_nets/core_lib_red_at_head.txt`. It holds 8
  names, and the 7 lib reds of today are among them. It has names only, not
  messages. `K0_REPORT.md` "Open points" and its lib section: the same 8
  fail with the pre-K0 `radial_profile.rs`. `the_envelope_meets_its_time_budget`
  is green today.
- [M] G-OPGOLDEN pre-campaign: `base_nets/every_op_keeps_its_toolpath_g_opgolden.log`
  (2026-12-09 20:48). A regex extraction of the change rows of both logs
  gives 36 rows each, and the two sets are identical.
- [M] transform provenance pre-campaign:
  `~/.cache/rs_cam_mt/provenance_fingerprints_at_6205b7f0a.out` (commit
  `6205b7f0a`, 2026-12-08). The left/right values are identical to today:
  three_pass (65, 5195990521772487700) vs (62, 11149036718235479600);
  arc_raster (42, 15544411323994925142) vs (41, 9885381240452128106).
- [M] FM1: today "differences: 50". `BRIEF.md` §2 rule 1: "at `e038bb5d2`
  ... 50 FM1 values were red from before the fix". [C] The CSV
  `tests/fixtures/feeds_matrix_2026-09-23/matrix_2026-09-23_sim.csv` was
  last changed at `e038bb5d2` (before the campaign). [C] The test is
  `#[cfg_attr(not(feature = "heavy-tests"), ignore = ..)]`
  (`feeds_matrix_instrument_fm1.rs:1931-1934`). Thus the step gates of the
  campaign show it green: they run without `heavy-tests`. I did not compare
  the 50 cells one by one.
- [M] Mid-campaign baseline: `~/.cache/rs_cam_simperf/ceiling/base_HEAD/summary.txt`
  (crates = `a70118968` = `087682d3f`, after P2 `5dba09fff`, before
  `4753548b8`). 8 binaries are red with the same test names as today.
  `CEILING_REPORT.md` (gate A section): `adaptive3d_emission_byte_parity`
  is red in the same way at `087682d3f`, and also with only
  `adaptive3d/path.rs` at that tree. This proves only that the steps after
  P2 did not cause these reds.
- [M] `planning/feeds_contract_2026-11-03/KNOWN_REDS_TRIAGE.md` (2026-11-11)
  lists as known reds: `every_op_conforms_w4` check 6 (row 11),
  `setters_have_rows_wp15a` (row 15, an older stale-test red, now fixed),
  `vendor_lut_sub_1mm` (row 19), `_litmatrix_rubbing_floor_clamp` (row 20),
  `layered_framework_owns_the_ladder_w3` (row 21), the S11 group incl.
  `lateral_setup_end_to_end` (row 22), `adaptpassload` (row 23),
  `perf_golden_sim_metrics` (row 24), `adaptrapidlift` (row 25). I did not
  compare the messages of 2026-11-11 with today.
- [C] `planning/folder_notes/rs_cam_core__compute.md`: "`every_op_conforms_w4`
  check 6 is a known red (`contour_each_level` skips serialising its
  default)". Today's panic names `contour_each_level` too.

- [M] `a_rapid_leaves_cut_depth_straight_up`: the same text
  "[(6930, 0.24951132908296492)]" is in `KNOWN_REDS_TRIAGE.md:192`
  (2026-11-11) and `planning/adaptive_research_2026-10-23/P15_D_verify.md:123`
  (2026-10-28, "the SAME red as master").
- [M] `wanaka_e2e_chipload_gate`: `planning/feeds_contract_2026-11-03/handoff/WHAT_IS_DONE.md:181`
  (2026-11-06): "Back Rough: one sample at 12.544 mm axial DOC ... Older
  than the programme; first seen in the full gate of 2026-11-06".
- [M] Lib reds: `~/.cache/rs_cam_simperf/k0/core_lib.log` (2026-12-09 21:12,
  the K0 work tree before its commit) holds the same numbers as today:
  "worst 0.18873018", "8.98 mm", "3.52 mm", "1 of 1361". The panic line of
  `column_deviations_pointwise_against_flat_model` was `simulate.rs:3590`
  then and is `:3556` now (the file moved, the number did not).
- [M] Search for the other undecided panic numbers ("1.4442334175109863",
  "1.331434945323434", "14.44 mm from the material", "3 of 1426 cells",
  "29926.17", "3378.358", "2244082c8f811d8c") over `~/.cache/rs_cam_simperf`,
  `~/.cache/rs_cam_mt` and `planning/`: each hit is from 2026-12-10, after
  P2 (the `ceiling/` gate logs). No pre-campaign hit.
- [M] `perf_golden_depth_level_geometry`: the pre-campaign G-OPGOLDEN log has
  no Profile row, so it gives no proof for the profile arms. The test goes
  through the session door (`session_levels`) [C], and the campaign changed
  `session/compute.rs`. Thus it is in the batch.
- [M] A second gate log exists: `~/.cache/rs_cam_simperf/full_gate/gate.log`
  (written until 2026-12-10 18:37). This triage reads only recovery8.

### Session generation path (the NotSet rows)

[C] `git diff e2089b491 927153ddf -- crates/rs_cam_core/src/session/compute.rs`
has these code hunks only:
- `mod simulation_preflight` and `pub use simulation::PlanCarveReport`;
- `JobPhases` (about line 1061): the transient `TriDexelStock::from_bounds`
  cell goes through `GridCapRole::TransientGrid.capped_cell` (comment: "same
  bits");
- `build_sim_request`: `display_stride: 1` removed;
- `simulate_candidate_isolated`: an `Admission::under_policy_cap` argument;
- `ProjectSession` (about line 2879): the prior stock comes from
  `current_prior_snapshot` (P2), only for `reads_machined_stock()` sources.
No hunk touches the feeds or geometry resolve that writes
`Operation(NotSet(..))`. The `session/mod.rs` diff is the doc example, the
re-export list and the `plan_stocks` field. Thus the 31 refusals come from
code that the campaign did not change.

### Campaign source changes (core `src/`, without CLAUDE.md)

[C] `git diff --stat e2089b491 927153ddf -- crates/rs_cam_core/src`: 65
files. Planner files: `adaptive/mod.rs` (test only), `adaptive3d/level_contour.rs`
(test only), `adaptive3d/path.rs` (the ray API, and the
`GridCapRole::TransientGrid.capped_cell` of item A on the planner stock).
No file in `ops/`, `finish/`, `feeds/`, `tool_load/`, `limits/` or
`geometry/` changed, except CLAUDE.md files. `dressup/tests.rs` changed 2
lines. [C] No failing test file changed in the campaign, except the
`&MemoryRoom::UNLIMITED` arguments of `4753548b8` (a signature-only edit).

### Per-test table

Reads: S = source scan, G = golden or pin, T = toolpath or planner number,
F = feeds number, R = refusal before any simulation, Sim = simulation number.

| target | test | panic (file:line, message) | reads | verdict | evidence |
|---|---|---|---|---|---|
| lib | `a_fresh_level_cuts_the_band_of_a_sweep_region_p43` | adaptive3d/tests.rs:4367 "a sample cuts 8.98 mm deep; one Depth/Pass and the clearance are 3.5 mm" | T | older | on pre-campaign lib red list [M] |
| lib | `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44` | adaptive3d/tests.rs:3389 "a sample cuts 3.52 mm deep" | T | older | same [M] |
| lib | `planner_sim_dexel_parity_contour_parallel` | adaptive3d/tests.rs:1737 "INTERIOR divergence is 76.00x lopsided (bar 2.50x)" | Sim | older | same [M] |
| lib | `planner_sim_dexel_parity_contour_parallel_world_stock_declared` | adaptive3d/tests.rs:2439 "with the world stock footprint declared" | Sim | older | same [M] |
| lib | `planner_sim_dexel_parity_geodesic_adaptive` | adaptive3d/tests.rs:1786 "1 of 1361 sim_higher cells lie OUTSIDE the F-027 border-clear zone" | Sim | older | same [M] |
| lib | `planner_sim_dexel_parity_geodesic_adaptive_world_stock_declared` | adaptive3d/tests.rs:2439 "with the world stock footprint declared" | Sim | older | same [M] |
| lib | `column_deviations_pointwise_against_flat_model` | compute/simulate.rs:3556 "flat-endmill floor vs flat model must be pointwise-exact within 50um, worst 0.18873018" | Sim | older | same; same number in k0/core_lib.log [M] |
| _litmatrix_rubbing_floor_clamp | `ipe_pocket_ships_its_computed_feed_above_the_floor_after_r4` | :310 "the Ipe cell's row moved" | F | older | feeds/LUT untouched [C]; KNOWN_REDS row 20 [M] |
| a_body_zone_meets_the_stock_p22_0c | `a_shank_wider_than_the_cutter_meets_standing_wood` | :181 "the flutes cut the slot floor 1 mm at a time: [FluteOverreach ...]" | Sim | undecided | sim reads dexel [C] |
| a_buried_project_curve_is_named_w6_5 | `a_curve_under_the_rough_allowance_is_named` | :97 "measured 1.4442334175109863 mm" | Sim | undecided | depth read on stock |
| a_clearing_cut_holds_the_pass_load_g_adaptpassload | `a_straight_plunge_entry_is_exempt_only_leaving_its_hole` | :741 "sim-only samples over 0.5460 moved (move, sim, exact): []" | Sim | undecided | KNOWN_REDS row 23 [M] |
| a_geodesic_arc_end_reads_the_stock_p22f2 | `a_geodesic_arc_end_reads_the_stock` | :316 "uncapped clearing samples past c D ... (1122, 11.25, 7.5, 1.3314...)" | Sim | undecided | red at a70118968 [M] |
| a_larger_rest_consumer_tool_refuses_d53 | `a_larger_rest_consumer_tool_refuses` | :220 "wide channel: the Ø8 Inside inset keeps area" | T | undecided | rest read (P2 touched `rest_stock.rs`) [C] |
| a_larger_rest_consumer_tool_refuses_d53 | `the_read_doors_answer_as_generation_does_g_c` | :283 "Inside keeps area on the wide channel" | T | undecided | same |
| a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift | `a_rapid_leaves_cut_depth_straight_up` | :188 "sim-only rapid flags moved: [(6930, 0.2495...)]" | Sim | older | same text at 2026-10-28 and 2026-11-11 [M] |
| a_rest_entry_does_not_peck_through_cleared_air_d55 | `a_rest_entry_does_not_peck_through_cleared_air` | :191 "a rest entry pecked down through cleared air: up to 2 strokes at one site" | T | undecided | red at a70118968 [M] |
| a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels | `a_rest_adaptive_skips_the_cleared_levels_...` | :1314 "a cut at (-2.00, -12.00, -3.000) lies 14.44 mm from the material A left; the bound is 4" | T | undecided | red at a70118968 [M] |
| a_sample_states_its_cut_kind_p29_3 | `a_pocket_sample_states_its_cut_kind` | :243 "no sample of kind EntryApproach that removes material" | Sim | undecided | sim samples |
| a_sample_states_its_cut_kind_p29_3 | `a_shelf_sample_states_its_cut_kind` | :478 "non-vacuity: a link in an entry span" | Sim | undecided | sim samples |
| adaptive3d_emission_byte_parity | 5 tests (`contour_parallel_by_area`, `contour_parallel`, `contour_parallel_flat`, `geodesic_adaptive_boundary`, `geodesic_adaptive`) | :290 "case <name>: the emitted motion moved." | T | undecided | red at 087682d3f [M]; planner reads dexel [C] |
| adaptive_plans_every_inset_piece_g_adaptpieces | `default_cleanup_clears_both_lobes_under_a_helix_entry` | :319 "material stands above the floor in 3 of 1426 cells (worst 1.500 mm)" | Sim | undecided | red at a70118968 [M] |
| crease_own_region_pr6b | `production_unified_finish_output_is_byte_identical` | :612 "taper: got (2410, 0x5707...), pinned (957, 0x852b...)" | G | older | `finish/` untouched [C]; no sim |
| derived_stepover_pr6a | 4 tests | :225 "Operation(NotSet(NotSet { op: \"Unified Finish\", kind: Feeds ...}))" | R | older | refusal; no feeds/ops code change [C] |
| drill_material_plumbing_f016 | 3 tests | :140 "NotSet { op: \"Drill\", kind: Feeds, fields: [\"spindle_rpm\"] }" | R | older | same |
| every_op_conforms_w4 | `check6_every_schema_default_round_trips_...` | :1265 "the required param `contour_each_level` names no field the config holds" | S | older | known red in folder notes and KNOWN_REDS row 11 [M] |
| every_op_keeps_its_toolpath_g_opgolden | `every_op_keeps_its_toolpath` | :1538 "the generated toolpaths moved (36 changes)" | G | older | 36 rows identical to pre-campaign log [M] |
| every_wide_step_has_a_named_source_p22a | `every_wide_step_on_the_shelf_has_a_named_source` | :1098 "the island-foot case is gone: the known red flips" | Sim | undecided | red at a70118968 [M]; an inverted known red |
| feeds_matrix_instrument_fm1 | `the_sim_subset_is_the_committed_csv_fm1` | :1892 "the FM1 walk differs from .../matrix_2026-09-23_sim.csv" | G | older | 50 values red at e038bb5d2 (BRIEF) [M] |
| geodesic_adaptive_keeps_the_research_geometry_s7_4 | `geodesic_adaptive_plans_the_research_geometry` | :209 "island pocket, two levels: the geometry left the research arm's" | T | undecided | planner reads dexel [C] |
| identity_setup_emission_frame_audit | 2 tests | :142 "NotSet { op: \"3D Adaptive\", kind: Feeds }" | R | older | refusal [C] |
| lateral_setup_end_to_end | 3 tests | :380/:477/:547 "NotSet { op: \"Pocket\"/\"Drill\", kind: Feeds }" | R | older | refusal; KNOWN_REDS row 22 [M] |
| layered_framework_owns_the_ladder_w3 | `region_first_keeps_the_pocket_of_before_w3` | :165 "the Contour pocket changed" | T | undecided | red at a70118968 [M]; KNOWN_REDS row 21 |
| layered_framework_owns_the_ladder_w3 | `region_first_keeps_zigzag_trace_and_profile_of_before_w3_2` | :490 "changed: [zigzag, trace, profile tabs, profile tabs spring]" | T | undecided | same |
| pencil_tip_float_channel_d1 | 4 tests | :275 "NotSet { op: \"Waterline\"/\"Pencil Finish\", kind: Geometry }" | R | older | refusal [C] |
| perf_golden_depth_level_geometry | `depth_stepped_fingerprints_match_golden` | :333 "depth-stepped emission moved against the golden (2 arm(s))" (profile_L1, profile_L8) | G | undecided | profile arms; session door changed [C]; golden last at a8325cb6d (2026-10-16) |
| perf_golden_sim_metrics | `sim_metrics_3d_match_golden` | :1100 "moved against the Phase 0 golden (35 field(s))" | Sim | undecided | red at a70118968 [M]; KNOWN_REDS row 24 |
| perf_golden_sim_metrics | `sim_metrics_match_golden` | :1100 "(38 field(s))" | Sim | undecided | same |
| pindrill_emission_frame_g_pindrill | `pin_holes_land_where_the_stock_says_the_pins_are` | :112 "NotSet { op: \"Pin Drill\", kind: Feeds }" | R | older | refusal [C] |
| safe_z_emission_frame_g_safez_local | 2 tests | :163 "NotSet { op: \"3D Adaptive\", kind: Feeds }" | R | older | refusal [C] |
| scallop_candidates_m4 | `the_arms_are_actually_different` | :441 "RingLimit(RingLimitReached { max_rings: 50, rings_emitted: 51 ...})" | T | older | RingLimit from `3f56065c9` (2026-12-07) [C]; finish untouched |
| setters_are_crate_private_wp15b | `every_session_setter_is_declared_crate_private` | :291 "I read 1 public declaration(s): .../simulation.rs:428: pub fn carve_plan_stock" | S | campaign | line 428 from `5dba09fff` [C] |
| setters_have_rows_wp15a | `every_public_setter_has_a_command_row` | :377 "I read 1 setter(s) that no row calls: .../simulation.rs:428: carve_plan_stock" | S | campaign | same [C] |
| simulation_issue_channel_m1 | 2 tests | :207/:367 "NotSet { op: \"Pocket\", kind: Geometry, fields: [\"stepover\"] }" | R | older | refusal; red at a70118968 [M] |
| the_test_doors_are_gated_fld0405 | `no_product_file_names_a_test_door` | :590 "FLD-04 + FLD-05 ... `TierMap::label_at`" | S | older | flagged `export/runbook/scene.rs:390,392`, blame `fac782cff` (2026-11-23) [C] |
| transform_provenance_fingerprints | `arc_raster_full_dressups_fingerprint` | :470 "arc_raster geometry moved" | G | older | identical values at `6205b7f0a` [M] |
| transform_provenance_fingerprints | `three_pass_full_dressups_fingerprint` | :344 "three_pass geometry moved" | G | older | same [M] |
| unified_finish_dropped_band_finding_d1 | 3 tests | :202/:370 "NotSet { op: \"Unified Finish\" / \"Waterline\" }" | R | older | refusal [C] |
| unified_finish_tapered_end_to_end_m21 | 7 tests | :291 "NotSet { op: \"Unified Finish\", kind: Feeds }" | R | older | refusal [C] |
| vendor_lut_sub_1mm | `embedded_count_matches_after_expansion` | :171 "expected 502 embedded observations" | F | older | LUT untouched [C]; KNOWN_REDS row 19 [M] |
| vendor_lut_sub_1mm | `sub_1mm_tapered_ball_softwood_finish_matches` | :46 "expected the 1mm 2-flute ZrN v8 tapered row to win" | F | older | same |
| wanaka_e2e_chipload_gate | `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` | :319 "Back Rough peak axial DOC = 12.544 mm exceeds commanded DPP 3 mm + tolerance 0.5 mm" | Sim | older | same 12.544 mm in WHAT_IS_DONE.md (2026-11-06) [M] |

2 campaign + 51 older + 23 undecided = 76; the 31 NotSet tests sit in 10 targets.

### Alternatives for the campaign pair

- `pub(crate) fn carve_plan_stock`: rejected. `rs_cam_cli/src/project.rs:674`
  calls it [C].
- A `Command::CarvePlanStock` row: possible, but it runs a carve inside
  `apply`. `run_simulation` and `run_simulation_memoized` stay outside
  `apply` as compute doors [C]. The compute-door list keeps one rule for
  the three.
