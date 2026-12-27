# Rows 29 and 30: 2D Adaptive drills dots along a wall and leaves a skin at a wall

HEAD is `e8d54ac24` (row 29d). "New" is the present tree: `29c.patch` on HEAD, plus edits 1 to 4 of `design_30_wall_skin.md`.
Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/30/` (M). Patch: `M/2930.patch`. CLI of the present tree: `M/cli_n1`.
[M] = measured on the emitted program. [T] = proved with a trace or an injection. [R] = read or concluded, not proved.

## 1. Result

- The dots and the wall skin are gone in the measured jobs, with the exceptions of section 5. [M]
- 0 rapids in wood and 0 cuts below the floor in each 2D program. No 2D program cuts more past a wall or an island than HEAD. [M]
- The three Adaptive gate programs are 33 to 44 % faster. The five jobs are 3 to 74 % faster. [M]
- **Seven stop rules are met (section 5). The change is not ready for a commit without your rulings.**
- **The one fix attempt is used and it failed (section 4).** The tree does not contain it.

## 2. What I built

| File (`crates/rs_cam_core/`) | Change |
|---|---|
| `src/adaptive/material_grid.rs` | `29c.patch`; state `CELL_WALL`; `keep_fringe` keeps the strip of a cell outside the wall; `stamped_state`, `segment_cuts`; `seed_from_material_mask` keeps WALL only beside standing cells; U1 to U5 |
| `src/adaptive/search.rs` | `29c.patch`; the sliver arms read `CELL_FRINGE` and `CELL_WALL` |
| `src/adaptive/path.rs` | `29c.patch`; the wall loop cuts where `segment_cuts` is true; the air limit is a length, `WALL_AIR_CELLS` = 4.0 * `RING_STEP_CELLS`; U6 |
| `src/adaptive/CLAUDE.md` | cell states and sentries, 3,927 characters |
| `tests/a_2d_adaptive_feeds_along_a_wall_it_does_not_drill_it_g_adaptwalldots.rs` | new, from row 29 |
| `tests/a_2d_adaptive_leaves_no_skin_at_a_high_wall_g_adaptwallskin.rs` | new, 7 tests |

Differences from the design:

1. At the start of a span, the wall loop also stamps the segment before the span (`clear_segment(a, b, r)`).
2. The sentry does not refuse the corner skins of the 18 mm core tool. It counts and prints them (ruling 9). All other wall points must have 0 skin.
3. No advisor tool exists in this session. I did not call the advisor.

`mop_patch_start` reads the exact region through `stands_on_lattice`. The truncated read stays only in the arm with no region; no production job reaches that arm.

## 3. Measurements, HEAD against new [M]

### 3.1 Gate programs (22 jobs, 0 failed)

| Program | Time s | Cycles | Wood over the floor mm² | Path wider than 3.0 mm |
|---|---|---|---|---|
| `adaptive_dense` | 934 > 540 | 105 > 21 | 26.58 > 0.04 | 637 > 272 mm |
| `adaptive_star` | 735 > 494 | 96 > 39 | 83.78 > 69.32 | not compared |
| `adaptive_wave` | 763 > 426 | 78 > 6 | 27.55 > 0.08 | 536 > 120 mm |
| `base` | 37m45s > **38m19s** | operation 01: 17 > 15 | see 3.5 | not compared |
| Other 18 | equal time | | | |
| Total | 16083 > 15144 | | | |

`star` keeps 10.07 mm² of reachable wood (HEAD 17.89). It stands in four star tips of 2.3 to 2.6 mm² each; HEAD leaves these too.
Cut outside the drawing: 0.05 mm² or less.

### 3.2 The five jobs, and `k10`, `k95` (time s / cycles / wood mm²)

| Job | HEAD | 29c | New |
|---|---|---|---|
| `six5` | 2081 / 406 / 61.48 | 487 / 52 / 52.38 | 533 / 60 / 36.52 |
| `six6` | 731 / 94 / 85.49 | 662 / 78 / 77.25 | 706 / 82 / 51.88 |
| `q50` | 421 / 79 / 22.75 | 114 / 8 / 20.91 | 116 / 8 / 10.78 |
| `six635` | 1608 / 288 / 96.54 | 621 / 66 / 84.28 | 730 / 90 / 59.05 |
| `six4` | 1491 / 260 / 40.22 | 550 / 50 / 37.02 | 629 / 64 / 23.03 |
| `k10` | 179 / 10 / 120.56 | 175 / 9 / 143.21 | **236** / 11 / 111.22 |
| `k95` | 155 / 7 / 149.99 | 206 / 8 / 155.81 | **257** / 8 / 125.22 |

The peak width does not grow, except +0.002 mm for `six635`. This is less than the 0.05 mm cell of the instrument.
In the random pockets of section 3.4, the 18 mm bit goes from 18.000 to 18.028 mm at 8 places. This is the full slot width on both. One of the 8 goes from 17.711 to 18.028 mm.

### 3.3 Special jobs and islands

| Job | Time | Cycles | Dots | Wood mm² |
|---|---|---|---|---|
| `core5` | 15m48s > 7m28s | 122 > 24 | 72 > 0 | 67.20 > 36.67 |
| `slot5` | 45m49s > 17m12s | 560 > 176 | 356 > 22 | 51.49 > 36.58 |
| `rest5` | 13m32s > 5m57s | 143 > 38 | 95 > 4 | 19.80 > 10.71 |
| `slot` (3 mm) | 103m03s > **105m32s** | 1280 > 1312 | 388 > 420 | 12.88 > 2.08 |
| `isl` | 41m50s > 22m29s | 406 > 164 | 12 > 16 | reachable 36.68 > 0.06 |
| `i_nocore` | 39m13s > 24m08s | 186 > 70 | 10 > 0 | reachable 54.51 > 4.06 |
| `i_slot` | 78m36s > **84m05s** | 500 > 612 | 2 > 0 | reachable 42.72 > 20.68 |

Islands: the largest cut past a wall or an island is 0.007 mm on HEAD and on new. This is about the size of the chord error.
No tool centre stands outside the drawing or in an island.

### 3.4 Places, shapes and random pockets

| Set | Mean or sum of time s | Wood mm² | Slower places | Places with more wood |
|---|---|---|---|---|
| 104 places, 8 mm, "outside" 28 | mean 196.93 > 38.18 | mean 20.80 > 13.88 | 30 of the 104 | 0 |
| the same, "exact" 76 | mean 167.70 > 36.14 | mean 19.22 > 13.86 | | 0 |
| 162 places, 4 mm, "outside" 134 | mean 116.64 > 74.10 | mean 7.34 > 3.45 | 18 of the 162 | 0 |
| the same, "exact" 28 | mean 88.25 > 82.57 | mean 4.12 > 3.44 | | 0 |
| 56 fault places of 29d, 6 mm | sum 4360 > 3676 | sum 802.63 > 439.46 | 25, worst +16 | 0 |
| 60 random, 6 mm | sum 2236 > 2119 | sum 622.59 > 468.28 | 31, worst +19 | 0 |
| 17 fault places, 18 mm centre-cutting | sum 2136 > 2117 | sum 2108.92 > 1199.06 | 9, worst +34 | 0 |
| 60 random, 18 mm centre-cutting | sum 3798 > 3622 | sum 5975.82 > 4196.30 | 38, worst +27 | 0 |
| 2 fault places, 18 mm core | sum 348 > 231 | sum 277.68 > 144.87 | 0 | 0 |
| 60 random, 18 mm core | sum 5046 > 4729 | sum 6123.36 > 4530.49 | 27, worst +31 | **1, +1.86** |

Your random pockets (`my.py`, seeds 3000 and 9000, 180 pockets): 1 pocket is past the wall by 0.004 mm on HEAD and on new. No pocket failed.

Seven shapes, sum of the time, and the most reachable wood of one shape:

| Tool | Time | Most reachable wood mm² |
|---|---|---|
| 3 mm | 25m24s > 17m58s | 5.73 > 0.08 |
| 6 mm | 30m34s > 23m20s | 22.67 > 0.32 |
| 8 mm | 45m17s > 26m27s | 44.91 > 0.37 |
| 18 mm core | 56m08s > **56m22s** | 215.89 > 26.93, all in corners |

### 3.5 Geodesic

- `base` operation 01: 1812 > 1845 s (`nc-time`, with acceleration), 17 > 15 cycles. A replay without acceleration gives +22 s: +27 cut, +8 descent, -11 rapids, -2 air. [T]
  I did not split the other 11 s.
  It removes 977 mm³ more wood in the sum (height field, 0.2 mm). At the high X side one strip of 129 mm² and 549 mm³ now stays, and HEAD cuts it.
  HEAD leaves the same kind of strip at the low X side (303 mm³), and new cuts it. Section 10.1 gives the cause.
- `riv2_geo`: 46m19s > **47m47s**, cycles 205 > 213. Tool-centre area that stays: 439.0 > 430.8 mm².
- `riv8_geo`: 27m29s > **27m37s**, cycles 162 > 163. Tool-centre area that stays: 156.0 > 131.8 mm². Samples outside the safe envelope: 2437 on both.
- I did not measure the cut past a wall for the Geodesic programs. The instrument for the cut past a wall reads 2D drawings only. (Corrected: each of these jobs has one flat tool.)

### 3.6 The open questions

- Places 10.9 and -8.0 (4 mm): the wood is 7.47 > 3.44 and 8.17 > 3.44 mm². The four corners alone hold 3.43 mm². Answer: less than HEAD.
- Place -0.9 (4 mm): 6.09 > 3.46 mm². The strips on the two low walls are gone.
- Places 3.2 and 52.9 (4 mm): 0 past a wall.
- Corner (106.2, 19.6), 18 mm: HEAD leaves 76.42 mm² of reachable wood in 6 patches; two strips of 16.28 and 15.45 mm² stand at the low Y wall. New leaves 0. The time is 100 > 99 s.
- The named slower places of 29d: 6 mm (54.1, 23.3) 59 > 60 s, 18 mm (44.1, 116.7) 88 > 101 s. Both keep less wood. The other five are faster.
- Islands with slot lines: 112 added cycles. The cycles that cut 2 to 20 mm³ go from 110 to 170 and take 437 s more. The time is lifts and helices for small patches. [T]
- `k95`, `k10`: one or two added long entries at full depth. Corrected values: 52 to 56 s each, section 10.3. In `k95` they are zigzag ramps, not helices. [T]

## 4. The fix attempt that failed

Idea: a re-entry with a helix goes down at the nearest stand that has room, and then feeds to the strip.
Result: `k10` 236 > 991 s and `k95` 257 > 1090 s, with 79 to 88 new dots. The mop went down beside cells that it then cannot cut.
I put `path.rs` back to edits 1 to 4, from my own copy. The attempt is in `M/failed_attempt_clear_stand.patch`. I made no second attempt.

## 5. Stop rules that are met

1. **Gate program slower than HEAD:** `base`, +34 s, all in operation 01. The program cuts more wood in the sum.
2. **Small pockets slower:** `k10` +57 s, `k95` +102 s. The added time is mainly long entries (section 10.3), so ruling 8 does not hold for all of it.
   The 18 mm core shapes are +14 s in the sum (section 10.3).
   Many places are slower by 1 to 34 s. All but 4 of them keep less wood. I traced 7 slow places: the added time is part cut, part air and part lifts.
   Places 52.9, 54.9 and 61.9 (4 mm) keep equal wood and are 12, 6 and 2 s slower. Ruling 8 does not hold there.
3. **Jobs outside the list, slower:** `slot` +2m29s (32 more cycles), `i_slot` +5m29s, `riv2_geo` +1m28s, `riv8_geo` +8 s.
4. **More wood than HEAD:** 18 mm core tool, pocket (100.1, 87.2), 49.1 x 32.8 mm, +1.86 mm². The skin stands in two corners.
   In `a_rough_takes_one_pass_per_layer`, three Geodesic cases keep 2.1, 2.2 and 10.5 mm³ more than HEAD (section 10.2).
   Also the strip in operation 01 of `base` (section 10.1).
5. **More than 1 mm² of reachable wood on a 6 mm piece:** `i_slot` 20.68 and `i_nocore` 4.06 mm². HEAD leaves 42.72 and 54.51.
6. **Geodesic pins and byte parity counts move:** section 7.
7. **A red test that was green on the base:** `a_rough_takes_one_pass_per_layer`.

**Cause of rules 4 (the pocket) and 5** [T]: a re-entry needs room for a helix, and the strip has none.
I removed only this condition (injection T). The corner skins of the sentry went to 0, `i_slot` to 0.77, `i_nocore` to 0.02 and the pocket to 0.49 mm².
This is not a repair: `i_slot` then takes 96m35s, `i_nocore` 28m37s, and the tool feeds straight down at the wall.

## 6. Injections (each restored from my copy, `cmp` equal)

| Injection | Red |
|---|---|
| 1 `keep_fringe` skips AIR cells | U1 (2 tests), U2, U3, U4; 5 of 7 sentry tests |
| 2 `cuts` reads `presence` only | 6 of 7 sentry tests; `a_centre_cutting_tool_gets_no_later_plan`, `each_stated_style_leaves_no_arm_uncut` |
| 3 the air limit counts steps | U6 |
| 4 `compute_boundary_distances` reads WALL as inside | U3 |
| 5 the seed keeps each WALL cell | U4 |
| 6 the wall loop always cuts the full ring | sentry claim 3: 102.00 mm of repeated feed |

## 7. Step 6: the reds, and the moved values (nothing blessed)

`adaptive3d_emission_byte_parity`, `1 passed; 5 failed`, as on the base:

| Case | Pin | HEAD | New |
|---|---|---|---|
| `geodesic_adaptive` | 1455 | 1440 | **1550** |
| `geodesic_adaptive_boundary` | 864 | 841 | **884** |
| `contour_parallel`, `_by_area`, `_flat` | 421, 382, 1124 | 411, 372, 1123 | the same as HEAD |

I ran this test on the content of `e8d54ac24` (section 10.2). The HEAD counts are equal to this table.

Geodesic pins (moves). The HEAD values are from a run on `e8d54ac24` (section 10.2):

| Pin | Pin value | HEAD | 29c | New |
|---|---|---|---|---|
| island pocket, one level | 958 | 958 | 966 | **919** |
| island pocket, two levels | 1970 | 1969 | 1987 | **1895** |
| shelf, one level | 1028 | 1026 | 1032 | **992** |
| star | 2282 | 2266 | 2287 | **2319** |

`a_geodesic_arc_end_reads_the_stock_p22f2` was red on the base with 2 samples. It has the same 2 places now. The ratio falls from 1.33 to 0.80 and from 1.09 to 0.66, and `ae` rises from 11.25 to 12.00 mm.

`a_rough_takes_one_pass_per_layer`: green on HEAD, six messages now. The first column is the table of the test, not a value of HEAD. Section 10.2 has the HEAD values:

| Geodesic case | Table | New | Meaning |
|---|---|---|---|
| plateau, core | 1411.3 mm³ | 1413.38 | 2.1 mm³ more wood |
| plateau, centre cutting | 1054.9 | 1057.13 | 2.2 mm³ more wood |
| slot 6 mm | 5937.4 | 5941.67 | 4.3 mm³ over the table; 10.5 mm³ over HEAD (5931.2) |
| boundary center | deepest 6.00 mm, 1088.2 mm³ | 3.28 mm, 1074.0 mm³ | better: the row turns green |
| boundary inside | 9.00 mm, 459.3 mm³ | 6.00 mm, 437.8 mm³ | better; the "held off" control then passes the old limit |
| small, core | 12.00 mm, 7435.4 mm³ | 9.00 mm, 7349.1 mm³ | better; the same control |

Section 10.2 states where this wood stands. I have no past-wall value for these test cases.

`every_op_keeps_its_toolpath_g_opgolden` was red on the base (256 changes) and has 272 now. Against the HEAD log, only four cells move: `adaptive/each_face`, `adaptive/fresh`, `adaptive/rest`, `adaptive3d/ramp_geodesic`.

## 8. Tests on the final tree

| Command | Result |
|---|---|
| core `--lib adaptive::` | `104 passed; 0 failed; 1 ignored` |
| `g_adaptwallskin` | `7 passed; 0 failed` |
| `g_adaptwalldots` | `6 passed; 0 failed` |
| `g_adaptentrywall` | `3 passed; 0 failed` |
| `g_coredescent` | `23 passed; 0 failed` (the 2 reds of row 29 are green) |
| `g_adaptpieces` | `5 passed; 0 failed` (known red before) |
| `folder_maps_name_real_files_f140` | `4 passed; 0 failed` |
| `g_adaptpassload` | `1 passed; 1 failed; 9 ignored`, the message of the base (left 0, right 2) |
| `adaptive3d_emission_byte_parity` | `1 passed; 5 failed` |
| `geodesic_adaptive_keeps_the_research_geometry_s7_4` | `0 passed; 1 failed; 1 ignored` |
| `the_geodesic_preset_keeps_its_plan_s7_3` | `1 passed; 1 failed` |
| `a_geodesic_arc_end_reads_the_stock_p22f2` | `1 passed; 1 failed` |
| `a_rough_takes_one_pass_per_layer` | `0 passed; 1 failed` |
| `every_op_keeps_its_toolpath_g_opgolden` | `1 passed; 1 failed; 1 ignored` |
| clippy, workspace, `--all-targets`, three features, `-D warnings` | rc 0 |
| `rustfmt --edition 2024 --check`, 5 files | clean |

The first clippy run was red: `needless_pass_by_value` in the new sentry. I changed one test helper to a reference, and ran the sentry again after that.
The injections ran before this edit. The edit changes no claim of the sentry.

No API and no file format breaks. The emitted 2D Adaptive and Geodesic programs change.

## 9. Not run, not measured

- The core full gate, the long lists, full `--lib`, viz, mcp and cli tests.
- The widest step in the simulation (stop rule of the design). I have the width per 1 mm of path from the replay only.
- The Geodesic cut past a wall, and the wood and the time per moved Geodesic pin.
- A full simulation of the repair that section 10.1 describes.
- A trace of each slow place. I traced 7.

## 10. The four measurements

No code changed and nothing is blessed. Scripts and data are in M. "Abs Z" is the Z of the full program: the stock top is 24.75 and the table is 0.

**Three facts that the first report did not have:**

1. The strip of operation 01 is not an error of the new code, and the next operation cuts it (10.1). [T]
2. **`base` keeps a different wall skin in the finished part.** "Back rest 6 mm" does not cut it in the new program. It is 0.16 to 0.20 mm wide, 170 mm long and up to 7.5 mm high (10.1 b). [M]
3. **`k95` has a new safety finding, `safety.non_centre_cutting_descent`** (10.3). HEAD has none in `k95`. [M]

### 10.1 The strip in `base` operation 01

**a. The cause [T].** The place (520.9, 181.2) is the centre of a strip: X 511.2..521.6, Y 47.0..342.8, about 0.4 mm wide, up to 7.62 mm thick.
It stands at the level abs Z 15.75, at the high X side of the outer contour ring.

1. `emit_runs` in `adaptive3d/level_contour.rs` starts a closed ring at the vertex nearest to the tool. It closes the ring at the same point, with no overlap.
2. The entry helix does not reach the level. `emit_helix` lifts each step to the uncut higher surface at the stock corner. The helix ends 8 mm too high.
3. The feed goes from there to the next corner in one chord. The chord descends over the full side: new `X512.503 Y55.950 Z-1.374` > `X512.550 Y344.503 Z-9.000` (Z0 = stock top).
4. The other three sides run at the level. No move repeats the first side. A wedge stays.

HEAD does the same at the low X side: `X118.997 Y344.550 Z-0.329` > `X118.950 Y55.997 Z-9.000`. It leaves 302.6 mm³ there, up to 8.30 mm thick, and new cuts that strip.
Rows 29 and 30 change only the place where the clearing ends, and thus the side where the ring starts. This is an old fault, not an error of the new code.

The repair, not written: the ring goes on past its start until the descending part is cut at the level. The owner is `adaptive3d/level_contour.rs`. It needs its own row.

**b. The later operations [M].** I carved all operations of the setup "1 Back" in order, HEAD and new. "Back rest 6 mm" meets the strip first:

| First contact, X 520.0..522.6 | HEAD | New |
|---|---|---|
| Move | `X519.200 Y161.400` > `Y337.600`, abs Z 15.75 | the same move |
| Depth of the wood | 5.85 mm | 5.85 mm |
| Width of the cut at this depth | 0.70 mm | 1.00 mm |
| Wood per mm of path, largest | 4.07 mm² | 5.49 mm² |
| Feed | 1129 mm/min | 1102 mm/min |
| Wood per minute, largest | 4.6 cm³ | 6.1 cm³ |

- At the low X side, the same tool has a depth of 6.00 mm and a width of 1.94 mm on HEAD and on new. The largest wood per mm on that long side falls from 13.26 to 11.32 mm².
- The measured peak of the operation is equal: depth 4.54 mm, width 5.66 mm, 0.146 kW. The worst crossing of the rigidity limit falls from 105 to 63 %.
- "Cavity rest pocket 6 mm" then finds equal wood on both (876 mm³). **No wood of the strip stays after it.**

**The other wall skin, in the finished part [M].**

| Wood that only one program leaves, mm³ | New leaves | HEAD leaves |
|---|---|---|
| after "Back bulk rough 18 mm" | 667 | 1644 |
| after "Back rest 6 mm" | 340 | 106 |
| after the last operation of "1 Back" | **319** | 66 |

- 248 of the 319 mm³ are one patch: X 518.0..520.6, Y 139.4..311.6, abs Z 8.25..15.75, at the wall of the deep recess.
- HEAD cuts it with "Back rest" at X 517.200, abs Z 9.75 and 8.25. The new program has no such move.
- The deep floor ends at X 520.20 on HEAD and at X 520.00 to 520.04 on new. One place near Y 140 is up to 1.2 mm wide.
- The epoxy then fills the recess. The front finish cuts to abs Z 10.1..12.0 there, through the skin. The line between wood and epoxy thus moves 0.16 to 0.20 mm over 170 mm on the front face.
- The probable cause [R]: the new operation 01 clears this recess up to X 519.8..520.0, and HEAD leaves low wedges from X 517 on. Only a narrow strip stays for "Back rest", and its field does not fit. I did not trace this in the planner.

The full program goes from 29258 to 29336 s (+78 s, CLI run time): Back bulk rough +30, Back rest +16, Lake outline +14, Lake pockets +4, Front bulk rough +17, Finish tier 0 -4.
The first report gave operation 01 only. There are 0 collisions and 0 rapid collisions on both.

**c. The findings [M].** The header lines of the two programs are equal, line for line.

- The strip of operation 01: no finding names it. `geom.rough_left_stock` of operation 01 names the same 3 other places on both. The mirror strip of HEAD has no finding either.
- The skin of "Back rest": the detail of `geom.rough_left_stock` names it as place (2), "X452.4..454.4 Y102.0..291.8, 94.0 mm², 7.50 mm above the cutter ... the Geodesic Adaptive field does not fit". HEAD names 44.7 mm² at X454.0..454.4. The header line does not show the place.

**d. Patches over 50 mm³ [M]** (height field, 0.2 mm, arcs read):

| Program | New leaves, HEAD cuts | HEAD leaves, new cuts |
|---|---|---|
| `base` op 01, all | 29 patches, 667 mm³, 333 mm² | 64 patches, 1644 mm³, 1002 mm² |
| `base` op 01, over 50 | 549.4 (the strip) | 546.3 (X 457.8..520.4, Y 137.8..190.6) |
| | | 302.6 (the mirror strip) |
| | | 246.2 (X 269.6..329.2, Y 262.2..309.8) |
| | | 144.3 (X 398.8..431.8, Y 227.8..236.2) |
| | | 129.5 (X 215.4..230.6, Y 326.8..352.8) |
| | | 117.1 (X 338.2..395.4, Y 231.4..256.0) |
| | | 73.1 (X 435.4..455.2, Y 193.2..222.0) |
| `riv2_geo` | none over 50; 93 mm³, largest 19.0 | none over 50; 170 mm³, largest 20.7 |
| `riv8_geo` | none over 50; 73 mm³, largest under 10 | none over 50; 175 mm³, largest 33.9 |

### 10.2 The tests on the content of `e8d54ac24` [M]

I put the four files of `e8d54ac24` in place, ran the tests, and put the new files back. `cmp` is equal for the four files, before and after. Logs: `M/m2/log_head/`, `M/m2/log_new/`.

| Test | HEAD | New |
|---|---|---|
| `a_rough_takes_one_pass_per_layer` | **1 passed** | **0 passed; 1 failed** |
| `geodesic_adaptive_keeps_the_research_geometry_s7_4` | 0 passed; 1 failed | the same |
| `the_geodesic_preset_keeps_its_plan_s7_3` | 1 passed; 1 failed | the same |
| `adaptive3d_emission_byte_parity` | 1 passed; 5 failed | the same |

Pins, as pin / HEAD / new: island one level 958 / 958 / 919 (the hash is red at HEAD), island two levels 1970 / 1969 / 1895, shelf 1028 / 1026 / 992, star 2282 / 2266 / 2319.
Byte parity: `geodesic_adaptive` 1455 / 1440 / 1550, `geodesic_adaptive_boundary` 864 / 841 / 884. The three Contour Parallel cases are equal on HEAD and new.

Standing wood of the Geodesic cases of `a_rough`, mm³:

| Case | HEAD | New | Difference |
|---|---|---|---|
| plateau, core | 1411.3 | 1413.4 | **+2.1** |
| plateau, centre cutting | 1054.9 | 1057.1 | **+2.2** |
| slot 6 mm | 5931.2 | 5941.7 | **+10.5** (the 4.3 was against the table) |
| bowl, core | 4817.8 | 4792.5 | -25.3 |
| small, core | 7435.4 | 7349.1 | -86.3 |
| boundary center | 1088.2 | 1074.0 | -14.2 |
| boundary inside | 459.3 | 437.8 | -21.5 |
| rib, remaining | 5.9 | 0.0 | -5.9 |
| slot 6 mm, remaining | 9754.7 | 9751.2 | -3.5 |

Where it stands (CLI copies of the cases, `M/rl/`, Z0 = stock top):

- Both plateau cases: one patch of 1.4 mm² at the plateau wall, X 30.0..31.1, Y 74.4..78.8. It is up to 3.2 mm thick and 0.6 mm wide. My 0.1 mm cell reads 4.0 mm³; the test reads 2.1 and 2.2 mm³.
- Slot 6 mm: 4 patches at the open end of the slot, 11 mm³ and 4 mm². The largest is 8.3 mm³ at X 32.3..37.7, Y 64.0..65.0, up to 7.5 mm thick and 1.0 mm wide. HEAD leaves 3 patches with 1 mm³ in the sum.

I did not trace which rule leaves these patches.

### 10.3 What the added time cuts [M]

Seconds, HEAD > new. "Down" is each feed that descends: helix, ramp and plunge. "Own wood" is wood that no other cycle cuts and that the other program does not cut; the HEAD value is in brackets.

| Job | Total | Cut | Feed in air | Down | Rapids, lifts | Cycles | Own wood of new |
|---|---|---|---|---|---|---|---|
| `k10` | 179 > 236 | 25 > 28 | 2 > 2 | 107 > 157 | 45 > 48 | 10 > 11 | 93.9 mm³, 9.4 mm² (0.5, 0.0) |
| `k95` | 155 > 257 | 24 > 27 | 1 > 5 | 98 > 189 | 31 > 36 | 7 > 8 | 289.4 mm³, 28.9 mm² (41.8, 4.2) |
| `slot` | 6183 > 6332 | 504 > 506 | 155 > 157 | 317 > 306 | 5207 > 5364 | 1280 > 1312 | 65.7 mm³, 11.0 mm² (0.9, 0.2) |
| `i_slot` | 4716 > 5045 | 423 > 422 | 420 > 422 | 1772 > 1656 | 2101 > 2546 | 500 > 612 | 200.1 mm³, 33.4 mm² (56.5, 9.4) |
| `riv2_geo` | 2779 > 2867 | 862 > 859 | 202 > 241 | 1342 > 1376 | 373 > 391 | 205 > 213 | 144.2 mm³, 581 mm² (83.4, 249) |
| `riv8_geo` | 1649 > 1657 | 450 > 454 | 26 > 25 | 898 > 902 | 275 > 277 | 162 > 163 | 143.3 mm³, 307 mm² (48.3, 191) |
| `base` op 01 | 1809 > 1843 | 1248 > 1278 | 189 > 185 | 280 > 291 | 93 > 89 | 17 > 15 | 1748.8 mm³, 1052.8 mm² (662.4, 330.2) |
| 18 mm core, 7 shapes | 3368 > 3382 | 792 > 909 | 225 > 329 | 2114 > 1948 | 238 > 197 | 50 > 42 | 7243.7 mm³, 724.4 mm² (288.0, 28.8) |

- `slot`: the added time is lifts. 20 cycles with 168 s cut 10.7 of the 11.0 mm² of skin.
- `i_slot`: the added time is lifts. 68 cycles with 527 s cut 32.4 of the 33.4 mm².
- `riv2_geo`: 39 s of the 88 s are feed in air. 22 cycles cut all of the 581 mm².
- 18 mm core shapes: +14 s for 724 mm² of wall skin. Four cycles of 52 to 56 s cut 0 to 3.2 mm² of own skin each. HEAD has cycles of this kind too.

The long entries of `k10` and `k95`, except the first entry of each job (68 to 73 s on both):

| Job | Entry | Time | Wood of its cycle | Own wood |
|---|---|---|---|---|
| `k10` HEAD | (48.7, 41.0) | 54 s | 721 mm³ | 0 |
| `k10` new | (45.9, 39.8) | 56 s | 2952 mm³ | 34.7 mm³, 3.5 mm² |
| `k10` new | (44.4, 41.0) | 55 s | 201 mm³ | 44.6 mm³, 4.5 mm² |
| `k95` HEAD | (56.0, 39.5) | 53 s | 3153 mm³ | 1.7 mm³, 0.2 mm² |
| `k95` new | (55.5, 40.5) | 53 s | 3491 mm³ | 39.2 mm³, 3.9 mm² |
| `k95` new | (42.5, 39.5) | **52 s** | 244 mm³ | **0.1 mm³, 0.0 mm²** |
| `k95` new | (44.4, 40.5) | 52 s | 340 mm³ | 187.5 mm³, 18.8 mm² |

`k10` has one added long entry and `k95` has two. One of the two in `k95` gives nothing to the finished pocket. The entries of `k95` are zigzag ramps along the path, because a helix has no room.

**Safety, both directions [M]:**

- `k95` new: "21 move(s) push the centre into wood ... worst: move 660 at X52.100 Y39.525 Z-7.292, 0.72 mm of wood over the tip, descent 1.9 deg". The limit is 0.50 mm. HEAD has no such finding; row 29 alone has 14 moves with 0.57 mm.
  It is in the ramp of the entry (55.5, 40.5). This ramp has legs of 2.2 mm at X 55.462..57.614, and the core is 7.3 mm wide. The probable cause is that the core does not clear itself on so short a leg [R].
- `k10` HEAD: the core tool feeds straight down 10 mm at (59.0, 39.5), F400, with `safety.non_centre_cutting_plunge`. The new `k10` has no core finding.
- No other new job of my logs has a core finding.

### 10.4 Places 52.9, 54.9 and 61.9 (4 mm)

| Place | Time s | Cut | Feed in air | Down | Rapids, lifts | Cycles |
|---|---|---|---|---|---|---|
| 52.9 | 80 > 92 | 27 > 30 | 24 > 25 | 4 > 5 | 24 > 32 | 6 > 8 |
| 54.9 | 85 > 91 | 30 > 28 | 23 > 27 | 4 > 5 | 28 > 31 | 7 > 8 |
| 61.9 | 84 > 86 | 27 > 27 | 25 > 26 | 4 > 4 | 27 > 28 | 7 > 7 |

- **52.9 and 54.9:** the first different move is the first spiral step after the entry, 10 mm from each wall, by 0.023 mm. The spiral then takes a different course and ends earlier: 474 > 305 mm and 529 > 100 mm of cut. One or two more short cycles cut the rest.
  The cause is the stamp radius `reach_sq` (R + 1e-9 mm). Lattice cells stand exactly at R, and f64 put some of them outside on HEAD. The new code always cuts them.
  The check, `M/ties2.py`: of 162 places, 16 have such a cell at this stand, and 10 of the 16 differ at this move. 142 have none, and 0 of the 142 differ there. 4 have no such stand. [T]
  This is a change of course, not a rule that adds cycles. In 61.9, HEAD also has the early end (100 mm).
- **61.9:** the programs are equal up to the wall at X 38. HEAD leaves the wall at `X37.667 Y12.000` and returns at `Y14.667`. New follows the wall and cuts 0.2 mm³ that HEAD leaves. New then has one last cycle of 5 s at (12.0, 12.3) that cuts no wood. [M]

### 10.5 Open points of the measurements

- The planner trace of the "Back rest" skin (10.1 b), the `a_rough` patches (10.2) and the short ramp legs of `k95` (10.3).
- The front finish height over the skin comes from the tool tip positions, not from a carve of the tapered ball.
- The V-bit is read as a 0.3 mm flat in the carve of the Back setup, the same on both sides.

## 11. The three traces of the lead

Marks: [T] traced with prints or a replay, [M] measured in a program, [C] read in the code, [R] reasoned, not proved.
The prints are out of the tree (11.5). There is no repair in the tree.

### 11.0 Result

| Fault | Cause | On HEAD too | Repair |
|---|---|---|---|
| Skin of "Back rest 6 mm" | **A:** `strip_pass` cuts only the edge of a band. Here the band spans two floors, and the wall between them gets no line | **Yes** [T] | separate commit, only in `adaptive3d/` |
| Patch at the plateau, 1.4 mm² | **B1:** the wall margin of the coarse cell on fresh stock | Yes, the full wall [T] | none in this stage |
| Patch at the 6 mm slot | **B2:** a slot with no field on fresh stock | Yes, the full slot [T] | none in this stage |
| `k95`, core in wood 0.72 mm | **C:** the ramp folds over a cut of 18 mm that ends in a tail of 2.2 mm (row 16h) | The code yes, `k95` no [T] | separate commit, only in `dressup/entry_descent.rs` |

**Cause A lies only in `adaptive3d/level_contour.rs`, and HEAD has it.** On HEAD it does not show in the three gate jobs. It shows when operation 01 leaves slightly different wood. Rows 29 and 30 move it, they do not make it.

### 11.1 Trace 1a: the skin of "Back rest 6 mm" [T]

**There is no level 9.75 or 8.25.** The levels of the op are 18.75, 15.706, 12.75, 8.206, 6.75 and 5.356. The depth 9.75 (15.75 - 6.0) is round 1 of a contour of `strip_pass`. The depth 8.25 is round 2, the pocket floor.

`region_contour_pass` and the wall pass, for Y 122..292 (setup frame):

| Condition | Stops the cut? |
|---|---|
| `one_pass.on` | no, it is true |
| no region at all | **yes, at each level.** The level grid reads the stock at the tool centre only. There it is 8.25, the floor |
| `contour_line_length` 0, load cap, entry, one-pass guard | not reached |

HEAD gives the same answer, so these passes did not cut the strip on HEAD. `strip_pass` cut it.

**What `strip_pass` does**

| | HEAD | new |
|---|---|---|
| Cells X <= 454.4 (pocket side, floor 8.25) | stand | stand |
| Cells X 454.6 and 454.8 (shelf side, floor 15.75) | do not stand | **stand** |
| Bands | two, 0.4 mm apart | **one** |
| Line at X 454.2 | Y 103..324, 1633 points cut at 9.75 and 8.25 | none for Y 118..292 |

1. Operation 01 leaves the shelf wall about 0.2 mm thicker on new. The two columns of cells then stand.
2. The two bands become one.
3. The contour follows only the edge of the joined band. The step of 7.5 mm is inside the band and gets no line.

The finding calls this strip `NoField`. That label is wrong.

### 11.2 Trace 1c: the count [T]

The instrument compares the line that each floor side needs with the lines that ship, after `strip_pass`. It counts runs of 15 mm or more, the least cut length of the op.

| Job | HEAD, missed | new, missed |
|---|---|---|
| `base` op 2 | 0 of 32 pieces | 1 of 39: 181.6 mm long, 7.5 mm high |
| `riv2_geo` | 0 of 92 | 0 of 42 |
| `riv8_geo` | 0 of 320 | 0 of 326 |

Op 2 is the only 3D Rough of `base` on remaining stock. The same job with a different stepover in operation 01 (the job has 5.5):

| Stepover mm | 5.0 | 5.2 | 5.4 | 5.5 | 5.6 | 5.8 |
|---|---|---|---|---|---|---|
| HEAD, missed mm | **303.8** | 0 | **216.1** | 0 | **299.4** | 0 |
| new, missed mm | 291.2 | 177.0 | 295.4 | 181.6 | 0 | 0 |

HEAD misses the strip in 3 of 6, new in 4 of 6. Each missed run is 7.5 mm high and lies in a band with more than one floor. This is an old fault.

### 11.3 Trace 1b: two other causes, both on fresh stock [T]

`one_pass.on` is false on fresh stock. `region_contour_pass` and `strip_pass` return at once, so cause A cannot act here.

- **B1, plateau.** Both programs leave wood along the full 80 mm wall. The nearest line at Z -8 is 0.88 mm from contact. The wood in X 30..31.6 is 1258 mm³ on HEAD and 1262 mm³ on new. Two climbing moves of HEAD nick this wood (`p_core.head.nc` lines 4123 and 4204). New has one such climb fewer at this place, and that is the patch.
- **B2, slot of 6 mm.** The slot has no field at any level, the same on both. The full 360 mm² stays: 7102 mm³ on HEAD, 7109 mm³ on new. The patch is the edge of this wood at the mouth, where outside moves nick it at other levels.

The three patches have three causes. B1 and B2 are nicks in wood that HEAD leaves too.

### 11.4 Trace 2: the core in wood in `k95` [T]

**Which code gives the short legs?** `emit_ramp` with a fold. 2D Adaptive has no surface probe, so the ramp goes there and back over the cut that follows. `leg_cap_mm` and `max_leg_mm` act only on straight legs, and a fold does not use them [C].
The cut that follows is only 18.0 mm long: `X44.000` to `X57.500`, then `X55.462 Y40.464`, then `X57.614 Y39.809`. The last two pieces are 2.2 mm each. The fold turns at that end on each lap.

**Why does row 16b not refuse it?** 16b asks if the full run has an extent of one core diameter, 7.3 mm. This run reaches 13.5 mm. The rule does not look at the end of the run.

**Did the dwell check of row 16c see it?** Yes. It found an excess of 1.534 mm. It looks only one core diameter further, found no clean fold, and kept the least one (1.350 mm).

**Does `max_ring_slope` refuse this ramp?** Yes. The ring permits a slope of 0.0216 and the ramp has 0.0338.

**S3 as designed does not fit.** I ran its bound in the product code, as a print:

| Entry | Now: half walk, excess | S3: bound, best in the bound | Shorter run (11.7) |
|---|---|---|---|
| `k95` (44.0, 39.5) | 155.3 mm, 1.350 | 239.1 mm, 0.0205 at 233.8 mm | run of 13.5 mm: 0.000 at 156.3 mm |
| `k95` (59.0, 39.5) | 155.8 mm, 0.000 | 150.3 mm, 0.318 | not needed |
| `k10` (45.5, 41.0) | 159.8 mm, 4.501 | 422.2 mm, 0.038 at 404.8 mm | none |
| `k10` (60.0, 41.0) | 160.3 mm, 0.168 | 211.2 mm, 0.019 at 206.3 mm | run of 17.8 mm: 0.000 at 153.3 mm |

1. **The bound is too small.** It uses the depth in wood (10.0 mm), but the fold spreads its full drop (10.5 mm, with the 0.5 mm of clearance). `k95` therefore stops at 0.0205 and the limit is 0.02. With 10.5 mm the bound is 250.7 mm, and the excess is 0.000 at 245.8 mm.
2. **It can take away a good fold.** In row 2 the bound is shorter than the search of today.
3. **It is slow.** The design expects 0.1 to 1.2 s. The ramp runs at F400: `k95` gets 157 mm more, 24 s. `k10` gets 490 mm more, 73 s.
4. **It repairs places that are not bad.** `k10` (45.5, 41.0) has an excess of 4.501, but no core finding. My replay gives 0.49 mm of wood over the tip, under the limit of 0.50. The dwell rule does not know which wood is there. The value also adds up along the ramp, so it is not a depth.

My replay (`M/trace/k95/foldsim.py`, independent of the product code) of the `k95` entry:

| Fold | Length mm | Wood over the tip mm |
|---|---|---|
| shipped | 310.6 | 0.787 (product: 0.72) |
| S3, 233.8 | 467.6 | 0.523 |
| S3, 245.8 | 491.6 | 0.499 |
| run of 13.5 mm, 156.3 | 312.6 | **0.493** |

### 11.5 The prints are out

`cmp` is equal for the 19 files of `adaptive3d/` and for `dressup/entry_descent.rs`. Both folders equal HEAD. The four changed files of `adaptive/` equal my copy. `git status --short -- crates` shows 4 changed and 2 new files, as before. The trace binaries of `k95` and `k10` give the same moves as the shipped ones.

### 11.6 Repair for cause A

- **Owner:** `strip_pass` in `adaptive3d/level_contour.rs`.
- **Smallest repair [R]:** after the bands have their contours, find each floor step inside a band that still has standing cells and no line. Give it the line of its lower side, in the same rounds and under the same guard. Keep the least cut length of the op. A step is a floor difference of more than one cell, the test that `grow_open_side` has now.
- **Not recommended:** a split of all bands at each step. On terrain it can move the ring order of many bands where nothing is missed. I did not count these bands.
- **What it moves:** only 3D Rough Geodesic on remaining stock. On HEAD no gate program can move for runs of 15 mm or more, because the count is 0 in `base`, `riv2_geo` and `riv8_geo` [T]. With rows 29 and 30, only `base` op 2 moves. Pins and goldens: not run.
- **Time [R]:** 181.6 mm, two rounds, at most F3999: about 5.5 s in `base`, plus one entry. HEAD has this cut now.
- **Sentry:** a pocket beside a shelf, a 3D Rough on remaining stock, and a skin on both walls so that the cells touch across the step. The wood at the pocket wall must go down to the floor. It must be red without the repair. A second case with a gap of two cells must be green on both sides.
- **Proof job for the lead:** `M/trace/r2_5.0.toml`. HEAD misses 303.8 mm there.

### 11.7 Repair for cause C

- **Owner:** `fold_that_holds_the_dwell` in `dressup/entry_descent.rs`. Its caller `emit_ramp` passes the run.
- **Smallest repair [R]:** when the present search ends with an excess, try the run without its last piece, then without its last two, and so on. The run must keep the least run length and the extent of row 16b. Take the first fold with no excess. If there is none, keep the fold of today.
- **What it moves:** only a ramp of a tool with a core, in an op with no surface probe, where the search ends with an excess. Count [T]: `base`, `riv2_geo`, `riv8_geo` and the five small jobs have no fold with a core. `core5` has 4 folds and none has an excess. `k95` changes one entry. `k10` changes one entry and keeps the other. Pins, goldens and the shapes of row 16h: not run.
- **Time:** `k95` +2 mm, 0.3 s. `k10` -14 mm, -2 s. [T for the lengths]
- **What it does not repair:** a run that is curled as a whole, for example the 8 mm circle of row 16h. S3 stays for these shapes, after a new design of points 1 to 4 above.
- **Sentry:** a unit test with the run of `k95` (6 points, 7.3 mm core, 0.5 mm blades, 10 mm deep). The excess must be at most 0.02, and the length at most one core diameter more on each half than today. The first part is red without the repair, the second part is red with S3. Then the job `k95` with no `safety.non_centre_cutting_descent`.

### 11.8 Repair for B1 and B2

I recommend none. The repair is a contour on fresh stock. The code comment of P44 build 1 records why it is off: with the coarse cell it made a cut 10.3 mm deep at 4.166 mm per pass. A rest op cuts this wood. The lead must decide what `a_rough_takes_one_pass_per_layer` compares, because it is red on two nicks.

### 11.9 Corrections and open points

- 10.1 b and 10.5: the trace of the skin is 11.1. The label `NoField` in the finding of the strip is wrong.
- 10.3: the "probable cause" of the `k95` finding is now proved (11.4).
- Not run in this step: tests, clippy, a build of either repair. The tree has no code change since section 8.
- The count of 11.2 does not hold runs under 15 mm.


## 12. Repairs A (row 35) and C (row 16h, first part)

Tree: HEAD `a6e122168` plus rows 29 and 30. HEAD moved to `9dea1a590` later; that commit changes only `planning/`. `M` is `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/30`. "29+30" means rows 29 and 30 without A and C (`cli_n1`). "Final" means the tree of this report (`cli_AC`).

### 12.0 Result

- **A:** no missed run of 15 mm or more is left in the six stepover jobs. The skin of `base` is gone: the wood that only new leaves after "1 Back" goes from 319 to 74.8 mm3. The largest single place is 8.3 mm3.
- **C:** `k95` and `k10` have no core finding.
- **Time of the full `base`:** HEAD 29257.9 s, 29+30 29336.3 s, final 29348.3 s. A adds 11.9 s to rows 29 and 30, and 0 s to HEAD.
- **No stop rule is met.**
- **One new red from rows 29 and 30,** which section 8 did not show: `a_refused_later_entry_moves_along_its_cut` (12.7). A and C do not cause it.

### 12.1 What is built

**A, `adaptive3d/level_contour.rs`.** `strip_pass` first cuts the edge lines of the bands, as before. Then `floor_steps` reads each band. A step is two neighbour cells whose level floors differ by more than one planner cell. The function removes the upper side of each step, and the outline of the other cells gives the line. Only the points beside a step take part (`FloorSteps::near`). The rounds, the one-pass guard and the least cut length are those of the edge line. A step that an edge line has cut does not stand, so it gets no second cut. `standing.rs` has one new read, `stands`.

**C, `dressup/entry_descent.rs`.** `fold_with_least_excess` is the search of before. `fold_that_holds_the_dwell` calls it for the whole run. If the excess is over `NON_CENTRE_CUTTING_TOL_MM` (0.02), it drops the last piece, then the last two, and so on. The first fold with no excess ships. A part of the run is at least as long as the largest of: the least run length of the fold, the least leg, the extent of row 16b. The lap cap stays. No clean part: the fold of before.

**Difference from 11.6 and 11.7:** none in the rule. A shorter part of a closed run is an open run, because it does not come back to its start. 11.7 did not say this.

### 12.2 Sentries and injections

| Test (`--lib`) | Without the repair | With it |
|---|---|---|
| `a_strip_at_a_floor_step_inside_a_band_is_cut_row35` | red: the pocket strip stands at Z 6.00, the floor is 0.5 | green |
| `two_bands_at_a_floor_step_need_no_step_line_row35` | green (as 11.6 asks) | green |
| `a_fold_leaves_a_hook_at_the_end_of_its_run_row16h` | red: excess 1.341 mm | green |
| `a_run_with_no_clean_part_keeps_its_fold_row16h` | green: this test holds the fold of before | green |

Two more injections for C. A longer walk in the manner of S3: both C tests are red (ramp 463.6 mm, limit 306.6 mm). The first shorter part with no check of the excess: both are red. I restored each injection from my copy, and `cmp` is equal.

### 12.3 Proof 1: A alone on the `adaptive/` of HEAD

- **22 gate programs: byte-equal to `g_r29d`.** This is weak evidence for A. The gate export of `base` holds two operations, and no gate program has this fault.
- **Full `base`, 18 operations: byte-equal to HEAD.** `riv2_geo` and stepover 5.5: byte-equal.
- **`riv8_geo` moves:** one more run of about 15 mm at a floor step, X66..76 Y15.7..23.9. It cuts 107 mm3 that HEAD leaves. +7 s (28m30 to 28m37). No place has more wood.

| Stepover | HEAD, missed mm (runs of 15 mm or more) | A alone |
|---|---|---|
| 5.0 | 303.8 | 0 |
| 5.4 | 216.1 | **40.4** |
| 5.6 | 299.4 | 0 |
| 5.2, 5.5, 5.8 | 0 | 0 |

**Your target of 0 is not met at 5.4 with A alone.** The 40.4 mm (115.6 mm3) is one run with two causes [T]:

1. About 30 mm (Y 294..324) is not a floor step. The cells stand 0.02 to 0.03 mm inside the edge of the disc. The edge line reaches them and the progress rule stops it. HEAD does the same.
2. 9.7 mm (Y 323.8..328.2) is a floor step, but shorter than 15 mm. The pass records it as `ShortForecast`.

I made no second attempt. With the final tree, 5.4 has 0.

### 12.4 Proof 2: final tree

| Job | Against 29+30 | Core finding, wood |
|---|---|---|
| `base`, full | +11.9 s, only in "Back rest 6 mm" (1093.3 to 1105.0 s) | cuts 244 mm3 more; no place has more wood |
| `riv2_geo` | one more run, +9 s (47m47 to 47m56) | cuts 31.5 mm3 more; no place has more wood |
| `riv8_geo` | one more run, +4 s (27m37 to 27m41) | cuts 51.9 mm3 more; no place has more wood |
| Six stepovers | | missed runs of 15 mm or more: 0 in all six |
| `k95` | XY feed 1846 to 1848 mm | none (29+30: 21 moves) |
| `k10` | XY feed 1521 mm (HEAD 1535) | none (HEAD: 5 moves) |
| `core5` and the slot and island shapes | byte-equal | as before |
| 18 mm core tool `c18` | XY feed 39133 to 39138 mm | text as 29+30; skin values equal |

In `base`, `riv2_geo` and `riv8_geo`: rapids in wood 0, cuts below the floor 0, collisions 0, rapid collisions 0.

**`base` after the last operation of "1 Back", HEAD against final:** only final leaves 74.8 mm3 (83 places); only HEAD leaves 66.0 mm3.

**Profile, Trace and Pocket ramps.** C can move these too, so I ran the shape set and the random set of row 16, 29+30 against final:

- Shape set: 8 programs are slower, by 0.25 to 1.0 s. In four (`ushort`) the core contact goes from 1.12 to 1.01 mm and the warning goes away. In four (9x4 rectangle) it goes from 1.04 to 1.03 mm, and these had no warning before.
- Random set, 71 of 120 jobs with a program: no job has a worse core contact and none is slower. One job goes under 1.05 mm (24 to 23).
- Both sets: no new rapid in wood, no new plunge, no new warning, no change of the wood.

### 12.5 Ruling 2: the label

The strip place of `base` with the text "the Geodesic Adaptive field does not fit" (94.0 mm2) is gone. What is left there has two labels that exist: "nearer to a wall than a contour line of the planner can run" (38.2 mm2) and "a cut there is shorter than Min Region Cut Length" (19.8 mm2). I added no label.

**One gap:** a strip that the one-pass rule holds has `PlaceWhy::OnePassHold`, and `LeftWhy` has no such value. An older `NoField` record can still give the text there. I read this in the code; no job shows it.

### 12.6 Proof 3: missed runs under 15 mm

Number / total length mm / total mm3. Runs of 15 mm or more: 0 in all of these.

| Job | HEAD | Final |
|---|---|---|
| `riv2_geo` | 133 / 51.2 / 25.5 | 113 / 56.7 / 32.6 |
| `riv8_geo` | 209 / 300.2 / 72.8 | 265 / 379.3 / 104.6 |
| `base` with "Back rest" (`s5.5`) | 46 / 71.2 / 555.2 | 58 / 94.7 / 557.4 |

The job `base.toml` has no rest operation, so it has no strip pass. I used `s5.5`, which is `base` with "Back rest 6 mm".

### 12.7 Tests on the final tree

| Command | Result |
|---|---|
| `--lib adaptive` (holds `adaptive3d`) | `235 passed; 6 failed; 7 ignored` |
| `--lib dressup` | `188 passed; 0 failed; 1 ignored` |
| 28 sentry programs of the three folder files | 24 green, 4 red |
| `folder_maps_name_real_files_f140` | `4 passed; 0 failed` |
| clippy, workspace, `--all-targets`, three features, `-D warnings` | rc 0 |
| `rustfmt --edition 2024 --check`, 10 files | clean |

**The 6 lib reds** have the names of your base log `chk_r29d.log`: four `planner_sim_dexel_parity_*`, `..._p43`, `..._p44`. Four of them give the values of the earlier logs. The two Geodesic parity tests give new values:

| Test | Earlier logs | Final | Final, step lines off |
|---|---|---|---|
| `..._geodesic_adaptive`, cells outside the zone | 1 of 1361 | 2 of 1362 | 2 of 1362 |
| `..._geodesic_adaptive_world_stock_declared`, cells | 225 | 198 | 198 |

A does not move them. Rows 29 and 30 are the probable cause; I did not trace it.

**The 4 red sentry programs:**

1. `g_adaptpassload`: `1 passed; 1 failed; 9 ignored`, the message of the base.
2. `adaptive3d_emission_byte_parity`: `1 passed; 5 failed`, the counts of section 7.
3. `g_boardrapid`: `11 passed; 1 failed`, `a_3d_rough_entry_goes_down_in_its_own_cut_only`. This is row 14 of `triage.md`.
4. **`k5_centrecut`: `7 passed; 1 failed`, `a_refused_later_entry_moves_along_its_cut`. This red is new.**

I ran test 4 on three variants of the tree:

| Tree | Result |
|---|---|
| `adaptive/` of HEAD, with A and C | green |
| 29+30 with A, without C | red, 11.25 mm2 |
| 29+30 with C, without A | red, 11.25 mm2 |

So rows 29 and 30 cause it [T]. A core tool refuses an entry in a pit, and the uncut place `NoCoreEntry` is 11.25 mm2 at X-27 Y-27, at most 0.87 mm high. The limit of the test is one stepover square, 9.99 mm2. I changed no limit.

I restored each variant, and `cmp` is equal. The three patches in `M` (`A.patch`, `C.patch`, `2930.patch`) share no file, and each one matches the tree.

One API note: `fold_that_holds_the_dwell` has two new parameters. It is private. No public API and no file format breaks.

Not run: the core full gate, the long lists, full `--lib`, viz, mcp and cli tests.

### 12.8 Points for you

1. **The slivers grow with rows 29 and 30, not with A.** In `riv8_geo`, A alone gives 210 / 299.8 / 69.1. The final tree has 31.8 mm3 more than HEAD.
2. **The finding of `riv8_geo` names more area:** 131.8 to 160.2 mm2, 136 to 139 places (29+30 to final). The wood does not grow. The step lines record their short runs, and before they had no record.
3. **C makes the 9x4 rectangle 0.35 to 1.0 s slower** for 0.01 mm less contact. The dwell rule does not know which wood is there, so it repairs a ramp that had no warning.
4. **5.4 with A alone** (12.3) matters only for the commit of A before rows 29 and 30.
5. **The new red of 12.7:** you decide if 29+30 needs a repair there, or if the limit of the test is too narrow. The place is 1.26 mm2 over the limit. I did not trace why the new plan leaves it.

## 13. Trace of `a_refused_later_entry_moves_along_its_cut`

Read-only trace. No source change, no build, no cargo job. The job is `M/pit/pit.toml` with `M/pit/pit.stl`; the scripts are in the same directory.
Coordinates are plate coordinates of the test. G-code = plate + 32 in X and Y, and plate - 12 in Z.

### 13.1 The finding

`cli_AC` gives the test value: 11.25 mm2, X -27.0..-25.5, Y -28.5..-25.5, 0.87 mm.

| CLI | `NoCoreEntry` | cells of 2.25 mm2 | tallest |
|---|---|---|---|
| `cli_r29d` (HEAD) | 2.25 mm2 | 1 | 0.29 mm |
| `cli_A` | 2.25 mm2, G-code equal to HEAD | 1 | 0.29 mm |
| `cli_n1` (29+30) | 11.25 mm2 | 5 | 0.87 mm |
| `cli_AC` (final) | 11.25 mm2, G-code equal to `cli_n1` | 5 | 0.87 mm |

A and C change nothing here. The area counts tool-centre cells that stand more than 0.01 mm over the level floor. It is not an area or a volume of wood.
HEAD has one more place of 2.25 mm2 with no drop record. The new plan has none.

### 13.2 The wood that stands

**The volumes in this section come from a replay with a fault. Section 14.4 has the correct values.**

Replay of the G-code on a 0.1 mm grid (0.2 mm agrees). "Wood" is the height over the lowest surface that an 18 mm flat tool can reach on the STL.

| Region | HEAD | new |
|---|---|---|
| within 25 mm of the pit centre | 448.7 mm3, highest 3.13 mm | 494.3 mm3, highest 2.95 mm |
| model, 60x60 | 1000.9 mm3, highest 8.50 mm | 1046.3 mm3, highest 8.50 mm |
| stock, 64x64 | 3760.6 mm3, highest 12.0 mm | 3778.1 mm3, highest 12.0 mm |

- Within 25 mm, new leaves 176.3 mm3 more in some cells and 118.1 mm3 less in others. New leaves the west side of the pit (180.5 mm3, to 2.55 mm more). HEAD leaves the south side (150.0 mm3, to 3.25 mm more).
- At the pit bottom, wood over the cutter height at the tool centre:

| Over | HEAD | new |
|---|---|---|
| 0.1 mm | 5.90 mm2, 1.25 mm3, max 0.43 mm | 14.37 mm2, 5.35 mm3, max 0.89 mm |
| 0.25 mm | 1.77 mm2 | 9.96 mm2 |
| 0.5 mm | 0 | 3.58 mm2 |

The lowest cut in the pit is Z 5.44 in HEAD and Z 5.90 in new.

### 13.3 The entry

- The refused entry is the same in both: (-30.00, -28.50), Z 4.98, level Z 3.0. [proved, log]
- HEAD: one piece is skipped. The cut goes in again at (-30.00, -27.00), a skip of **1.50 mm**, and then goes north.
- New: three short pieces refuse, one after the other. The cut goes in again at (-25.85, -28.85), a skip of **4.17 mm**, and then goes south-east. One stepover is 3.16 mm.
- New also records a skipped piece of 14.6 mm2 at level Z 2.0. HEAD has none.
- The two programs are the same in this region up to the cut that ends at (-15.80, -28.34). There HEAD lifts and enters again at (-13.68, -15.78). New goes along the south side with a keep-down link to (-13.50, -28.50) and cuts. So other wood stands when the planner comes to the refused entry, and the cut starts in another direction.

Which rule: it is in the **row 30** part, not in the row 29 part. [measured] `cli_29c` (row 29 only) gives 2.2 mm2, and its G-code is byte-identical to HEAD up to line 4708, far after the pit. The other row 29 builds also give 2.2 mm2. `cli_29c` is from commit `659e0e609`; HEAD before and after 29d gives the same program here, so the older base does not change this result.

The single rule of row 30 is **not proved**. No CLI holds a part of row 30, and no CLI prints the mop decision. The step where the plans part is a mop link, so the candidates are the link rule (`feed_link_*`: the start is not read, the end is read by `legal`), `nearest_stand`, and "keep each patch that moved". The wall cells and the last wall loop change an earlier part of the same level (G-code line 1254), so they are also possible.

### 13.4 Core contact and time

| | HEAD | new |
|---|---|---|
| core contact of the pit ramp (limit 1.0 mm) | 0.835 mm | 0.836 mm |
| worst of the program | 1.0004 mm | 1.0004 mm, same place |
| moves over 1.005 mm | 0 | 0 |
| rapids in wood | 0 | 0 |
| program time | 334.3 s | **360.1 s** |
| cut length, rapid length | 5052, 164 mm | 5482, 126 mm |

### 13.5 My reading

**It is a real loss at the pit bottom, and it is small.** Round the pit it is mostly a shift.

- Real: 4.1 mm3 more wood over 0.1 mm at the pit bottom, a floor 0.46 mm higher, and 25.8 s more time.
- Shift: the plan leaves the west side in place of the south side. The net is +45.6 mm3 within 25 mm, and the highest point is 0.18 mm lower.
- Not a cell effect: the fine grid shows the same change as the five cells.
- The core is safe in both. The finding `geom.rough_left_stock` reports the wood.

The limit of the test (3.16 x 3.16 = 9.99 mm2) rests on two statements: the cut skips at most one stepover, and the next pass cuts beside it. The new plan breaks the first one: the skip is 4.17 mm. The planner has no rule that holds the skip to one stepover; in HEAD the direction of the cut gives the short skip. So the test shows a property that the code does not guarantee. I have no derivation for another limit, and I propose none.

Not proved: which rule of row 30 turns the plan; if other jobs lose or gain at a refused entry.

### 13.6 The two short questions

- **(a)** The tool of the 9x4 rectangle is the 18 mm end mill with an 8 mm core and 1.0 mm blade protrusion. `dwell_excess_mm` of its first ramp is 0.037 mm before C and 0.0195 mm after C (limit 0.02), from my Python copy of the rule on the emitted ramp. I have no value for the lower passes of the 9 mm job, because my copy puts the wood top at Z 0.
- **(b)** The simulation reads the core at samples 1 mm apart (`zone_contact`), and this ramp goes down 0.047 mm per mm. So a peak between two samples can be missed by more than the 0.02 mm slack. My copy of the kernel rule gives 1.010 to 1.018 mm at 1 mm samples (no warning under 1.02) and 1.031 to 1.050 mm at 0.1 mm samples. The columns (0.4 or 0.1 mm) change little.

This corrects 12.8 point 3: the old ramp did pass the slack (1.05 mm in a finer replay), and the simulation did not see it.

### 13.7 Side fact, not traced

**Withdrawn. The value 4.74 mm over 0.9 mm2 at (0.4, -30.0) was a fault of my replay.** See section 14.

## 14. The cut below the STL at (0.4, -30.0) (row 38)

Read-only. No source change, no build, no cargo job, no repair. Coordinates as in section 13. The allowed Z is the exact highest STL point under the flat 18 mm disc (`M/pit/drop.py`: vertices, edges and faces of the triangles). The stock to leave is 0, so nothing is added.

### 14.1 Result

- **The 4.74 mm is a replay fault, not a cut.**
- **A smaller cut is real:** at most 0.75 mm deep, 0.19 mm2 where it is over 0.1 mm (0.1 mm cells). HEAD and new are equal.
- **In the plan it is a cut into the side of the step, at most 0.23 mm sideways.** The code permits 0.3 mm. The step rises 10 mm in 1 mm, so a small side error gives a large depth.

### 14.2 The replay fault [T]

The STL and the frame are correct. The fault is in `lead/cut/29/hf.c`, the program that makes the height field.

For a cell past the end of a sloped move, `hf` starts the half chord at the clamped end of the move. It must start at the foot point on the line of the move. So `hf` lets the tool reach the cell too early, where the move is still low.

Cell (0.35, -29.95), move of line 3695 (HEAD): `hf` gives Z 3.76, the correct value is Z 8.22, the STL is at 8.50. The error always goes one way: `hf` removes too much wood. A level move has no error.

`M/pit/hf2.c` has the correct rule. It agrees with my separate exact calculation (`who.py`): 0.745 mm at (-0.05, -29.95) and 0.297 mm at (0.45, -29.95). I did not change `hf.c`.

### 14.3 The real cut [T]

Each emitted point is at or over its allowed Z (error 0.001 mm, the G-code rounding). Only the straight lines between points go under it.

| Line HEAD / new | Move, plate X Y Z | Tool centre and Z at the worst place | Allowed Z | Under | Sideways into the STL |
|---|---|---|---|---|---|
| 3695 / 3326, the move at (0.4, -30.0) | (9.9, -30.0, 3.28) to (8.925, -31.854, 10.819) | (9.339, -31.066) Z 7.615 | 7.973 | 0.358 | 0.036 mm |
| 3696 / 3327, the deepest in wood | (8.925, -31.854, 10.819) to (7.95, -33.708, 12.0) | (8.712, -32.260) Z 11.077 | 12.0 | 0.923 | 0.228 mm |
| 3700 / 3331 | (4.3, -37.944, 11.516) to (2.6, -38.472, 12.0) | (4.128, -37.997) Z 11.565 | 12.0 | 0.435 | 0.139 mm |
| 5147 / 5535 | (1.5, -39.0, 2.0) to (-0.75, -39.0, 11.855) | (0.0, -39.0) Z 8.57 | 12.0 | 3.43 | 0.001 mm |

The last row touches the STL at one point of its edge. It removes no wood that I can measure. Four more moves are 0.14 to 0.22 mm under.

**The code that gives this Z.** All these moves belong to the "Waterline cleanup" of the 3D Rough:

1. `waterline_cleanup` (`adaptive3d/clearing.rs:2545`) puts a point at most `cell_size * 1.5` = 2.25 mm apart on the contour.
2. `drape_path_to_leave` (`adaptive3d/path.rs`) lifts each point to the allowed Z of the full tool. The line between two points then crosses the step.
3. `lift_chords_to_leave` (`surface/chord_lift.rs`) tests that line, but with a smaller tool. `rough_3d.rs:50` makes this tool: the radius less the chord tolerance.
4. The chord tolerance is the larger of the op tolerance (0.1 mm) and the segment merge tolerance (0.3 mm, the default). So the test tool has a radius of 8.7 mm, not 9.0 mm.

Proof: I tested every cutting move of both programs with a radius of 8.7 mm. The worst value under the allowed Z is 0.000 mm. The lift does what the code asks.

The model gouge guard reads the same 8.7 mm, so it gives no finding. Its module text calls this intended (B2, operator ruling 2026-10-23: a graze within the tolerance of the op is not a defect).

**For your decision:** the operator sets a tolerance of 0.1 mm, and the segment merge default makes it 0.3 mm. The 3D Rough has no radial stock to leave. So on a steep wall a rough can go up to 0.3 mm into the finished side, and a finish pass cannot put that wood back. I did not check how a stock to leave of more than 0 changes this on a wall.

### 14.4 What the replay fault changes in earlier sections

I ran these again with `hf2`. No conclusion changes sign.

| Value | With `hf` | Correct |
|---|---|---|
| 13.2, within 25 mm of the pit, HEAD / new | 448.7 / 494.3 (+45.6) mm3 | 512.7 / 541.7 (**+29.0**) mm3 |
| 13.2, model 60x60 | 1000.9 / 1046.3 mm3 | 1072.5 / 1101.2 mm3 |
| 13.2, stock 64x64 | 3760.6 / 3778.1 (+17.5) mm3 | 3862.4 / 3869.6 (**+7.2**) mm3 |
| 13.2, pit bottom table | | no change |
| 12.4, `base` after "1 Back", only new leaves / only HEAD leaves | 74.8 / 66.0 mm3 | 67.8 / 54.3 mm3 |
| 12.4, `riv2_geo`, `riv8_geo`, cut more by final | 31.5, 51.9 mm3 | 29.7, 45.7 mm3; still no place with more wood |

Not run again: the other volumes of sections 10 to 12 that came from `hf` (the slivers, the six stepovers, the shape sets, A alone).

## 15. The rule behind the pit skip and the longer pit program (step 2 of the pit work)

### 15.1 Result

- **The rule is named:** `segment_cuts` (sub-point wood) as a reason to start or continue a span in the last wall loop (`emit_capped_walk_with`, `adaptive/path.rs`).
- **The repair attempt failed conditions 2 and 3. It is out of the tree.** The diff of `crates/` against HEAD (which has A and C) is byte-equal to `2930.patch` (`cmp`).
- `a_refused_later_entry_moves_along_its_cut` is still red: 11.2 mm2, limit 9.99 mm2.
- The failed code is in `M/fix61_failed.patch` (it applies on `path.rs` of rows 29+30).

### 15.2 The rule [T]

I gave each rule of rows 29+30 a switch in a temporary build (`M/cli_sw`) and ran the pit job. Skip = the longest group of `NoCoreEntry` in mm2. Time = distance / feed, no acceleration.

| Switches | Skip | Time |
|---|---|---|
| HEAD, or all rules off | 2.2 | 334.3 s |
| All rules on (the present tree) | 11.2 | 360.1 s |
| **Only `segment_cuts` off** | **2.2** | **315.6 s** |
| Only `segment_cuts` on | 90.0 | 370.2 s |
| Only the start rule of a link off | 11.2 | 311.1 s |
| Only the sub-points of the cells outside the part (`CELL_WALL` wood) off | 11.2 | 339.1 s |
| Only the wall lift after a length of air off | 90.0 | 344.0 s |
| Only the capsule stamp on the first step of a wall span off | 2.2 | 405.9 s |

Eight more rules change nothing when they are off (byte-equal programs). `segment_cuts` is the only rule that, when it is off, puts back the skip and the time together.

**The time.** Almost all the time is helix descents: 34 descents in HEAD, 36 in the new program, 14 to 22 s each.

1. The wall loop starts spans where only sub-points stand. The lattice width there is 0.000. The spans cut 0.7 to 2.2 mm, and the links to them are up to 19 mm long.
2. `filter_short_groups` (`adaptive3d/clearing.rs`) drops a group of less than 15 mm with its entry. It counts the links.
3. So the skin spans keep groups that HEAD drops, and each keeps its helix.

**The skip.** The skin spans move the last tool position. The later entry is then at (-30.00, -28.50), not at (-30.00, -30.00). The core refuses it there, and the skip along the cut is longer.

### 15.3 The attempt

- **Half 1, skin last:** up to 3 wall rounds start spans on lattice wood only. Then up to 3 rounds also start on skin.
- **Half 2, no long link to skin:** when the link is longer than the cut, the span gets its own entry, so the filter can drop it. This half acts only when the planner knows no helix.

| Condition | Result |
|---|---|
| 1. Sentries and k5 | Pass: walldots 6, wallskin 7, k5 8 passed (limit unchanged) |
| 2. Gate programs | **Fail:** `adaptive_star` 494 to 516 s (+4.5 %). The other 20 programs: +0 s. Wood is not more (table below) |
| 3. Core finding | **Fail:** `non_centre_cutting_descent`, 19 moves in `k10`, 14 in `k95`. The present tree has none |
| 3. Time | **Fail:** all three jobs are slower (table below) |
| 4. Pit time | Pass: 315.7 s, HEAD 334.3 s; skip 2.2 mm2. Leaves 177.2 mm3 less than HEAD and 3.4 mm3 more |
| 5. New test | Not written. The k5 test is red without the repair |

`base` is the 22nd gate program. I did not run it with the repair, because the repair had already failed.

| Job | Present tree | With the attempt |
|---|---|---|
| `slot` | 6332 s | 6434 s |
| `i_slot` | 5045 s | 5056 s |
| `riv2_geo` | 2876 s (10.3: 2867 s, before A and C) | 2926 s |
| `k10` / `k95` | 234 / 257 s | 265 / 264 s |
| `slot5` / `isl` / `i_nocore` | 1032 / 1349 / 1448 s | 1080 / 1394 / 1503 s |
| `core5` / `riv8_geo` / `rest5` | 448 / 1661 / 357 s | 457 / 1664 / 356 s |

Wood, attempt against the present tree: `star` 1.00 mm3 more and 4.50 less; `dense` 0.05 and 0.05; `wave` equal.

### 15.4 Why it failed

- **Half 1 causes all of it in the 2D jobs [T].** With half 1 alone, `star`, `dense`, `wave`, `k10` and `k95` are byte-equal to the full attempt. With half 2 alone they are byte-equal to the present tree.
- **`star` [T]:** the present tree cuts skin and lattice wood in one tour of the ring. Skin last makes a second tour. The last run of the first level goes from 149 to 440 mm, and 411 mm of it cuts no wood. This occurs on each of the 3 levels.
- **`k10` [part T]:** the app puts the worst move in the folded ramp at (45.5, 41). That ramp now takes 2531 mm3, before 1803 mm3, because the wall spans that cut there first now come later. My own replay does not show the core finding, so I do not know the exact step that causes it.
- **Half 2 alone is not enough [T]:** the pit then has a skip of 11.2 mm2 and 316.7 s.
- **A limit to the 3D slice does not help [T]:** the 3D Rough of `riv2_geo` goes from 1680 to 1730 s. It leaves 86.1 mm3 more in some places and 115.4 mm3 less in others.

Other forms that I measured on the pit before the attempt: no re-entry for skin (390.3 s); no skin start with a link longer than its cut (skip 11.2 mm2, 294.8 s); the two together (2.2 mm2, 319.4 s, k5 green, but the wallskin sentry red).

### 15.5 For your decision

The cost starts in `filter_short_groups`: it counts the link length as cut length. A rule there that counts only the length that cuts would act on the cause and leave the 2D planner alone. It is outside `adaptive/`, so I did not try it. It can also change programs that have no skin. I have no measurement of it, and I do not know if it repairs the skip.

## 16. "Lake outline channel 6 mm": 263 to 277 s

Read-only. No repair. Times are distance / feed, no acceleration.

### 16.1 Result

- **Rows 29+30 cause it alone [T].** The program of this operation is the same with and without A and C.
- **The operation before it leaves other slivers.** "Back rest 6 mm" of the new program leaves slivers 0.4 to 0.6 mm wide beside the lake curve. HEAD cuts them there.
- **The added runs cut almost nothing:** 0 to 0.07 mm3 each.

### 16.2 The short runs [T]

| | HEAD | New |
|---|---|---|
| Lines / runs | 4697 / 117 | 5120 / 124 |
| Cut length | 1044.5 mm | 1141.6 mm |
| Time | 262.6 s | 276.8 s |
| Plunge at one point | 6 | 10 |
| Runs 0.01 to 1 mm | 24 | 26 |
| Runs 1 to 3 mm | 38 | 38 |
| Runs 3 to 10 mm | 27 | 29 |
| Runs 10 to 30 mm | 14 | 13 |
| Runs over 30 mm | 8 | 8 |

### 16.3 The wood that differs [T]

- The slivers are 1.4 to 1.7 mm2 each, 2.9 to 3.3 mm from the lake curve. They stand from Z 11.88 (one: 11.68) to Z 15.75, the floor of "Back bulk rough 18 mm".
- The new runs are at (323.8, 102.5), (324.0, 105.7), (315.9, 114.1), (313.7, 115.4), (312.9, 126.4), (308.8, 152.0), (316.8, 77.2) and (137.7, 102.5), each on two passes (Z about 15.74 and 14.06).
- HEAD has one place of this type that the new program does not have: (304.5, 158.7).

### 16.4 The cause in the code

1. The tool radius is 3.0 mm. The slivers are at or just outside this distance.
2. `ladder_top` and `contact_tops` (`compute/execute/curve.rs`) read the stock with `max_clearance_tip_z_for_profile`. This read is high on purpose: it adds a cell margin and takes the highest wood of a cell that is partly cut.
3. So a sliver just outside the tool reads as contact, and `ladder_passes` (`ops/project_curve.rs`) puts a short run or a plunge on each earlier pass.

One more part of the time is a run of 165.7 mm (4.3 s) from (142.06, 119.30). 337 of its 671 points have no wood in either program, and HEAD does not go there. I think that the point at (137.68, 102.53) stops the air-cut filter from dropping this part. That last step is an inference. I did not trace it.

## 17. Trial in `filter_short_groups` (step 3 of the pit work)

### 17.1 Result

- **No form passes.** V1 and V2 repair the time and make the skip worse: 90.0 mm2, against 11.2 (present tree) and 2.2 (HEAD).
- **Both leave 286 mm3 more wood than HEAD in the pit, and the finding does not name it as `ShortGroup`.**
- The trial is out of the tree. The diff of `crates/*/src` is byte-equal to `2930_src.patch`, and the full diff to `2930.patch` (`cmp`).
- The trial code is in `M/filt/trial_failed.patch` (temporary, with the switch and the trace).

The two forms:

- **V1:** the length of a group is its `Cut` length only.
- **V2:** the `Cut` length plus the link steps where `segment_cuts` finds wood on a replay of the plan. It needs a read helper of about 50 lines in `slice.rs` and the polygon as one more argument of the filter.

### 17.2 The conditions

| Condition | V1 | V2 |
|---|---|---|
| Pit time not more than HEAD (6m01s; present 6m29s) | Pass: 5m19s | Pass: the same program |
| No new core finding | Pass: 0 in all jobs | Pass |
| No job more than 1 % slower than `cli_n30` | Pass | Pass |
| Dropped wood recorded as `ShortGroup`; not more wood than HEAD outside the records | **Fail** (17.3) | **Fail** |
| Sentries of rows 29+30 | Pass: 6 and 7 passed | Pass: 6 and 7 passed |
| `a_refused_later_entry_moves_along_its_cut` | Red | Red |

The k5 test now fails one assertion earlier (line 467, "a later entry in the pit refuses"). No entry refuses there, and the 90.0 mm2 has the reason `NoField`. The other 7 tests of the file pass.

Times (`nc-time`):

| Job | HEAD | `cli_n30` | V1 | V2 |
|---|---|---|---|---|
| pit | 6m01s | 6m29s | 5m19s | 5m19s |
| `riv2_geo` | 46m19s | 47m56s | 47m16s | 47m34s |
| `riv8_geo` | 27m29s | 27m41s | 27m27s | 27m27s |

All other programs are byte-equal to `cli_n30` with V1 and with V2 (checksum without comments):

- `slot`, `i_slot`, `k10`, `k95`, `slot5`, `isl`, `i_nocore`, `core5`, `rest5`. These are 2D operations and do not use this filter.
- `base` and the 21 gate programs, `adaptive3d` included.

So only three jobs of this set test the change.

### 17.3 The wood (0.1 mm cells, `hf2`)

| Job, form | More than HEAD / less | More than present / less | Largest new place against HEAD |
|---|---|---|---|
| pit, both | 302 / 16 mm3 | 279 / 0 mm3 | 187.7 mm2, 300.5 mm3, up to 2.48 mm high |
| `riv2_geo` V1 | 144 / 327 mm3 | 88 / 14 mm3 | 43.6 mm2, up to 1.10 mm high |
| `riv2_geo` V2 | 151 / 326 mm3 | 83 / 0 mm3 | 43.6 mm2, up to 1.10 mm high |
| `riv8_geo`, both | 114 / 348 mm3 | 105 / 8 mm3 | 35.7 mm2, up to 0.72 mm high |

The highest new places on riv are at the outer edge: 4.00 mm (`riv2_geo`, 6.0 mm2) and 4.03 mm (`riv8_geo`, 10.0 mm2), both at most 1.4 mm wide.

**The record has a gap [T].** The filter records the box of the `Cut` points. It does not read the links. In the pit, the group that matters has a `Cut` length of 0.00 mm, so its box is a point. The finding counts "0 with a cut length under Min Region Cut Length" and gives the 90.0 mm2 the reason "field does not fit". On HEAD this gap also exists, because HEAD uses the same record.

### 17.4 Why the skip becomes worse (steps 1 to 3 are in the trace)

The group is at (-30.00, -28.50), Z 3. It has 0.00 mm of `Cut` and 18.06 mm of link, and 10.84 mm of that link cuts wood.

1. Present tree: the filter keeps the group. The core rule refuses its entry. The code records the piece (351 mm2, `no core entry`), and most of the wood goes: 11.2 mm2 stays. I did not separate the move along the cut (`reenter_cut`) from the later rest pass.
2. V1 and V2: the filter drops the group (0.00 and 10.84 mm, limit 15 mm). A dropped group is evidence only, not a left piece. The log shows no refused entry and no left piece at Z 3.
3. The next level finds 93.4 mm2 there, and the field does not fit.

The comment of the k5 test gives the same value: 90 mm2 when there is no move along the cut.

### 17.5 A `Cut` that touches only skin

It counts with its full length in both forms. So do the parts of a `Cut` that touch no wood.

Effect on the pit: one place. The group at (10.87, -30.00) has 17.00 mm of `Cut`: 10.63 mm touches wood and 2.13 mm of that is lattice wood. The filter keeps it, and it keeps its helix. It is not in the corner of the skip. The other groups with skin only are under 15 mm and drop with V1 and V2.

### 17.6 For your decision

- The filter alone cannot repair the skip: the wood at that place is cut by a link, and the repair of a refused entry starts only from a group that the filter keeps.
- A form that also hands a dropped group to the rest pass could have both results. I did not try it (you asked for no third form), and I have no measurement of it.
- The gap in the record (17.3) is separate from rows 29+30.

### 17.7 Tests and runs

With the trial build, `RS_F` = 0 / 1 / 2: walldots 6 passed; wallskin 7 passed; k5 7 passed and 1 failed, the same for all three. No Rust test ran after the restore, because the source is byte-equal to the earlier state. Not run: the `adaptive3d` lib tests and an injection (no form passed), and viz, cli and mcp tests.
