# Repair 5, stages S0 and S1: a 3D Rough takes no layer deeper than one pass

Status on 2026-12-24: S0 is accepted (commit `8b5b613c1`). The lead asked for red cases on remaining stock; they are made and wait for review. Order of the lead: S2 alone on HEAD, then S1 + P1 + P2 + S3 as one landing. S1, P1 (the exact entry read) and S2 were in the tree together and are measured below. They are out of the tree now: the six source files are equal to HEAD `97f8d43ed`.
Base: commit `afaf2d163`.

## S0: what I built

- `crates/rs_cam_core/tests/common/deepest_layer.rs`: a grid of points, the replay of the emitted moves of a flat tool, the reachable floor and the wood that stands.
- `crates/rs_cam_core/tests/a_rough_takes_one_pass_per_layer.rs`: 14 cases, each with the two strategies, and the table `EXPECTED` (28 rows).
- `crates/rs_cam_core/tests/common/mod.rs`: the `mod` line and one row of the doc table.

The limit is Depth/Pass plus 0.5 mm, plus the cut tolerance. A row has one of three states:

- `Green`: no layer is over the limit.
- `Narrow(stage)`: a layer is over the limit, and it is never wider than a third of the tool.
- `Wide(stage)`: a layer over the limit is wider than a third of the tool.

A row also holds an upper bound for the deepest layer, the wide path length and the standing wood.

## Results on the base commit

Deepest layer (mm) / path with a wide cut (mm) / standing wood (mm3).

| Case (limit, mm) | Geodesic Adaptive | Contour Parallel |
|---|---|---|
| plateau, core (4.5) | Wide S3: 6.98 / 3 / 1426 | Narrow S5: 6.90 / 0 / 1434 |
| plateau, centre cutting (4.5) | Narrow S3: 7.20 / 0 / 1055 | Narrow S5: 7.20 / 0 / 1084 |
| bowl, core (4.5) | Green: 4.23 / 0 / 4885 | Narrow S5: 8.00 / 0 / 2605 |
| small, core (3.5) | Wide S3: 4.50 / 7 / 27353 | Wide S5: 4.50 / 7 / 26602 |
| small, centre cutting (3.5) | Wide S3: 13.50 / 26 / 23725 | Narrow S5: 13.50 / 0 / 3924 |
| sweep wall, P43 (3.5) | Green: 3.00 / 0 / 14977 | Green: 3.00 / 0 / 9949 |
| sweep wall, wide stock (3.5) | Wide S3: 12.00 / 14 / 28740 | Wide S5: 12.00 / 16 / 20455 |
| slot, remaining stock, P44 (3.5) | Green: 3.00 / 0 / 722 | Green: 3.00 / 0 / 612 |
| island (3.5) | Wide S3: 19.50 / 2 / 2912 | Narrow S5: 13.06 / 0 / 973 |
| slot 6 mm (3.5) | Wide S3: 19.50 / 65 / 19155 | Narrow S5: 19.50 / 0 / 3514 |
| boundary outside (3.5) | Wide S2: 11.50 / 128 / 3032 | Wide S2: 11.50 / 128 / 3044 |
| boundary center (3.5) | Narrow S3: 9.00 / 0 / 1166 | Narrow S5: 4.50 / 0 / 1234 |
| boundary inside (3.5) | Narrow S3: 9.00 / 0 / 463 | Narrow S5: 4.50 / 0 / 1096 |
| rib, remaining stock, P41 (3.5) | Green: 3.00 / 0 / 6 | Green: 3.00 / 0 / 0 |

The stage of a row is my reading of section 3 of the design. No stage is proven yet.

## Injections

| Injection | Result |
|---|---|
| Table: a green row to `Wide`, a red row to `Green`, one lower depth bound, one lower wood bound | red, exactly these 4 rows |
| Measure: a point near the disc edge keeps half of its wood (a blend) | red, 27 rows. The green P43 row reads 5.62 mm |
| Standing wood reads 0 | red, each of the 21 rows that are over the limit |

The test itself also gives each row the two other states, and asserts that both fail. For each row over the limit it holds the tool off the deep layers. The depth is then in the limit, and the standing wood must fail.
Injections 1 to 5 of the design need the code of S1 to S5. I did not run them.

## Test results

- Sentry: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 25.22s`. Three runs give identical lines.
- Clippy for this one test with `-D warnings`: clean.
- `--lib` base, with the parity, p43 and p44 filter: `FAILED. 0 passed; 6 failed; 2 ignored`. These are red before S1.

## Where the result differs from the design

1. **P43 is not a deep cut.** The lib test `a_fresh_level_cuts_the_band_of_a_sweep_region_p43` reads 8.98 mm. On the same path no point loses more than 3.00 mm, with a point distance down to 0.02 mm. The simulation agrees: the largest `axial_layer_mm` (one cell) is 3.00 mm over 73937 samples. The 8.98 mm is `axial_engagement_mm`, which takes its top and its low from different cells. 16 samples read more than 3.05 mm. The two that I traced are on steep descents from Z 12 to Z 3. I did not find which cells give the 8.98 mm.
2. The refused bowl entry with Geodesic Adaptive makes no deep cut. It leaves wood. `small, core` is the red case for a refused place.
3. The controls are green only for the wide cut. Each has thin strips over the limit.
4. On remaining stock each Geodesic Adaptive case that I ran is green in depth. Only `island, remaining` with Contour Parallel is red (S5). So S4 turns no row; its proof is the standing wood.
5. The standing wood is only an upper bound. The test does not accept more wood because it is in `left_stock`. This is stricter than the design.

## Limits of the cases

- `small, centre cutting` with Geodesic Adaptive depends on a tie of the drop cutter on the diagonal of a wall triangle. With the other diagonal it read 3.34 mm. `slot 6 mm` shows the same cause.
- `island` is smaller than in `findings_D.md`, to keep the test below 60 s.
- `sweep wall, wide stock` is a new case that I found.

## Not run

- viz `--lib`, the workspace clippy and the other core tests: S0 changes only test files.
- The exact P44 lib path on the points. The session form of the case reads 3.00 mm; the lib test reads 3.52 mm.
- The 12.544 mm of `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` on the points.

## Addition to S0: remaining stock (not committed)

The lead asked for the fresh-stock red cases as `FromRemainingStock` with no removal. The table has 30 rows now.

| Case and strategy | Deepest / wide mm / standing mm3 | State |
|---|---|---|
| `island, remaining`, Contour Parallel | 5.00 / 0 / 2046 (39 mm over the limit, widest 1.00 mm) | Narrow, S5 |
| `slot 6 mm, remaining`, Geodesic Adaptive | 3.00 / 0 / 9755 | Green |

The Geodesic Adaptive rows are green because the one-pass hold keeps the tool off and leaves the wood.

Rows that I measured and did not keep:

- `plateau, core, remaining`: both strategies green (4.00 / 2783 mm3 and 4.45 / 1359 mm3). The pair takes 153 s.
- `small, remaining` and `island, remaining` with Geodesic Adaptive: green (3.00 / 9600 mm3 and 3.00 / 4140 mm3). They take 45 s and 65 s.
- `slot 6 mm, remaining` and `small, remaining` with Contour Parallel: 6.00 mm deep on 1 to 4 mm of path, 0.09 mm wide at the stock corner, less than 0.05 mm3 of wood. These are edge slivers and prove nothing.

Two runs: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 35.38s` and `36.27s`, with identical lines. Clippy for this test with `-D warnings` is clean.

## S1: the design has no effect alone

I added `begin_toolpath` and `end_toolpath` in `path.rs` as section 2.2 of the design says. The `PARITY:` lines and the depth lines of the six lib tests are identical to the base: `FAILED. 0 passed; 6 failed; 2 ignored`.

Cause: `TriDexelStock::stamp_tool_at` (`dexel_stock/mod.rs:270`) and `stamp_linear_segment` (`:289`) call `end_toolpath()` before they stamp. The four planner stamp sites use them (`adaptive3d/clearing.rs:608`, `:621`, `:913`, `:999`). The first planner stamp drops the record.

Proposal, not made: two `pub(crate)` functions in `dexel_stock/mod.rs` that keep the open record, and the four sites call them. The public functions and `stamping.rs` keep their behaviour. S1 does not own these two files, so the lead decides.

`dressup/mod.rs:462` and `dressup/feedopt.rs:386` also stamp a toolpath through the public function. I did not measure an effect.

### Base numbers for S1

| Test | Base |
|---|---|
| `planner_sim_dexel_parity_*` (4) | red |
| `a_fresh_level_cuts_the_band_of_a_sweep_region_p43` | red, 8.98 mm (limit 3.5) |
| `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44` | red, 3.52 mm (limit 3.5) |
| `--lib _p39` to `_p46` | 27 passed, 2 failed (p43, p44) |
| `a_geodesic_arc_end_reads_the_stock_p22f2` | red, move 1122, 11.25 mm wide at 7.5 mm deep |
| `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` (run with `--ignored`) | red, 12.544 mm (limit 3.5) |
| `a_shank_wider_than_the_cutter_meets_standing_wood` | red, moves 24 and 25, 6.5 mm over the tip, flute 6.0 mm |
| `a_rest_entry_does_not_peck_through_cleared_air` | red, 2 strokes (pin 1) |
| `a_rest_adaptive_skips_the_cleared_levels_and_cuts_only_where_material_stands` | red, 14.44 mm (limit 4) |
| `adaptive3d_planner_never_ahead_of_emitted_path` | 2 passed |
| `adaptive3d_plan_matches_merged_path_g_plansimgap` | 2 passed |
| `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut` | 8 passed |

## S1 with the record in effect: built, STOPPED on stop rule 5 (not committed)

The parity gate is green, but the deepest cut of some cases goes up, and the board programs become slower in air. The code is in the tree as made.

### Code

- `adaptive3d/path.rs`: `begin_toolpath` after the clears, `end_toolpath` before the result.
- `dexel_stock/mod.rs`: `pub(crate) stamp_point_in_toolpath` and `stamp_segment_in_toolpath`. The public `stamp_tool_at` and `stamp_linear_segment` call `end_toolpath()` and then these.
- `adaptive3d/clearing.rs`: the four planner sites (`:608`, `:619`, `:911`, `:997`) call the new functions.
- Unit test `a_cut_edge_in_pieces_keeps_its_top_with_an_open_record`: mean top 7.0 with the record, below 5.0 without it.

### Injections

| Injection | Result |
|---|---|
| no `begin_toolpath` | 4 parity tests red |
| public stamp at `:619` | 4 parity tests red |
| public stamp at `:997` (`RapidWithFloor`) | 4 parity tests red |
| public stamp at `:911` (`Rapid`) | **stays green: no parity test covers this site** |
| public stamp at `:608` (point) | not run |

### Tests

| Test | Base | S1 |
|---|---|---|
| `planner_sim_dexel_parity_*` (4) | red | green |
| P43 band (lib) | red, 8.98 mm; one cell 3.00 mm | red, 8.98 mm; one cell **4.50 mm** |
| `a_fresh_level_cuts_to_the_wall_line_that_no_plan_passes_p43` | green, 3.00 mm | **red, 4.16 mm**; one cell 3.00 mm |
| P44 (lib) | red, 3.52 mm; one cell 3.00 mm | red, 3.72 mm; one cell 3.09 mm |
| `--lib _p39` to `_p46` | 27 passed, 2 failed | 26 passed, 3 failed |
| P22F2, p22_0c, d55, restlevels | red | red, same depths and counts (P22F2: move 1142, was 1122) |
| wanaka chipload gate (`--ignored`) | red, 12.544 mm | red, 12.544 mm |
| planner_never_ahead / plansimgap / k5_centrecut | 2 / 2 / 8 passed | 2 / 2 / 8 passed |

### Rows of the sentry that move (base to S1)

| Case, strategy | Deepest mm | Standing wood mm3 |
|---|---|---|
| `sweep wall`, Geodesic | 3.00 to **5.62 UP**, 8.00 mm wide | 14977.5 to 14865.3 |
| `island`, Geodesic | 19.50 to 16.50 down | 2912 to 3348.7 |
| `bowl, core`, Geodesic | 4.23 to 4.18 down | 4885 to 4894.7 |
| `slot 6 mm, remaining`, Geodesic | 3.00, same | 9755 to **20495.9** (the number for S4) |
| `island, remaining`, Contour Parallel | 5.00, same | 2046 to 2322.7 |
| `slot, remaining`, Geodesic / Contour Parallel | same | 722 to 726.3 / 612 to 614.2 |
| `plateau, core` / `small, core`, Geodesic | same | 1426 to 1443.1 / 27353 to 27374.6 |

Cause of the `sweep wall` rise: levels Z 9 and Z 6 leave full-height wood beside the wall corner. The base planner does not see it, and the wood stands at the end. With the record, level 3 sees it and cuts it in one step. The EXPECTED table still holds the base numbers, so the sentry is red with S1.

### Short copy of the back rough (`d4125` and the same job at other Depth/Pass)

The seconds are the session clock of toolpath 1. The depths are on the points.

| Depth/Pass | Seconds | Deepest mm | Wide path mm | Path over 4.7 mm |
|---|---|---|---|---|
| 4.125 | 1795.5 to 1754.9 | 7.50, same | 47 to 31 | 717 to 440 mm |
| 3.4 | 1920.4 to 1916.7 | 4.60 to **5.47 UP** | 0 | 0 to 3 mm |
| 3.3 | 1927.6 to 1935.7 | 5.62 to 5.70 up | 0 | 9 to 13 mm |
| 3.2 | 2116.7 to 2122.6 | 5.03 to 5.52 up | 0 | 7 to 10 mm |

Rapid through stock: none at 4.125 and 3.4; one at 3.3 and one at 3.2, on the base and with S1. Peak memory is 0.2 to 0.7 % lower and the wall time of the CLI is 0.2 to 1.0 % higher. I did not extract the planner time alone.

### Seconds against the volume that they cut

Correction: the first issue of this report had other volumes for the short copies (-107, -500, -592, -266). My script replayed the 18 mm tool as a 6 mm tool. The numbers here come from the corrected script. The board and rivmap100 numbers do not change.

Clock: `nc-time` of the whole program. Volume: a replay of the whole program on a 0.25 mm grid, clamped at the stock bottom. The deepest value of this replay also counts edge slivers, so do not compare it with the tables above.

| Program | Seconds | Volume change mm3 |
|---|---|---|
| rivmap100 | 1955 to 1959 | +4.6 |
| short copy 4.125 / 3.4 | 2333 to 2283 / 2458 to 2455 | **+167 / -452** |
| short copy 3.3 / 3.2 | 2468 to 2476 / 2675 to 2682 | **-514 / -272** |
| board `m4_adaptive3d_fresh` | 6967 to **8601 (+23 %)** | **-581** |
| board `clip_4adaptive3d_*`, 16 programs | **+17 to +36 %** | **-9 to -581** |
| board `m4_adaptive3d_from_` | 2369 to 2328 | +32 |

Board: 176 jobs, 145 equal, 18 moved (all 3D Rough), 13 with no base output to compare. The speed gate (21 jobs) moves only `adaptive3d.nc` (474 s, same) and rivmap100.

The board seconds are time in air. In `clip_4adaptive3d_helix_9.3_center` the ramps grow from 23485 to 41497 mm. The part in air grows from 20561 to 38740 mm. The plunges lose 950 mm, and 950 mm at the 3 degree ramp angle is 18150 mm. So the entries ramp through height that the base plunged. The section "Answers on the speed condition" gives the cause.

New warning: `project.rapid_collision` (Rapid move hits stock) is new in 11 of the 18 moved board programs. `clip_4adaptive3d_helix_-17.0_center` counts 4. In 9 of the 11 the contact is real: the collet nut touches wood. The section "Trace of the two causes" gives each place.

The board programs of this group cut to Z -31.5 to -34.5 in stock 24 mm thick. That is a property of these generated jobs, and the base does the same.

### Not run for S1

viz `--lib`, the workspace clippy, the injection at `:608`, the planner time alone, and the points on rivmap100 (the grid replay gives 8.00 mm before and after, limit 8.5).

## Answers on the speed condition (S1 is not accepted in this form)

The tree holds the S1 code of the section above, with no change. The probe and the trial were temporary edits of `dexel_stock/mod.rs` and `clearing.rs`. I restored both files and compared them with the S1 copies: they are equal.

**The result: S1 does not hold the time alone, and the trial does not hold it on each job.**

### 1. Where the added time goes

The time goes into the descents of the entries, mostly in air. The level cuts and their length stay the same (`-17.0_center`: 7649 to 7549 mm). The gain grows with the depth of the level.

| Part | Example | Base to S1 |
|---|---|---|
| Longer ramps at the same entries | `helix_9.3_center`, ramp length in air | 20561 to 38740 mm |
| Added entries | `helix_-17.0_center`, count of descents | 80 to 92 |

A named added pass: the entry at (18.85, 32.20) in `helix_-17.0_center`, on each level from about Z -10 down. At level Z -16 it plunges 7.9 mm, ramps 165 mm and cuts 7.88 mm3. It cuts 0.00 mm3 at the level itself. The base cuts this row in one pass from (52.13, 32.20) to (18.9, 32.20).

### 2. The guess of the lead: partly right

- **The larger part is not a second cut. It is a ramp that starts too high.** The entry ramp reads its start with `max_top_z_in_disc`, and this read is the area mean of the 16 samples of a cell. A cell at the wall holds cut samples and full-height samples, so its mean stays near half of the depth. A probe on `helix_-17.0_center` shows it. The table gives the mean height of the read above the entry Z, over 5 or 6 entries for each level:

| Level (stock frame, top 24) | Area mean (S1) | Highest sample under the tool |
|---|---|---|
| 20 | 2.10 | 2.00 |
| 10 | 4.00 | 2.00 |
| 0 | 4.58 | 2.00 |
| -6 | 5.46 | 2.00 |

- The smaller part is a second cut, as the lead says. The added entries cut thin wood again. I take the cause (`cell_has_material` reads the same mean) from the code. I did not probe it.

### 3. The proposal, with its trial

The entry reads the highest record sample that the tool covers, over the exact swept footprint of the leg. This needs no new constant. The exact footprint is necessary: `entry_ramp.rs::contact_top` grows its disc from 3.0000 to 3.0026 mm, and then it finds the uncut wall. With the grown disc the trial is slower than S1 on two programs (`-17.0_center`: 1815 s against 1561 s).

The trial removes the growth with a shrink of 0.003 mm. That number is for the trial only.

| Program | Base s | S1 s | Trial s | Volume, trial against base mm3 |
|---|---|---|---|---|
| `helix_-17.0_center` | 1147 | 1561 | 1244 | -369 |
| `helix_-17.0_inside` | 1058 | 1352 | 1017 | -66 |
| `helix_-9.3_center` | 3591 | 4799 | 4250 | -9 |
| `helix_-9.3_inside` | 2406 | 2806 | 2404 | -207 |
| `helix_9.3_center` | 5969 | 7603 | 6401 | -494 |
| `m4_adaptive3d_fresh` | 6967 | 8601 | 7398 | -494 |
| `m4_adaptive3d_from_` | 2369 | 2328 | 2325 | +158 |
| rivmap100 | 1955 | 1959 | 1969 | +7 |
| short copy 4.125 | 2333 | 2283 | 2283 | +167 |
| short copy 3.4 / 3.3 / 3.2 | 2458 / 2468 / 2675 | 2455 / 2476 / 2682 | 2455 / 2476 / 2681 | -451 / -513 / -272 |

The seconds of all descents, split at the stock bottom (Z -24):

| Program | In the stock: base, S1, trial | Under the stock: base, S1, trial |
|---|---|---|
| `helix_-17.0_center` | 384, 604, 428 | 141, 316, 178 |
| `helix_-9.3_center` | 887, 1197, 867 | 1051, 1920, 1706 |
| `helix_9.3_center` | 1398, 2285, 1411 | 1720, 2443, 2115 |

So the trial is near the base inside the stock. The rest of the added time is mostly at levels under the stock bottom, which only these generated jobs have. In `helix_-17.0_center`, 8 added entries in the stock remain (44 s).

By the design text, S2 (the boundary) and S3 (`complete_level`) do not change the read of the ramp start. So the ramp read belongs with S1. The added entries are a matter for S2 or S3. I did not measure that.

The code needs two files that are not mine: `adaptive3d/entry_ramp.rs` and an accessor for the record samples in `stock/dexel.rs`.

Risk: a wall strip narrower than one sample (1/4 cell) can stand under the tool edge and the read does not see it. The entry then plunges beside it. The trial has no test for this.

### 4. The wood that stays is real

The maps compare the stock after the last level, on a 0.125 mm grid. No later level cuts this wood.

| Program | Wood that stays | Area | Highest piece | Wood that S1 cuts deeper |
|---|---|---|---|---|
| `helix_-17.0_center` | 454 mm3 | 29 mm2 | 22.0 mm | 9.5 mm3 |
| `helix_9.3_center` | 586 mm3 | 27.5 mm2 | 24.0 mm | 2.4 mm3 |
| short copy 4.125 | 840 mm3 | 624 mm2 | 5.15 mm | 1007 mm3 on 377 mm2, max 4.98 mm |
| short copy 3.4 | 470 mm3 | 1170 mm2 | 1.50 mm | 18 mm3 |
| short copy 3.3 | 589 mm3 | 1145 mm2 | 1.72 mm | 75 mm3 |
| short copy 3.2 | 276 mm3 | 674 mm2 | 1.94 mm | 3 mm3 |

The short copy rows are on a 0.25 mm grid. They replace the first issue, for the same tool error.

**In the two board jobs these are full-depth posts at the ends of rows.** Example: (52.0, 35.1) in `helix_-17.0_center`. The base cuts it at each level, because its entry stands at x 52.13. The S1 entry stands at x 51.39 and later at 50.65, so S1 cuts this point no deeper than Z -14. I did not trace why the entry moves.

These board jobs have one operation, so no finish follows. In the full back job, a 6 mm rest and the cavity, lake and channel operations follow the Rough. They are off in the short copy, so I can not say that they meet this wood, or at which depth.

### 5. The `sec` column

It is the whole program: all toolpaths and tool changes in the `.nc` file. The clock is `nc-time` of the base CLI, at the feeds that the program holds, with the built-in machine `shapeoko_xxl_ricky_tuned`. The board programs and rivmap100 have the feed cap from the simulation ("no feed raised"). The feed optimisation sets only the Face feeds of rivmap100. The short copies run with `--feed-modulation off`. The table "Short copy of the back rough" uses a different clock: the session clock of toolpath 1.

### The rapid warning

The first issue said that my replay finds no wood in the S1 rapids. That is wrong. The replay modelled only the cutter. The section "Trace of the two causes" replaces it.

### Not done

No test ran on the trial. The trial ran on 7 of the 18 moved board programs, rivmap100 and the 4 short copies.

## Trace of the two causes

The tree holds S1 with no probe code. The diff of the four files is equal to `s1.patch` (`cmp`, sha256 `7f1943c22fb0f14188f611e797c064b3d06289bfcf9c36afb6a2ad5f75651830`).

**Result: S1 does not land now. In 9 programs a new rapid puts the collet nut into real wood. The air ramps come from one read that takes the mean of a cell.**

### (a) The air ramps

Program `clip_4adaptive3d_helix_-17.0_center`, stock frame (top 24), planner cells 0.5 mm, tool radius 3.000 mm.

| | S1 | Base, same level |
|---|---|---|
| Entry | (21.75, 17.37, -7.50) | (17.30, 17.37, -7.50) |
| Top that the entry reads | **1.875** | -5.33 |
| Highest true wood under the disc and the full ramp | **-6.00** | -6.00 |
| Too high | **7.88 mm** | 0.67 mm |
| Cell that gives the read | r29 c42, centre (21.000, 14.500), 2.972 mm from the axis | centre (34.0, 14.5) |

- Levels in the S1 cell: 24 (4 samples), -4 (3 samples), -6 (9 samples). The mean is 1.875.
- The true wood of this cell is the same: a strip 0.10 mm wide of the uncut wall, in a cell 0.5 mm wide. The strip stands outside the tool.
- So the record of S1 is right, and the read is wrong. It takes the mean of the full cell, with wood that the tool does not touch.
- The base cell is wrong: 0.2 of its area stands at 24, so the true mean is 0.0. The base lost the strip through repeated stamps. That error made the base ramps short.
- 13 entries of each program, read less true top: base mean 0.30 mm (max 0.67), S1 mean 2.59 mm (max 7.88). No read is under the true top.

The reads: `adaptive3d/clearing.rs:1129` (`contact_z`) and `adaptive3d/entry_ramp.rs:234` (`contact_top`). Both call `max_top_z_in_disc` (`dexel_stock/mod.rs:486`), which gives the cell mean. `clearing.rs:1157-1163` takes the higher of the two.

### (b) `Rapid move hits stock`

The warning has two sources: the cutter (`RapidClearanceCheck::strikes`, `stock/collision.rs:804`) and the shank, holder and nut (`stock/contact.rs`). An exact replay on a 0.05 mm grid with the nut (diameter 20 mm, stick-out 30 mm, from the job file) covers all 18 program pairs.

| Program | Warnings, base to S1 | Rapid into real wood, base to S1 |
|---|---|---|
| `helix` and `ramp`, `9.3_center`, `9.3_inside`, `17.0_center`, `17.0_inside` (8) | 0 to 1 each | **0 to 1 each: nut** |
| `m4_adaptive3d_fresh` | 0 to 1 | **0 to 1: nut** |
| `helix` and `ramp`, `-17.0_center` (2) | 0 to 4 each | 0 to 0: false warning |
| `helix` and `ramp`, `-17.0_inside` (2) | 1 to 1 | 0 to 0: false warning |
| `helix` and `ramp`, `-9.3_center` (2) | 12 to 7 | **12 to 7: nut** |
| `helix` and `ramp`, `-9.3_inside`, `m4_adaptive3d_from_` (3) | 0 to 0 | 0 to 0 |

The first three rows are the 11 programs where the warning is new.

- **Real, new, 9 programs.** The rapid at (16.412, 8.713) goes down from program Z 5.5 to -31.0 (move 16327; 17304 in `m4_adaptive3d_fresh`). The nut bottom is 1.00 mm under the wood top at (6.93, 5.58). The wood is 0.21 mm inside the nut rim, on 0.06 mm2. The cutter is clear.
- **Real, in the base already.** `-9.3_center`: 12 rapids, up to 3.50 mm deep on 80 to 135 mm2. S1 has 7.
- **False.** `-17.0_center`, moves 3942, 4270, 4598, 4908 at (49.909, 32.200). The wall starts 3.010 mm from the axis of the 3.000 mm tool. The cells (49.200, 35.200) and (49.400, 35.200) hold this wall in half of their samples, and the check reads their highest sample. `-17.0_inside` is the same class: (21.760, 20.260) with S1, (21.260, 20.260) in the base.
- **Short copy 3.3 and 3.2: false, on the base and with S1.** The rapid goes to program (509.423, 305.521), Z 12.05 (3.2: 12.45). A 0.02 mm replay gives the highest wood under the 9 mm tool radius as 11.55 (3.2: 11.95), 0.50 mm under the tip. Higher wood (13.16, 3.2: 13.50) starts outside 9.00 mm. The striking cells are at stock (455.2, 282.4) and (455.2, 282.6). The nut bottom is 12.30 mm above the stock top.

The nut also meets wood in feed moves, in the base and with S1. For example, 1076 and 1122 program lines in `helix_9.3_center`, up to 4.50 mm. These jobs cut 34.5 mm deep with a 30 mm stick-out. The planner reads only the wood under the cutter (`clearing.rs:1104-1167`), so it does not know the nut.

### The standing wood of `slot 6 mm, remaining`

The base cuts this wood in **legal passes of 3.00 mm** (last pass 0.50 mm). S1 leaves it because of a false hold. It is not hidden deep cutting.

- The wood is not in the slot. It is a ring at the stock edge, with the tool centre at X -4.76 and the same on each side. `strip_pass` cuts it (`level_contour.rs:1591`, one-pass test at `:2055`).
- S1 cuts the ring at Z 22, 19, 16 and 13, then stops. The base goes on to 0.5.
- `one_pass.rs::deep_cell` (`:391`) calculates `covered part x (cell mean - cutter)`. The limit is 3.50 mm.

| Rim cell (-1.8, 29.8), before the pass at Z 10 | Base | S1 |
|---|---|---|
| Cell mean | 13.961 | 14.875 |
| Result of the rule (covered part 0.750) | 2.97 (the full cells give 3.00) | **3.656, held** |
| True removal under the tool | 3.00 | 3.00 |

The uncut quarter of the cell stands at 20.5, outside the tool. This is the same fault as (a): the read takes wood that the tool does not touch.

### Proposal (no code)

| Change | Files | Lands |
|---|---|---|
| P1. One read: the highest record sample inside the exact swept footprint. The entry reads use it in place of the cell mean. No new constant | accessor in `stock/dexel.rs` and `dexel_stock/mod.rs`; `clearing.rs`, `entry_ramp.rs` | with S1 |
| P2. `deep_cell` uses the same samples: the highest covered sample less the cutter | `one_pass.rs` | with S1, after P1 |
| P3. The rapid of an entry stops above the height where the nut or the shank reaches wood. The feed does the rest | `clearing.rs::plan_entry`; the holder shape must come in from `compute/execute/rough_3d.rs` | own stage, before S1: the base has the fault |
| P4. The high channel of the cutter check reads samples inside the footprint | `stock/collision.rs`, `dexel_stock/mod.rs` | own stage, last. It removes only a false warning |

- P1 gives most of the time back, not all of it: `helix_9.3_center` 5969, 7603, 6401 s and `helix_-9.3_center` 3591, 4799, 4250 s (base, S1, trial). The rest is mostly under the stock bottom.
- P2 can hold more than today where only one sample of a cell is high. I did not measure that.
- P3 moves a contact from rapid to feed. It does not remove the contact. The holder warning stays, and it is right: the job needs a longer stick-out or less depth. The new rapid of the 9 programs needs only about 1 mm more feed travel.
- P1 needs a test for a wall strip that is narrower than one sample.

**Can S2 land before S1? Yes, by the design.** S2 changes which cells the planner keeps at the boundary and the region that it cuts. It does not read the replay record. Two conditions:

1. S2 and S1 both edit `path.rs`. So `s1.patch` needs a new fit after S2.
2. I did not measure S2 without S1. The base planner still loses thin strips at edges, so an `outside` case of the sentry can stay deeper than one pass. That gate decides it.

Recommended order: P3, S2, then S1 with P1, P2 and S3 as one landing. P4 is free.

### What stays red

- `a_fresh_level_cuts_to_the_wall_line_that_no_plan_passes_p43` stays red with S1 (4.16 mm). The expected value does not change.
- The sentry table does not change. `sweep wall` at 5.62 mm is a real deeper cut. The stage that lands with S1 must bring it to 3.00 mm.

### Limits of this trace

- I matched 13 of the entries of one program for (a), not each entry of each program.
- I did not trace why the S1 entry moves from x 52.13 to 51.39 and leaves the posts at the row ends.
- `target/release/rs_cam_cli` has no probe code, but it is a build of the tree with S1, step 2 and S2, not of HEAD. Build it again before any use.

## Step 2 (exact entry read) and S2: built, NOT ready to land (not committed)

This section replaces older numbers where the two differ. Patches: `s1.patch`, `s1_entry.patch`, `s1_s2.patch` in the work folder `cut/onepass5`. "Entry" is S1 plus step 2.

### Result

- **The landing condition is not reached.** Three groups of programs have more contacts of the nut than the base.
- **S2 does not reach its gate.** The two `outside` cases stay red.
- **S2 changes only containment `inside` in the measured programs.** The other programs have the same moves as step 2.
- **S2 has a fault with Contour Parallel and containment `center`:** 1124 s to 4217 s on one extra job.
- The posts stay, some added entries stay, and `sweep wall` stays at 5.62 mm. So S3 must own them.

### Replays without the nut

These earlier results had only the cutter: `exact.py`, the `near*.py` scripts, `loc9.py`, `loc11.py`, `entr.py`, each volume replay, and the first statement "no rapid enters wood". That statement was wrong. `safe.py` has the cutter, the flute top, the shank and the nut, on rapids and fed moves.

### Contacts (base, S1, entry, S2)

Cutter on rapids: 0 everywhere. Shank: 0 everywhere. The short copies, rivmap100 and `m4_adaptive3d_from_` have 0 in each column.

| Program | Nut, rapid | Nut, fed | Wood over the flute top, fed |
|---|---|---|---|
| `9.3_*`, `17.0_*`, `m4_adaptive3d_fresh` | **0, 1, 1, 1** | **1039, 1087, 1105, 1105** | 63, 50, 49, 49 |
| `-9.3_center` | 12, 7, 7, 7 | **953, 986, 973, 973** | 33, 22, 22, 22 |
| `-9.3_inside` | 0, 0, 0, 0 | 341, 337, 335, 315 | 9, 8, 16, 3 |
| `-17.0_center` | 0, 0, 0, 0 | **262, 267, 266, 266** | 3, 2, 2, 2 |
| `-17.0_inside` | 0, 0, 0, 0 | 210, 220, 218, 144 | 32, 36, 36, 4 |

The wood at (6.93, 5.58) is a full-height strip at the nut rim, 0.06 mm2. The base cuts it at level Z -34. S1 cuts it at -34.5, so the rapid of S1 on level -34 meets it, by 1.00 mm.

All 17 base programs with nut contact have the warning `project.holder_collision`. The two programs with nut rapids also have `project.rapid_collision`.

### Step 2: the exact entry read

- `TriDexelStock::max_top_in_sweep` (`dexel_stock/mod.rs`) and `top_of_samples` (`stock/dexel.rs`) read the highest sample that the swept disc touches. They use the coverage functions of the stamp. There is no shrink constant.
- A cell with no sample levels gives its ray top. So the read is on the safe side.
- Injections: read the cell mean, radius one sample step smaller, radius one sample step larger. Each one is red.

Entries into standing wood, from an independent 0.05 mm replay (plunge in wood / ramp that starts under wood). Rapids into wood: 0 everywhere.

| Program | Base | S1 | Entry | S2 |
|---|---|---|---|---|
| `9.3_center`, `m4_adaptive3d_fresh` | 49 / 2 | 31 / 2 | 1 / 0 (0.005 mm2) | 1 / 0 |
| `-9.3_center` | 6 / 5 | 10 / 5 | 2 / 0 (0.033 mm2) | 2 / 0 |
| `-9.3_inside` | 6 / 4 | 5 / 1 | 1 / 0 (0.003 mm2) | 0 / 0 |
| `-17.0_inside` | 2 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| `m4_adaptive3d_from_` | 2 / 1 | 1 / 0 | 0 / 0 | 0 / 0 |
| short copy 4.125 | 0 / 1 | 0 / 0 | 0 / 0 | 0 / 0 |
| rivmap100 | 66 / 0 | 67 / 0 | 67 / 0 | 67 / 0 |

- The 0.05 mm replay has its own cell error, so I do not call the last three small areas real or false.
- rivmap100: the plunges are at most 1.01 mm deep, over the full disc, in the base also. The replay takes the wood top as program Z 0. I did not find the cause.
- Ramps that start more than 0.6 mm above wood: `9.3_center` 39, 55, 2, 2; `-9.3_center` 19, 33, 5, 5; `-9.3_inside` 10, 33, 0, 2; `-17.0_center` 8, 12, 0, 0; `-17.0_inside` 6, 11, 0, 0. **S2 brings back 2 of them in `-9.3_inside`, up to 30.50 mm.** I did not trace them.

`a_rest_entry_does_not_peck_through_cleared_air_d55` stays red: 3 strokes (base and S1: 2, pin 1). A rim cell of the remaining stock is 1/16 cut and keeps only its mean, 9.6875. The read can not tell it from a full cell at that height. It costs time only.

### S2: the code

- `outer_band::centre_polygons` is the one limit for the boundary clear and for `RegionClip`. Each strategy and each ordering uses it. `boundary_reach` is deleted.
- The doc comment at `rest_regions.rs:37` still names `boundary_reach`. That file is not mine.

### S2: the sentry

| Case | Base and S1 | S2 | S2 injection (raw boundary) |
|---|---|---|---|
| `outside`, Geodesic: deepest / wide / stands | 11.50 / 128 / 3032 | 11.50 / **1** / 1799 | 11.50 / **128** / 3032 (red) |
| `outside`, Contour Parallel | 11.50 / 128 / 3044 | **15.00** / 0 / 982 | 12.00 / 0 / 1458 |
| `center`, Geodesic | 9.00 / 0 / 1166 | 9.00 / 0 / 1166 | same |
| `center`, Contour Parallel | 4.50 / 0 / 1234 | 4.50 / 0 / **1925** | 4.50 / 0 / 1925 |
| `inside`, Geodesic | 9.00 / 0 / 463 | 9.00 / 0 / **1040** | 9.00 / 0 / 463 |
| `inside`, Contour Parallel | 4.50 / 0 / 1096 | 4.50 / 0 / **1654** | 9.00 / 0 / 1740 |

- The wide band of `outside` goes. Thin strips stay, up to 2.07 mm wide for Geodesic and 1.25 mm for Contour Parallel.
- The deepest strip of Contour Parallel goes UP, 11.50 to 15.00 mm.
- The other rows that leave more wood (`island`, `slot 6 mm, remaining` and the small ones) come from S1. S2 does not move them.
- `sweep wall`, Geodesic: 5.62 mm with S1 and with S2.

### S2: containment `inside` and `center`

| Program | Seconds, entry to S2 | Wood that S2 leaves more | Where |
|---|---|---|---|
| `-17.0_inside` | 1017 to 930 | 1785 mm3 | one full-height ring, 78 mm2, at the legal limit |
| `-9.3_inside` | 2404 to 2118 | 1141 mm3 net | four pieces of the same ring, 64 mm2 |
| `*_center` | no change | 0 | |

Before S2 the mask was larger than the legal limit, and the clip cut the moves at the limit. Now the mask is the limit, and the outermost cut lies inside it. So a strip of about 0.8 mm stays. **The shorter time comes with less wood cut. It is not a gain.**

I made one extra job, because no board job uses Contour Parallel: `-9.3_*` with `clearing_strategy = "contour_parallel"`.

| Extra job | Seconds: base, S1, entry, S2 | Entries, base to S2 | Nut on rapids |
|---|---|---|---|
| `center` | 1124, 1125, 1124, **4217** | 38 to 130 | 0 to 2 |
| `inside` | 2372, 3351, 3624, 3624 | 124 to 124 | 0 to 0 |

- In `center`, 62 entries cut less than 3 mm each and take 2168 s. They stand at the four corners of the limit. Each ramp starts at the stock top again.
- The levels of S2 have no cut along the limit, only 4 corner pieces. From the moves, I conclude that the strip there stands and that each ramp must clear it.
- The base has the same corner entries with `inside` (38 entries, 636 s). S2 brings them to `center`.
- `inside` also gets slower from S1 and step 2, not from S2. I did not know this before.

### The posts and the added entries

Pieces that stand more than 10 mm over the base (0.05 mm grid):

| Program | S1 | Entry | S2 |
|---|---|---|---|
| `-17.0_center` | 11, 20.5 mm2 | the same | the same |
| `9.3_center` | 4, 24.9 mm2 | 4, 21.1 mm2 | the same |
| `-9.3_center` | 17, 1.4 mm2 | the same | the same |
| `-17.0_inside` | 4, 4.4 mm2 | the same | the ring, 78.2 mm2 |
| `-9.3_inside` | 5, 13.5 mm2 | 6, 13.6 mm2 | the ring, 64.0 mm2 |

Entries (count, seconds), base, S1, entry, S2:

| Program | Base | S1 | Entry | S2 |
|---|---|---|---|---|
| `-17.0_center` | 80, 524 | 88, 920 | 88, 606 | 88, 606 |
| `-9.3_center` | 228, 1938 | 238, 3118 | 238, 2573 | 238, 2573 |
| `9.3_center` | 350, 3118 | 350, 4729 | 354, 3526 | 354, 3526 |
| `-17.0_inside` | 77, 632 | 77, 922 | 77, 591 | 71, 518 |
| `-9.3_inside` | 139, 1216 | 138, 1623 | 138, 1224 | 125, 1035 |
| short copy 4.125 | 412, 246 | 319, 234 | 319, 234 | 319, 234 |
| short copy 3.4 | 388, 221 | 377, 273 | 377, 273 | 377, 273 |

### Seconds in the stock / under the stock bottom, and the wood cut in the stock

| Program | Base | Entry | S2 | Wood, S2 less base |
|---|---|---|---|---|
| `-17.0_center` | 857 / 290 | 925 / 319 | the same | -448 mm3 |
| `-9.3_center` | 1976 / 1615 | 1954 / 2296 | the same | -26 mm3 |
| `9.3_center`, `17.0_*` | 3220 / 2749 | 3235 / 3166 | the same | -494 mm3 |
| `m4_adaptive3d_fresh` | 4003 / 2964 | 4018 / 3380 | the same | not compared |
| `-17.0_inside` | 723 / 335 | 699 / 318 | 665 / 265 | -1851 mm3 |
| `-9.3_inside` | 1475 / 931 | 1483 / 921 | 1321 / 797 | -1331 mm3 |
| `m4_adaptive3d_from_` | 2154 / 215 | 2110 / 215 | the same | +160 mm3 |

Short copies, total seconds, base to S2: 4.125: 2333 to 2283; 3.4: 2458 to 2455; 3.3: 2468 to 2476; 3.2: 2675 to 2681.

- **The speed condition fails** on `-17.0_center` (+68 s in the stock) and `9.3_center` (+15 s). The two cut LESS wood than the base.
- The seconds over the base are entries: +82 of +97 s, +635 of +659 s and +408 of +432 s (`-17.0_center`, `-9.3_center`, `9.3_center`). The ramps start higher, because the record now shows strips that stand. Under the bottom the reason is the same.

### rivmap100: 1955 to 1964 s

S2 changes no move.

| Step | Net seconds | What |
|---|---|---|
| base to S1 | +3.6 | One new visit at program (61.0, 44.5), Z -5.4 to -9.0: 4 moves become 65, 3.7 s |
| S1 to entry | +2.3 | 73 places. An entry gets some more pecks or helix turns |

- These are the seconds at the program feeds. The `nc-time` clock gives +4 and +5, because it adds the acceleration.
- **Most of the added time is helix turns that repeat at the same XYZ.** A repeated move has the start and the end of one of the 12 moves before it. The new visit makes the same turn 7 times, 1.7 of its 3.7 s. Step 2 adds 3.0 s of repeated moves, more than its net +2.3 s.
- **The base has this fault too: 3197 repeated moves, 117 s of 1955 s, in 67 places.** S1 has 118 s and step 2 has 121 s. I think that the surface stops the helix, and the planner still makes each turn of the planned depth. I did not trace the code. A repair of this fault can give back more than S1 and step 2 cost. It is a separate item.
- Final stock, base to S1: 5 mm3 less wood stands. So 3.6 s has 5 mm3 of wood. S1 to entry: 4 mm3 more and 4 mm3 less.
- rivmap100 also gets the new warning `geom.rough_left_stock` on the 3D Rough in S2. The moves are equal, so S2 changes the report of the left stock, not the cut. I did not trace it.

### Tests with S2

- `--lib adaptive3d:: dexel_stock:: stock::dexel`: 279 passed, 3 failed: `_p43` band, `_p43` wall line, `_p44`. The same three are red with step 2. The four parity tests are green.
- Green: k5_centrecut (8), `adaptive3d_boundary_clear_parity` (4), `_g_boundaryphantom` (1), `_p39`, `_r2`, `adaptive3d_entry_stock_aware`, planner_never_ahead, `_g_plansimgap`.
- Red, known: `adaptive3d_emission_byte_parity` (1 passed, 5 failed; triage G3-C), `_d55` (3 strokes).
- viz `--lib`: 778 passed. viz `new_3d_op_boundary_is_silhouette_plus_tool_r2`: 4 passed. mcp: 43 passed. clippy, workspace, all targets: rc 0. `rustfmt --check`: clean on the 7 files.
- Planner cost on the short copies 4.125 and 3.2, two runs each: the mean time of S2 is +0.5 % and -0.7 % against the base; memory within 1 %. Stop rule 1 is not hit.
- Not run: `adaptive3d_interior_cell_parity_f029` (it needs `heavy-tests`) and the core full gate.
- No expected value is changed.

## Plan for P1 and P2 (they land with S1 and S3)

The patches are in `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/`: `s1.patch` (S1), `s1_entry.patch` (S1 and P1), `s1_s2.patch` (S1, P1 and S2), `s2_alone.patch` (S2 on HEAD, not built or measured).

**P1, the exact entry read: the code exists**, in `s1_entry.patch`. It has the tests and the three red injections of the section above. S1 and S2 both edit `path.rs`, so S1 needs a new fit after S2 lands.

**P2, the exact depth read: no code.** File: `adaptive3d/one_pass.rs`, function `deep_cell`.

1. Today the rule is `covered part of the cell x (cell mean - cutter)`. With the record, the mean holds wood that the tool does not cover. Example: 3.656 mm against the true 3.00 mm, so a legal pass is held.
2. New rule: the highest sample that the tool covers, less the cutter surface over the cell. Use the same coverage functions as P1 and the stamp. Add no constant.
3. A cell with no sample levels gives its ray top, as in P1.
4. Test first: the rim cell (-1.8, 29.8) of `slot 6 mm, remaining`. The pass of 3.00 mm must go through. A strip of one sample that is deeper than the limit must be held.
5. Injections: read the mean again; read the samples that the tool does not cover. Each one must be red.
6. Proof: `slot 6 mm, remaining` goes back from 20496 to at most 9754.7 mm3 of standing wood, with no layer over 3.5 mm.
7. Risk: a cell where only one sample is high can now be held, where the mean let it pass. Count the holds before and after.

**A named case for S3.** The strip at stock (6.93, 5.58) in `clip_4adaptive3d_helix_9.3_center` has the full height. One move of the base cuts it from program Z 0.00 to -34.00. That is the depth fault itself. After S3 each level must cut it, and the nut rapid of S1 at (16.412, 8.713) must go.
