# Findings, group A: Face, Pocket, Adaptive 2D, Zigzag

Marks: [M] measured in emitted G-code, [C] read in the code, [I] inferred.

| ID | Operation | What happens | Size | Severity | How sure |
|---|---|---|---|---|---|
| A-1 | Pocket, Zigzag, entry style Helix | The entry helix has its centre on the first point of the wall pass. It cuts into the wall, at each entry, to the full depth. | 0.3 x D past the wall: 1.8 mm for D6, 3.6 mm for D12 | part | sure |
| A-2 | Zigzag, Pocket with pattern `zigzag` | The last row can stop almost one stepover before the last wall. A strip stays at full height. The same strip stays at islands. No warning. | up to the stepover minus a little: 2.5 mm at 3.5; 4.6 mm at 5.9 (D6) | part | sure |
| A-3 | Adaptive 2D, two or more regions | A small region (20 x 20 mm, D6) gets no motion at some positions of the drawing. The other regions are cut. The program is exported with the pocket missing. No warning. | 391 mm2 at full depth in the example; 32 of 36 equal pockets in a grid | part | sure (the exact position rule is not found) |
| A-4 | Face | The same lattice rule as A-2: a strip at the far Y edge of the stock stays uncut. No warning. | 15 x 200 mm for D50, stepover 45, stock 130 mm; 1.6 mm for D6, stepover 5.9 | part | sure |
| A-5 | Pocket, pattern `contour`, stepover more than R | The last ring stops too far from the centre line. A wall or a post stays at full height in the middle. No warning. | 2.8 x 39 mm at stepover 4.5 (0.75 x D); 1.0 mm wide at 3.6 (0.6 x D); 4.6 mm at 5.4 | part | sure |
| A-6 | All operations of the group | A spindle speed outside the range of the machine goes into the G-code. The load numbers use that speed. No warning. | `M3 S30000` and `M3 S99999` for a machine with `max_rpm = 24000`; `M3 S500` for `min_rpm = 6000` | tool | sure |
| A-7 | Face, Pocket, Zigzag with a machining boundary (`inside`, or a negative offset) | The boundary only clips the finished rows or rings. No row or ring runs along the boundary, so a strip stays at full height with no warning. | 25 x 200 + 15 x 200 (D50, stepover 40); 1.8 at each side (D6, stepover 2.4) | `quality` | sure on the size; the clip is by design |
| A-8 | Adaptive with `dogbone = true` | Each sharp turn of the clearing path gets an overcut, also at the wall. The cutter goes through the wall at many places, at full depth. No warning. | 2.85 past the wall (D6, 60 x 40 rectangle); 2.95 (L shape) | `part` | sure |
| A-9 | Pocket contour with `dogbone = true` | The overcut is one tool radius along the corner bisector, not the length that the corner needs. The corner where the ring starts gets no overcut. | 2.05 past the wall, the need is 0.88 (D6, 90 degrees); 1 of 4 corners has none | `part` | sure on the sizes; the length is stated in the code |

All jobs and scripts are in `W` = `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/A`. The G-code zero is the
stock corner. The stock starts 10 mm before the drawing, so G-code X = drawing X + 10. One job repeats with
`cd W; timeout 120 ../cli project NAME.toml --memory-limit 3GiB --emit-gcode NAME.nc --output-dir d_NAME --summary`.
`p.py` compares the height map of `nc_check.py` with the area that the tool can reach (shapely: inset by R, then outset by R).

## A-1 Helix entry cuts into the wall

- Jobs: `h1_pocket.toml`, `h1_zigzag.toml`, `h1_pocket12.toml`, `g_isl_pocket_h.toml`, `r_pocket_helix.toml`.
  Pocket 60 x 40 x 5, `entry_style = "helix"`.
- [M] Result at cell 0.1: D6 1.750 mm past the wall and 5.00 mm deep, Pocket and Zigzag. D12: 3.500 mm. D4 in a rest
  pocket: 1.100 mm. Zigzag does it at each row end, so both side walls get a line of round notches (`h1_zigzag.png`).
  Islands get the same notches.
- [M] G-code of `g_isl_pocket_h.nc` (the wall is at X10 and Y50):
  - line 15 `G0 X13.000 Y47.000 Z0.500`
  - line 24 `G1 X13.000 Y48.800 Z0.250`
  - line 33 `G1 X11.200 Y47.000 Z-0.000`
- Hand calculation: the centre of the helix is (13, 47), one radius (3.0) from both walls. The helix radius is
  0.3 x 6 = 1.8. The cutter edge goes to X = 13 - 1.8 - 3 = 8.2. The wall is at 10. The gouge is 1.8 mm.
- Cause [C]: `DressupContext::entry_containment` (`compute/execute/dressup_apply.rs`) is set only for 2D Adaptive. Its
  comment says "the other ops keep their entries". `emit_helix` (`dressup/entry_descent.rs`) then uses the entry point as
  the centre with no check of the region. Ramp entries do have a check.
- Warnings [M]: only `project.sim_outside_envelope` (tool load). No text names the wall.
- Against: `planning/PROGRESS.md` has the note "2.5D helix beside a pocket wall has no containment check", so the team
  knows the cause. It is not in the three lists of the brief, and the product does not tell the user. The GUI text in
  `linking_dressup.rs` recommends Helix for deep pockets. Adaptive 2D with Helix is correct (0 cells outside).

## A-2 Zigzag leaves a strip at the last wall

- Jobs: `s35_zigzag`, `s45_zigzag`, `h1_wide` (stepover 5.9), `z_last`, `slot7`, `g_isl_zigzag_`, `r_zigzag_ramp`, `r_pz`.
- [M] D6, pocket 60 x 40 x 5. The strip has the full height of 5.0 mm:

| Stepover | Strip at the last wall |
|---|---|
| 2.4 | 0.4 mm |
| 3.5 | 2.5 mm x 57 mm (144 mm2) |
| 4.5 | 2.5 mm |
| 5.5 | 1.2 mm |
| 5.9 | 4.6 mm (269 mm2) |

- [M] Stepover 2.4 (0.4 x D) also leaves much in other sizes: 2.0 mm in a 20 x 20 pocket, 2.0 mm on both sides of a
  12 x 12 island, 1.2 mm in a slot 7 mm wide.
- Hand calculation, stepover 3.5: the rows start at Y = 3 and must reach Y = 37 (34 mm). 34 / 3.5 = 9.71, so the last
  row is number 9 at 3 + 31.5 = 34.5. Its edge is at 37.5. The wall is at 40. The strip is 2.5 mm.
- Cause [C]: `zigzag_lines_on_lattice_reported` (`ops/zigzag.rs`) puts a row at `origin + i * stepover` and stops when
  the position is more than `perp_max`. It puts no row at `perp_max`.
- Warnings [M]: none in the log or in the G-code header.
- Against: a raster has no wall pass by design, and a user can add a Profile. But the first wall gets a full row and the
  last wall does not, and no text tells the user. The rest cut after a larger tool has the same strips (58.7 mm2).

## A-3 Adaptive 2D leaves out a complete pocket

- Job: `real_mix.toml` (made by `a18.py`). One operation, D6, stepover 2.4, depth 5. The drawing has a 60 x 40 pocket at
  (0, 0) and a 20 x 20 pocket at (80, 10).
- [M] Cell 0.1: the 60 x 40 pocket is correct. The 20 x 20 pocket has no motion: 391.2 mm2 at the full height of 5.0.
- [M] Exit code 0, "Ops 1/1 current", and the G-code is written. The one item to act on is "high air cutting".
- [M] The result changes with the position in the drawing. One 20 x 20 pocket alone, D6: X = 0 to 32 gives 755 feed
  lines; X = 33 and more gives 0. Y does the same. The stock origin has no effect.
- [M] The first X with no motion is 33 for D6 and 20 x 20; 24 for D6 and 14 x 14; 66 for D12 and 40 x 40.
  D3 with 10 x 10 has no failure up to X = 400.
- [M] Grids of 36 equal pockets lose 32 (20 x 20, 16 x 16, 12 x 12) and 30 (30 x 12). 25 x 25 and 40 x 30 lose 0.
  Stepover 0.6 to 4.5, the entry style and `cleanup_strategy` do not change it.
- Cause, the silence [C]: `generate_adaptive` (`compute/execute/clearing_2d.rs`) does
  `if level_tp.moves.is_empty() { continue; }` for each region and level, with no finding. The check "generated ZERO
  cutting moves from a non-empty input region" (`generated_empty.rs`) looks at the complete operation only.
- Cause, the missing motion [I]: a small region goes to `contour_parallel_segments` and `emit_capped_walk`
  (`adaptive/path.rs`). That route starts only on a step that is inside the pass load. On solid stock it can refuse each
  step. Why the position matters is not found; a rounding effect on the grid is possible.
- Against: a small pocket alone fails with a clear error, so the user sees it. Only a drawing with more regions is silent.

## A-4 Face leaves a strip at the far edge

- Jobs: `f_d50b`, `f_d50c` (`a20.py`), `f_4.5_None`, `f_5.9_None` (`a19.py`). Default `stock_offset`, depth 2.
- [M] D50 on 200 x 130, stepover 45: Y 115 to 130 stays at full height (15 mm, 3000 mm2). D50 on 200 x 150, stepover 40:
  Y 145 to 150 stays (5 mm, 1000 mm2). D6 on 60 x 40: 1.0 mm at stepover 4.5, 1.6 mm at 5.9.
- [M] Last row of `f_5.9_None.nc`, line 103: `G1 X60.000 Y35.400 Z-2.000 F1500`. The edge is at 35.4 + 3 = 38.4.
  The stock goes to 40.
- Hand calculation, D50 on 130: rows at 0, 45, 90; the next is 135, more than 130. The last edge is 90 + 25 = 115.
- Cause [C]: `face_scan_lines_reported` (`ops/face.rs`) calls the row function of A-2.
- Warnings [M]: none about uncut stock.
- Against: `stock_offset = 10` was correct in the D6 jobs, so the user can prevent it. The default does not, and stepover
  up to one half of D is always correct with the default (the last row is then less than R before the edge).

## A-5 Pocket contour leaves a wall in the middle

- Jobs: `rbl_3.6`, `rbl_4.0`, `rbl_4.5`, `rbl_5.4` (`a25.py`), `rib_5.7` (`a24.py`, picture `rib_5.7.png`).
- [M] D6, depth 5, cell 0.1, 0 cells outside the wall in each job. What stays has the full height of 5.0 mm:

| Stepover | Pocket | What stays in the middle |
|---|---|---|
| 3.6 (0.6 x D) | 60 x 20.2 | wall 1.0 mm wide, 40.8 mm2 |
| 4.0 (0.67 x D) | 60 x 21.8 | wall 1.8 mm, 72 mm2 |
| 4.5 (0.75 x D) | 60 x 23.8 | wall 2.8 mm, 109 mm2 |
| 5.4 (0.9 x D) | 60 x 27.4 | wall 4.6 mm, 171 mm2 |
| 5.7 (0.95 x D) | 40 x 40 | post 5.2 x 5.2 mm |

- [M] G-code of `rbl_4.5.nc` at Z-5: ring 1 is Y13.0 to Y30.8 (lines 55 to 59), ring 2 is Y17.5 to Y26.3 (lines 64 to 68).
  There is no ring 3.
- Hand calculation: ring 2 cuts up to Y 17.5 + 3 = 20.5 and from Y 26.3 - 3 = 23.3. The wall is 2.8 mm.
- Rule: the inset by one more stepover is empty, so the cascade ends. A wall of up to 2 x (stepover - R) can stay.
- Cause: the ring cascade `OffsetRingSet` (`polygon.rs`, used by `ops/pocket.rs`) has no last centre pass [I, from the G-code].
- Warnings [M]: only `project.sim_outside_envelope` (load). No text about uncut stock.
- Against: with a stepover up to R (0.5 x D) it cannot occur. The pocket size must also fit: only some widths have it.
  The app accepts each stepover from 0.05 to 50 mm. `x_pocket_sobig` (stepover 20 on D6) cuts one ring and leaves the middle.

## A-6 Spindle speed outside the machine range

- Jobs: `rpm_500`, `rpm_30000` (`a27.py`), `x_adaptive_rpmbig`, `x_face_rpmbig`. The project file states
  `[job.machine.spindle.Variable] min_rpm = 6000.0, max_rpm = 24000.0`.
- [M] `x_adaptive_rpmbig.nc` line 7: `M3 S99999`. `rpm_30000`: `M3 S30000`. `rpm_500`: `M3 S500`. Exit code 0.
- [M] The log of `x_adaptive_rpmbig` has no text about the spindle. It reports "Peak commanded advance/tooth: 0.008 mm/tooth".
- Hand calculation: a machine that stops at 24000 gives 1500 / (24000 x 2) = 0.031 mm per tooth, about 4 times the report.
- Cause [C]: `MachineProfile` has a `clamp` to the range (`machine/mod.rs`), and the feeds calculator uses the range. The
  emitter (`gcode/emitter.rs`) clamps only when the post definition has `limits.max_rpm`. The machine range is not used there.
- Against: a user must type the value by hand. A GRBL controller limits S to `$30`, so the spindle itself is safe. The error
  that stays is the load number, and the feed that comes from it.

## A-7 A boundary clip leaves a strip that the tool can reach

- Jobs: `bf_40`, `bf_20` (`b5.py`; Face, D50, stock 200 x 130, depth 1.0, boundary `stock` + `inside`), `bd_face_inside0`,
  `bd_pocket_inside6` (`b4.py`; D6, stepover 2.4). Repeat: `./py.sh b5.py`, picture `bf_40.png`.
- [M] `bf_40`: the cut is Y 15.25..104.75. The strips Y 0..15 and Y 105..130 stay at full height (8230 mm2). Exit code 0, no
  text about an uncut area. `bf_20`: strips of 15 mm and 5 mm.
- [M] `bd_face_inside0`: strips of 1.8 mm at both Y edges. `bd_pocket_inside6`: the last ring is 1.2 mm inside the limit.
- G-code of `bf_40`: the cut rows are `G1 X25.000 Y40.000 Z-1.000 F1500` and `G1 X175.000 Y80.000 Z-1.000 F1500` only. The
  rows Y0 and Y120 are rapids at Z29.5, because the clip removes them.
- Hand calculation: `inside` permits the tool centre Y 25..105. The rows are 0, 40, 80, 120. A tool with its centre on Y25 and
  Y105 cuts the full stock. The cut is 40 - 25 = 15 to 80 + 25 = 105.
- Cause [C]: `clip_annotated_to_boundary_set` (`geometry/boundary.rs`) cuts the moves of the finished path. The Face, Pocket
  and Zigzag generators do not read the boundary (they do read the obstacles, `compute::execute::territory`).
- Against: `FEATURE_CATALOG.md` calls the function "stock-boundary clipping", so the clip itself is by design. The finding is
  the silent strip. Adaptive has the same clip and leaves no strip of this type at stepover 2.4.

## A-8 Adaptive with dogbones cuts through the wall

- Jobs: `dz_adaptive` (`b10.py`; 60 x 40, D6, stepover 2.4, depth 5, `dogbone_angle = 90` = the default), `db_adaptive`
  (`b8.py 3`; L shape). Repeat: `./py.sh b10.py`. Pictures: `dz_adaptive.png`, `db.png`.
- [M] cell 0.1: 146 mm2 outside the drawing, at most 2.85 mm from the wall, 5.0 mm deep. The same job without the
  dogbone: 0 mm2 outside.
- G-code (drawing + 10; the tool centre can go to Y47.000), `dz_adaptive.nc` lines 1432 to 1436:
  `G1 X66.668 Y45.443 Z-1.667`, `G1 X66.668 Y46.943`, `G1 X66.668 Y49.943`, `G1 X66.668 Y46.943`, `G1 X66.668 Y45.943`.
  The path goes to the wall and back. The dressup reads this reversal as a corner and adds 3.0 mm into the wall.
- Hand calculation: 49.943 - 47.000 = 2.943 mm past the limit of the centre. 267 fed moves have the centre past the limit.
- Cause [C]: `apply_dogbones` (`dressup/mod.rs`) tests only the turn angle of three fed moves at one Z. It does not know the
  wall or the ring. Its comment says "inside corners". A clearing path has sharp turns that are not corners of the part.
- Warnings: exit code 0. The verdict has only "Much of the path cuts air".
- Against: the dogbone is off by default, and a user has no reason to use it on a clearing pass that a finish pass
  follows. The product accepts it for Adaptive without a note. Zigzag with a dogbone is correct (`dl_zigzag`, `db_zigzag`).

## A-9 Dogbone of the Pocket is too long, and one corner has none

- Jobs: `db_pocket` (`b8.py 3`), `dz_pocket` (`b10.py`). Picture: `db.png` (left).
- [M] cell 0.1: four of the five inside corners have a notch of 15.7 mm2 each, at most 2.05 mm past each wall. The inside
  corner at (0, 40) has none. The path of each ring starts there.
- Hand calculation, 90 degrees, R = 3: the tool edge reaches the corner point when the centre moves R x (sqrt(2) - 1) =
  1.243 mm on the bisector. That is 0.879 mm past each wall. The product moves 3.0 mm: 2.121 mm past each wall. The notch goes
  1.757 mm beyond the corner point.
- Cause [C]: `apply_dogbones` uses `b + direction x tool_radius`. The loop runs from move 1 to the move before the last, and
  the start corner has a ramp or a retract on one side, so it is never tested as a corner.
- Against: the comment of the function and `test_dogbone_overcut_distance` state the length of one tool radius, so the
  length is on purpose. No source for that length is given there. The missing corner has no text. A square part does not
  fit into the pocket at that corner.

## Cases that are correct

All cases are [M] at cell 0.2 mm or 0.1 mm. "Correct" means: 0 mm2 outside
the drawing, 0 mm2 below the floor, 0 mm2 uncut in the reachable area, and no
rapid in stock. The Pocket cases have a stepover of not more than the radius.

- Pocket contour: rectangle; island 12 x 12; island at 8 mm and at 5 mm from the wall; L; U.
- Pocket contour, Zigzag and Adaptive on a dumbbell with a 4 mm neck: both lobes stay (no fault of the B-1 type).
- Pocket contour: 7 mm slot with a ramp entry; nested loops (a pocket in a ring island); two regions with one shared edge; two separate regions (`by_area` and `global`).
- Pocket contour with link moves, leads, arc fit and segment merge.
- Pocket contour with `finishing_passes = 2`.
- Adaptive: no cut outside the drawing in all jobs; slivers of 0.2 mm to 0.6 mm only; the helix entry stays in the region; nested loops.
- A slot of exactly the tool width: each operation fails with a clear error and `export.op_left_out`.
- A tool that does not cut at its centre, entry `none` or `ramp`: Pocket and Zigzag use a ramp; Adaptive warns with `safety.non_centre_cutting_descent`.
- Rest from an earlier tool (D12, then D4): Pocket has no uncut area; Adaptive leaves slivers of 0.7 mm2 or less; a first cut to 3 mm and a rest cut to 5 mm.
- Face: 2.5 mm deep with a 1.0 mm pass (3 layers of 0.834 mm); `one_way`; entry `none`, `ramp` and `helix` with links and leads; D50 on 60 x 40.
- Levels: 5.0 mm with a 2.0 mm pass gives 3 x 1.667 mm. No level is deeper than the stated pass.
- Values that the product refuses with a clear range: stepover 0 or negative; depth per pass 0, negative or 100; floor 0 or negative; feed 0 or negative; plunge 0; spindle speed 0; Face `stock_offset = -3`.
- A feed of 1e6 becomes 3000 mm/min with a warning. A plunge of 20000 becomes 2500 mm/min.
- Obstacles (box, clearance 2.0) at the pocket edge and across the middle: Pocket, Adaptive, Zigzag and Face stay 2.1 mm or more from the clamp; no rapid goes through it.
- Pocket `open_paths` = `extend_left` and `extend_right`, a straight line and a line with a corner: correct side, all the area cut.
- Bull nose, ball nose and tapered ball nose: Pocket, Adaptive, Zigzag and Face stay in the drawing and above the floor. A V-bit with no tip diameter: refused with a clear text.
- `feed_optimization`: a feed above the stated value has the warning `export.feed_above_stated`.
- `top_z` below the stock top on a fresh stock: the first pass is too deep, and the product reports it. `retract_z` below the top: reported. A pinned `bottom_z` on Pocket or Zigzag: refused.
- Drawings (`b11.py`): a clockwise ring; a circle of 720 segments; a wall of 0.6 mm between two pockets; two loops that overlap (the product cuts the union); the same loop twice. Zigzag has the strip of A-2 in the overlap job (2.0 mm).
- A 3 mm cutter with a 6 mm shank, cutting length 6, floor at 10: Pocket, Adaptive and Zigzag put the shank into the wall by 4 mm. The product warns with `project.holder_collision`.
- Dogbone and an island: the corners of the island get no notch (`dz_pocket`).
- Boundary `center`, `inside` and `outside` on the stock: no tool centre outside the boundary.

Observations that are not findings:

- `nc_check.py` reads `layer_mm` and `plunge_mm` from single cells. An edge sliver of 0.4 mm2 gives the full depth. I examined each such value with an independent replay (`W/plu.py`).
- Rest Zigzag and rest Adaptive plunge straight at the plunge feed next to the wall of the earlier cut. The disc overlap is 0.24 or less there. One Adaptive plunge has an overlap of 0.64 at 1.667 mm deep.
- Face accepts a pinned `bottom_z` and does not use it (`fb_-3`: the cut stays at the depth value). The GUI prints a note for this (G-BOTTOMPIN). The CLI prints nothing.
- Adaptive with a ramp entry gives rapids through stock in two jobs (`m_40x30`, `g_L_adaptive_h`). The product warns with `project.rapid_collision`.

