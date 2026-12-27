# Brief 5l: a core tool starts a wall line at the level

`design_5l_ring_overlap.md` with its lead rulings is the contract. Build stage S1 only (edit list steps 0 to 7).
The lead does step 8.

## Files you own

- `crates/rs_cam_core/src/adaptive3d/level_contour.rs`, `complete_level.rs`, and `clearing.rs` (only the visibility of
  `side_link_ok`), `adaptive3d/CLAUDE.md` (limit 4000 characters)
- `crates/rs_cam_core/tests/a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge.rs` (new)
- `planning/cut_safety_review_2026-12-23/fix_5l_report.md` (new)

## Base and tools

- Base commit: `e9f8607cc` or later on `master`. The working tree under `crates/` is clean when you start. Check it.
- "Before" CLI: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/36/cli_after`. "Before" programs: `lead/cut/speed/g_n30`.
- Build "after" with the profile `release-fast`. Copy it to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/5l/cli_after`.

## Measure after step 6

1. The gate programs with `speed_gate.py make`, before against after: which differ, and the time of each.
2. `base` op 01: the time, `closes.py`, the wood that stays more and less (`hf2`), and the core findings.
3. The rim wood after the whole setup "1 Back": place, area, height (ruling 3). Also the largest depth and the wood
   per mm of "Back rest 6 mm", before and after, and its warnings (ruling 6).
4. `slot`, `riv2_geo` and `riv8_geo` jobs of `lead/cut/30/`: time and core findings.

## Known reds that are not yours

Core `--lib`: `_p43`, `_p44`, four `planner_sim_dexel_parity_*`, `column_deviations_pointwise_against_flat_model`,
`the_envelope_meets_its_time_budget`. Files: `g_adaptpassload` (1), `p22f2`, `s7_4`, `s7_3`, opgolden (272 values),
`adaptive3d_emission_byte_parity` (5), `g_boardrapid` (1), `a_rough_takes_one_pass_per_layer`,
`k5_centrecut::a_refused_later_entry_moves_along_its_cut`, `p22_0c` (`a_shank_wider...`). Compare the failure text before
and after, because a red test can hide a second fault. Bless nothing.

## Rules

The stop rules of the design hold. No program may get slower: stop and report the numbers. Each cargo command goes through
`scripts/cargo_lane.sh` with `timeout`; one heavy job at a time; small independent checks side by side. No GUI run. No
commit. Report in Simplified Technical English: result first, then measurements, injections, tests run, tests not run.
