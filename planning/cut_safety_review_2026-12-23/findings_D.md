# Findings D: adaptive3d (3D Rough)

Status: complete. D-1 to D-6 are checked. The observations, the correct cases and the cases that I did not check are at the end.

Marks: [C] read in the code, [M] measured by a run in the work folder, [I] inferred.

| ID | Operation | What happens | Size | Severity | How sure |
|---|---|---|---|---|---|
| D-1 | adaptive3d, both strategies, also rest roughing | The tool enters a vertical model wall sideways. The limit is the segment merge tolerance (0.3 mm), not the operation Tolerance (0.1 mm). No warning. | 0.2 to 0.3 mm sideways (6 mm tool), 0.12 to 0.2 mm (3 mm rest tool) | `part` (small) | sure of the motion; the ruling B2 can make it accepted |
| D-2 | adaptive3d, both strategies | A thin wall strip stays on each level. One pass at a later level then cuts it over its full height. | 13.5 to 19.5 mm deep at Depth/Pass 3 mm, 0.65 to 2.2 mm wide | `tool` | sure; `CLI project` warns in most cases, `CLI run` does not |
| D-3 | adaptive3d, contour_parallel | A 7.0 mm gap between two islands is not cut by a 6 mm tool. | 88.6 mm2, 14 mm high | `quality` | sure; only a note in the diagnostics |
| D-4 | adaptive3d, contour_parallel, tool that does not cut at its centre, entry Plunge or Ramp | The planner refuses the entries and drops the cuts after them. The full ring of stock round the model stays uncut. The program header has no warning. | 1155 mm2, 23 400 mm3, up to 24.5 mm high | `quality`, and `tool` for the next operation | sure |
| D-5 | `CLI run`, each operation that I tried | `--spindle-speed N` has no effect. The program has the suggested speed. No message. | S13638 for a requested 8000, 12000, 24000 and 0 | `tool` | sure |
| D-6 | adaptive3d, both strategies, boundary `model_silhouette` with containment `outside` | The levels stop inside the boundary. The last ring then cuts the outer strip in one pass over its full height. With contour_parallel the tool also plunges straight down through that strip. | 19.5 mm deep, 2.4 mm wide, on all four sides, at Depth/Pass 3 mm and feed 2000; two plunges 19.5 mm deep at 500 mm/min | `tool` | sure of the motion; partly warned |

## How to repeat

The work folder is `W` = `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/D`. The CLI is `W/../cli`.

The models are boxes, made with trimesh. Each has the base plate (0,0,0)-(60,60,5). Coordinates are in mm.

- `slot6`: plus (0,0,0)-(27,60,20) and (33,0,0)-(60,60,20). The open slot is 6.0 mm wide.
- `islands`: plus (10,20,0)-(25,40,20) and (32,20,0)-(50,40,20). The gap is 7.0 mm.
- `island`: plus the box (20,20,0)-(40,40,20), turned 30 degrees round Z about its centre.
- `cyl`: plus a cylinder at (30,30), radius 12, Z 0 to 20.
- `small`: plus walls of 20 mm height that leave a pocket of 9 x 9 mm at (20,10)-(29,19).
- `pocket`: plus walls of 20 mm height that leave a pocket of 30 x 30 mm at (15,15)-(45,45).

`CLI run` command, with NAME, STL and EXTRA:

```
W/../cli run adaptive3d --memory-limit 3GiB --input W/STL.stl --tool end_mill:6 \
  --tool-set flute_count=2 --tool-set cutting_length=60 --tool-set stickout=70 \
  --tool-set centre_cutting=yes --set entry_style=plunge \
  --set feed_rate=2000 --set plunge_rate=500 --set stepover=1.5 EXTRA -o W/NAME.nc
```

`CLI project` command:

```
W/../cli project --memory-limit 3GiB --output-dir W/NAME.out --emit-gcode W/NAME.nc --summary W/NAME.toml
```

Frames: `CLI run` puts Z0 at the stock top, 5 mm over the model. The stock is 70 x 70 x 25 mm, and the model is at (5,5,-25). The project files put Z0 at the stock bottom, and the model is at (5,5,0).

`W/ncl.py` is a copy of `nc_check.py` with the option `--side S`. It makes the tool radius smaller by S for the gouge test only. A gouge that goes to 0 at S = 0.3 is a cut of less than 0.3 mm sideways.

## D-1: sideways cut into a vertical wall

This is the first lead of the brief. The motion is real. It is not an error of the checker.

G-code of `base.nc` (terrain_small, 6 mm flat, first lead), lines 24805 and 24806:

```
G1 X71.272 Y2.384 Z-49.370 F500
G1 X70.708 Y2.000 Z-53.500
```

Hand calculation: the model edge is the plane Y 5.0. The tool radius is 3.0. At the start of the move the centre is at Y 2.384, so the tool edge is at Y 5.384. That is 0.384 mm over the model edge, at Z -49.370. At the end the centre is at Y 2.000 and the tool edge is at Y 5.000. Between the two, the tool goes down while it is still over the edge. Example: at Y 2.200 the tool edge is 0.2 mm over the model edge, and the tip is at Z -51.35, which is below the surface there.

Gouge depth against the sideways allowance S (cell 0.1) [M]:

| Program | S 0.05 | S 0.10 / 0.12 | S 0.20 | S 0.30 |
|---|---|---|---|---|
| `base.nc`, near (70.45, 5.05) | 3.10 | 2.36 / 2.02 | 0.64 | 0 |
| `gone.nc`: pocket, geodesic, Depth/Pass 40, line 364 (S 0.05) and line 353 | 4.633 | - / 2.839 | 0.945 | 0 |
| `gr6.nc` op R1: small, 3 mm tool after a 12 mm tool, leave 0, lines 715-719 | 0.735 | - / 0.337 | 0 | 0 |
| `glev.nc`: leave 0, contour_each_level, line 1561 | 0.222 | - / 0.074 | 0 | 0 |

`gone.nc` lines 362-363: `G1 X46.700 Y45.820 Z5.500 F500`, then `G1 X45.830 Y46.711 Z5.500 F2000`.

Cause [C]: `Adaptive3dGeometry::chord_tolerance` (`crates/rs_cam_core/src/adaptive3d/mod.rs`) returns `tolerance.max(segment_merge_tolerance)`. The chord lift (`surface/chord_lift.rs`, `lift_chords_to_leave`) uses it. The gouge guard (`compute/model_gouge.rs`, `allowance_probe_radial_tolerance_mm`) makes its probe smaller by the same value. So the guard cannot see this cut. The default of the merge tolerance is 0.3 mm (`compute/config.rs`, `default_segment_merge_tolerance`).

Proof of the cause (cell 0.1; gouge at S 0.02 / 0.05 / 0.12 / 0.20) [M]:

| Model | Merge | Tolerance | Gouge |
|---|---|---|---|
| cyl | on | 0.1 | 8.068 / 3.186 / 0.156 / 0 |
| cyl | on | 0.02 | the same program, 2793 moves |
| cyl | off | 0.1 | 8.068 / 3.186 / 0 / 0 |
| cyl | off | 0.02 | 0 / 0 / 0 / 0 |
| island | on | 0.1 and 0.02 | 0.672 / 0.578 / 0.297 / 0 |
| island | off | 0.1 | 0.177 / 0 / 0 / 0 |
| island | off | 0.02 | 0 / 0 / 0 / 0 |

The programs are `d1{cyl,island}{m,n}{1,2}.nc` (m = merge on, n = merge off; 1 = tolerance 0.1, 2 = 0.02).

Warnings of the product: none for this cut.

Against the finding: the operator ruling B2 (2026-10-23, in the comments of `model_gouge.rs`) says that a graze within the own tolerance of the operation is not a defect. 3D Rough states an axial leave only. The merge tolerance is a visible field. For a rough with a later finish, the finish does not remove this mark, because it is a cut into the part.

For the finding: the operator value Tolerance has no effect while the merge is on. With leave 0 the cut goes into the part. The 3 mm rest tool cuts 0.12 to 0.2 mm sideways, and its radius is 1.5 mm.

## D-2: one pass cuts a strip of many levels

Command 1: STL `slot6`, no EXTRA (`cp_slot6.nc`). Lines 744-746:

```
G1 X64.250 Y2.000 Z-4.500
G1 X63.500 Y2.000 Z-24.000 F500
G1 X38.750 Y2.000 Z-24.000 F2000
```

Calculation: line 746 is 24.75 mm long and removes 315 mm3 [M]. The stock is 19.5 mm high there (Z -4.5 to -24.0). 315 / (24.75 x 19.5) = 0.65 mm wide. The Depth/Pass is 3 mm.

Command 2: STL `island`, EXTRA `--set clearing_strategy=geodesic_adaptive` (`ga_island.nc`). Lines 9522-9524:

```
G1 X5.000 Y2.000 Z-19.500 F500
G1 X2.000 Y5.000 Z-19.500 F2000
G1 X2.000 Y65.000 Z-19.500
```

Line 9523 is 4.24 mm long and removes 127.7 mm3 [M]. The stock is about 13.5 mm high. 127.7 / (4.24 x 13.5) = 2.2 mm wide.

Other cases [M]: `cflat.nc` (Depth/Pass 7, detect_flat_areas) line 312 cuts 9.5 mm deep over 61 mm and removes 502 mm3. `ggslot6.nc` cuts 19.5 mm deep. `s10.nc` (stepover 10) cuts 13.5 mm deep at line 15785.

Cause: not found. The ring on the outer band repeats at Z -4.5 on each level, and the band below it stays.

Warnings of the product: `CLI project` gives `project.sim_outside_envelope` in most cases. `ychsmall` and `ycrsmall` (contour_parallel, layer 13.5 mm at (2, 39.5)) give no WARNING. `CLI run` has no simulation; its header says "Depth of cut not measured".

Against the finding: the strip is thin, so the force is low. The simulation warns in most cases. The tests `a_fresh_level_cuts_the_band_of_a_sweep_region_p43` and `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44` are known red tests about bands and slots, so a part of this can be known.

## D-3: a 7.0 mm gap stays uncut with a 6 mm tool

Command: STL `islands`, no EXTRA (`cp_islands.nc`). The same result comes from `CLI project` (`gcislands.nc`).

Uncut stock [M]: X 30.7 to 36.3, Y 26.5 to 43.5, 14 to 15.5 mm high, 1241 mm3. The area is 88.6 mm2 after an erosion of 0.6 mm.

Calculation: the gap in stock X is 30.0 to 37.0. The tool centre can go from X 33.0 to X 34.0. So the tool fits, with 1.0 mm to spare.

The gaps of 8, 9, 10 and 12 mm are cut to the floor [M]. The values min_region_cut_length 0, stay-down 0 and 500, and `region_ordering=by_area` do not change the 7 mm result [M].

Cause: not found. The geodesic strategy leaves the same place (98.5 to 105 mm2), but its warning `geom.rough_left_stock` names it.

Warnings of the product: no WARNING in the header. One console note: "15.00 mm high, 6.75 mm wide, 195.2 mm2 at (31.8, 29.5) at a wall".

Against the finding: a note names the place and the size. A rest operation can cut it. The known red test `..._p44` is about a slot that is too narrow for the field. It uses the geodesic plan, so it is not the same path, but the family is the same.

## D-4: a tool that does not cut at its centre leaves the full outer ring

`CLI run` cannot state such a tool. Use the project file `W/nccpsmall.toml` (STL `small`, contour_parallel, stepover 1.5, entry Plunge). The tool line is:

```
centre_cutting = { stated = "no", centre_core_diameter_mm = 2.0, blade_protrusion_mm = 0.3 }
```

| File | Tool and entry | Entries refused | Uncut |
|---|---|---|---|
| `nccpsmall` | no, plunge | 2429 | 1155 mm2, 23 435 mm3 |
| `nccrsmall` | no, ramp | 2429 | the same ring |
| `nccp2small` | no, plunge, stepover 2.0 | 2118 | 1180 mm2 |
| `nccpislands` | no, plunge, STL `islands` | 2118 | 1155 mm2, 6626 mm3 |
| `ncchsmall` | no, helix | 0 | 54 mm2, in the pocket only |
| `ychsmall`, `ycr1small`, `ycr3small`, `ycr10small` | yes, helix and ramp 1, 3, 10 degrees | 0 | 2 mm2 or less |

All values are [M]. The lowest Z of `nccpsmall.nc` is 5.5. The plan floor is 0.5. The ring is 5.75 mm wide and up to 24.5 mm high.

Calculation: the steepest legal ramp is atan(0.3 / 2.0) = 8.53 degrees. A descent of 3 mm needs 3 / 0.15 = 20 mm of path. A side of the ring is 70 mm long. So a legal ramp exists [I].

Cause [C]: `effective_entry_style` (`adaptive3d/path.rs`) changes Plunge to a ramp at the legal angle. `plan_entry` (`adaptive3d/clearing.rs`) finds no legal descent at the point. `stamp_and_advance` then writes only `tracing::info!("G-CENTRECUT entry refused: no core-legal descent")` and sets `core_blocked = true`. `PlannerCursor::drops` drops each cut until the next legal entry.

Warnings of the product: no WARNING in the header. The verdict says only "Much of the path cuts air". One console note gives "24.50 mm high, 5.75 mm wide, 1305.0 mm2 at (-5.0, -5.0)". `FEATURE_CATALOG.md` says that an entry that can only plunge deeper than the protrusion "is kept and named" (K6). Here the planner drops it and does not name it.

Against the finding: the refusal protects the tool. A console note gives the size of the stock. The helix entry works. The finding is about the missing warning in the header and about the default entry.

## D-5: `CLI run --spindle-speed` has no effect

Command: STL `small`, EXTRA `--spindle-speed 8000`. Then `grep M3 NAME.nc`.

| Request | Program |
|---|---|
| no flag | `M3 S13638` |
| `--spindle-speed 8000`, `12000`, `24000`, `0` | `M3 S13638` |
| `--set spindle_rpm=9000` | `M3 S9000` |
| `--spindle-speed 12000 --set spindle_rpm=9000` | `M3 S9000` |
| `drop_cutter`, ball 6 mm, 8000 and 24000 | `M3 S18000` |
| `waterline`, ball 6 mm, 8000 and 24000 | `M3 S10610` |

Calculation: with 8000 requested and feed 2000, two flutes, the operator expects 2000 / (8000 x 2) = 0.125 mm per tooth. The program gives 2000 / (13638 x 2) = 0.073 mm per tooth. With 24000 requested, the tool runs at 57 % of the requested speed.

Cause [C]: `run.rs` (`crates/rs_cam_cli/src/run.rs`) writes `post.spindle_speed = args.spindle_speed`. The operation comes from `draft_toolpath`, and Suggest fills its own `spindle_rpm`. `effective_spindle_rpm` (`crates/rs_cam_core/src/compute/catalog.rs`) uses the post value only when the operation has none. So the flag never reaches the program. The help text says "Spindle speed in RPM [default: 18000]".

Warnings of the product: none. Nothing says that the flag is not used.

Against the finding: `--set spindle_rpm=N` works. The GUI and the project file are not affected. The suggested speed is a good speed for the tool; the danger is only when the operator needs another speed, for example below a machine limit.

## D-6: boundary "outside" leaves a full-height strip for the last ring

Project: `W/b_outside.toml`, made by `W/m11.py`. STL `island`, 6 mm flat, contour_parallel, entry Plunge, stepover 1.5, Depth/Pass 3. The boundary is:

```
enabled = true
source = "model_silhouette"
containment = "outside"
offset = 0.0
```

Lines 2482-2485 of `b_outside.nc`:

```
G0 X5.000 Y2.000 Z25.500
G1 X5.000 Y2.000 Z5.500 F500
G1 X2.000 Y5.000 Z5.500 F2000
G1 X2.000 Y65.000 Z5.500
```

Hand calculation:

- The model edge is X 5.0. The boundary moves out by the tool radius, so the tool centre can go to X 2.0.
- On the levels Z 22, 19, 16, 13, 10 and 7 the smallest centre X is 5.25 [M]. The tool edge is then at X 2.25. The stock from X 0 to X 2.25 stays at its full height.
- The ring at Z 5.5 has its centre at X 2.0. The tool covers X -1 to 5, so it takes the full strip. The height is 25.0 - 5.5 = 19.5 mm.
- Line 2485 is 60 mm long and removes 2827 mm3 [M]. 2827 / (60 x 19.5) = 2.42 mm wide. The small excess over 2.25 mm is the scallops.

Volumes at cell 0.2 mm [M]:

| Line | Move | Removed | Depth |
|---|---|---|---|
| 2483 | plunge at (5, 2), 20 mm, F500 | 314 mm3 | 19.5 mm |
| 2490 | plunge at (65.28, 67.72), 20 mm, F500 | 346 mm3 | 19.5 mm |
| 2485 | X 2, 60 mm, F2000 | 2827 mm3 | 19.5 mm |
| 2492 | X 68, 60 mm, F2000 | 2796 mm3 | 19.5 mm |
| 2494 | Y 2, 60 mm, F2000 | 2755 mm3 | 19.5 mm |

The end of a 6 mm tool is 28.3 mm2. So the plunge at line 2483 has wood under 314 / 19.5 = 16.1 mm2, or 57 % of the tool end. The next deepest plunge in this program has 2.5 mm of wood.

The geodesic strategy (`W/b_outgeo.toml`) gives the same ring: line 8523 removes 3392 mm3 over 60 mm at 19.5 mm deep. I found no deep straight plunge there.

Control: `b_center` (the same project, containment `center`) and `b_inside` do not have this ring. Their deepest layers are slivers (D-2).

Cause, for contour_parallel [C]: the boundary clip in `adaptive3d/path.rs` clears the planner stock in each cell outside the boundary polygon. The planner then sees no stock from X 0 to X 5 and sends no level there. The real stock is still there. The comment at that place describes this same failure ("full-depth axial DOC"). The correction G-CLIPAIR (`outer_band::boundary_reach`) keeps the reachable stock, but only for the geodesic strategy, and its region mask keeps the centres inside the boundary. The ring at Z 5.5 uses the larger limit of `outside` [I]. I did not find the function that writes the ring.

Warnings of the product: the header has `project.sim_outside_envelope`. Its text names a different and smaller event: "the worst crosses the machine rigidity by 10 % (move 187: depth 3.00 mm)". The console gives the true value in a list with the title "Exceeded without refusing the export": "cleanup depth of cut, peak 19.5000 mm, limit 4.7244 mm". The program header has no line about 19.5 mm.

Against the finding: `outside` is not the default containment. The console names the 19.5 mm. The strip is 2.4 mm wide, not a full slot. An operator who reads only the header or its detail text sees a 10 % excess.

D-6 and D-2 have the same effect. D-6 has a known cause and a much larger volume, so it has its own ID.

## Observations (not findings)

- False warning: `project.rapid_collision` on `gsd0` ("7 rapid move(s) go through stock") and on `ncghislands` (2 moves). My replay at cell 0.1 mm finds no rapid that removes wood. A coarse `resolution_mm` of 1.0 gives more of them.
- `--set spindle_rpm=1000000` writes `M3 S1000000`. This is A-6 of group A.
- Helix entry on `slot6` writes 505 333 lines, about 23.7 hours. This is program time, not a cutting error.
- The "plunge" and "layer" values of `nc_check.py` come from one cell. A sliver gives a large value. I used the removed volume to judge each one. The checker is not wrong, but its two values need this second test.

## Cases that are correct

Gouge values are at S 0.12 or as D-1 states. "Clean" means: no rapid through wood, no shank contact, no gouge other than D-1.

- `CLI run`, contour_parallel, 6 mm flat, STL small, thin, dome, cone and pocket: gouge 0, clean.
- `CLI run`, terrain_small: no rapid through wood, no shank contact; the gouge is D-1.
- Gaps of 8, 9, 10 and 12 mm: cut to the floor.
- contour_parallel with a 12 mm tool over a 9 mm pocket: clean, the pocket stays.
- Short flute: the shank contact of 12 mm is warned (`project.holder_collision`, `tool.flute_overreach`).
- contour_parallel with stay-down 500 and clearance 0, and with stay-down 0: clean; only D-3 stays.
- contour_parallel with contour_each_level, ball and bull tools: clean.
- Geodesic with bull, ball, tapered and V tools, flat areas, by_area, stay-down 0 and 500, short tool, 12 mm tool: gouge 0, clean. The uncut outer ring is named by `geom.rough_left_stock`.
- Rest roughing, 6 mm or 3 mm after 12 mm (cr1, cr4, cr6, gr1, gr5, gr6): no rapid through wood, no deep wood, no shank contact. Gouge 0, except D-1 in gr6. The left stock is named.
- Tool with `centre_cutting = no`, geodesic: the deep descents are warned (`safety.non_centre_cutting_descent`, `safety.helix_inside_core`); gouge 0.
- Tool with `centre_cutting = no`, contour_parallel, helix entry: no entry refused, the ring is cut.
- Straight plunges with a centre-cutting tool: 3.5 mm of wood or less, except D-6.
- Depth/Pass 24.5: one pass as asked, warned (419 %).
- Boundary `center`, `inside`, and stock `inside` with offset -10: clean, except D-1 and D-2.
- Clamp box in the stock: the rapids go over it at Z 47, and the stock near it stays. I read this in the G-code; I did not measure the clearance separately.
- Heights: bottom 12 gives the lowest Z 12.0; bottom -5 stops at the plan floor 0.5; top 20 reaches the floor (layer 13.5, D-2).
- Out-of-range values are refused with a clear range: stock to leave, stepover, depth per pass, feeds, ramp angle, helix pitch and radius, tolerance, clearances, spindle_rpm 0, NaN, infinity, cutting length 0.
- `--safe-z` -5, 0 and 1 are raised to 5 mm over the stock.
- Feed 1000000 gives a machine-safety warning.
- `--stock-z 5` on a 20 mm model gives the header warning `safety.cuts_into_model`.

## Not checked

- cr2, cr3, cr5, ctap and cvb: more than 16 000 lines, not replayed.
- gr1, cr1 and gr5, first operation with the 12 mm tool: gouge 1.3 to 1.4 mm at S 0.05. It looks like D-1, but I did not run the other S values.
- `--units inch` with a small model, a stock origin that is not 0, and the other post processors.
- Holder contact. The replay tests the shank only.
