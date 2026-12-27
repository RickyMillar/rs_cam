# Brief 43: no wedge at the first ring of a Contour Parallel rough

`design_43_contour_parallel_wedge.md` with its lead rulings is the contract. Build steps 0 to 4.

## Files you own

- `crates/rs_cam_core/src/adaptive3d/path.rs` (`entry_bore_rule` and its docs), `clearing.rs`, `level_contour.rs` (only the
  shared `grid_outlines`), `CLAUDE.md` of that folder (limit 4000 characters)
- the new sentry, the shared fixture code in `crates/rs_cam_core/tests/common/`, the `g_ringwedge` test (only to use the shared
  code and to correct its header), and the Helix row of the `g_centrecut` test (design section 6)
- `planning/cut_safety_review_2026-12-23/fix_43_report.md` (new)

## Measure after step 3

1. The cases of table E1 to E3 with the real planner: wedge, feed time, rapid time, core findings. Add the box with a stepover
   of 12 mm.
2. The channel rest rough: ruling 3.
3. The gate programs with `speed_gate.py make`. `v/yes.toml` and each program with a centre-cutting tool: byte-identical.
4. One `rivmap100` 3D Rough (Contour Parallel, helix): byte-identical if its tool cuts at its centre. State the tool.

## Known reds, machine rules, report

As in `brief_5l.md`. Compare names and messages. Bless nothing, commit nothing. No program may get slower, except the channel
case of ruling 3: stop and report the numbers.
