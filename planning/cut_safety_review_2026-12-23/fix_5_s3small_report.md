# Row 5, S3-small: `complete_level` (2026-12-26)

Base: the code of `af8ef2bb3`. The code of this report is commit `305a9c1ee`. In the text, HEAD or "base" is the code before that commit. The checks A to F came after the commit and changed no code.
Work folder N: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/lead/cut/onepass5/s3s`. The program of this tree is `N/cli_v9`.
"Limit" is Depth/Pass plus the stay-down clearance. A "place" is wood that one move cuts deeper than the limit.

## Result

- **The goal is met on the wanaka back rough at 4.125 mm.** 7 places of 3 mm or wider become 0. The time is 2265 s (base 2237 s, bound 2321 s). The contacts stay at 0.
- **One new stop point (check B).** In `-9.3_inside` the largest width x depth over the limit goes from 6.00 to 13.20 mm2. A full-width cut of that bit has 12.0 mm2. The section that the tool cuts at one time does not go up (9.12 mm2 in both).
- **Two stop rules are not met.** Two of the visits in `small_yes` and one in `small_no` cut no wood (point G, row 5i). The deepest cut goes up in `small, core` and `small, centre cutting` (section 4, accepted).
- **One case is not repaired.** `sweep wall, wide stock` keeps its Wide row (point H, row 5j).
- **Correction.** An earlier form of this report used the limit 6.5 mm for the board jobs. Their Depth/Pass is 2.0 mm and the clearance is 0.5 mm, so the limit is 2.5 mm. Check B uses 2.5 mm.

## 1. What I built

- **`adaptive3d/complete_level.rs` (new).** On fresh stock, for Geodesic Adaptive, at each level but the last. It finds the wood with `stock_top_z_at` and cuts it with `StripTops`.
- **The end of the loop (point 0).** Each run must make `left` smaller by one cell or more. The code decides this before it emits the run. If not, the run does not ship and the loop stops.
- **The way in.** A tool with a core only climbs on the way in from open air. On each straight chord, no floor is higher than the floor of the chord end (`climbs`). The tool thus arrives on the floor.
- **`ShippedLines` (point 2).** It records each cut chord as it shipped: after the core clamp, the chord hold and the simplification. A new visit can start one Depth/Pass below such a chord, only at a point on that chord. Entries do not count. `SAME_PLACE_MM` (1e-6 mm) is only a rounding tolerance.
- **`beside`.** The emitter ships no cut of one point, and then the entry goes too. A run of one centre thus cut nothing and came again at each level. It now gets a second centre: the one with the least rise of the floor.
- **`clearing.rs` (point 1).** The helix arm and the ramp arm of `stamp_emitted_segment` return the last fed point. The doc of `emitted_entry_end` is corrected.
- **Other files.** `path.rs`: one call at the end of `clear_planned_level`. `level_contour.rs`: some items are `pub(super)`, and `emit_runs` gives its body to `emit_run`. `CLAUDE.md`: the file and its rule.
- No public shape breaks. There is no new dial.

Differences from the design: the line is a walk over planner cells, not the offset rings of section 2.4. No advisor tool is available in this session, so I made no advisor call.

## 2. The `clearing.rs` change (point 1)

| Arm | Planner Z, HEAD | Tool Z | Planner stock below the emitted cut, HEAD | Tree |
|---|---|---|---|---|
| helix | 5.000 | 7.966 | 2040 reads, 2.605 mm at most | green |
| ramp | 5.000 | 7.992 | 2027 reads, 2.279 mm at most | green |

The sentries are `a_held_helix_end_is_the_planner_position` and `a_held_ramp_end_is_the_planner_position` (`entry_end_tests`).

**The other arms (row 3n), not changed.** I ran the fixture through them once and did not keep that code.

| Arm | Entry | Tool Z | Planner stock too low, at most |
|---|---|---|---|
| envelope | helix | 7.966 | 2.605 mm |
| envelope | ramp, plunge | 7.992 | 2.279 mm |
| plain `Rapid` | helix | 7.966 | 0.890 mm |
| plain `Rapid` | ramp | 7.992 | 0.898 mm |

**The change alone on HEAD** moves one program, the back rough at 4.125: 2237 to 2256 s, and 323 mm3 less wood. The gate total goes from 16008 to 16026 s. All other gate and board programs are byte-equal. The moved entry is the helix at G-code (507.8, 339.8): planned to Z 12.375, held at Z 15.199. With `complete_level` the pass cuts that wood, so I recommend one commit for both.

## 3. Programs

### Wanaka

| Job (limit, mm) | Base | Tree | Places 3 mm or wider, base to tree |
|---|---|---|---|
| back 4.125 (4.625) | 2237 s | 2265 s | 7 to 0 |
| back 3.4 (3.9) | 2395 s | 2410 s | 1 to 0 |
| back 3.3 (3.8) | 2399 s | 2412 s | 2 to 1 (3.29 mm wide, 4.86 deep) |
| back 3.2 (3.7) | 2592 s | 2608 s | 2 to 1 (3.40 mm wide, 4.83 deep) |
| front (4.5) | 2035 s | 2038 s | 0 to 0 |
| ring, Depth/Pass 3.4 (3.9) | 2465 s | 2481 s | 1 to 0 |

- No place of 4.2 mm or wider stays. 4.2 mm is 2.8 planner cells, the width that the pass finds for certain.
- At 4.125, 17 places of 1 to 3 mm width stay (213 mm2, 7.50 mm deep at most), and 26 narrower ones. They are row 5f.
- The tree cuts 1066 mm3 more wood than the base at 4.125.
- The cutter, flute top, shank and nut have 0 contacts at 4.125, 3.4, 3.3, 3.2, front and ring, on rapids and fed moves.
- Core in wood at 4.125: 5 moves, 1.01 mm at most, before and after.
- Planner at 4.125: 14.16 to 14.33 s and 733 to 746 MB. The base has 14.16 to 14.28 s and 726 to 742 MB.

**Point G, the ring.** Its job file has Depth/Pass 3.4 mm and stay-down clearance 0.5 mm, so the limit is 3.9 mm. Its rough has the same moves as the back job at 3.4. The other two ops are face cuts at Z 24.75, which is the top of the stock in the job file.

| Width of the place | Base: places, mm2, deepest | Tree: places, mm2, deepest |
|---|---|---|
| 3 mm or wider | 1, 188.7, 7.50 mm | 0 |
| 1 to 3 mm | 8, 109.5, 4.60 mm | 8, 175.4, 7.50 mm |
| 0.3 to 1 mm | 10, 16.9, 6.90 mm | 13, 28.2, 7.50 mm |
| less than 0.3 mm | 7, 0.6, 4.60 mm | 11, 0.7, 6.30 mm |

- The base has one place of 3.50 mm width along the wall line at Y 348.3 to 352.0, X 227 to 502. The tree leaves three slivers in that band: X 221 to 232, 238 to 291 and 313 to 502, 1.94 mm wide at most, 7.50 mm deep. They are row 5f.
- The largest width x depth goes from 26.25 to 14.55 mm2. A full-width cut has 61.2 mm2.
- Contacts are 0 for the cutter, flute top, shank and nut, on rapids and fed moves. They are also 0 with the stock top at Z 26.0, which is the top that the face ops use. The replay has no clamps.

**Point F, the body that stands higher.** At X 492 to 520, Y 138 to 188 the tree leaves 386 mm3 more than the base. The body is 4.10 mm wide and stands to Z 14.53.

- **Cause: the last closed wall line starts at another place.** It is the wall line of the last level (Z 8.25). A tool with a core goes down along the line at its core slope, and leaves a wedge below that descent. The line does not go round a second time.
- The base enters at (234.1, 335.3), at Z 16.25. When it comes to (501.4, 154.3) it is at Z 8.7. Its moves 30671 to 30682 take the body. Move 30682 (511.05, 146.90, 8.52) to (511.00, 341.55, 8.25) takes 307 mm3 of the 386 mm3, up to 7.29 mm deep.
- The tree enters at (501.4, 154.3), and its line starts at Z 14.75. Its moves 31279 to 31290 go over the same XY and reach Z 8.25 at Y 191.8. The wedge is thus here.
- The wedge of the base is at its own start. In X 215 to 300, Y 322 to 352.5 the tree leaves 732 mm3 less.
- **No later move of this rough meets the body.** Move 31290 is the last one there. The next op gets it. In the window, the last cuts over the limit go from 6.0 to 3.7 mm2.
- The ladder repair does not change it: the program at 4.125 mm is the same before and after that repair.

### Gate and board

The gate: 21 of 22 programs are byte-equal, rivmap100 included. Only the back rough at 4.125 moves (16008 to 16035 s in total).
The board jobs: 146 of 163 are byte-equal. The other 17 files are 6 programs:

| Program | Base | Tree | Change | More wood cut in the stock, mm3 |
|---|---|---|---|---|
| 9.3 and 17.0 (eight files) | 99 m 29 s | 81 m 04 s | -1105 s | 1027 (read on 9.3 center) |
| `m4_adaptive3d_fresh` | 116 m 07 s | 97 m 42 s | -1105 s | not read apart |
| -9.3 center | 59 m 51 s | 58 m 47 s | -64 s | 478 |
| -9.3 inside | 40 m 06 s | 38 m 51 s | -75 s | 155 |
| -17.0 center | 19 m 07 s | 20 m 48 s | **+101 s** | 1169 |
| -17.0 inside | 17 m 38 s | 18 m 59 s | **+81 s** | 13 |

The repair of the repeated ladder takes -17.0 center from +1018 s to +101 s.

### Point 3: the visits of the two slower board programs

**-17.0 inside: 14 visits, 79.8 s, 55 mm3. One visit at each level, all at one sliver 0.89 mm wide.** Each cut is 1.9 mm long and takes 0.1 s; the other time is the way there and back.

| Level Z | Seconds | mm3 | Widest, mm |
|---|---|---|---|
| 20 | 3.3 | 4.94 | 0.89 |
| 18, 16, 14, 12, 10 | 3.8, 4.2, 4.6, 5.1, 5.5 | 3.88 each | 0.89 |
| 8, 6, 4, 2, 0 | 6.0, 6.4, 6.8, 7.2, 8.0 | 3.88 each | 0.89 |
| -2, -4, -6 | 8.5, 5.1, 5.4 | 3.88 each | 0.89 |

**-17.0 center: 30 visits, 1456 mm3.** Two at each level, all almost equal. The table gives the time that the program loses when one visit goes, 68.5 s in total. The tool then still needs a way to its next cut, and that way is not in the 68.5 s.

**Check D, all moves of the +101 s.** The sum of length / feed gives +98.7 s; the machine model adds the other 2 s.

| Kind of move | Change |
|---|---|
| level moves inside the visits, 15 levels (Z -2 to -30), 7.1 to 7.2 s each | +107.2 s |
| ramps down of the cuts that follow (the stock is lower there) | -10.1 s |
| other level moves | +0.5 s |
| vertical feeds down | +1.1 s |
| rapids, feeds up | 0.0 s |

At each level the visits have 101 mm of path: 27.5 mm is cut line, at F490 and F753. The other 73 mm is the way there and back, at Z level, at F1000. No new entry and no new rapid comes in.

| Visit | Seconds | mm3 | Widest, mm |
|---|---|---|---|
| first, at each of 15 levels (22 to -6) | 2.0 | 47.5 | 2.01 |
| second, levels 22 to 2 | 2.2 to 2.3 | 49.7 to 50.9 | 2.41 |
| second, levels 0 to -6 | 3.1 to 3.2 | 46.9 to 49.7 | 2.41 |

One line for each visit: `N/v5/visits_-17.0_inside.txt` and `N/v5/visits_-17.0_center.txt`.

### Point 4: contacts of the board jobs

| Program | Flute top, fed | Nut, fed | Nut, rapid |
|---|---|---|---|
| -17.0 center | 3 to 0 | 262 to 258 | no change |
| -17.0 inside | 32 to 30 | 210 to 208 | no change |
| -9.3 center | 33 to 5 | 953 to **958** | 12 to 11 |
| -9.3 inside | 9 to **16** (6.5 to 7.0 mm) | 341 to **401** (2.0 to 3.5 mm) | 0 to **2** (1.0 mm) |
| 9.3 center | 63 to 0 | 1039 to 0 | no change |

- **Fed contacts of the nut are certain in the base.** The stick-out is 30 mm and the nut radius is 10 mm. The nut goes into the uncut block when the tool is below Z -30 beside it. The contact is -30 minus Z.
- **The two rapid contacts of -9.3 inside** are moves 7692 and 7703. They go down to Z -31.000 at (16.5, 13.0) and (53.5, 17.0), beside the uncut block. The nut goes 1.0 mm into it. The cutter touches nothing. They are the entries of two visits of `complete_level`.
- **Open point: those visits prepare a cut that does not come.** They are part of 4 visits (58 cells) whose piece the last level leaves. `places` reads the legal centres of the next level, not its plan. This is row 5h, and it also removes the two rapid contacts.
- `-9.3_inside` now goes down to Z -33.5; HEAD stops at Z -32.0. The block is 24 mm high.

### Check A: how the tool gets to the new slivers of -9.3 inside (not a stop point)

Bit radius 3 mm. "Distance" is from the axis to the sliver. Move numbers are those of my replay.

| Sliver | Rapid ends | Fed plunge, F300 | Distance at the plunge | The move that takes the sliver |
|---|---|---|---|---|
| (9.7, 31.2), 0.53 mm wide | Z +0.5 | 7509, to Z -27.063 | 5.9 mm | ramp 7510, F600, 25.48 mm high |
| (9.7, 17.4), 0.55 mm wide | Z +0.5 | 7521, to Z -17.569 | 11.4 mm | ramp 7522, F600, 18.29 mm high |
| (31.3, 9.7) | Z +0.5 | 7598, to Z -29.5 | 14.5 mm | level cuts 7601 and 7602, F1000, 20.17 mm in the block |

- Each rapid stops 0.5 mm above the block. No rapid goes through or against a sliver.
- In the five board programs, no rapid descent of the tree has wood in the circle of the cutter. None has a wall higher than 5 mm at less than 0.5 mm from the flutes. HEAD has 3 to 5 such rapids in three programs.
- One fed plunge (7676, at (17.00, 12.31)) goes through a sliver 0.16 mm wide. HEAD has the same kind of plunge (7485).

### Check B: load of the thin cuts

The limit is Depth/Pass plus 0.5 mm: 2.5 mm for the board jobs, 3.5 mm for the small jobs. Each pair is HEAD to tree. "Swept" is the wood over the limit that a move takes for each mm of travel: the section that the tool has at one time.

| Program | Full width x Depth/Pass, mm2 | Largest width x depth, mm2 | Swept, mm2 | Total area, mm2 | Places |
|---|---|---|---|---|---|
| -17.0 center | 12.0 | 1.20 to 0 | 0.84 to 0 | 0.3 to 0 | 2 to 0 |
| -17.0 inside | 12.0 | 20.90 to 14.46 | 21.12 to 14.08 | 5.4 to 4.5 | 5 to 6 |
| -9.3 center | 12.0 | 18.00 to 13.20 | 25.56 to 25.56 | 11.2 to 5.7 | 11 to 10 |
| **-9.3 inside** | 12.0 | **6.00 to 13.20** | 9.12 to 9.12 | 0.9 to 4.5 | 4 to 11 |
| 9.3 and 17.0 center | 12.0 | 34.24 to 2.48 | 41.10 to 0.38 | 41.2 to 0.2 | 8 to 1 |
| `small_no` | 18.0 | 18.93 to 4.72 | 19.12 to 3.90 | 55.5 to 11.8 | 3 to 16 |
| `small_yes` | 18.0 | 66.83 to 10.21 | 285.86 to 12.53 | 153.8 to 18.5 | 2 to 14 |
| back 4.125 | 74.2 | 114.11 to 14.91 | 92.26 to 31.80 | 1341.4 to 254.6 | 38 to 43 |
| back 3.4 | 61.2 | 26.25 to 14.55 | 24.65 to 23.90 | 315.9 to 204.9 | 26 to 32 |
| back 3.3 | 59.4 | 16.01 to 16.01 | 28.57 to 28.57 | 356.1 to 283.8 | 27 to 28 |
| back 3.2 | 57.6 | 16.40 to 16.40 | 13.74 to 13.74 | 278.4 to 236.2 | 22 to 24 |

- **The stop point** is `-9.3_inside` at (9.7, 17.4): 0.55 x 24.00 mm = 13.20 mm2, above 12.0. The next two are 11.73 mm2 at (9.7, 31.2) and 11.09 mm2 at (31.3, 9.7).
- The 24.00 mm is the deepest cell of the place, not one front. Ramp 7522 takes 18.29 mm there, about 10 mm2. The largest swept section is at (17.00, 12.31) and is the same in HEAD.
- `m4_adaptive3d_fresh` is not read.

**One more fact: steep descents in the visits.** For a bit that cuts at its centre, the line of a visit follows the floor with no slope limit. It can then go down one Depth/Pass in 0.25 mm of travel, which is almost a plunge. The largest section of all wood of `-9.3_inside` goes from 11.6 to 43.9 mm2 in such a move (1446). The depth stays at one Depth/Pass (2.00 mm).

| Program | Fed descents in wood steeper than 45 degrees | Their wood, mm3 |
|---|---|---|
| -9.3 inside | 0 to 2 | 0 to 85 |
| -9.3 center | 1 to 54 | 15 to 348 |
| 9.3 center | 1 to 32 | 6 to 294 |
| `small_yes` | 16 to 53 | 845 to 1348 |
| -17.0 center, -17.0 inside, `small_no`, the wanaka back jobs | 0 to 0 | 0 |

All the new ones run at the plunge feed, within 10 %. The faster ones (1, 1 and 2 moves) are in HEAD too. I matched the two moves of `-9.3_inside` to a run of `complete_level`; I did not match those of the other programs. A bit with a core has none: its slope limit is in `glide`.

### Check C: the warnings of -9.3 inside

The app still shows its holder and collet warnings, and two more.

| Diagnostic | HEAD | Tree |
|---|---|---|
| `project.holder_collision`, "Holder hits the stock" | 333 fed moves put the holder 'Collet nut' into the stock; worst 2.00 mm, move 7437, Z -32.000 | 392 fed moves; worst 3.50 mm, move 7721, Z -33.500 |
| `tool.reach_to_holder`, "Holder may reach the stock" | stickout 30 mm, cuts 32 mm below the top | stickout 30 mm, cuts 33.5 mm below the top |
| `tool.flute_overreach` | 3 moves, 6.50 mm | 10 moves, 6.50 mm |
| `geom.rough_left_stock` | shown | shown |
| `project.rapid_collision`, "Rapid move hits stock" | none | 2 rapid moves go through stock |
| `project.sim_outside_envelope` | none | 4 of 20074 samples; the worst is 20.06 mm deep, 0.20 mm wide (move 7601) |
| Verdict | 4 to act on | 6 to act on |

- The rapid warning is right. The app counts a body contact on a rapid as a struck rapid (`stock/collision.rs`). It is the nut, at the two moves of point 4.
- `9.3_center` and `17.0_center` lose their holder, left stock, flute and envelope warnings. `-9.3_center` loses its envelope warning. The back rough at 4.125 loses "Rapid move hits stock".

### Point G: the two small jobs

Stock 70 x 70 x 25 mm. "Stands" is the wood above the lowest cut of the three programs.

| Job | State | Time | Removed, mm3 | Stands, mm3 |
|---|---|---|---|---|
| `small_no` | HEAD | 501 s | 22391 | 20800 |
| `small_no` | before the ladder repair | 1440 s | 41628 | 1563 |
| `small_no` | now | 1053 s | 42311 | 880 |
| `small_yes` | HEAD | 434 s | 26021 | 16639 |
| `small_yes` | before the ladder repair | 923 s | 42578 | 81 |
| `small_yes` | now | 836 s | 42555 | 104 |

`small_no` has 69 visits (549 s, 26380 mm3). `small_yes` has 67 visits (393.5 s, 23035 mm3).

- The base leaves much of this wood standing. The added time is mostly useful cutting.
- The narrow visits are not: 19 visits narrower than 1.4 mm in `small_no` take 65.8 s for 164 mm3. 49 in `small_yes` take 134 s for 395 mm3.
- **Visits with no wood:** two in `small_yes` (level 22), one in `small_no`. A planner cell on the block edge has its outer half outside the stock. The planner keeps wood there that does not exist.
- I tried one repair: a cell on the block edge is not a place. It removed those visits, but `small_no` went to 1522 s, `small, core` left 9366 mm3 in place of 7435, `island` cut 16.5 mm deep in place of 13.5, and 9 board programs moved. I took it out.
- Tables: `N/v6/visits_small_no.txt`, `N/v6/visits_small_yes.txt`. The replay reads the 126 to 132 arc moves of these programs as lines.

## 4. Sentry `a_rough_takes_one_pass_per_layer` (point 7): green

`S5f` is a new stage name in the test, with a one-line doc. No Green or Narrow row became Wide. Changed Geodesic rows `[deepest, wide, stands]`:

| Case | Old | New | Cause |
|---|---|---|---|
| plateau, core | Wide(S3) [6.98, 3, 1425.5] | Narrow(S5f) [6.98, 0, 1411.3] | the pass cuts the wide places |
| plateau, centre cutting | Narrow(S3) [7.20, 0, 1054.9] | Narrow(S5f) [7.20, 0, 1054.9] | stage name only |
| bowl, core | Green [4.23, 0, 4885.5] | Green [4.23, 0, 4817.8] | more wood cut |
| small, core | Wide(S3) [4.50, 7, 27352.9] | Narrow(S5f) [**12.00**, 0, 7435.4] | wood cut; deeper sliver |
| small, centre cutting | Wide(S3) [13.50, 26, 23725.1] | Narrow(S5f) [**16.50**, 0, 7231.5] | wood cut; deeper sliver |
| sweep wall | Green [3.00, 0, 14977.5] | Green [3.00, 0, 14599.5] | more wood cut |
| island | Wide(S3) [19.50, 2, 2911.9] | Narrow(S5f) [13.50, 0, 2520.5] | the pass cuts the wide places |
| slot 6 mm | Wide(S3) [19.50, 65, 19154.6] | Narrow(S5f) [19.50, 0, 5937.4] | the pass cuts the wide places |
| boundary center | Narrow(S3) [9.00, 0, 1166.0] | Narrow(S5f) [6.00, 0, 1088.2] | more wood cut |
| boundary inside | Narrow(S3) [9.00, 0, 462.8] | Narrow(S5f) [9.00, 0, 459.3] | more wood cut |

- **The two deeper rows.** You accepted 8.28 mm for `small, core`; it is now 12.00 mm. The slivers are 0.1 to 0.5 mm wide. The lines of the earlier levels are at X 68.5, and a later chord is at X 68.0. `StripTops` does not count the cell on the disc edge, so the pass does not see the sliver. Both cases were Wide rows.
- **Point H: `sweep wall, wide stock` stays Wide(S3) [12.00, 14, 28739.6].** The wide place is the stock corner at (-33.8, 48.3), cut at Z 0. I traced it in the planner:
  1. At Z 6 the wood in the corner stands at Z 9. No chord shipped at the new centres, so the visit starts one pass below the stock top, at Z 9. It cuts nothing in the corner cells, and those cells get no second visit at that level.
  2. At Z 3 the same delay leaves the corner cells at Z 6.
  3. Z 0 has no `complete_level` places, because the next level has no legal centre there. The cut at Z 0 then takes 6 mm (limit 3.5 mm).
  - The cause is the rule that only the same point counts. It is safe, but it can delay a corner by one level. The deepest cut of the row, 12 mm, is at another place, (9.3, 40.3), beside the wall. Contour Parallel has the same one. I did not trace it.

## 5. Injections

| Injection | Result |
|---|---|
| i1 guard of the loop off | green: `climbs` and the climb-only rule already prevent the case. The guard is a second defence |
| i2 `climbs` out of `straight` | red: `a_run_goes_round…` leaves a cell; no hang |
| i3 i2 and the guard off | red on the bound of runs: the same run comes twice |
| i4 climb-only rule off | red: both ridge tests, and the `bowl, core` row (4885.5 against 4817.8 mm3). The plateau does not change |
| i5 i4 and the guard off | red on the bound of runs |
| i6 `climbs` out of `start_on_wood` | red: the line crosses the ridge |
| i7 a near point in place of the same point | red: `a_shipped_chord…`; `small, core` 13.49 mm deep |
| i8 no second centre | red: `a_run_of_one_centre_has_a_line_to_ship` |
| i9 second centre = the nearest | red: the same test |
| brief 5: no cut | red: the table is that of HEAD |
| brief: hold off, cut none | red on the standing wood |
| brief 3: run reversed | plateau green; `small, core` red |

- **Point 0.** Your analysis is the cause of the hang: i3 and i5 repeat the same run without an end.
- **Point 8.** The climb-only rule is necessary, and i4 is its red proof. The proof is on standing wood, not on core-in-wood depth: the core clamp keeps the core out of the wood in each case that I found.
- The i7 tolerance is 0.5 mm, one cell of the 6 mm tool.
- I ran the three "brief" injections on an earlier form of this stage, before `ShippedLines` and `beside`. I did not run them again.

**Refused-entry bowl:** the pass cuts 68 mm3. The 448 mm2 of left stock stays.
**Band of cause 4:** the pass cuts it in layers of 1.5 mm at the point that I read, apart from the slivers.

## 6. Tests on the final tree

- Core `--lib`: 3083 passed, 8 failed, 16 ignored. The 8 are the known reds. The parity numbers are those of the base.
- Integration files: the 14 known reds and no other.
- mcp: 43 passed. cli: all passed. viz `--lib`: 778 passed, 3 ignored.
- clippy with the three features: clean. `cargo fmt --all -- --check`: clean.

**Point 9: `every_op_keeps_its_toolpath`, not blessed.** 173 changes against 164 on the base. The 9 new ones are all in `adaptive3d/ramp_geodesic`. The cause of each is the visits of `complete_level`: with the pass off the numbers are those of HEAD.

| Field | Golden | Tree |
|---|---|---|
| arc_count | 15 | 16 |
| bbox_min Y | -15.0 | -15.5292 |
| gcode_hash | da5e97cafb01b544 | afec003573f99eb0 |
| linear_count | 1068 | 1106 |
| move_count | 1092 | 1131 |
| moves_hash | bc3249851d791445 | 2ad4920558eadcbf |
| rapid_length_mm | 114.908 | 98.238 |
| span_count | 94 | 105 |
| spans_hash | 4909718fa88dee3f | a3f8de90abf42604 |

A tenth line was red before and has a new value: cutting_length_mm 2293.782 (golden), 2294.528 (HEAD), 2423.152 (tree).

## 7. Decisions

Made by the lead:

1. The 14 visits of -17.0 inside stay. There is no filter and no constant. The way down beside the wall stays a feed.
2. The contacts of the nut in -9.3 inside are accepted: the job goes deeper than its stick-out. Check C holds.
3. The visits that prepare a cut that does not come are an open point (row 5h).
4. The deeper slivers of `small, core` and `small, centre cutting` are accepted as `S5f` (row 5f).
5. The two changes go in one commit. The two other entry arms are row 3n.
6. The visits with no wood are row 5i. `sweep wall, wide stock` is row 5j.

Open, for the lead:

1. **The stop point of check B** in `-9.3_inside`. I recommend to accept it as row 5f: the swept section does not go up. The way in that starts beside a sliver is a part of that row.
2. **The steep descents** for a bit that cuts at its centre. A slope limit in `glide` for this bit also removes them, but it moves programs and costs time. I did not measure it.
