# Refutation of findings_A (2026-12-23)

I tried to disprove nine findings with my own shapes, tools and calculations. None falls. Three are smaller than
stated (A-6, A-7, A-9). Three are larger (A-1, A-2, A-4). A-3 now has a cause. Marks: [C] read in the code,
[M] measured by me, [I] inferred.

| Id | Verdict | Severity | Reason in two sentences |
|---|---|---|---|
| A-1 | STAYS, LARGER | part | My L pocket (D5, D8) gets a cut of 0.3 x D into the wall (1.5 and 2.4 mm). Profile has the same fault (D6: 1.8 mm inside, 1.4 mm outside), and the finding does not name it. |
| A-3 | STAYS, cause found | part | The search for the nearest stock starts at the drawing origin (0,0) and ends at 1.5 x the size of the region. A small region farther away gets no motion, also as one region among others, and no message names it. |
| A-8 | STAYS | part | My trapezoid (D5, D8) gets cuts of 2.4 and 3.8 mm past the wall, many of them far from a corner. A path reversal is a turn of 180 degrees, so the angle test always accepts it. |
| A-5 | STAYS | part | With a stepover above R, my rectangle keeps a wall of 2.2 x 15 mm and my hexagon a wall of 1.6 x 7 mm (D8). The help text recommends up to 60 % of D, so a recommended value gives the fault. |
| A-2 | STAYS, LARGER | part | A strip stays at each stepover, also at an inner wall of an L shape (D6: up to 4.2 mm). A second fault loses the FIRST row: always at 180 degrees, and at 0 degrees at some positions. |
| A-4 | STAYS, LARGER | quality | The far strip is as stated. The first-row fault of A-2 also occurs here, so Face can leave a strip at the near edge too. |
| A-6 | STAYS SMALLER | tool, a warning only | The GUI Spindle row already gives the warning. `cli project` and the G-code header give none, and the load numbers use the false speed. |
| A-9 | STAYS SMALLER | quality | The missing notch at the start corner is a fault (1.243 mm of material stays, D6). The length of one radius is stated in a comment and pinned by a test. |
| A-7 | STAYS SMALLER | quality | The strip is real, and Adaptive leaves material too, which corrects the finding. The registry declares `TerritoryXy::ClipAfter` for these ops, so the clip is a stated design. |

**Structure.** A-2, A-4 and A-7 do not have one cause. A-2 and A-4 share the row kernel
`zigzag_lines_on_lattice_reported` and have two faults in it. A-7 is a separate design choice. A-5 is the ring
cascade. One sentry can hold all four: the swept area equals the area that the tool can reach.

**Operator rulings needed:** A-9 (the shorter notch only) and A-7. The other changes need none. Tell the operator
that the A-2 change adds one contour per level to each Zigzag, so the time grows.

## Changes, in the order I recommend

### 1. A-1: the helix stays inside the region of the op

- The rule exists: `contained_helix_radius` and `helix_fit_holds` (`dressup/mod.rs`) shrink the helix, and an entry
  with no room becomes a ramp along the cut. `entry_containment` (`compute/execute/dressup_apply.rs`) is set for 2D
  Adaptive only [C].
- Change: set it for Pocket, Zigzag and Profile. Pocket and Zigzag give the area of the tool centre
  (`tool_centre_pieces`). Profile gives an empty region, so its entry is always a ramp.
- `entry_containment_regions` (`session/compute/clip_entry.rs`) reads `helix_floor_lap`. Do not switch that flag on
  for these ops. Add a separate capability for the containment.
- `arc_fit` reads the same field. Split the field into two, or the arcs of these ops change too.
- Effect: an entry on the wall pass has no room, so it becomes a ramp. A helix moved into the pocket is a separate change.
- Tests that can move: `every_op_keeps_its_toolpath_g_opgolden`, `every_op_states_its_capabilities_w2_4`,
  `every_op_states_its_entry_contract_k4`, `one_entry_rule_two_emitters_p29_8`,
  `a_helix_leaves_no_core_and_a_ramp_never_outruns_the_feed_g10`, `profile_on_cuts_on_the_line_p6_3`,
  `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`, `drill_entry_dressup_g_wanaka_drill_ramp`.
- Sentry: an L pocket, D5 and D8, helix; Pocket, Zigzag, Profile inside and outside. `fed_moves_outside_region`
  (`entry_audit`) is 0. It is red today.
- Injections: give `None` for Zigzag; give the outline without the inset; keep the full radius when there is no room.

### 2. A-3: a region far from the origin is cut

- Change (a): `MaterialGrid::find_nearest_material_where` (`adaptive/material_grid.rs`) ends with a true scan of the
  full grid. Its comment says "full scan", but the window stops at `1.5 x max(cols, rows) x cell`.
  `find_nearest_material_spread` (`adaptive/search.rs`) has a copy of the limit. Make one owner.
- Change (b): `mop_residue_into_segments` (`adaptive/path.rs`) starts at the grid centre when nothing is cut yet, as
  `find_entry_point` does. Today it uses `P2::new(0.0, 0.0)`.
- Change (c): `generate_adaptive` (`compute/execute/clearing_2d.rs`) skips a level with no moves
  (`if level_tp.moves.is_empty() { continue; }`). Record a finding when the level has stock, and give it an export gate.
- Change (a) alone moves no path that cuts today [I]. Change (b) can move start points.
- Tests that can move: `every_op_keeps_its_toolpath_g_opgolden`, `adaptive_property_harness`,
  `adaptive_plans_every_inset_piece_g_adaptpieces`, `a_clearing_cut_holds_the_pass_load_g_adaptpassload`, the core
  `--lib` tests of `adaptive`, and those of `adaptive3d` and `adaptive/geodesic`, which also call the mop.
- Sentry: one 18 x 17 pocket, D5, at X 0, 30, 100 and -80, and the same in Y; each cuts the same area. Second arm: a
  40 x 40 and an 18 x 17 region in one op; both are cut. Both arms are red today.
- Injections: restore the 1.5 limit; restore `(0,0)` together with the limit; drop the finding of (c).

### 3. A-8 and A-9: a dogbone belongs to a corner of a closed wall pass

- `apply_dogbones` (`dressup/mod.rs`) tests only the turn angle of three moves at one Z. It knows no wall, no side and
  no closed ring [C].
- Change: apply it only to closed wall passes that state their material side (`MaterialRing`). Accept a corner only
  when it turns away from the material side. A reversal is never a corner. Clearing paths of Adaptive and Zigzag rows get no notch.
- Change: treat the ring as closed, so that the corner at the start point gets its notch (A-9).
- The length `R (1 / sin(half angle) - 1)` is what the corner needs (0.414 R at 90 degrees). Today it is R. This part
  changes a stated behaviour: **operator ruling**.
- Tests that can move: the dogbone tests in `dressup/tests.rs` (`test_dogbone_overcut_distance` pins R; the span tests
  use a threshold of 170 degrees), `transform_provenance_fingerprints`, `dressup_span_invariants`,
  `a_sample_states_its_cut_kind_p29_3`, `no_removing_sample_is_outside_the_gates_p29_6`,
  `one_record_on_every_surface_p29_10`.
- Sentry: a trapezoid with Adaptive and dogbones cuts nothing past the wall outside a notch at a real corner; an L
  profile has five notches, one at each inside corner. Both are red today.
- Injections: accept a reversal; loop from move 1 to n-1; apply it to open passes.

### 4. A-2 and A-4, first fault: the first row is lost

- Cause: row 0 lies exactly on the lowest vertex. The offset or the rotation gives the two ends of that edge a
  difference of about 1e-15. `scan_line_intersections` (`ops/zigzag.rs`) then sees one vertex, and the row has length
  zero. The program holds a plunge at the corner and no row [C][M].
- Change: in `scan_line_intersections`, a vertex within a tolerance of the scan line is ON the line (distance 0). Use
  the existing `LATTICE_EPS` x stepover. Use the same tolerance in the test `perp_pos > perp_max`.
- Correct this first. It is small, and it also repairs Face, VCarve and Inlay flat areas, which use the same kernel.
- Tests that can move: the `ops/zigzag.rs` and `ops/face.rs` lib tests, `every_op_keeps_its_toolpath_g_opgolden`,
  `perf_golden_depth_level_geometry`, `face_stock_top_frame_f028`; only where a row was lost.
- Sentry: a rectangle at angles 0, 90, 180, 270 and at several positions gives the same number of rows, and no row of
  length zero. It is red today at 180 degrees.
- Injections: remove the tolerance; apply it to one end of the edge only; keep the strict test at `perp_max`.

### 5. A-2 and A-4, second fault: the last strip

- A row at `perp_max` alone is not enough. An inner wall and a slanted wall keep a strip too.
- Change for Zigzag and Pocket pattern `zigzag`: after the rows, cut one contour along the inset region. The kernel
  already computes that region. Both ops go through `ZigzagRaster::prepare` (`compute/execute/clearing_2d.rs`), so
  there is one site.
- Change for Face: add a last row at `perp_max`. The edges are air, so no contour is necessary. `FaceLattice` must own
  this row, so that a rest pass stays on the rows of the full pass (B8).
- VCarve and Inlay flat areas call the same kernel and can have the same strip [I]. Measure them in this step.
- Tests that can move: those of change 4, and `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`,
  `layered_framework_owns_the_ladder_w3`, `param_sweep`. Each Zigzag golden moves.
- Sentry: the swept area equals the reachable area for a rectangle, an L and a hexagon, at stepovers of 0.2 to 0.95 D.
  It is red today.
- Injections: drop the contour; contour only the outer ring and not the islands; drop the last Face row.

### 6. A-5: the ring cascade cuts its remainder

- `pocket_contours_reported_with_cancel` (`ops/pocket.rs`) stops when the next offset is empty. It does not test what remains [C].
- Change: compute the region less the swept rings. If something remains, cut it: first the offset by R of each last
  ring, then the corner posts. Do this for each component. If something still remains, record it
  (`PocketCascadeReport::truncated_core_mm2` is the existing channel).
- Below a stepover of R nothing changes, so those goldens stand [M: 0 left at 0.45 to 0.6 of D on three shapes].
- Tests that can move: `a_pocket_feeds_its_slot_first_ring_unlifted_p23d`, `offset_growth_m5`, `param_sweep`; only at a stepover above R.
- Sentry: the swept-area sentry of change 5 with the pattern `contour`, stepovers 0.7, 0.8 and 0.95 D.
- Injections: drop the remainder; test only the last ring of the whole cascade and not each component; ignore the corner posts.

### 7. A-6: each surface names a spindle speed outside the range

- `spindle_range_reason` (`rs_cam_viz/src/ui/properties/feeds_speeds.rs`) holds the rule and the sentence, in the GUI
  only. Move it to core beside `rpm_ceiling_above_spindle` (`gcode/mod.rs`). The GUI reads it from there.
- Add a `Gate` (`diagnostics/consequence.rs`) and its arm in `export_warnings`. It is a warning, not a refusal and not a silent clamp.
- Tests that can move: `a_job_with_each_finding_exports_and_names_it_k6`, the test `the_summary_names_each_finding_k6`
  in `rs_cam_cli/src/project.rs`, a count of `Gate::ALL`, and the header of a job outside the range.
- Sentry: 40000 and 300 on a machine of 6000 to 24000; the header and `export_warnings` name both. It is red today.
- Injections: test only the maximum; compare with the post limits and not the machine; warn at exactly 24000.

### 8. A-7: the boundary becomes the region of the op (operator ruling)

- Question for the operator: is a machining boundary a clip, or the area to clear? 3D finish ops already read it as
  their region (`TerritoryXy::Regions`). Face, Pocket, Zigzag and Adaptive are `ClipAfter` (`compute/catalog/registry.rs`).
- If it is the area to clear: make these ops `Regions` and intersect their outline with the boundary before the rows
  or rings. The clip stays as the guard. Do changes 5 and 6 first, or the strip stays.
- If it is a clip: keep the motion and add one finding that names the area left uncut.
- Tests that can move: each boundary test of a 2.5D op, and the territory column in the registry tests.
- Sentry: the swept area equals the reachable part of boundary and outline. It is red today.
- Injections: intersect with the boundary before the tool containment; use the boundary for the rows and not the
  contour; remove the clip.

## Stop rules

- Stop when a golden moves for an op that the change does not name.
- Stop if change 1 gives a ramp that leaves the region, or if an entry disappears.
- Stop if change 3 removes a notch from a Profile or Pocket corner that has one today, except at a reversal.
- Stop if change 5 or 6 cuts outside the drawing by more than the path tolerance. Measure the swept area, not the plan.
- Do not start the shorter notch (A-9) or change 8 before the operator rules.

## Evidence (for the lead)

Work folder: `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/refute_A`. `proj.py` writes a project and runs the
CLI. `sweep.py` sweeps a disc of the tool radius along the emitted G-code with shapely. I used no script of the finder
as proof. I took only the header of one of their project files.

### A-1 (`a1.py`, `a1p.py`) [M]

L shape 55 x 48, legs 24 mm, depth 3, stepover 0.4 D. Values: largest cut past the wall in mm.

| Op | no entry | helix | ramp |
|---|---|---|---|
| Pocket D5 / D8 | 0.009 / 0.008 | 1.5 / 2.4 | 0.009 / 0.008 |
| Zigzag D5 / D8 | 0.001 / 0 | 1.5 / 2.4 | 0.001 / 0 |
| Profile D6 inside / outside | 0.009 (one value) | 1.8 / 1.407 | not run |

`planning/PROGRESS.md` lists "2.5D helix beside a pocket wall has no containment check" as an open item. It is not a ruling.

### A-3 (`a3_1.py` to `a3_5.py`) [M]

- 18 x 17, D5: X 0 to 29.6 cuts; X 29.9, 30, 40, 60 and 100 give no motion. The formula gives 29.79.
- A shape of four sides, 30 x 26, D8, predicted limit 48.667: Y 48.2 cuts, Y 49.2 does not. X -78.2 cuts, X -79.2 does not.
- 40 x 40 at 0 with 18 x 17 at X 50 or X 130: no feed move in the small region, exit code 0, no text.
- Strategies at X 0 / X 40 (feed moves): Legacy 290 / 283, ResidueMop 477 / 478, ContourParallelNarrow 246 / 0,
  ContourParallelHybrid (the default) 246 / 0. The finding says that the strategy changes nothing. That is wrong.
- Chain [C]: a small region takes the narrow route. Its ring walk refuses each step on solid stock, because a full
  slot is over the pass load. So the mop makes the first motion, and it searches from (0,0).

### A-8 and A-9 (`a8.py`, `a8b.py`) [M]

- Trapezoid (0,0) (60,0) (48,40) (0,40), depth 2, stepover 0.35 D. Without dogbones: 0 for each op.
- Adaptive D5: 19 spots, worst 2.412 mm; 15 are away from a corner (worst 0.962). D8: 12 spots, worst 3.838; 5 are
  away from a corner (worst 0.612).
- Zigzag and Pocket `zigzag`: 0. Pocket `contour` and Profile: notches at corners only, 1.768 mm for D5.
- L shape, D6, Profile inside and Pocket contour: four notches; the start corner (0,48) has none and keeps 1.243 mm.
  The reflex corner correctly has none.

### A-2 (`a245.py 2`, `a2c.py`, `a2d.py`) [M]

D6, depth 2, angle 0. Values: strip width in mm / area in mm2.

| Shape | s 1.2 | 1.8 | 2.4 | 3.0 | 3.6 | 5.4 |
|---|---|---|---|---|---|---|
| Rectangle 44 x 31 | 1.0 / 44 | 1.6 / 71 | 1.0 / 47 | 1.0 / 49.5 | 3.4 / 157 | 3.4 / 170 |
| L | 0 | 0.6 / 16 | 1.2 / 70.5 | 0.375 / 9.4 | 2.4 / 71 | 4.2 / 190.5 |

- In the L, the strip is also at the inner wall. Pocket `zigzag` gives the same strip with `finishing_passes` 0, 1 and 2.
- Lost first row (D6, stepover 2.4, eight rectangles): at 180 degrees the row is lost in 8 of 8, at 0 degrees in 1 of 8
  (51 x 37 at 3.3, 7.7), at 90 degrees in 0 of 8. The strip there is 2.4 mm, one full stepover.
- `q1_180.nc`: `(51, 38, -2)` follows `(51, 38, -2)`: a feed of length zero at row 0, then the retract.
- A port of the two functions gives the same result: at 180 degrees the edge ends differ by 3.6e-15 and the interval is
  `[-41, -41]`. At 0 degrees they are equal and the interval is `[3, 41]`.
- "Against" in the finding says that the first wall gets a full row. That is not always true.

### A-4 (`a245.py 4`, `a4b.py`) [M]

- Stock 97 x 71 at (0,0), D10: stepover 4 and 5 leave 0; 6 leaves 1.0; 7 leaves 2.0; 8 leaves 3.0; 9.5 leaves 4.5 mm.
  These strips are at the NEAR edge, because row 0 is lost. At stepover 8 the far edge keeps a second strip of 2 mm.
- The same stock at (20,30) has row 0. 90 x 70, 80 x 60 and 97.3 x 71.7 have it too.
- `stock_offset = 0`, stepover 8: a far strip of 5 mm.

### A-5 (`a245.py 5`) [M]

D8, pattern `contour`. Width in mm / area in mm2.

| Shape | s 3.6 to 4.8 | 5.6 | 6.4 | 7.6 |
|---|---|---|---|---|
| Rectangle 44 x 31 | 0 | 0 | 2.2 / 33.4 | corner posts 0.90 / 5.3 |
| L | 0 | 0.92 / 1.3 | 0 | corner posts 0.90 / 6.6 |
| Hexagon | 0 | 1.6 / 10.8 | 0 | 0.18 |

The corner posts are a second form. They start above 1.707 R at 90 degrees. The help text of `stepover` says "40-60% of
diameter for roughing". No text in the log names the wall.

### A-6 (`a6.py`) [M]

Machine 6000 to 24000. Speeds 24001, 40000, 5999 and 300 go unchanged to `M3 S`, exit code 0, no text about the spindle.
The advance per tooth reads 0.019 at 40000 and 2.500 at 300. `clamp_rpm` (`gcode/emitter.rs`) clamps only when the
controller facts state a PWM spindle with `$30` and `$31` (`ControllerFacts::rpm_range`) [C]. The statement of the
finding that GRBL limits S to `$30` is thus true for a PWM spindle only.

### A-7 (`a7.py`, `a7b.py`) [M]

- Face, stock 120 x 90, D20, stepover 13. Boundary `inside`, offset 0: cut Y 3 to 88, so strips of 3 and 2 mm. The 2 mm
  strip is there without a boundary too (A-4). Offset -7: cut Y 16 to 75 of 7 to 83, so strips of 9 and 8 mm. Offset +7:
  a strip of 3 mm at the near edge of the stock.
- Outline 83 x 61 with the boundary 17 mm inside the stock edge, all sides inside the outline:

| Op | widest rest, D8 s3.2 | area | widest rest, D5 s2.0 | area |
|---|---|---|---|---|
| Zigzag | 2.58 mm | 268 mm2 | 0.98 mm | 141 mm2 |
| Pocket contour | 3.66 mm | 574 mm2 | 1.40 mm | 226 mm2 |
| Adaptive | 4.68 mm | 173 mm2 | not run | not run |

- The finding says that Adaptive leaves no strip. In my job it leaves patches at the boundary, not a strip.
- No text names the rest in any of these jobs.
