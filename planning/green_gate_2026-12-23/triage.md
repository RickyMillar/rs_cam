# Triage of the 48 red core tests (2026-12-23)

Marks: [C] read in the code, [M] measured (a run or a campaign file), [I] inferred.
Runs: the built test programs of 2026-12-23, `target/debug/deps`, one at a time.

48 tests: 12 defect, 15 unclear, 13 old value, 8 test fixture. "Probable" and "candidate" do not meet rule 1 of the operator; a build of the old commit must prove them first.

| Test | Verdict | Cause | Commit | How sure | Section |
|---|---|---|---|---|---|
| `perf_golden_depth_level_geometry::depth_stepped_fingerprints_match_golden` | **defect** | A dropped open loop ends the pocket cascade; 3664 of 12068 moves stay and the core is not cut. (The profile arms: old value.) | `da4ed5efd` | very sure | G3-A, G3-B |
| `lib::a_fresh_level_cuts_the_band_of_a_sweep_region_p43` | **defect** | The planner stock blends, so a strip stays and is cut 8.98 mm deep. | shown by `73b6142d8`; the motion is older | sure (reveal), probable (cause) | G1-A |
| `wanaka_e2e_chipload_gate::wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` | **defect** | A strip is cut over its full height, 12.544 mm (the D-2 signature). | candidate `49a63308d` | defect sure, commit not | G1-A |
| `a_geodesic_arc_end_reads_the_stock_p22f2::a_geodesic_arc_end_reads_the_stock` | **defect** | An uncapped step cuts 11.25 mm wide at 7.5 mm deep. | candidate `e038bb5d2` | probable | G1-A |
| `lib::a_slot_narrower_than_the_field_is_cut_to_its_floor_p44` | **defect** | Same class as p43, 3.52 mm against 3.5 mm. | shown by `73b6142d8` | sure (reveal), probable (cause) | G1-A |
| `lib::planner_sim_dexel_parity_contour_parallel` | **defect** | The planner claims more removal than the simulation. | `e038bb5d2` | sure from the diff, not run | G1-A |
| `lib::planner_sim_dexel_parity_contour_parallel_world_stock_declared` | **defect** | The planner claims more removal than the simulation. | `e038bb5d2` | sure from the diff, not run | G1-A |
| `lib::planner_sim_dexel_parity_geodesic_adaptive` | **defect** | The planner claims more removal than the simulation. | `e038bb5d2` | sure from the diff, not run | G1-A |
| `lib::planner_sim_dexel_parity_geodesic_adaptive_world_stock_declared` | **defect** | The planner claims more removal than the simulation. | `e038bb5d2` | sure from the diff, not run | G1-A |
| `a_body_zone_meets_the_stock_p22_0c::a_shank_wider_than_the_cutter_meets_standing_wood` | **defect** | The finding `tool.flute_overreach` is false: a wall cell on the radius counts as a full column. | `e038bb5d2` | sure from the arithmetic, not run | G2-A |
| `a_rest_entry_does_not_peck_through_cleared_air_d55::a_rest_entry_does_not_peck_through_cleared_air` | **defect** (time only) | The entry pecks one stroke in air. | `e038bb5d2` or `226db817b` | probable | G2-A |
| `every_op_conforms_w4::check6_every_schema_default_round_trips_and_every_driver_field_is_refused` | **defect** (small) | The schema calls `contour_each_level` required, and the file omits it. | `e8072f172` | sure | Group 4 |
| `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels::a_rest_adaptive_skips_the_cleared_levels_and_cuts_only_where_material_stands` | **unclear** | A rest cut runs 14.44 mm from standing material, in air. | 4 candidates | not sure | G2-A |
| `a_larger_rest_consumer_tool_refuses_d53::a_larger_rest_consumer_tool_refuses` | **unclear** | The 8 mm tool finds no rest region in the wide channel. | `4221e321d` or `c708f25c2` | not sure | G2-D |
| `a_larger_rest_consumer_tool_refuses_d53::the_read_doors_answer_as_generation_does_g_c` | **unclear** | Same region, other door. | same | not sure | G2-D |
| `adaptive_plans_every_inset_piece_g_adaptpieces::default_cleanup_clears_both_lobes_under_a_helix_entry` | **unclear** | 3 cells hold slivers that the old stamp removed; probably old value. | `e038bb5d2` | probable | G2-B |
| `a_buried_project_curve_is_named_w6_5::a_curve_under_the_rough_allowance_is_named` | **unclear** | The depth reads 1.4442 mm, 0.056 mm less; probably old value. | 4 candidates | not sure | G2-B |
| `adaptive3d_emission_byte_parity::contour_parallel_by_area_emission_is_byte_identical` | **unclear** | The planner reads the blended stock; judge it after G1-A. | `e038bb5d2` | probable | G3-C |
| `adaptive3d_emission_byte_parity::contour_parallel_emission_is_byte_identical` | **unclear** | The planner reads the blended stock; judge it after G1-A. | `e038bb5d2` | probable | G3-C |
| `adaptive3d_emission_byte_parity::contour_parallel_flat_emission_is_byte_identical` | **unclear** | The planner reads the blended stock; judge it after G1-A. | `e038bb5d2` | probable | G3-C |
| `adaptive3d_emission_byte_parity::geodesic_adaptive_boundary_emission_is_byte_identical` | **unclear** | The planner reads the blended stock; judge it after G1-A. | `e038bb5d2` | probable | G3-C |
| `adaptive3d_emission_byte_parity::geodesic_adaptive_emission_is_byte_identical` | **unclear** | The planner reads the blended stock; judge it after G1-A. | `e038bb5d2` | probable | G3-C |
| `geodesic_adaptive_keeps_the_research_geometry_s7_4::geodesic_adaptive_plans_the_research_geometry` | **unclear** | Same cause as byte parity. | `e038bb5d2` | probable | G3-C |
| `transform_provenance_fingerprints::arc_raster_full_dressups_fingerprint` | **unclear** | 3 more moves, probably kept rest links; probably old value. | candidate `28a993585` | not sure | G3-D |
| `transform_provenance_fingerprints::three_pass_full_dressups_fingerprint` | **unclear** | 1 more move, same cause. | candidate `28a993585` | not sure | G3-D |
| `every_op_keeps_its_toolpath_g_opgolden::every_op_keeps_its_toolpath` | **unclear** (3 rows), old value (40 rows) | 40 rows are the new Unified Finish rings; `pencil/rest` has no first commit. | `3f56065c9`, `827dbe422` | probable | G3-E |
| `_litmatrix_rubbing_floor_clamp::ipe_pocket_ships_its_computed_feed_above_the_floor_after_r4` | **unclear** | A 6 mm row wins now, and the chip is 1.67 times higher; probably old value. | candidates `d82985059`, `b57dab8de` | not sure | Group 4 |
| `crease_own_region_pr6b::production_unified_finish_output_is_byte_identical` | old value | The mid-steep band has iso-field rings with more points; surface check still open. | `3f56065c9`, `827dbe422` | probable | G3-E |
| `layered_framework_owns_the_ladder_w3::region_first_keeps_the_pocket_of_before_w3` | old value | The ramp is 20 degrees, not 3; the hash also holds new fields. | `35f8e1a56`, `f9fb7a044` | probable | G3-B |
| `layered_framework_owns_the_ladder_w3::region_first_keeps_zigzag_trace_and_profile_of_before_w3_2` | old value | Same cause. | same | probable | G3-B |
| `feeds_matrix_instrument_fm1::the_sim_subset_is_the_committed_csv_fm1` | old value | Junction speeds, true engaged depth, a new finish depth finding. | `bd7769144`, `73b6142d8`, `dc3ae5cfb` | sure (measured) | G3-F |
| `perf_golden_sim_metrics::sim_metrics_match_golden` | old value | The stamp changed the stock readings; the entries are slower. | `e038bb5d2`, `f9fb7a044` | probable, very sure | G3-G |
| `perf_golden_sim_metrics::sim_metrics_3d_match_golden` | old value | The depth is the wood over the cutter; the stamp changed the volume. | `73b6142d8`, `e038bb5d2` | probable | G3-G |
| `a_clearing_cut_holds_the_pass_load_g_adaptpassload::a_straight_plunge_entry_is_exempt_only_leaving_its_hole` | old value | The 2 false alarms of the pin are gone. | unknown | value sure, commit not | G1-B |
| `every_wide_step_has_a_named_source_p22a::every_wide_step_on_the_shelf_has_a_named_source` | old value | An inverted known red: the bad case is gone. | unknown, after 2026-11-10 | value sure, commit not | G1-B |
| `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift::a_rapid_leaves_cut_depth_straight_up` | old value | The simulation flags one rapid; the exact check finds none in material. | unknown, before 2026-10-20 | value sure, commit not | G2-D |
| `project_curve_takes_a_lateral_offset_p35f::a_split_is_cut_piece_by_piece_with_a_warning_p35f` | old value | The label is "Project curve" now. | `b709aa436` | sure | G2-C |
| `a_project_curve_keeps_within_the_flute_length_p35g::the_switch_lifts_the_tool_out_of_the_flute_overreach_p35g` | old value | Same label. | `b709aa436` | sure | G2-C |
| `vendor_lut_sub_1mm::embedded_count_matches_after_expansion` | old value | 65 rows were added; the lib pin has 567. | `bd72997c9`, `910dcf6d5` | sure | Group 4 |
| `vendor_lut_sub_1mm::sub_1mm_tapered_ball_softwood_finish_matches` | old value | An operator ruling admits the SpeTool chart, and its row wins. | `2d0f7849f` | sure | Group 4 |
| `lib::column_deviations_pointwise_against_flat_model` | test fixture | The filter takes a ramp column as a floor column; the simulation is exact. | not found | cause sure, commit not | G2-C |
| `a_sample_states_its_cut_kind_p29_3::a_pocket_sample_states_its_cut_kind` | test fixture | No approach sample removes material now; the claims pass. | `e038bb5d2` | probable | G2-B |
| `a_sample_states_its_cut_kind_p29_3::a_shelf_sample_states_its_cut_kind` | test fixture | Same, for a link in an entry span. | `e038bb5d2` | probable | G2-B |
| `simulation_issue_channel_m1::engagement_is_unmeasurable_below_the_fresh_material_floor` | test fixture | The entries are ramps now, so the one engaged plunge is gone. | candidates `35f8e1a56`, `951cae27d`, `e038bb5d2` | probable | G2-B |
| `one_vbit_shape_owner_g_vflattip::no_file_computes_the_vbit_shape_outside_its_owner` | test fixture | The scan reads the floor line of a tapered ball as a V-bit. | `2274ddea4` | sure | Group 4 |
| `the_test_doors_are_gated_fld0405::no_product_file_names_a_test_door` | test fixture | A local variable has the name of a test door. | `fac782cff` | sure | Group 4 |
| `fresh_generation_ignores_simulation_b19::a_fresh_op_generates_the_same_moves_before_and_after_a_simulation_b19` | test fixture | A batch run records no snapshot that nobody reads. | `a21477cbc` | sure | Group 4 |
| `lib::the_envelope_meets_its_time_budget` | test fixture | A wall-clock limit fails under the load of the full run. | none | sure | Group 4 |

Builds that settle most open rows (each commit against its parent):

1. `e038bb5d2`: parity (4), p22f2, p22_0c, d55, restlevels, adaptpieces, w6_5, p29_3 (2), m1, byte parity (5), s7_4, both simulation goldens.
2. `28a993585`: the two transform fingerprints.
3. `3f56065c9` and `827dbe422`: crease and the Unified Finish rows of opgolden.
4. `4221e321d` and `c708f25c2`: d53 (2).
5. `73b6142d8`: p43, p44.


## Group 1: depth and load

### G1-A. The planner stock blends; it reads less stock than there is (8 tests)

What the code does:

- [C] The simulation opens a replay record for each toolpath (`dexel_stock/simulation.rs:167` and `:550`, `begin_toolpath`). `dexel_stock/stamping.rs:993` `cut_cell` then cuts a partly covered cell to the area mean of its 16 sub-samples. A second stamp at the same place changes nothing.
- [C] No code in `adaptive3d/` calls `begin_toolpath`. `cut_cell` takes the `None` arm: each stamp blends the cell again, so n partial stamps leave (1-f)^n of the height. A strip beside the cutter disappears from the planner stock and stays in the wood.
- [C] `adaptive3d/mod.rs:549` `stock_top_z_at` is `ray_top`, the blended value. The wall line on fresh stock (`level_contour.rs:983`, `WallRule::FreshStock`), the held-stock test (`:1105`) and the one-pass rule (`one_pass.rs:158`) read it.
- [C] The strip pass on remaining stock has the correct read already (`StripTops`, `level_contour.rs:1405`, phase P45). The fresh path does not use it.

Evidence for each test:

| Test | Reading [M] | What it shows |
|---|---|---|
| `planner_sim_dexel_parity_*` (4) | 717, 128, 1361 and 225 cells differ; in all of them the planner claims more removal than the simulation; worst 8.516 mm | `e038bb5d2` corrected the simulation stamp only. Before it both sides blended in the same way. |
| `a_fresh_level_cuts_the_band_of_a_sweep_region_p43` | 8.98 mm, limit 3.5 | The P43 note, section 10.0, names this mechanism at a throat of 20.5 mm (7.79 mm). A trial with `conservative_top_at` gave 3.75 mm. |
| `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44` | 3.52 mm, limit 3.5 | Levels 4, 1, 0.5. The floor level cuts from 4 to 0.5, so level 1 left a strip [I]. Small, same class. |
| `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` | 12.544 mm at (63.81, 28.07, 9.00); Depth/Pass in the file 3.456; stock top 25 | 25 - 3.456 - 9 = 12.544. The first level cut the strip. No later level did. The last level then cut it over its full height. One sample, 4.665 mm3. |
| `a_geodesic_arc_end_reads_the_stock_p22f2` | move 1122: width 11.25 mm at 7.5 mm deep, removal ratio 1.33 | A fed step with no feed cap cuts wider than `c D` 6.528 + 2.250. The removed volume agrees, so the cut is real. That the planner read is the cause is [I]. |

Which commit made each one red:

- Parity (4): `e038bb5d2` (2026-12-08). Sure from the diff; not run. Proof build: `e038bb5d2^` against `e038bb5d2`.
- p43, p44: `73b6142d8` (2026-11-25). It changes only the depth reading, and its message says that the G-code is identical. So the deep cut is older than the red. Proof build: `73b6142d8^` against `73b6142d8`.
- wanaka: green at `c3808eb04` (3.456 mm, 2026-10-20), red on 2026-11-06. Candidate `49a63308d` (the fixture changed to `geodesic_adaptive`). Not proven.
- p22f2: green on 2026-11-10 (P22b.md), red in the first log of December. Commit unknown.

**Is it D-2?** The effect is the same: a strip stays on each level and a later level cuts it over its full height. The wanaka sample is a clear D-2 case. The cause above also fits D-2, because D-2 occurs on fresh stock with both strategies. That it is the ONLY cause of D-2 is not proven. D-6 has another cause (the boundary clip clears the planner stock).

**Is it the descent clamp or a refused core entry?** No, for p43, p44, p22f2, wanaka and D-2. The lead found the clamp as the cause of wide deep cuts on `nz_wanaka_wide_r2_r1_c025.toml`. That is a second, separate defect.

- [C] `clamp_descents_to_limit` (`adaptive3d/path.rs:2313`) and `core_entry_refused` (`adaptive3d/clearing.rs:1270`) act only when `tool::body::core_of` gives a core. For a bare shape it gives `None` (`tool/body.rs:499`).
- [C] p43 uses `FlatEndmill::new(18.0, 25.0)`, p44 uses `flat_cutter()`, and p22f2 uses `FlatEndmill::new`. All three are bare shapes.
- [C] All 12 tools of the wanaka fixture state `centre_cutting = "yes"`. The D-2 command states `--tool-set centre_cutting=yes`.
- [M] p43 and p44 gave the same 8.98 and 3.52 mm on 2026-12-10 (`~/.cache/rs_cam_simperf/recovery8/01_core_full.log`). `29f1ddeff` and `363f39f98` are of 2026-12-20.

So a correction of the clamp does not make these tests green, and G1-A does not correct the clamp. A tool that does not cut at its centre can have both defects.

Smallest correct change:

1. Give the planner stock the replay record. Owner: the place in `adaptive3d/clearing.rs` that makes `material_stock`; the rule stays in `cut_cell`. The parity tests are the sentry.
2. Run p43, p44, wanaka, p22f2 and the D-2 commands again. An area mean still lowers the top of a cell that holds a thin strip. So step 1 alone possibly does not make p43 green.
3. If a red stays, the fresh wall line reads the cell-centre bound of `StripTops`. Do not add a second reader.

This change moves the motion of each 3D Rough. Do it before any re-bless of an `adaptive3d` golden. Do not widen the limits of p43, p44 or wanaka.

### G1-B. Two pins that are old because the bad case is gone

- `a_straight_plunge_entry_is_exempt_only_leaving_its_hole`: [M] 0 of 15766 samples are over the bound, peak 0.5000. The pin wants 2 false alarms of the simulation. The assertion before it (no real overload) passes. Zero false alarms is the correct value. On 2026-11-09 the same test showed a real "Residue mop" overload (0.94 of D, moves 2810 and 6159); that is gone too. The test was red already at `c6826ad05` (2026-11-03, `planning/feeds_contract_2026-11-03/STATUS.md:460`). The commit that gave 0 is not known, so rule 1 of the operator is not met. Bisect from `90e03440b` to `e038bb5d2` before the pin changes. Change then: `PLUNGE_SIM_ONLY_FLAGS` = 0.
- `every_wide_step_on_the_shelf_has_a_named_source`: an inverted known red. Its text says what to do when the case goes: assert that `unnamed` is empty. [M] The row "OTHER" now has 0 samples past both cells (6 on 2026-11-09, removal ratio 0.10, P22a.md). The commit is not known; it is after 2026-11-10 (P22b.md shows a pass).


## Group 2: material or motion in the wrong place

I ran each program of this group once from the built files. Each one gives the failure of the gate.

### G2-A. A partly covered wall cell stands at its area mean, and a reader takes it as a full column (p22_0c, d55, restlevels)

`e038bb5d2` gives a partly covered cell the area mean of its 16 sub-samples. Before, repeated stamps wore the cell away. So a wall cell now stands high beside each cut. That is the correct volume. A reader that takes the full cell by its centre then finds wood where the cutter passes.

- `a_shank_wider_than_the_cutter_meets_standing_wood_p22_0c`: **defect** (a false `tool.flute_overreach`). [C] `stock/contact.rs` `zone_sample` takes each column with its centre inside or on the outer radius (1.5 mm). A column with its centre exactly on the radius is half covered. After layer 11 its mean top is (8 x 20 + 8 x 9) / 16 = 14.5 mm. The tip is at 8.0 mm, so 6.5 mm of wood stands over it. The flute is 6.0 mm. [M] The test reports exactly 6.5 mm at moves 24 and 25. Commit `e038bb5d2`: sure from the arithmetic and the diff, not run on the old build.
  - Smallest change, owner `stock/contact.rs`: the flute-top probe reads only columns that lie fully inside the outer radius. Both readers (drill flute overreach, `flute_top_zone`) use that one rule. Risk: thin wood at the edge of the radius is then not seen; state that in the doc comment.
  - Sentry: this test, and a case where wood stands well inside the radius and the finding must fire.
- `a_rest_entry_does_not_peck_through_cleared_air_d55`: **defect**, time only. [C] `adaptive3d/clearing.rs:1130` takes `contact_z` from `max_top_z_in_disc`, and `path.rs:210` starts the peck there. [M] One site has 2 strokes from 10.5 mm; the pin is 1. The test was green on 2026-11-25 (`be6dfe3b9`) and red on 2026-12-10. That a mean wall cell of the 7 mm slot raises `contact_z` is [I]. Commit: `e038bb5d2` probable, `226db817b` possible. The change is the G1-A change plus one rule for a partial cell in the disc read.
- `a_rest_adaptive_skips_the_cleared_levels_and_cuts_only_where_material_stands`: **unclear**. [M] In the arm with shift 10, a cut at (-2.00, -12.00, -3.000) is 14.44 mm from the material that operation A left; the limit is 4 mm. The tool cuts air, it does not cut the part. Candidates: `ef7e75977`, `87bc0bb17`, `e88fe9491`, `e038bb5d2`. Compare builds before a pin changes.

### G2-B. The old stamp hid a small remainder (adaptpieces, w6_5, p29_3, m1)

- `adaptive_plans_every_inset_piece_g_adaptpieces`: **unclear**, probably old value. [M] 3 of 1426 cells and 3 of 1437 cells stand 0.375 to 1.500 mm high under the default helix entry. All heights are multiples of 3/16 mm, the step of a 16-sample mean of a 3 mm depth. So slivers narrower than a cell stand there, and the old blend removed them [I]. The slivers are real if this is correct. The operator decides if the helix default may leave them. Commit `e038bb5d2`: probable.
- `a_buried_project_curve_is_named_w6_5`: **unclear**, probably old value. [M] The deepest engagement is 1.4442 mm; the test wants the leave (0.5) plus the depth (1.0) less the floor. The finding still fires. A sloped stamp now writes the lowest cutter surface, so the prior rough leaves about 0.056 mm less [I]. Candidates: `e038bb5d2`, `35a0e978a`, `8f1b52170`, `29583e163`.
- `a_sample_states_its_cut_kind_p29_3` (2 tests): **test fixture**, probable. The claims on the kinds pass; only the check "the fixture has such a sample" fails. [M] No `EntryApproach` sample removes material (pocket), and no link in an entry span does (shelf). An approach moves through air above the entry, so 0 is the expected value [C, `P29-3_DESIGN.md:64`]. Commit `e038bb5d2`: probable. Change, owner the test: assert the kind on all samples, or make a fixture where the approach touches wood.
- `engagement_is_unmeasurable_below_the_fresh_material_floor` (m1): **test fixture**, probable. [M] 0 engaged samples; the pin is 1, one vertical plunge of a pass 0.02 mm deep. The entries are ramps now, and the one vertical move reads 0. Candidates: `35f8e1a56` (default ramp angle), `951cae27d`, `e038bb5d2`. The built program holds debug prints of another agent, so another agent works on this test.

### G2-C. The label and a wrong column filter (p35f, p35g, column deviations)

- `p35f` and `p35g`: **old value**. The tests search for "Project Curve"; the product prints "Project curve". Commit `b709aa436` (2026-12-15, noun-first labels), sure. `compute/catalog/tests.rs:606` pins the new label. Change, owner the tests: read the label from the registry.
- `column_deviations_pointwise_against_flat_model`: **test fixture**. The request is one sloped feed from (0, 0, 10) to (10, 0, -1) with a flat tool of 6 mm. The column (7, 1) is 3.162 mm from the end centre, outside the last disc. The trailing edge crosses it at x = 9.8284, where Z = -0.81127. The deviation is 0.18873 mm. [M] The test reports 0.18873018. So the simulation is exact, and the filter `|dev| < 0.5` takes a ramp column as a floor column. The commit is not found (between 2026-07-09 and 2026-11-09). Change, owner the test: judge only the columns inside the end disc.

### G2-D. The rapid flag and the wide channel (adaptrapidlift, d53)

- `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`: **old value**. [M] The exact check finds 0 of 593 rapids in material. The simulation flags one (move 6930), and its exact clearance is 0.2495 mm. The motion is correct; the simulation check reads a wall cell too close. The text is the same since 2026-10-20 (`DEFECTS.md:36`). Commit unknown, so rule 1 is not met. Change: name this move in `SIM_ONLY_FLAGS`, or make the rapid check use the exact clearance.
- `a_larger_rest_consumer_tool_refuses_d53` (2 tests): **unclear**. [M] The 8 mm tool finds no rest region in the wide channel. The message of `be6dfe3b9` (2026-11-25) says that the test was red before that commit, "not traced", and suspects P45 or P46. Candidates: `4221e321d` (P45) and `c708f25c2` (P46) first, then `4586e9bb7`, `9b5819afd`. `e038bb5d2` is later, so it is not the first cause. If the source rough now cuts the floor of the wide channel, the fixture has no wide rest and the test needs a new fixture. If the region is lost, it is a defect. The test must print the region area first.

## Group 3: goldens and fingerprints

No test program of an old commit exists. So a commit is "sure" here only when a log or a commit message measures it, or when the numbers agree exactly.

### G3-A. DEFECT: a pocket loses its inner rings (`perf_golden_depth_level_geometry`, pocket arms)

The two pocket arms of the test go from 12068 to 3664 moves and from 96544 to 29312 moves. This is lost cutting, not a better path.

- [M] On 2026-12-20 at 19:58 the same test was red only for `profile_L1` and `profile_L8` (`/tmp/claude-1001/s/949112028092/scratchpad/baseline/head_gate.log:1212`). In the work tree of the ring fix at 23:34 the pocket arms are red too (`gates/rbatch_7.log:118`, same scratch folder).
- Commit `da4ed5efd` (2026-12-20, G-RINGCAP), very sure. The old red of the profile arms hid the new red. The gate table of `ringfix_report_2026-12-20.md` calls the test "in the baseline".
- [C] `polygon.rs:891` `close_small_gap` returns `None` when the gap of an open loop is larger than `FlattenPolicy::UNTOLERANCED_MM` (0.010 mm, `:1535`). `keep_valid_loops` (`:975`) then drops the loop as if it had collapsed. `ops/pocket.rs:320` ends the cascade when `rings.is_empty()`.
- The pocket stops after about 3 of 10 rings. A core stays uncut [I, from the move ratio; I did not measure the area].
- [C] `truncated_core_mm2` stays `None` in this case. The only sign is one `geom.offset_library_failure` finding.
- Section 2 of the same report saw a loss from 8 to 3 rings, and repaired only the gaps up to 0.010 mm.

Smallest correct change, owner `polygon.rs`:

1. A broken open loop is not an empty result. The offset repairs the loop or tries again, and it gives the caller a separate "failed" state.
2. The pocket always records the standing area in `truncated_core_mm2` when the cascade stops before a true collapse.
3. Keep the drop of an inverted loop. It stops a cut up to 19.46 mm outside the walls. Do not revert `da4ed5efd`.

Sentry: the two pocket arms with their OLD golden, and a swept-area check on the 1400-vertex ring of this test. The G-RINGCAP sentries stay green. The scallop and adaptive cascades use the same offset. I did not check them.

**Do not bless the pocket arms.** A bless makes the loss permanent.

### G3-B. A field that is not geometry moved the hash (profile arms, `layered_framework_owns_the_ladder_w3`)

[C] `tests/common/fingerprint.rs:44` hashes the `Debug` text of each move. That text holds the intent, the feed and the feed cap.

- Profile arms (the same test as G3-A): the count is equal and the hash differs. **Old value.** Commit `6e1e5a731` (intent `FinishingCut` to `ClearingCut`), probable; its opgolden change moved only `moves_hash`, and the G-code stayed byte-equal. `5d700703a` and `c0db8dcb6` also add fields.
- w3 (2 tests): **old value**, probable. Contour goes from 232 to 172 moves and Zigzag from 312 to 240.
  - The count: `35f8e1a56` (ramp angle 3 to 20 degrees, an operator ruling), probable. The message of `b9c2fe66e` proves the same cause for the 2D simulation golden: a stated ramp of 3 degrees gives the old golden back.
  - The hash alone: `c0db8dcb6`, `5d700703a`, then `f9fb7a044`.
  - Independent check before the re-pin: state a ramp of 3 degrees in the fixture. The counts 232 and 312 must return. If they do not, the cause is wrong.

Smallest change, owner `tests/common/fingerprint.rs`: hash the geometry of the moves apart from their fields. Re-pin w3 after the G3-A correction.

### G3-C. The adaptive 3D goldens follow the planner stock (byte parity, 5 tests; `s7_4`, 1 test)

**Unclear. Do not bless before the G1-A correction.** The planner reads the blended stock, and these goldens record what it then plans.

- [M] Moves: by_area 382 to 371, contour_parallel 421 to 410, flat 1124 to 1123, geodesic_boundary 864 to 841, geodesic 1455 to 1439. In s7_4: 958 (hash only), 1970 to 1967, 1028 to 1026, and 0 as before. The pin 0 for "channel, two levels" is old and is not a red.
- The adaptive3d sentries were green on 2026-11-22 (the P46 note) and red on 2026-12-10. `e038bb5d2` is probable. It is the only candidate in that window that can touch all the cases, and it blessed the opgolden arms `adaptive3d/{by_area_helix_cp,fresh,ramp_geodesic,rest}` in the same commit.
- After G1-A: run the parity tests first. If they are green, the planner stock is correct. That is the independent check. Then bless with both commits named.

### G3-D. Rest links and arcs (`transform_provenance_fingerprints`, 2 tests)

**Unclear**, probably old value. [M] arc_raster gives 65 moves (pin 62), three_pass gives 42 (pin 41). Both were already so at `6205b7f0a` (2026-12-08). The last correct pins are of 2026-11-15. Best candidate: `28a993585` (G-LINKKEEP: the merge and the arc fit keep a recorded lifted link whole, so more moves stay) [I]. Others: `226db817b`, `1d168f71c`, `951cae27d`. Compare `28a993585^` with `28a993585`. The added moves must all lie on a recorded link.

### G3-E. The Unified Finish rings (`crease_own_region_pr6b`, `every_op_keeps_its_toolpath_g_opgolden`)

- crease: **old value**, probable, in two steps [M]. Pin 957 / 660 moves (taper / ball); then 2410 / 828; since the evening of 2026-12-20, 2668 / 913.
  - Step 1: `3f56065c9` (G-RINGLIMIT, an operator ruling: the mid-steep band uses the iso-field rings), probable.
  - Step 2: `827dbe422` (G-SEEDRING: more points on the seed ring), probable.
- opgolden: 43 changes [M]. They are exactly the 43 rows of `seedring_fix_report_2026-12-20.md`, section 11.10, and `da4ed5efd` moved none.
  - 40 rows are in `unified_finish/{claims,fresh,no_c2_no_hookup,rest}`: **old value**, probable, the same two commits. The lead left them unblessed on purpose.
  - 3 rows are in `pencil/rest` (cutting length 1421.249 to 1402.04 mm): **unclear**. This arm was red before 2026-11-03, so its first commit is not known. `226db817b` and `e038bb5d2` moved it again.

Independent check: no point of the new rings lies under the drop surface of the tool. The scripts exist (`planning/territory_finish_2026-12-20/seedring_fix/diff_golden.py` and `classify_lower.py`). They ran for `claims_rest_clip` and the scallop arms. Run them for the four arms above and for the two crease tools. Then do a field-only bless. The text of the crease pin ("H2.4 must not move a single emitted move") needs a new claim, because two later rulings moved it.

### G3-F. FM1: three named commits, each one measured (`feeds_matrix_instrument_fm1`)

**Old value**, sure. [M] `planning/multitool_2026-11-26/fm1_attribution/ATTRIBUTION.md` ran each commit: `bd7769144` moved 5 values (junction speeds), `73b6142d8` moved 40 (the engaged depth is the wood over the cutter), and `dc3ae5cfb` moved 18 (ids and severities of the finish depth finding). The sum is more than the 50 of today: `e038bb5d2` blessed its own values later, and a value can move twice [I].

The new depth is the correct one: it states the wood that stands over the cutter. It is larger, for example 7.196 to 7.999 mm for the Scallop ball. Bless the CSV with these three commits in the message.

### G3-G. The simulation metrics (`perf_golden_sim_metrics`, 2 tests)

- 2D, 49 fields, **old value**, two causes:
  - 38 fields were red on 2026-12-10. The run times agree with the golden (the Pocket cuts for 137.0035 s in both). Only stock readings moved. So the motion is the same and the stamp changed: `e038bb5d2`, probable.
  - 11 fields came on the evening of 2026-12-20. The Pocket total is 14.835 s longer, and its helix time is 14.835 s longer. The Zigzag total and helix are both 22.104 s longer. So only the entries are slower: `f9fb7a044` (the entry feed rule), very sure. The ring loss of G3-A is not in this golden.
- 3D, 35 fields, **old value**, probable. No run time moved. The depth fields come from `73b6142d8`, the engagement and the volume from `e038bb5d2`.
  - The operator must see one number before the bless: the peak axial depth of the Waterline arm reads 6.72 mm (it read 3.93 mm). The motion is not new. The reading is.

Sentry for both: a bless only from the build that has the named commits, field by field.

## Group 4: data, text and structure

- `vendor_lut_sub_1mm` (2 tests): **old value**, sure.
  - Count 502 to 567: `bd72997c9` added 12 rows (P16) and `910dcf6d5` added 53 (P24a). The lib test `test_embedded_loads_all_observations` reads 567 already. Delete this copy, so that one test owns the count.
  - Winner: the SpeTool row `1000-2f` in place of the Amana ZrN v8 row. Commit `2d0f7849f` (P23c, an operator ruling). `1a34bc612` proved it on two sibling tests: rule off gives green, rule on gives red. The new row has the lower chip of two exact rows (0.0254 mm), so it is the safe side. The name `d82985059` in KNOWN_REDS is wrong.
- `_litmatrix_rubbing_floor_clamp`: **unclear**, probably old value. The Ipe 6 mm cell reads `amana-flat-hardwood-pocket-6000-2f-spektra`; the pin is the 6.35 mm compression row. A row of the exact diameter is the better source, and `explainer_p13c/assert_claims.py:182` asserts the same row at 6 mm. But the point rises from 0.048864 to 0.081627 mm per tooth, 1.67 times, in the hardest wood of the table. The row moved twice (first to a Freud row, `STATUS.md:463`). Candidates for the last step: `d82985059`, `b57dab8de`. The doc of the file forbids a blind bless: derive the three constants again, and let the operator see the 1.67.
- `one_vbit_shape_owner_g_vflattip`: **test fixture**, sure. The scan finds `tan` in `tool/mod.rs` `ProfileFloor::Line` (`2274ddea4`). That line is the floor of a tapered ball, not a V-bit. Change: one entry in `ALLOWED` with this reason.
- `the_test_doors_are_gated_fld0405`: **test fixture**, sure. A local variable `label_at` in `export/runbook/scene.rs:397` (`fac782cff`) has the name of the test door `TierMap::label_at`. Change: rename the variable.
- `every_op_conforms_w4` check 6: **defect**, small, sure. [C] `compute/operation_configs.rs:1950` `contour_each_level` is absent from the saved file when it is false, but the schema calls it required. Commit `e8072f172`. Change: `#[param(help = HELP_CONTOUR_EACH_LEVEL, optional)]`, as `cut_past_open_sides` has. This test is the sentry; run the MCP schema pins too.
- `the_envelope_meets_its_time_budget`: **test fixture**, sure. [M] 348 ms in the full run; alone it passes. The load of the parallel tests is the cause, and no commit is. Change: count the evaluations, not the wall time.
- `fresh_generation_ignores_simulation_b19`: **test fixture**, sure. Since `a21477cbc` a batch run keeps only the stock grids that an entry reads. Both pockets of the fixture are fresh, so no snapshot exists. The panic is the check on the fixture, before the claim. So the claim is not tested today. Change: run the simulation of the fixture with `SimReadsKind::Viewer`.

## Three more red tests (lead check, 2026-12-24)

The agent of repair 6a found three red tests that this list does not hold. The lead ran the job of each test
through the CLI builds of the repairs (after repair 2, after repair 3, and after repairs 3b, 3f and 4).
Repair 6a causes none of them.

| Test | Class | Cause and evidence |
|---|---|---|
| `a_job_with_each_finding_exports_and_names_it_k6::a_ramp_that_rubs_is_red_in_the_drawer_and_writes_no_export_warning_k6` | old expected value | `ab2d7d13d` moved the top feed from 1342 to 2100 mm/min. Test binaries of 2026-12-23 20:06 and 21:30 pass. The lifted moves are the last ring (2 mm square). An independent replay (cell 0.05 mm) finds 0.0000 mm3 of wood on each move of that ring, so it is air and has no chip limit. The feed climbs from the ramp feed: 500 + 200 mm/min per mm x 2 mm per move = 900, 1300, 1700, 2100. New value: 2100, 3 of 16 moves. |
| `readiness_shows_the_limits_g_readylimits::readiness_paints_one_row_per_limit_g_readylimits` (viz) | wrong expectation | Red before the repairs of this week: the entry row reads 44 % under the rubbing floor in a build of the same job from each repair. The page shows the worst row per LIMIT (its own doc, V3). The test says "one toolpath, so each row is its own worst". That is false when the body and the entry have a row of the same limit. The test must fold the rows by limit, as the page does. (Inference: no old test binary exists.) |
| `a_mesh_model_gives_its_part_outline_ra::the_default_mesh_profile_cuts_the_outline_to_the_bottom_ra` (feature `step`) | defect of group E, or a wrong bound | The same nearest distance (2.990 mm for a 3 mm radius) in each build. A chord of the round corner cuts inside its arc: 0.47^2 / (8 x 3) = 0.009 mm. The full gate does not build the feature `step`, so no gate showed it. Decide it with repair 10 (E-1, E-2, E-3): the test bound must be the stated tolerance of the offset. |
| `no_surface_matches_a_limit_p29_10` (viz) | defect, small, of the browser UI | `ea7b5a6d3` added `crates/rs_cam_viz/src/web/load.rs:34` `metric_word`: it matches the limit kinds and writes its own chart words. The rule: a surface reads the text of the core row. The commit of the browser UI did not run this test. Change: the core gives the short word of a metric, and the page reads it. |

## Expected values that a repair changed (the list for the operator)

| Test | Old claim | New claim | Cause | Why the new claim is correct |
|---|---|---|---|---|
| `a_pocket_feeds_its_slot_first_ring_unlifted_p23d`, claim 4, Zigzag arm (now claim 5) | a zigzag Pocket has no feed cap | the first row of each level has the slot feed as its cap; no other row has a cap | G-ZIGZAGSLOT (repair 3g, 2026-12-24) | P23d named this row as an open item. Two independent replays of the G-code find the full tool width on that row (88 mm in the square, at F1000 before and F600 after) |
| `test_embedded_loads_all_observations` | 567 rows | 651 rows | row 15 (2026-12-25) | 84 printed Onsrud 52-200 rows; the lead compared each one with an independent copy of the chart: 0 differences |
| `a_tie_takes_the_lower_chip_and_names_both_rows_q3` | the tie is in the store | the test makes the tie in a copy of the store; all old assertions stay. A new test holds the row of the real store | row 15 | the old tie came from a stored flute count of 2 for 60-200; the catalogue prints three |
| `a_winner_outside_the_band_still_ships_under_an_exact_member_p23c` | cell: Profile, 3.175 mm, white oak | cell: Pocket, 3.0 mm, ipe | row 15 | the old cell now has an exact row as winner; the assertions stay |
| `the_spindle_power_binds_and_names_the_curve_k2b` | 15 mm deep, 8 mm wide | 18 mm deep, 10 mm wide | row 15 | the plain row has a lower chip than the rougher row, so a larger cut is necessary to reach the power limit |
| `the_size_law_stays_inside_the_measured_band_on_the_industrial_rows_p13` | 33 groups, slope 0.5701, band 1.103 to 1.752 | 38 groups, slope 0.5067, band 1.123 to 1.831 | row 15 | the lead calculated it again in Python: without the 52-200 rows the old figures come back. Each ratio stays above 1. The product does not use the slope |
| `matrix_2026-09-23.csv` | - | 47 of 1000 cells change, no status change | row 15 | 41 cells read a 52-200 row; 6 change text only |
| `mcp_wire_surface.json` | - | the texts of `match_chart` and `rpm_ceiling` | rows 15 and 15b | the old texts are wrong after 15b |

`the_sim_subset_is_the_committed_csv_fm1` is still red and not blessed. On the code before row 15, 14 cells (50 fields) differ from the committed file (G3-F names the commits). Row 15 moves 7 cells (41 fields), all 6 mm Profile or Waterline, with no status change and no new finding. The lead ran both sides on 2026-12-25.

Golden rows that repair 3g moves, for the bless stage (feed and split points only): `pocket/zigzag`, `zigzag/fresh`, `zigzag/each_face`.

Golden row that repair 3k moves, for the bless stage: `adaptive3d/by_area_helix_cp` (moves 646 -> 480, arcs 254 -> 102, cutting length on HEAD 2638.811 -> 2257.113 mm). The equal turns of the helix go away; the stock does not change.

`every_op_keeps_its_toolpath` has 164 changes after 3k, 43 at the triage. The bless stage names the commit of each row before it writes a value. Example: `adaptive/each_face` has 1421 -> 2063 mm of cutting length, and no note above names its cause.

Two red tests that the table above does not name (found 2026-12-25, red on HEAD before repair 16b too): `the_geodesic_preset_keeps_its_plan_s7_3` (feature `research`, 2266 against 2282) and `every_ignore_states_its_kind_f152` (`a_pocket_clears_its_core_on_a_dense_outline.rs`, line 318). Each one needs a row and a cause.

### Added 2026-12-26, row 5 (S3-small)

- `every_op_keeps_its_toolpath`: 173 changes, 164 before. The 9 new ones are all in `adaptive3d/ramp_geodesic`. Cause: the visits of `complete_level` (with the pass off, the numbers are those of the commit before). `cutting_length_mm` was red before and has a new value: 2293.782 (golden), 2294.528 (before), 2423.152 (now). The table is in `../cut_safety_review_2026-12-23/fix_5_s3small_report.md`, point 9.
- `a_rough_takes_one_pass_per_layer`: 9 Geodesic rows have new expected values, and one row has only a new stage name. Section 4 of the same report gives old value, new value and cause. No Green or Narrow row became Wide. Two rows have a deeper sliver: `small, core` 4.50 to 12.00 mm and `small, centre cutting` 13.50 to 16.50 mm, less than 1 mm wide.

### Added 2026-12-26, row 16c (Trace ramps on its own line)

- `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`: the test
  `a_straight_plunge_op_with_a_no_tool_warns_on_each_deep_plunge` is now `a_trace_with_a_no_tool_ramps_each_deep_plunge`.
  Old: no ramp, a plunge record, a `CentreCut` row, 1 warning. New: `EntryRamp` moves, no record, no row, 0 warnings.
  `b9bf55844` set the old value from plan rule K4. The new value is correct: the core of the bit stays out of the wood
  (lead replay, 3.00 mm before, 0 after). The fixture pass goes from 0.5 to 3 mm, because a pass of 0.5 mm needs no ramp.
- `entry_contract_table_is_pinned`: the new field `core_ramp`, `OnOwnCut` for Trace and `No` for the other five rows.
- `every_op_keeps_its_toolpath`: the same 173 changes as after row 5, line for line.

### Added 2026-12-26, one more red test (lead, the full viz run)

- `the_power_row_names_its_force_line_b6::a_thin_chip_paints_the_extrapolation_line_b6` (viz): the fixture no longer has
  a thin chip. The door gives 0.0647 mm, inside the measured range of 0.04 to 0.10 mm, so no extrapolation line is
  correct. Cause: `b34751fd5` (row 15), a plain 3.175 mm bit now reads the plain Onsrud 52-200 row. Inferred from the
  report of row 15 and the diff; no build of the commit before it ran this test. The report of row 15 says that the
  viz integration tests did not run. Repair: a fixture with a thin chip (row 12), not a new claim.

### Added 2026-12-26, one more red core test (found by `fix-10a`, read by the lead)

`no_rapid_ends_below_the_stock_bottom_g_boardrapid::a_3d_rough_entry_goes_down_in_its_own_cut_only`. Not a safety fault:
the lead printed both programs, and no rapid goes into uncut space below the bottom (0 bad, Helix and Ramp). The Helix
case is green. The Ramp case has no rapid below the bottom at all, so the check "a rapid goes down into the own cut" has
nothing to read. The likely cause is row 5 (`305a9c1ee`), which changed the plan of the 3D Rough (inferred, no older build ran).
Repair in row 12: a fixture in which the Ramp plan enters a second time below the bottom. No limit value changes.


### Added 2026-12-26, a viz test that crashes at random

`render_pipelines_headless_g_pipesmoke` ends with SIGSEGV in 3 of 7 runs with 2 test threads, and in 0 of 6 runs with one.
The backtrace is in `libvulkan.so.1`, under `request_device`: two tests make a graphics device at the same time. The app
makes one device. Repair in row 12: one lock around the device of this test file. Until then run it with `--test-threads 1`.
