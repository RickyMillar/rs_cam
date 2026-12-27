# Brief 34, stage 1: a cut is worth its line or its wood

`design_34_slivers.md`, section 2 "Stage 1" with its edit list, sentries, injections and stop rules, and the lead rulings at the
end, is the contract. Build stage 1 only. It starts after row 43 is committed; the base is that commit.

## Files you own

- `crates/rs_cam_core/src/adaptive3d/level_contour.rs`, `clearing.rs`, `tests.rs`, `CLAUDE.md` (limit 4000 characters)
- the texts of step 3: `operation_configs.rs` (doc of `min_region_cut_length_mm`), `toolpath_stats.rs` and the `LeftWhy` text
- `planning/cut_safety_review_2026-12-23/fix_34_s1_report.md` (new)

## Measure

1. The step 1 refactor changes no result: the named tests, and the gate programs byte-identical, before you start step 2.
2. After step 2: the gate programs with `speed_gate.py make`. For each program that changes: feed time, rapid time, entries,
   volume removed, core findings, deepest sample against one Depth/Pass.
3. State for each added cut if it removes wood that stood before. A cut that removes no wood is a defect of the rule.
4. The lead runs the full program and compares it with section 6 of the design.

## Known reds, machine rules, report

As in `brief_5l.md`. Compare names and messages. The P44 test changes only as section 4 of the design states. Bless nothing,
commit nothing.
