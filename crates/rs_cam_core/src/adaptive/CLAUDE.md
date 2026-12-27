# `adaptive/` — 2D adaptive clearing

## Files

- `mod.rs` entry `adaptive_toolpath`, parameters, piece split; `path.rs` orchestrator, capped walker,
  frontier hop, mop, links, emission; `opening.rs` the starter pocket (P22b: moved from `path.rs`); `spiral.rs` contour spiral; `search.rs` step measures, `PassLoad`,
  `ToolCentreRegion`, direction search, entries; `material_grid.rs` 2D stock grid, fringe points;
  `geodesic/` Geodesic Adaptive, the 2D plan (its own `CLAUDE.md`).
- Research (`--features research,test-support`, `-- --ignored`): `research_geodesic.rs`, test support of `geodesic/`
  (readouts, cascade, `run_2d`; it plans nothing); render harness `tests/adaptive_geodesic_2d_renders_g1.rs`.

## Invariants

- 2D (`KeepDownLinks::WithinPassLoad`): every step of every producer and
  every link step holds `step_within_pass_load`: swept width <= the ceiling
  (0.3626 at s 2, R 3), sub-point slivers <= ceiling + cell/D, at the end and
  at each cell along the step (`measure_step`). No fallback. A move is legal
  only when the whole segment is inside `ToolCentreRegion` (every piece).
- A point the cutter stands on is read by `LinkLoad::legal` (`ToolCentreRegion::stands`), also a link end and a
  lattice stand, never by the lattice mask alone. Reach on a fringe grid and `stands` hold `LATTICE_EPS_MM`
  (f64 rounds a wall line to either side of the region). `crossed_by` holds it too: an end on a ring touches, so
  each caller also reads the midpoint (a chord on an island arc).
- Planner stock is the emitted path: a step stamps its capsule, a re-entry
  R + the contained helix radius (flat lap), the mop keeps each patch that moved, emission drops only collinear
  points, no dressup merge; arcs are held inside the region.
- `CELL_WALL`: centre outside the part, sub-points inside still stand (the skin on a wall, `material_grid.rs`). Never a stand,
  an entry, a target or a count; only the sliver reads and the last wall loop (`segment_cuts`) see it.
- Exempt: opt-in slot lines, the steps out of a straight plunge. Adaptive3d
  keeps the historical rule (byte parity). Run order is part of the plan
  (no rapid reorder); a `Rapid` retracts Z-only before XY travel.
- The planner plans one inset piece; both adapters split (D2, `mod.rs`).
- A tool that does not cut at its centre (`PlannerHelix::plans_the_rest`; rows 16b, 16f): each stated entry style gives
  one plan. `adaptive_toolpath_with_helix_fallback` plans with the helix, then cuts the wood that is left (`path::material_left`)
  with more plans that keep no room for a helix. The dressup then cuts the helix, else the ramp, else the plunge with its
  warning. The stated style is read in one place, `EntryContract::dressup_style`.

## Sentries

- `cargo test -p rs_cam_core -q --lib adaptive` (S2 in `search.rs`), and `--test` each of:
  `a_clearing_cut_holds_the_pass_load_g_adaptpassload`, `a_link_feeds_only_within_the_pass_load_g_adaptlinkload`,
  `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`, `adaptive_keeps_its_planner_order_g_adaptorder`,
  `adaptive_property_harness`, `contour_spiral_gcode_validity_phase0`, `adaptive3d_emission_byte_parity`,
  `adaptive_plans_every_inset_piece_g_adaptpieces`, `a_core_tool_goes_down_only_beside_its_core_g_coredescent`,
  `a_2d_adaptive_cuts_each_region_wherever_it_lies_g_adaptreach`,
  `adaptive_goes_down_inside_the_walls_g_adaptentrywall`,
  `a_2d_adaptive_feeds_along_a_wall_it_does_not_drill_it_g_adaptwalldots`,
  `a_2d_adaptive_leaves_no_skin_at_a_high_wall_g_adaptwallskin`. Research: `--features research --lib adaptive::research_geodesic`. Geodesic: `geodesic/CLAUDE.md`.

## Do not

- Do not stamp stock no emitted move cuts: a later step reads it wide.
- Do not trust one simulated sample over the bound: read it on the exact
  geometry first (`print_exact_width_along_move`; the sim blends partial
  cells). The accel model, not a plan, decides a wall-clock win.
