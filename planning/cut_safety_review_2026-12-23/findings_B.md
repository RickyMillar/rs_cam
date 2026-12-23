# Findings, group B: profile, trace, chamfer, v_carve, inlay, inlay_plug

[M] = measured on the emitted G-code (height map of `nc_check.check()`, compared with a shapely ideal).
[C] = read in the code. [I] = inferred. All cases ran on 2026-12-23 with `CLI run`.
In the CLI frame the box minimum of the drawing is at (5, 5) and the stock top is Z0.

| ID | Operation | Event | Size | Severity | How sure |
|---|---|---|---|---|---|
| B-1 | profile, side Inside | When the inside offset splits at a narrow neck, the program cuts only one piece. It is not always the largest piece. No warning. | 509 mm2 of the sweep missing (one 35 x 20 mm lobe) | part | sure |
| B-2 | each op that reads an SVG | The SVG import does not turn the Y axis. The program cuts the mirror image of the picture. No warning. | whole part | part | sure of the motion; the intent is open |
| B-5 | inlay + inlay_plug, V-bit with a flat tip | The plug rides up at each sharp corner of the design and does not seat. No warning. | 0.29 mm (square, tip 1.0), 0.63 mm (star, tip 1.0) | part | sure |
| B-7 | trace, v_carve, inlay, chamfer | A cut below the stock bottom goes into the table. The rule for this exists, but the export warnings and the CLI do not name it. | 8.0 mm (trace), 4.0 mm (v_carve), 2.0 mm (inlay), 1.1 mm (chamfer) | part (table, tool) | sure for the CLI and the G-code header |
| B-4 | chamfer, V-bit with a flat tip | `tip_offset` (default 0.1) is less than the tip radius, so the tip face runs over the edge. The bevel stops too high. No warning. | 0.35 mm (tip 1.0), 0.85 mm (tip 2.0) of 1.5 mm | quality | sure |
| B-6 | inlay + inlay_plug, sharp V-bit | The fit at corners depends on `stepover`. The help text says that the walls do not. | 0.17 mm (star, default), 0.63 mm (star, stepover 0.5), against a stated gap of 0.1 | quality | sure for 0.5; fairly sure for the default |

B-3 is not a finding (the product warns); see "Observations".

The scripts and all `.nc` files are in `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/B`
(`W`). A session cleanup can delete that folder. Each command below runs in `W`; `CLI` is `../cli`.
`EM` = `--tool-set flute_count=2 --tool-set centre_cutting=yes --tool-set cutting_length=25 --tool-set stickout=35`.
`F` = `--set feed_rate=1500 --set plunge_rate=400`.

## B-1: profile Inside cuts one piece of a split offset

Drawing `b_dumbR.dxf`, one closed polyline, mm:
`(0,0) (35,0) (35,8) (50,8) (50,0) (70,0) (70,20) (50,20) (50,12) (35,12) (35,20) (0,20)`.
It is a 35 x 20 lobe and a 20 x 20 lobe with a neck 4 mm wide between them.

```
CLI run profile --input b_dumbR.dxf --tool end_mill:6 --stock-z 12 --memory-limit 3GiB EM F --set side=inside -o b_dumbR.nc
```

G-code [M], line 15 and after: `G0 X57.503 Y15.346 Z0.500`, `G1 X58.000 Y21.432 Z-1.750`. X stays in
57.2 to 72 for the whole program. The 35 x 20 lobe (X 5 to 40) has no motion.

Hand calculation: a 6 mm tool does not pass a 4 mm neck, so the offset by 3 mm gives two rings. The ring
sweep of the small lobe is 20 x 20 - 8 x 8 = 336 mm2. The ring sweep of the large lobe is
35 x 20 - 23 x 8 = 516 mm2. Measured missing: 508.9 mm2, which is the LARGE lobe.

Controls [M]:
- The same shape with the small lobe first in the vertex order (`a_dumb.dxf`): the small lobe is missing (328.9 mm2).
- Neck 6.2 mm: nothing is missing.
- The same drawing with `--set stock_to_leave_radial=0.1`: both lobes are cut.
- The same drawing with `trace` and `compensation=left`: both lobes are cut (`tr_split.nc`, X 8 to 37 and X 58 to 72).

Cause [C]: `crates/rs_cam_core/src/ops/profile.rs`, `profile_contour_reported` (line 342). The comment at
line 366 says "Take the first (largest) result contour", and the code takes the first one. Nothing sorts
by area, and nothing reports the ring that it drops. The path with a radial leave has the ruled
behaviour: it cuts each ring and writes `TabNote::SplitLoop` (line 156, ruling P35 D).

`TabNote::OffsetSplit` is a note of Project Curve only.

Product warnings: none in the log, in the export warnings or in the header, apart from the four
"unmodeled" rows of each run without a simulation.

Argument against: the tool cannot cut the neck, so the hole is not complete in each case. But the product
says nothing, and it cuts both lobes as soon as a leave of 0.1 mm is set.

Related, weaker [M]: `a_C2` (side Outside, a C with a 4 mm gap that the tool closes) leaves the inner room
uncut (784.9 mm2). There the log has a `G-RINGCAP` WARN line; the export warnings do not name it.

## B-2: an SVG is cut as its mirror image

`c4.py` writes the same picture (a letter L, foot at the bottom right) as `L.svg` (Y down, as the SVG
standard states) and as `L.dxf` (Y up).

```
CLI run profile --input L.svg --tool end_mill:6 --stock-z 12 --memory-limit 3GiB EM F -o L_svg.nc
CLI run profile --input L.dxf --tool end_mill:6 --stock-z 12 --memory-limit 3GiB EM F -o L_dxf.nc
```

Result [M]: the DXF part has its foot at low Y (letter L). The SVG part has its foot at high Y. Seen from
above, that is the mirror image of the picture. A rotation does not correct it. Text and logos come out
mirrored; a V-carve of an SVG is the usual case.

Cause [C]: `crates/rs_cam_core/src/io/svg_input.rs`, `root_to_mm` (line 207): `sy = height / vh` is
positive, and no other step turns Y. The code knows the difference: `maps/tier_islands.rs` has the comment
"SVG Y grows downward, world Y grows upward".

Product warnings: none. `rg` over `planning/`, `crates/rs_cam_core/src/io/CLAUDE.md` and
`FEATURE_CATALOG.md` finds no ruling and no note.

Argument against: the viewport can show the mirrored shape before the cut [I, I did not open the GUI or
the web page]. A user who cuts from the Bottom setup gets a second mirror. It can be an intended frame, but
no text says so.

## B-5: an inlay cut with a flat-tip V-bit does not seat

Method: cut the pocket and the plug, turn the plug about the vertical centre line of the design, lower it
to its stated position, and take the largest overlap over the whole map. The plug rides up by that overlap.
Tool: 6 mm V-bit, 60 degrees. `pocket_depth` 2, `glue_gap` 0.2, `stepover` 0.1, cell 0.1 mm.

```
CLI run inlay      --input NAME.dxf --tool v_bit:6 ... --tool-set included_angle=60 --tool-set v_tip_diameter=1.0 --set pocket_depth=2 --set stepover=0.1 F -o NAME_p.nc
CLI run inlay_plug --input NAME.dxf --tool v_bit:6 ... --tool-set v_tip_diameter=1.0 --set pocket_depth=2 --set glue_gap=0.2 --set proud_height=0.6 --set stepover=0.1 F -o NAME_g.nc
```

The first line of each `j_*.log` in `W` has the full command. `i2.py` and `i3.py` run the set.

| Design | Tip diameter | Ride-up [M] | Ride-up, hand calculation |
|---|---|---|---|
| rectangle 12 x 9 | 0 | 0.070 | 0 (measurement noise) |
| rectangle 12 x 9 | 0.5 | 0.144 | 0.127 |
| rectangle 12 x 9 | 1.0 | 0.287 | 0.254 |
| 5-point star | 0 | 0.100 | 0 (measurement noise) |
| 5-point star | 0.5 | 0.381 | 0.291 |
| 5-point star | 1.0 | 0.632 | 0.582 |

With the star and tip 1.0 the gap at the floor is 0.83 mm. The stated `glue_gap` is 0.2 mm.

Hand calculation: at a corner with half angle `h`, the round tip (radius `r`) cannot go into the corner of
the pocket. The plug is cut from the outside, so its corner stays sharp. The ride-up is
`r * (1 - sin h) / tan(a)`, with `a` the half angle of the bit. Square: `0.5 * (1 - 0.7071) / 0.5774 = 0.254`.
Star (h = 19.17 degrees): `0.5 * (1 - 0.3284) / 0.5774 = 0.582`.

Cause [C]: `crates/rs_cam_core/src/ops/inlay.rs`. The module text "**A flat tip.**" (line 45) derives the
fit for a straight wall and says that it holds for each tip. It does not hold at a convex corner of the design.
The sentry `crates/rs_cam_core/tests/inlay_pocket_and_plug_fit_g_inlaysplit.rs` uses only `tip_flat: 0.0`
(lines 400 and 413).

Product warnings: none. `planning/sim_perf_2026-12-09/VBIT_FLAT_TIP_REPORT.md` says "Inlay and edge clear
have no warning", but only about an outline that is narrower than the tip.

Argument against: with a small tip the error is small (tip 0.2 on a rectangle: 0.05 mm by the formula).
A woodworker can round the plug corners by hand.

## B-7: a cut below the stock bottom has no warning in the export

```
CLI run trace    --input r_deep.dxf --tool end_mill:6 --stock-z 12 EM F --set depth=20 --set depth_per_pass=3 -o r_deep.nc
CLI run v_carve  --input d_sq.dxf --tool v_bit:12 --stock-z 4 ... included_angle=60 --set max_depth=8 --set stepover=0.5 F -o d_vc.nc
CLI run inlay    --input d_sq.dxf --tool v_bit:12 --stock-z 4 ... included_angle=60 --set pocket_depth=6 F -o d_in.nc
CLI run chamfer  --input d_sq.dxf --tool v_bit:12 --stock-z 4 ... included_angle=90 --set chamfer_width=5 F -o d_ch.nc
```

(`d1.py` runs the last three.)

| Case | Stock bottom | Lowest Z in the G-code [M] | Below the stock |
|---|---|---|---|
| trace, depth 20 | -12 | -20.000 | 8.0 mm |
| v_carve, max_depth 8 | -4 | -8.000 | 4.0 mm |
| inlay, pocket_depth 6 | -4 | -6.000 | 2.0 mm |
| chamfer, width 5 on a 90 degree bit | -4 | -5.100 | 1.1 mm |
| v_carve, max_depth 30, 30 degree bit (`v_deep`) | -12 | -19.493 | 7.5 mm |

Hand calculation for the chamfer: (5 + 0.1) / tan 45 = 5.1 mm.

Cause [C]: the core has the rule. `depth_beyond_stock` in
`crates/rs_cam_core/src/diagnostics/adapters/from_static_checks.rs` (line 756) gives
`geom.depth_beyond_stock` ("Cuts below the stock"), and `diagnostics/ids.rs` line 366 gives it
`warn(Danger::Part)`. But `Gate::ALL` in `diagnostics/consequence.rs` (line 111) has no gate for it, and
`ProjectSession::export_warnings` (`session/compute/export.rs` line 161) walks only `Gate::ALL`. So the G-code
header and `cli run` do not show it. This is the same class of defect as S3 in `DEFECTS.md`.

Product warnings: the runs above name other subjects only (`tool.v_tip_unmodelled`,
`export.feed_above_stated`, `export.stated_cut_over_limit`). No row says that the cut leaves the stock.

Argument against: the GUI inspector and the MCP tool `get_toolpath_diagnostics` show the caution
[C: the two `depth_beyond_stock_*` sentries]. A user of those surfaces can see it before the export. For the
chamfer the rule reads `chamfer_width` as the depth [C: `depth_semantics: Explicit(chamfer_width)`,
`compute/operation_configs.rs` line 4219]. That is right only near 90 degrees: with a 60 degree bit the depth is
1.73 times the width, so the rule can stay silent there too [I, not run]. A through cut into a
spoilboard is normal for a small excess.

## B-4: a chamfer with a flat-tip V-bit is too small

```
CLI run chamfer --input cw_tip.dxf --tool v_bit:12 --stock-z 12 --memory-limit 3GiB --tool-set included_angle=90 --tool-set v_tip_diameter=1.0 --tool-set centre_cutting=yes --tool-set flute_count=2 --tool-set cutting_length=5.5 --tool-set stickout=35 F --set chamfer_width=1.5 --set side=outside -o cw_tip.nc
```

G-code [M] line 17: `G1 X3.000 Y2.900 Z-1.100 F400`.

| Case | Tip diameter | `tip_offset` | Z of the tip | Bevel not cut [M] | Calculated |
|---|---|---|---|---|---|
| `cw_tip` | 1.0 | 0.1 (default) | -1.1 | 0.35 mm | 0.4 mm |
| `cw_tip2` | 2.0 | 0.1 (default) | -0.6 | 0.85 mm | 0.9 mm |
| `cw_tipo` | 2.0 | 1.0 | -1.5 | 0.00 mm | 0 mm |

Hand calculation: the depth is `(1.5 + 0.1 - 0.5) / tan 45 = 1.1`. The flat tip reaches from the tool centre,
0.1 mm outside the edge, to 0.4 mm inside the edge. A flat ledge of 0.4 mm at Z -1.1 replaces the last part
of the bevel.

Cause [C]: `crates/rs_cam_core/src/ops/chamfer.rs`, `chamfer_depth` (line 121), with a default `tip_offset` of
0.1 for each tip. `bevel_depth_mm` in `compute/operation_configs.rs` (line 583) knows the case
"`o < r_tip`: the tip face touches the corner". The help text of `tip_offset` says that the tip runs in the
air "so the tip does not cut". That is false when `tip_offset` is less than the tip radius.
`UNDERIVED_DEFAULTS.md` line 167 lists the 0.1 default as underived.

Product warnings: none. `warn_bevel_inside_the_tip` (`tool/vbit.rs` line 79) covers only
`chamfer_width + tip_offset <= tip_radius`.

Argument against: the width at the top face is correct, and the user can set `tip_offset`.

## B-6: the inlay fit at corners depends on the stepover

Same method as B-5, with a sharp 60 degree bit, `pocket_depth` 2, `glue_gap` 0.1 (`i4.py`, logs `k_*`).

| Design | stepover 0.05 | default stepover | stepover 0.5 |
|---|---|---|---|
| rectangle 12 x 9 | 0.035 | 0.086 | 0.288 |
| 5-point star | 0.082 | 0.169 | 0.634 |

The values are the ride-up in mm [M]. The noise of the method is 0.03 to 0.08 mm at cell 0.1.
With the default and the star, the gap at the floor is 0.27 mm; the stated gap is 0.1 mm.

The pocket alone, against its ideal wall (`g1.py`; rectangle 30 x 20, `pocket_depth` 3, 12 mm 60 degree bit) [M]:

| stepover | default | 1 | 2 | 3, 5 and 20 |
|---|---|---|---|---|
| largest uncut height on the wall | 0.146 mm | 0.502 mm | 0.848 mm | 0.848 mm |
| mean uncut height on the wall | 0.001 mm | 0.006 mm | 0.017 mm | 0.017 mm |

The low mean shows that the error is local. The floor and the outside of the design are correct in each row. The
operation accepts stepover 20 with a 12 mm bit.

Cause [C]: `ops/inlay.rs` cuts the wall band with scan lines along X at `stepover`. No pass follows the
valley of a corner, so ridges stay there between two scan lines [I: from the place of the worst cells]. The help texts in
`compute/operation_configs.rs` say "The walls do not depend on it" (line 1446, pocket) and "The walls are exact at
any stepover" (line 1568, plug).

Product warnings: none. Argument against: the default stepover is small, the error on a rectangle is near the
noise, and a mallet can press the ridges flat. The finding is then the false help text and the accepted
large values.

## Observations (not findings)

- **B-3, chamfer wider than the cone of the bit** [M]: width 8 with a 12 mm 90 degree bit leaves up to 2.05 mm of
  the bevel uncut; width 6.3 leaves 0.35 mm. The product warns (`tool.reach_past_flute` and
  `export.stated_cut_over_limit`) when the cutting length is the cone height. The text does not say that the bevel
  stays uncut.
- Inlay pocket [M]: the full depth is one pass, with straight plunges of 2 to 3 mm at the plunge feed. The
  operation has no depth per pass. The tool must state that it cuts at its centre.
- Profile with tabs on a circle of 180 chords, radius 25 (`t_circ`) [M]: up to 0.055 mm into the part. I did not
  repeat it with a real `CIRCLE` entity.
- Profile with four 6 mm tabs on a 12 x 12 part (`t_small`) [M]: the bridges are 9.3 mm wide.
- `cli run` cannot state a tool that does not cut at its centre: `--tool-set centre_cutting={...}` is read as a
  text and refused. So I did not test the plunges of such a tool. `centre_cutting` not stated: clear refusal.

## Tried and correct

Profile:
- Outside and Inside on a rectangle, a C, a reversed rectangle and a neck of 6.2 mm.
- Side On, closed and open. An open line with side Inside: clear refusal. A slot as wide as the tool: clear error.
- `finishing_passes` 2 and 3, `climb=false`, `depth_per_pass` 5 in 12 mm, `stock_to_leave_radial` 5 and -1.
- Tabs on a square (outside, inside), a star and a square with a leave of 0.5; tab height 20; tab width 50.
- Ramp entries do not cut the part. No rapid goes through material.
- Refused with a clear reason: `depth_per_pass` 0 and -1, `tab_height` 30, `tab_width` -6, 100 tabs, feed 0 and
  -100, plunge 0, `in_control` compensation on GRBL.

Trace:
- No compensation, left and right, closed (both directions) and open (both directions), one pass, depth not a
  multiple of the pass, an acute V with left compensation.
- Refused: depth 0 and -3, `depth_per_pass` 0 and -1.
- `--units inch` on a drawing of 30 x 20: X moves 762 mm = 30 x 25.4. A DXF with an inch header (2 x 1 inch) and
  no `--units`: X moves 50.8 mm. The two scales multiply, as `io/mod.rs` states.

Chamfer:
- Square, square with a hole (outside and inside), star at 90 and 60 degrees, 1 mm wall, 2 mm slot, width 5.8 on a
  6 mm cone. Refused: negative `tip_offset`, width 0 and -1.

V-carve (error of the depth, largest):
- Star 0.005 mm, square with a hole 0.001, deep star with a 30 degree bit 0.010, square with no depth limit 0.000,
  2 mm slot 0.001, star with a 1.0 mm flat tip 0.017. No cut outside the outline.
- Refused: stepover 0 and 50, tolerance 0 and 5, `max_depth` 0, -2 and 1000.

Inlay and plug:
- Sharp bit with a small stepover: the plug seats within the noise of the method.
- The plug levels follow `depth_per_pass`. `depth_per_pass` 50 warns (`export.stated_cut_over_limit`).
- Refused: `pocket_depth` 0 and -2, stepover 0, `glue_gap` -0.5, `proud_height` -1, plug `depth_per_pass` 0.
