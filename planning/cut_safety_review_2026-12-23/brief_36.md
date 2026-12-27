# Brief 36: a Scallop takes the next ring

Read `design_36_ring_order.md` first, with its lead rulings. It is the contract. This brief adds only the limits.

## Goal

Stage 1 of the design (steps 1 to 8), then the fixture part of stage 2 (steps 2, 3 and 5).
The lead runs the full program (step 4) and the final checks.

## Files you own

- `crates/rs_cam_core/src/finish/surface_link.rs`
- `crates/rs_cam_core/src/finish/CLAUDE.md` (limit 4000 characters)
- `crates/rs_cam_core/tests/a_scallop_takes_the_next_ring_g_ringorder.rs` (new)
- `planning/cut_safety_review_2026-12-23/fix_36_report.md` (new)

## Do not touch

`crates/rs_cam_core/src/adaptive/**` and the two new `g_adaptwall*` tests have changes that are not committed (rows 29
and 30). Do not edit, restore or format them. No tree-wide git write.

## Changes to the design

1. **Do not bless a golden arm.** `every_op_keeps_its_toolpath_g_opgolden` is red before your change (272 values: the
   `adaptive/each_face`, `adaptive/fresh`, `adaptive/rest` and `adaptive3d/ramp_geodesic` arms). Save its output before
   and after. Report the arms that your change adds. The lead blesses them.
2. The CLI for "before" is `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/speed/cli_n30`. It is the present tree.
   Build "after" with the profile `release-fast` and copy the binary to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/36/`.
3. The measure scripts are in `ringorder/` here. Two walks exist on purpose: `replay.py` (designer) and `lead_walk.py`
   (lead). Do not join them. They read their input from the scratch directory. Give a new input on the command line.

## Known reds that are not yours

`p22f2`, `g_adaptpassload` (1), `s7_4`, opgolden (above), boardrapid `a_3d_rough_entry…`,
`a_rough_takes_one_pass_per_layer`, `k5_centrecut::a_refused_later_entry_moves_along_its_cut`; core `--lib`: `_p43`,
`_p44`, four `planner_sim_dexel_parity_*`, `column_deviations_pointwise_against_flat_model`,
`the_envelope_meets_its_time_budget`. Another red test is yours until you prove that it is not.

## Acceptance

- The table of design section 3, stage 2, on the two `nz_wanaka_wide` fixtures. `rivmap100` G-code is byte-equal.
- The sentry is red on the old code (arms a and b) and green on the new code. The four injections go red. Restore each
  one and prove it with `cmp`.
- No Scallop operation is slower. If one is, stop and report the numbers.

## Machine rules

Each cargo command goes through `scripts/cargo_lane.sh` with `timeout`. One heavy job at a time (a CLI program run of a
fixture is a heavy job). Run small independent checks side by side. No GUI run. Do not commit.

## Report

`fix_36_report.md`: result first, then the measurements before and after, the injections, the moved golden arms, the
tests that ran, and the tests that did not run. Simplified Technical English.
