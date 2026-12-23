# Findings, group E: the 3D finishing operations

| ID | Operation | What happens | Size | Severity | How sure |
|---|---|---|---|---|---|
| E-1 | ramp_finish | A straight feed move goes from a deep point to a raised point and cuts the top edge of a pocket wall. The diagnostic of this operation says "The toolpath is safe". | 0.84 mm | part | sure |
| E-2 | drop_cutter, horizontal_finish, radial_finish, spiral_finish, steep_shallow | The operation joins two surface samples with a straight feed move and does not check the line between them. At the top of a steep wall the ball cuts the edge. The size grows with the stepover or the point spacing. | 0.05 to 0.38 mm with default values; 0.58 mm at a stepover of 1 mm; 1.18 to 1.23 mm at 2 mm; up to 2.7 mm at the permitted maximum | part | sure |
| E-3 | pencil | The operation computes a safe height for each point of a pass, but it does not check the straight move between two points. At a corner, two points can be 7 mm apart, and the ball cuts the rim. | 0.61 mm with default values (rib end); 1.23 mm with 3 offset passes of 1 mm and 1.93 mm with 5 (pocket) | part | sure |
| E-4 | ramp_finish | The operation leaves a vertical wall uncut from one ball radius below its top edge to the floor. The warning gives a wrong reason: "tool cannot reach". | 7 mm of a 10 mm wall | quality | sure |
| E-5 | waterline, steep_shallow | At some levels the contour is wrong by up to half a sampling step: the ball goes into the wall. This occurs at a flat floor and on a plain 60 degree slope. With a large `sampling` value the straight moves cut the outer corners of the part. | 0.17 to 0.22 mm with default values; 0.37 mm at sampling 2; 1.02 mm at sampling 5 (the permitted maximum) | part | sure |
| E-6 | scallop, unified_finish | A skin stays on the lower part of a vertical wall. No warning in `CLI run`. | about 1.1 mm thick, 8 mm high | quality | medium |
| E-7 | steep_shallow (the lead-in, on by default) | The tool goes down on a slope from the pocket rim to the first point of a wall contour and cuts the rim. It happens again at each depth level. | 1.21 mm sideways, 1.3 mm deep (6 mm flat end mill, all default values) | part | sure |
| E-8 | pencil | With a ball smaller than `reference_tool_diameter` (6 mm by default) the operation finds no corner at the foot of a vertical wall and writes a program with no cut. The log says that the surface has no such feature. | the whole corner stays uncut (fillet of the 6 mm ball) | quality | sure |

## How the sizes are measured

"Size" is the depth of the cut into the part, normal to the surface: ball
radius less the distance from the ball centre to the STL triangles. The script
is `W/ex.py`; it samples each move every 0.05 mm and uses no grid.
`nc_check.py` gives a much larger number for the same moves (2.3 to 5.7 mm),
because it measures vertically and a vertical wall turns a small side cut into
a large vertical number. Both agree on the move and the place.

`W` = `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/E`,
`CLI` = `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/cli`.
The models are `W/m/<name>.stl` (written by `W/models.py`, 40 x 40 mm):

- `block`: a 20 x 20 mm block, 10 mm high, on a 5 mm base.
- `pocket`: a 24 x 24 mm pocket, 10 mm deep, in a 15 mm plate.
- `rib`: a 1 mm rib, 30 mm long, 8 mm high, on a 5 mm base.
- `boss`, `cpocket`: a round boss and a round pocket, radius 8 mm, centre
  (25, 25) in the G-code frame.
- `dome`, `vee`, `waves`, `slope60`, `slot3`, `slot6`, `hole`: as named.

The repeat at `--cell 0.1` was not done. The grid-free measure above replaces it.

The tool is a 6 mm ball. All other values are the defaults, unless stated. In
the G-code of `CLI run`, X0 Y0 is 5 mm outside the model corner, and Z0 is
5 mm above the model top.

Command for each case (`OP`, `MODEL`, `EXTRA` change):

```
CLI run OP --input W/m/MODEL.stl --tool ball_nose:6 --memory-limit 3GiB -o W/OP_MODEL_ball6.nc \
  --tool-set flute_count=2 --tool-set centre_cutting=yes --tool-set cutting_length=60 --tool-set stickout=70 \
  --set feed_rate=2000 --set plunge_rate=500 EXTRA
cd W && ./py.sh ex.py OP MODEL
```

A shorter command for one case is `cd W && ./py.sh v.py OP MODEL TOOL [value=...]`.
It runs the CLI and the exact measure (`ax.py`, any tool shape). TOOL is
`ball6`, `ball3`, `flat6`, `bull6` (corner radius 1 mm) or `taper` (1 mm tip,
5 degrees). It overwrites `W/OP_MODEL_TOOL.nc`, so run the command of a case
again before you look at its line numbers.

## E-1 ramp_finish cuts the rim of a pocket

`OP=ramp_finish MODEL=pocket`. Lines 1221 and 1222:

```
G1 X30.125 Y33.821 Z-14.191 F500
G1 X31.443 Y35.201 Z-5.599 F2000
```

Hand calculation. The pocket wall is at y = 37 and its top edge is at Z -5. At
76 % of the move the tip is at (31.130, 34.874, -7.638), so the ball centre is
at y 34.874, z -4.638. The distance to the edge is
sqrt(2.126^2 + 0.362^2) = 2.157 mm. The ball radius is 3 mm. The cut into the
edge is 0.843 mm. Lines 993 (0.776 mm) and 509 (0.528 mm) do the same. In all,
6 moves cut more than 0.2 mm.

The error is also in a project with a 3D rough first (`W/p_ramp_finish_pocket.toml`,
line 11112 of its NC file).

Other cases [M]: `slope60` with `slope_from=0` 0.433 mm (line 25, one straight
move of 25 mm across the top edge); `pocket` with `flat6` 0.231 mm (line 748),
`bull6` 0.255 mm (line 1124), `taper` 0.180 mm (line 4658); `block` with `taper`
0.183 mm (line 999). `sampling=0.1` decreases the pocket case to 0.101 mm.

Cause [C]: `finish/ramp_finish.rs`,
`ramp_finish_toolpath_structured_annotated_with_resolution`. It raises each
POINT to the drop-cutter height. It then calls `simplify_path_3d`. Nothing
checks the line between two points, and nothing checks the line again after the
simplification.

What the product says: the diagnostic `geom.ramp_reach_clamp`
(`diagnostics/adapters/from_generation.rs`) says "The toolpath is safe, but
that material is LEFT". `trace/narrate.rs` says "The emitted pass is SAFE".
There is no warning about a cut into the part. The simulation reports
0 collisions.

Against this finding: the doc comment of `ramp_finish_generation_resolution`
admits that a long chord cuts inside a curved wall. That text is about the
chord error of a curved contour (small), not about a jump of 8.6 mm in Z.
`tests/ramp_reach_clamp_pr8b.rs` tests points, not chords.

## E-2 five operations do not check the line between two samples

| Operation | Value | Model | Largest cut | G-code line | Moves over 0.1 mm |
|---|---|---|---|---|---|
| drop_cutter | default | block | 0.133 | 30984 | 143 |
| drop_cutter | `--set stepover=1` | block | 0.575 | 1296 | 46 |
| drop_cutter | `--set stepover=2` | block | 1.184 | 101 | 24 |
| horizontal_finish | default | block | 0.133 | 43821 | 286 |
| horizontal_finish | `--set stepover=1` | block | 0.575 | 3963 | 92 |
| radial_finish | default | block | 0.359 | 929 | 56 |
| radial_finish | default | pocket | 0.376 | 2195 | 52 |
| radial_finish | `--set point_spacing=2` | block | 1.231 | 1217 | 224 |
| spiral_finish | default | rib | 0.122 | 2055 | 33 |
| spiral_finish | `--set stepover=1` | rib | 0.675 | 228 | 56 |
| steep_shallow | default | block | 0.255 | 10138 | 90 |
| steep_shallow | `--set stepover=1` | block | 0.575 | 5475 | 27 |
| radial_finish | default | boss | 0.383 | 2858 | 55 over 0.2 |
| steep_shallow | default | boss | 0.239 | 12842 | 62 |
| steep_shallow | default | cpocket | 0.225 | 4374 | 30 |
| drop_cutter | `--set stepover=1` | vee | 0.133 | 77 | 82 |
| radial_finish | `--set point_spacing=5` (maximum) | pocket | 2.716 | 867 | not counted |
| spiral_finish | `--set stepover=20` (maximum) | block | 1.92 | 27 | not counted |
| drop_cutter, `flat6` | default | block | 0.174 | 12351 | 16 |
| horizontal_finish, `flat6` | default | block | 0.174 | 26062 | 32 |
| steep_shallow, `flat6` | default | block | 0.291 | 17612 | 169 |
| steep_shallow, `bull6` | default | block | 0.277 | 18751 | 167 |
| radial_finish, `taper` | default | pocket | 0.226 | 1109 | 104 |

Steep_shallow on `slope60` is in E-5. Spiral on dome and boss is 0.064 mm, which is near the tolerance.

Example, drop_cutter with stepover 2, line 101:
`(12.000, 14.000, -15.000)` to `(14.000, 14.000, -5.354)`.

Hand calculation. The block corner is at (15, 15, -5). At 76 % of the move the
ball centre is at (13.515, 14.000, -4.692). The distance to the corner is
sqrt(1.485^2 + 1.000^2 + 0.308^2) = 1.817 mm. The cut is 3 - 1.817 = 1.18 mm.

Cause [C]: `raster_toolpath_from_grid` (drop_cutter, and the shallow part of
steep_shallow) feeds straight between lattice points. The lattice pitch along
the row is the stepover. `finish/radial_finish.rs`, `finish/spiral_finish.rs`
and `finish/horizontal_finish.rs` do the same between their samples. The
repair exists: `surface/chord_refine.rs` divides such a move. Only scallop,
unified_finish and `surface_link.rs` call it. Scallop, unified_finish and
waterline are correct on the same three models (at most 0.06 mm).

What the product says: nothing about a cut into the part. The guard that finds
this error for 2.5D operations (`compute/model_gouge.rs`) is off for all 3D
finishers. The reason in `compute/catalog/capabilities.rs` (`Exempt`) is "the
op follows the surface itself (the 3D finishers)". That is not true between
two samples. The projects `W/p_cv_drop_cutter.toml`, `W/p_cv_radial_finish.toml`
and `W/p_cv_horizontal_finish.toml` (a 3D rough first, then the finish) show
the same cuts, 0 collisions and no such warning.

Against this finding: the defaults give a fine lattice, and then the error is
0.09 to 0.38 mm on a sharp edge at a vertical wall only. On the dome with
stepover 1 mm it is 0.05 mm. A user who wants a sharp vertical wall can use
waterline. `planning/tech_debt_2026-10-19/maps/core-finish.md` already notes
that these operations do not call `chord_refine`; it gives no size and does not
say that the part is cut. ROADMAP item 12 is about links, not about cuts.

## E-3 pencil cuts the rim at a corner of a pass

Default values, `OP=pencil MODEL=rib`. Lines 145 and 146:

```
G1 X24.568 Y6.901 Z-13.000 F500
G1 X25.980 Y7.874 Z-5.938 F2000
```

Hand calculation. The rib is x 24.5 to 25.5, y 10 to 40, top at Z -5. At 75 %
of the move the ball centre is at (25.632, 7.634, -4.679). The nearest point
of the rib is its corner (25.5, 10, -5). The distance is
sqrt(0.132^2 + 2.366^2 + 0.321^2) = 2.391 mm. The cut is 0.61 mm. On `block`
the largest default value is 0.17 mm, on `pocket` and `slot6` 0.13 mm.

Offset passes make it larger. Repeat:
`./py.sh v.py pencil pocket ball6 num_offset_passes=5 offset_stepover=1`.
Lines 889 and 890:

```
G1 X17.847 Y19.140 Z-15.000
G1 X17.473 Y12.225 Z-5.000
```

Hand calculation. The pocket wall is at y = 13, its top edge is at Z -5. At
76 % of the move the tip is at (17.564, 13.912, -7.439), so the ball centre is
at y 13.912, z -4.439. The distance to the edge is
sqrt(0.912^2 + 0.561^2) = 1.071 mm. The cut is 3 - 1.071 = 1.93 mm.

| `num_offset_passes` x `offset_stepover` | block | pocket | Moves over 0.2 mm (pocket) |
|---|---|---|---|
| default (1 pass) | 0.17 | 0.13 | 0 |
| 2 x 0.5 | 0.425 | 0.126 | 0 |
| 2 x 1 | 0.204 | 0.659 (line 380) | not counted |
| 3 x 1 | 0.204 | 1.234 (line 555) | 17 |
| 5 x 1 | 0.204 | 1.929 (line 890) | 41 |
| 2 x 2 | 0.162 | 1.583 | not counted |
| 10 x 3 | 2.048 (line 2064) | not run | not run |

Cause [C]: `paths_from_sampled` in `finish/pencil/chain_paths.rs` moves each
point of the chain sideways and then `lift_to_surface` sets the height of each
POINT. Nothing checks or divides the move between two points. Where the chain
turns at a corner, two adjacent points go in different directions and the move
between them becomes long. The moves are not links: with `hookup_distance=0.5`
the same cuts stay (1.929 mm and 0.600 mm) [M].

What the product says: nothing about a cut into the part.

Against this finding: with default values it is two moves at the end of a thin
rib. The large sizes need three or more offset passes of 1 mm, on a wall with a
sharp rim. On `slope60` with 5 x 1 the cut is 0. The code has a note about links
that are not refined ("G-TIERBURIAL, open" in `finish/pencil/emission.rs`), but
that is a different place.

## E-4 ramp_finish leaves the lower part of a vertical wall

`OP=ramp_finish MODEL=block`. The block wall goes from Z -5 to Z -15. The loops
go down to Z -8.0 and no deeper. The rest of the wall gets no pass. Waterline
with the same tool and model cuts the wall to the floor.

Hand calculation. At wall contact the ball centre is 3.0 mm from the wall. A
point 0.001 mm nearer than that touches the top edge when the drop cutter
computes its height, and the height is then the edge height less the radius:
-5 - 3 = -8.0. The clamp raises each deeper point to this height.

What the product says: in a project, "Ramp raised: tool cannot reach", with the
advice to use a smaller tool or a longer tool. The tool can reach: waterline
does it. A smaller ball gives the same result at its own radius. `CLI run`
prints no warning.

Against this finding: the material that stays is not a danger, and a project
does warn. The warning is the reason why the severity is `quality`.

## E-5 waterline cuts the wall at the level of a flat floor

`OP=waterline MODEL=cpocket`, default values. Lines 4681 and 4682 go through the
point (27.0, 29.75, -13.01). Hand calculation: the distance from the pocket axis
(25, 25) is sqrt(2.0^2 + 4.75^2) = 5.154 mm. The largest permitted distance is
8 - 3 = 5.0 mm. The cut into the wall is 0.154 mm (the script gives 0.156).

`MODEL=boss`: lines 3074 and 3075 go through (28.5, 14.75, -13.01). The distance
from the axis is 10.83 mm and it must be 8 + 3 = 11 mm. The cut is 0.17 mm. Line
3008 is a straight plunge down the wall at (35.25, 28.5), also 0.169 mm inside.

`MODEL=slope60`, steep_shallow, default values: the wall is a plain 60 degree
slope. At Z -14 the correct contour is at X 15.0, but the whole contour line is
at X 15.25: 77 moves. The horizontal error is 0.25 mm, half of the 0.5 mm
sampling. Normal to the slope it is 0.25 x sin 60 = 0.217 mm (the script gives
0.216; the lead arc at line 1968 gives 0.245). Waterline does the same with
`climb=false`: 0.210 mm at Z -13.93, line 3084, 77 moves. With its default
values waterline is at 0.03 mm there, because its levels have another Z.

| `--set sampling=` | cpocket | boss | dome |
|---|---|---|---|
| 0.5 (default) | 0.156 | 0.169 | 0.03 or less |
| 2 | 0.293 (line 1116) | 0.370 (line 669) | 0.293 (line 631) |
| 5 | 0.935 (line 85) | 0.993 (line 212) | 1.017 (line 307) |

steep_shallow with `--set sampling=5` uses the same contours and cuts the outer
corner by 1.84 mm (boss line 255, pocket line 88).

At sampling 5, line 85 of cpocket goes from (7, 2.172, -6) to
(2.172, 7, -6.039): one straight move across the outer corner of the part.

Cause. (a) Default values: on `cpocket` the error is only at the level on the flat floor.
`waterline_ladder` in `ops/waterline.rs` moves that level down by
`FLAT_FACE_NUDGE_MM` (0.01 mm), to -13.01 [C]. The contour there also runs in a
cross of lines over the flat floor (cpocket, lines 4650 to 4730) [M]. The other
levels are correct to 0.021 mm [M]. In `geometry/contour_extract.rs`,
`find_interval_boundary_x` and `find_interval_boundary_y` return the MIDDLE of
the lattice cell when the fibre has no interval end in the cell ("Fallback:
midpoint") [C]. This occurs when the X fibre and the Y fibre do not agree about
a node (`x_blocked && y_blocked`). All three wrong points are such middles on
the 0.5 mm lattice: (27.0, 29.75), (28.5, 14.75), (35.25, 28.5) [M]. That the
fibres do not agree 0.01 mm below a flat facet is inferred [I]. On `slope60`
the error is also half a cell, when the correct contour is exactly on a lattice
line; the same fallback is the probable cause [I]. (b) Large sampling: the waterline operation does not check its chords
with `surface/chord_refine.rs` [C]. The schema permits sampling from 0.1 to 5.0.

What the product says: nothing about a cut into the part.

Against this finding: 0.17 to 0.22 mm is small, and it occurs at few levels. A
sampling of 5 mm is a coarse value that the user must type.

## E-6 scallop and unified_finish leave a skin on a vertical wall

`OP=scallop MODEL=block`. The block wall is at y = 15 and goes from Z -5 to
Z -15. At x = 25, y = 14.0 the finished surface is at Z -6.08. The ball can
reach Z -14.24 there. The skin is y 13.9 to 15, thus 1.1 mm thick, and up to
8.1 mm high. In the floor band of the block, 17 % of the area is more than
0.5 mm high and 8 % is more than 2 mm high. unified_finish leaves less: 7 % and
3 %. Command: `./py.sh un.py scallop block ball6` and
`./py.sh prof.py scallop block y 25 10 16`.

Cause [I]: the last ring on the floor has its ball centre at about y 10.9. The
next ring, at about y 12.4, is already on the top edge of the wall. The step
between rings comes from the local slope, and no ring is at wall contact
(y 12.0).

Tapered ball on `pocket`: no cut into the part, but scallop leaves more than
2 mm on 6.4 % of the area and unified_finish more than 0.5 mm on 3.6 %.

What the product says: `CLI run` prints no warning. `ScallopReport::standing_mm2`
holds an estimate of such area, but the log does not show it.

Against this finding: a flat-tool rough that leaves 0.3 mm takes most of the
skin away first; then only the rough allowance stays. A scallop pass is a poor
choice for a vertical wall. The part is not cut, so nothing is spoiled.

## E-7 the lead-in of steep_shallow cuts the pocket rim

Repeat (default values, 6 mm flat end mill, model `pocket`):

```
cd W
./py.sh b1.py steep_shallow pocket flat6
./py.sh ax.py steep_shallow pocket flat6
```

`ax.py` measures any tool shape: the least distance from a point of the STL
surface to the outline of the cutter, when the point is inside the cutter. It
gives the same numbers as `ex.py` for the ball (0.934 and 0.935 mm on one case).

G-code, `W/steep_shallow_pocket_flat6.nc`, lines 3170 to 3176:

```
G1 X16.000 Y19.328 Z-5.000 F500
G1 X17.111 Y17.665 Z-14.000
G2 X16.390 Y17.367 Z-14.000 I-1.111 J1.663 F500
G1 X16.000 Y17.328 Z-5.000
G2 X14.586 Y17.914 Z-5.000 I-0.000 J2.000 F500
G1 X16.000 Y16.500 Z-14.000
G1 X16.500 Y16.000 Z-14.000 F2000
```

Hand calculation. The pocket wall is at x = 13 and the plate top is at Z -5.
Line 3175 goes from (14.586, 17.914, -5) to (16.0, 16.5, -14). At 14.5 % of the
move the tool centre is at (14.791, 17.709) and the tip is at Z -6.306. The
rim point (13.0, 17.69, -5) is 1.79 mm from the tool axis. The tool radius is
3 mm. Thus the side of the tool is 1.21 mm inside the wall, and the tip is
1.31 mm below the plate top. The same cut occurs at the other levels: 1.183 mm
at Z -13 (line 2844), 1.154 mm at Z -12 (line 2513). 16 moves cut more than
0.2 mm.

The lead-in is the source [M]. `./py.sh ld.py steep_shallow pocket flat6` makes
a project with this one operation, three times:

| Lead-in | Arc fitting | Deepest cut | Moves over 0.2 mm |
|---|---|---|---|
| off | off | 0.287 mm (this is E-2) | 7 |
| on | off | 1.209 mm | 25 |
| on | on | 1.209 mm | 25 |

With the round pocket `cpocket` the lead-in changes 0.285 mm to 0.388 mm. With
the 6 mm ball the lead-in adds nothing on `pocket`, `boss` and `cpocket`.
ramp_finish has no added cut on `pocket` and `boss`. waterline has none on
`pocket` and `cpocket` with the two tools, but on `boss` with the ball the
lead-in changes 0.169 mm to 0.231 mm (at the bad contour of E-5).

Cause: `dressup/mod.rs`, `apply_lead_in_out`. The operation does not state the
material side, so the arc turns left, here to the wall side
(`finish/steep_shallow.rs` sends `RingMaterial::NotStated`) [C]. The probe
lifts the arc points to the rim, Z -5 [M]. The last piece, from the arc to the
cut start, is `closing` [C]:

```
let mut held = hold_lead_chords(surface, from, vec![plunge_end]);
held.pop();
held.push(plunge_end);
```

`hold_lead_chords` calls `surface/chord_lift.rs`, `lift_chords_to_leave`. That
function lifts each end point first [C]. The cut start (16.0, 16.5) is exactly
3.0 mm from the wall, and the drop cutter counts this as contact with the rim:
the point (16.000, 17.328), also 3.000 mm from the wall, is lifted to Z -5 in
line 3173 [M]. So the end point goes up to Z -5, the whole piece is flat at the
rim height, and no point is put in between. Then `pop` removes the lifted end
and `push` puts the deep end back. The result is one straight move from the rim
to the depth, with no check [I: read from the code, and it agrees with the
G-code]. The doc comment of `lift_chords_to_leave` names this case ("with the
full tool a cut tangent to a wall reads the wall top").

What the product says: nothing about a cut into the part. The project run
prints vendor depth warnings and "0 collisions". The model gouge guard is
`Exempt` for this operation.

Against this finding: the P48 fix (556e7ab5b, 2026-11-22) and its sentry
`a_lead_arc_over_a_surface_holds_the_leave_p48` cover lead moves, so this looks
like a closed case. But the sentry has a low ridge on an open floor, and its
cut start does not touch a wall. The CLI contains that fix (its version text is
`e3da54be0-dirty`).

## E-8 pencil finds no corner at the foot of a vertical wall

Repeat: `./py.sh v.py pencil pocket ball3`. The NC file has no cutting move.
The exit code is 0.

| Model | Tool, value | `G1` lines in the file |
|---|---|---|
| pocket | ball 6 | 797 |
| pocket | ball 5.9 | 1 (the retract) |
| pocket | ball 4, ball 3, `taper` | 1 |
| pocket | ball 3, `reference_tool_diameter=3` | 780 |
| pocket | ball 3, `reference_tool_diameter=12` | 1 |
| pocket | ball 3, `min_valley_depth=0` | 1 |
| block, boss, slot3, slot6, rib | ball 3 | 1 |
| slope60, vee | ball 3 | 244 |

Hand calculation. The 6 mm ball leaves a fillet in the corner of floor and wall.
The gap along the diagonal is 3 x (sqrt(2) - 1) = 1.24 mm. A 3 mm ball leaves
0.62 mm. So the 3 mm ball has material to remove, and this is the purpose of
the operation.

Cause [C]: `polyline_passes_depth` in `finish/pencil.rs` drops the pencil tool
and the reference tool at the XY position of the corner line. It keeps the line
if the reference tool stays higher. At a vertical wall the corner line is
directly below the rim. Both balls then rest on the rim, 10 mm above the floor.
The difference is 0, and the operation rejects the line. When the tool is not
smaller than the reference, the function uses the tool's own height only
(10 mm), and it keeps the line.

What the product says: the log says "Generated an empty toolpath, and that is
expected here ... this surface has none of that feature"
(`compute/generated_empty.rs`). That is false for this model. `CLI run` adds
"no cutting move". A project run says "generated but produced zero in-material
cut" and gives the advice to check the setup and the stock position.

Against this finding: an empty program damages nothing, and a project run shows
that there is no cut. `detector=rest_depth` makes some cuts on `pocket`
(138 lines), but none on `block`. A wall of 60 degrees is correct. No sentry in
`finish/pencil/tests.rs` that I found has a vertical wall and a smaller tool.

## Cases that are correct

"Exact" is the measure of `ax.py`. All sizes are in mm.

- Clamp (box obstacle in a project, clearance 1.0), `pocket`, ball6, a rough and
  all ten operations: the least distance from the tool side to the box is 1.01.
- The same with flat6 for drop_cutter, waterline, steep_shallow, ramp_finish and
  spiral_finish: correct.
- Boundary (stock, offset -12; centre, inside, outside), ten operations on
  `pocket`: the tool centre stays inside the permitted rectangle.
- `stock_to_leave=0.5`, eight operations on `pocket`, `dome`, `slope60`: no
  error in addition to E-1, E-2 and E-5.
- scallop, ball6, 12 models: 0.059 or less. Also with slope limits, inside_out,
  continuous and iso_field: 0.052 or less.
- unified_finish, ball6, 12 models: 0.053 or less. Also with pencil claims:
  0.037 or less.
- waterline, ball6, on block, rib, pocket, dome, vee, waves, slope60, hole, slot3
  and slot6: 0.030 or less. On block with flat6 0.019 and bull6 0.021.
- waterline with `taper` on block and pocket: 0.102 at the sharp corner.
- waterline z_step 6 and 10 on block: correct levels.
- pencil, ball6, on dome 0.043, vee 0.006, slope60 0, slot3 0.015.
- pencil on waves and hole: no cut, and the stated reason is correct.
- spiral_finish, default, on dome, boss, vee, cpocket, slot3: 0.064 or less.
- ramp_finish on dome 0.051, boss 0.044, block with flat6 0.030 and bull6 0.063.
- drop_cutter slope limits: 0.083 or less. `min_z=5` cuts only the top, as the
  help text says.
- Rapid moves after a rough, ten operations on `block` and `pocket`:
  `nc_check.py` finds no G0 through material.
- No operation goes below the stock bottom.
- Tool kind: scallop and unified_finish refuse flat and bull nose, pencil
  refuses them too. The reason is clear.
- Nonsense values, refused with a clear reason and no file: stepover 0, -1 and
  nan; scallop_height 3 and -0.1; z_step 0; sampling 0 and nan; max_stepdown 0;
  angular_step 0; stock_to_leave -1; threshold 0; crossed slope limits.

## Notes, not findings

- `waterline` with `z_step=20` (the maximum) on `block` (15 mm high) writes a
  program with no cut, and the log says that the surface has no such feature.
  The vertical walls are there. A project run warns "zero in-material cut".
  ramp_finish refuses the equivalent case.
- The project run of spiral_finish warns that rapid moves go through stock;
  `nc_check.py` finds none. I did not find out which one is correct.
- `nc_check.py` reports a straight plunge of 2.732 mm at F500 for steep_shallow
  after a rough (block line 13428, pocket line 22858). I did not judge it.
- Not tested: drop_cutter, spiral_finish and horizontal_finish with `taper` on
  `pocket` (more than 100 s), and the largest values of ramp_finish on `slope60`
  with `order_bottom_up`.
