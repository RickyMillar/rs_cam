# Stage 1: the 31 `NotSet` tests

Date: 2026-12-23. Result: 30 of 31 tests are green. One test is red at a real
assertion, and it stays red. Nothing is committed.

## What changed

Ten test files in `crates/rs_cam_core/tests/` (80 insertions, 15 deletions).
Each fixture now calls `compute::fixture_values::fill_unset` on its op and
`fill_unset_dressups` on its dressups, at the place where it builds the op.
These helpers hold the values from before S11 and fill only the empty fields,
so a value that a test sets stays.

- No number is typed in a test file.
- No assertion, expected value, tolerance, product file, manifest or golden
  file changed. No pin moved. There is no break.
- `unified_finish_dropped_band_finding_d1.rs` has a second call site: one test
  replaces the op with a default Waterline.
- The brief names no injection, so none was run.
- The agent rules ask for one advisor call before the first edit. This session
  has no advisor tool, so that call was not made.

## The 31 tests

| File | Test | Result |
|---|---|---|
| derived_stepover_pr6a | the_ball_control_does_not_move_and_reports_nothing | green |
| derived_stepover_pr6a | the_claims_stepover_is_the_reach_policy_value_not_the_envelope_rule | green |
| derived_stepover_pr6a | the_derived_stepover_is_reported_as_a_diagnostic | green |
| derived_stepover_pr6a | the_per_point_fan_spaces_passes_off_the_tip_whatever_scalar_the_caller_passes | green |
| drill_material_plumbing_f016 | drill_op_carries_hardwood_material_from_stock | green |
| drill_material_plumbing_f016 | drill_op_carries_plastic_material_from_stock | green |
| drill_material_plumbing_f016 | drill_op_carries_softwood_material_from_stock | green |
| identity_setup_emission_frame_audit | identity_setup_adaptive3d_anchors_on_world_stock_top | green |
| identity_setup_emission_frame_audit | pinned_bottom_z_floors_adaptive3d_plan | green |
| lateral_setup_end_to_end | a_front_setup_drill_descends_along_local_z_at_the_drawing_coordinates | green |
| lateral_setup_end_to_end | a_front_setup_pocket_cuts_a_two_dimensional_region_in_its_work_plane | green |
| lateral_setup_end_to_end | a_lateral_setup_keeps_the_tool_out_of_its_obstacle | green |
| pencil_tip_float_channel_d1 | a_reachable_valley_measures_zero_float_rather_than_staying_silent | green |
| pencil_tip_float_channel_d1 | an_operation_without_centrelines_reports_not_measured | green |
| pencil_tip_float_channel_d1 | an_unreachable_valley_reports_its_float_on_every_surface | green |
| pencil_tip_float_channel_d1 | the_rest_depth_arm_refuses_a_valley_the_cutter_cannot_enter | green |
| pindrill_emission_frame_g_pindrill | pin_holes_land_where_the_stock_says_the_pins_are | green |
| safe_z_emission_frame_g_safez_local | a_negative_stock_origin_does_not_lift_the_retract_plane_above_the_stock | green |
| safe_z_emission_frame_g_safez_local | a_positive_stock_origin_does_not_put_the_retract_plane_inside_the_stock | green |
| simulation_issue_channel_m1 | issue_channel_census_synthetic_2d | green |
| simulation_issue_channel_m1 | engagement_is_unmeasurable_below_the_fresh_material_floor | RED: line 444, 0 engaged samples, pin is 1 |
| unified_finish_dropped_band_finding_d1 | an_operation_with_no_bands_reports_not_measured | green |
| unified_finish_dropped_band_finding_d1 | pinned_heights_machine_the_band_and_report_nothing_dropped | green |
| unified_finish_dropped_band_finding_d1 | rim_pinned_heights_drop_the_very_steep_band_and_every_surface_reports_it | green |
| unified_finish_tapered_end_to_end_m21 | ball_unified_finish_cuts_non_shallow_bands_end_to_end | green |
| unified_finish_tapered_end_to_end_m21 | tapered_unified_finish_cuts_non_shallow_bands_end_to_end | green |
| unified_finish_tapered_end_to_end_m21 | ball_unified_finish_semantic_links_survive_transforms | green |
| unified_finish_tapered_end_to_end_m21 | tapered_unified_finish_semantic_links_survive_transforms | green |
| unified_finish_tapered_end_to_end_m21 | ball_unified_finish_spans_and_annotations_stay_valid | green |
| unified_finish_tapered_end_to_end_m21 | tapered_unified_finish_spans_and_annotations_stay_valid | green |
| unified_finish_tapered_end_to_end_m21 | tapered_region_areas_prove_tip_scale_dials_end_to_end | green |

## The real failure

`crates/rs_cam_core/tests/simulation_issue_channel_m1.rs:444`

```
assert_eq!(shallow_engaged.len(), 1, "the shallow arm must read engagement on
exactly one sample, its entry plunge")   actual 0, expected 1
```

The panic comes before the later assertions of this test. No run shows their
state.

**What the pin says.** Commit 61ca0900e (2026-10-01) added it. Its comment
says that the shallow arm enters its 0.02 mm of material with one vertical
plunge. The stamp reads a vertical move at full immersion when it removes
volume, so one sample was engaged.

**What the motion is now** (measured in the shallow arm, tp0, 143 moves):

- Each ring except the last enters on a ramp from Z 0.5 to Z -0.02. The ramp
  samples remove 0.13 to 0.58 mm3 and read radial 0. That agrees with the
  0.05 mm floor that this test is about.
- The only fed vertical plunge is move 136, at XY (50.264, 14.016), from
  Z 0.48 to Z -0.02. Its two samples remove no volume and read radial 0, so
  that ground is already cut.

**Which side is wrong.** The test side, as far as the samples show. The main
claim (a cut below 0.05 mm reads no lateral engagement) holds with 0 engaged
samples. The pinned count describes an entry that the toolpath no longer has.
This is an inference: no build of 2026-10-01 was run.

**Which commit moved it.** Not identified. The S11 refusal (74af0f8e1,
2026-10-23) stopped this test before the assertion, so the change can be at
any commit after 2026-10-01.

- 35f8e1a56 (2026-11-13) moved the default ramp angle from 3 degrees to the
  material rule. I ran the test with the angle stated at 3 degrees: the count
  is also 0. That angle alone is not the cause.
- Candidates by subject only, not tested: 981ff4ed1 (a ramp follows arcs),
  e88fe9491 (one entry rule), d60ab8aa4, 951cae27d.

The debug lines and the 3 degree line for these runs are removed. `cmp` shows
that the file is equal to its repaired copy.

## Gates

Features: `heavy-tests,research,test-support`.

| File | `test result:` |
|---|---|
| derived_stepover_pr6a | ok. 4 passed; 0 failed |
| drill_material_plumbing_f016 | ok. 3 passed; 0 failed |
| identity_setup_emission_frame_audit | ok. 2 passed; 0 failed |
| lateral_setup_end_to_end | ok. 4 passed; 0 failed |
| pencil_tip_float_channel_d1 | ok. 4 passed; 0 failed |
| pindrill_emission_frame_g_pindrill | ok. 2 passed; 0 failed |
| safe_z_emission_frame_g_safez_local | ok. 3 passed; 0 failed |
| simulation_issue_channel_m1 | FAILED. 1 passed; 1 failed; 1 ignored |
| unified_finish_dropped_band_finding_d1 | ok. 3 passed; 0 failed |
| unified_finish_tapered_end_to_end_m21 | ok. 9 passed; 0 failed |

The ignored test is `rivers_b4_probe_project_curve_on_remaining_stock`. It was
ignored before this stage.

- Clippy (`-p rs_cam_core --tests`, the three features, `-D warnings`): exit 0.
- `cargo fmt --all -- --check`: exit 0.

## Open points for the lead

1. Rule on the pin at line 444. My recommendation: expect 0 engaged samples,
   and correct the comment above it. The next assertion (`.all(..)`) is then
   empty and can go.
2. A build of 2026-10-01 is necessary to prove which commit moved the entry.
