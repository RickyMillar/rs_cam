# Stage 1: the sea as a big-bit territory on nz-wanaka-wide (2026-12-20)

Campaign: `CAMPAIGN.md` (this folder). Fixture: `planning/fixtures/nz_wanaka_wide/`, setup "3 Front".
CLI: `rs_cam_cli_fix` (frozen scratchpad build of 2026-12-20 12:55, not HEAD), `--jobs 1`,
`--memory-limit 16GiB`. No file under `crates/` changed.

`tabulate.py --check` asserts each table block below against the JSON metrics, and each claim that a
section marks with **[claim]**. A number without a script name comes from the table blocks.

## Verdict

**H1 does not hold on this relief with the shipped finishing paths.** No variant beats R1 alone
(244.2 min front) in time. The best territory variant (`T_sea_R2__R1all`, 260.6 min) is 16.4 min slower.

- The ceiling of the saving is small. The R1 spends 32.7 min of its 202.5 min in the sea (runtime scaled
  by feed time, `analyse.py`). The R2 needs 22.3 min and the R3 25.5 min for the same sea. The saving is
  therefore at most 10.4 min (R2) or 7.2 min (R3), 4 % of the front **[claim]**. The real variants do not
  reach it: the R1 must also keep out of the sea, and that costs more than it saves (below).
- An R1 region with the sea as a hole needs `iso_field` (the offset cascade refuses or does not end,
  section 4). `iso_field` costs the R1 93.1 min on the whole board (295.6 against 202.5) **[claim]**.
  With it, the R1-rest variants are within 7 min of `c_r1only_iso` **[claim]**, and 89.7-99.4 min
  slower than R1 alone.
- The surface gets better in the R1-rest variants (over 0.2 mm 3674 against 4198 mm2; over 0.5 mm 260
  against 490 mm2). `c_r1only_iso` gives most of that gain (3821 / 292) without a territory. The gain
  comes from the iso-scallop rings, not from the big bit.
- **Safety: every variant with op 44 bounded to the sea gouges the model** (103.8-455.6 mm2 at
  0.05 mm, to 1.53 mm deep). The cause is in the emitted G-code (section 5). Whole-board big bits in the
  sweep show no such gouge.

**Roughing axis (operator, keep-through 18).** The big bit does **not** clear the sea faster than op 20
plus a finish, while it keeps the depth rule. Op 20 with the sea as a hole saves 5.8 min (24.6 to
18.8). The big bit then needs 62.8 min (R2) or 52.8 min (R3) in the sea, against 10.7 + 22.3 = 33.0 min
for op 20 in the sea plus the R2 sea finish **[claim]**. The R1 also grows by 42.0-53.8 min, because it
meets the standing coast foot **[claim]**. Front: 410.6 / 416.5 min against 333.9 / 341.2 min with op 20
kept. With max depth off the big bit needs only 30.4 / 31.3 min, but it bites 10.93 / 11.65 mm deep
**[claim]**: that breaks the depth rule. The regenerated op 20 also has 1 rapid collision and 42 moves
that push the centre into wood (2.86 mm worst, `metrics/t18.json` `safety_lines`).

**R_none (no op 20) did not run.** The sea holds 10.0-11.98 mm of wood (p5..max) after op 18; the land
holds 3.19 / 6.46 / 8.65 / 11.75 mm (p5 / p50 / p95 / max) and 783.9 cm3, twice the sea's 383.0 cm3
(`sea_depth.py`, `metrics/sea_depth.json`) **[claim]**. Without op 20 the R1 must clear the land at its
2 mm row depth: R_seaoff already shows the cost of a smaller unroughed area.

## 1. Method

| step | script | output |
|---|---|---|
| sea and land depth after op 18, from `relief_sheet_s1.stl` | `sea_depth.py` | `metrics/sea_depth.json` |
| region DXFs, base project, variant projects | `mkt.py <batch>` | `~/.cache/rs_cam_wide/territory/dxf/`, `base_territory.toml`, `variants/<batch>/` |
| CLI batch (free-memory check, one process) | `run.sh <batch> <keep>` | `~/.cache/rs_cam_wide/territory/<batch>/` |
| times, collisions, bites, surface (sweep `extract.py`) | `extract_t.py` | `metrics/<batch>.json` |
| op time in / out of the sea, border bands, path and border PNGs | `analyse.py` | `metrics/gcode_<batch>.json`, `figs/` |
| gouge window and op 44 feeds | `gouge_look.py` | `metrics/gouge.json`, `figs/gouge_*.png` |
| ball drop on the STL along the gouge feed | `gouge_drop.py` | `metrics/gouge_drop.json` |
| log facts (panics, refusals) | `logfacts.py` | `metrics/logfacts.json` |
| tables and claims | `tabulate.py [--check]` | this file |

The tiers: op 44 = the big bit (R2 = catalogue key 10, added as project tool 8, chart feeds from the
probe log; or R3 = tool 7 at its chart feed, stated depth 6). Op 45 = the R1 (tool 4). Both ops are
planner scallops with max depth "auto" (`mkt.ladder2`). The sea region `sea_in<r>` is the
`sea_pocket.dxf` loop inset by the tip radius r, with center containment. The R1 region
`board_minus_sea_in<d>` is the relief rectangle (edge_outer) with the sea inset by d as a hole:
`ov1` d = r + 1, `ovr` d = 2r. `R1all` = the R1 on the whole board. Op 18, op 20 and op 24 are as in
the fixture. Front = the sum of the op runtimes of `summary.json`.

Runtime split: `analyse.py` cuts the G-code at the op comment lines, puts each move in the sea or out by
its mid point (G-code (x, y) to stock-local (x, 400 - y)), and scales the op runtime by the feed-time
share (length / F, no acceleration; the `sea_share.py` method).

The proof that op 44 lands on the sea: `figs/path_T_sea_R2__R1rest_ov1_op44.png` (all R2 feed inside the
sea line; 0.00 min outside, split table) and `figs/path_T_sea_R2__R1rest_ov1_op45.png` (the R1 keeps out
of the sea interior). No code change was necessary.

## 2. Times, surface, bites, collisions

Bite: the sim-triage line "crosses material an upstream op left standing", median bite (peak) per op
in the order of the summary. The peak names the tool: 2 mm = the R1 auto row, 4 mm = the R2 auto row,
5.41-6 mm = the R3 at stated depth 6. `R_seaoff_R2__R1rest_ov1` prints no line for op 44.
Collisions: holder / rapid.

<!-- table:main -->
| batch | variant | front min | op 20 | op 44 | op 45 | op 45 in sea | >0.2 mm2 | >0.5 mm2 | gouge mm2 | collisions | bite median (peak) per tier |
|---|---|---|---|---|---|---|---|---|---|---|---|
| t20 | c_r1only | 244.2 | 24.6 | - | 202.5 | 32.67 | 4197.6 | 490.3 | 0 | 0/0 | 0.34 (2) |
| t20 | c_r1only_off | 155.3 | 24.6 | - | 113.6 | 23.28 | 4197.6 | 490.3 | 0 | 0/0 | 0.43 (5.72) |
| t20 | c_r1only_iso | 337.3 | 24.6 | - | 295.6 | 41.22 | 3821.1 | 291.6 | 0.2 | 0/0 | 0.34 (2) |
| t20 | T_sea_R2__R1all | 260.6 | 24.6 | 22.3 | 196.5 | 27.02 | 4197.6 | 490.3 | 103.8 | 0/0 | 0.24 (2) / 0.16 (4) |
| t20 | T_sea_R2__R1rest_ov1 | 333.9 | 24.6 | 22.3 | 269.9 | 12.05 | 3674.5 | 260 | 192.8 | 0/0 | 0.32 (2) / 0.16 (4) |
| t20 | T_sea_R2__R1rest_ovr | 337.1 | 24.6 | 22.3 | 273 | 13.04 | 3689.4 | 261.5 | 294.6 | 0/0 | 0.35 (2) / 0.16 (4) |
| t20 | T_plan_R2_R1 | 617.9 | 24.6 | 416.5 | 159.6 | 6.01 | 4889.6 | 400 | 0.1 | 0/0 | 0.1 (2) / 0.16 (4) |
| t20 | T_sea_R3__R1all | 264.1 | 24.6 | 25.5 | 196.8 | 27.42 | 4197.6 | 490.3 | 264.9 | 0/0 | 0.24 (2) / 0.12 (5.41) |
| t20 | T_sea_R3__R1rest_ov1 | 341.2 | 24.6 | 25.5 | 273.9 | 13.94 | 3703.6 | 266 | 455.6 | 0/0 | 0.35 (2) / 0.12 (5.41) |
| t20 | T_sea_R3__R1rest_ovr | 343.6 | 24.6 | 25.5 | 276.3 | 14.77 | 3691.7 | 267.7 | 322.4 | 0/0 | 0.33 (2) / 0.12 (5.41) |
| t20 | T_plan_R3_R1 | 387.1 | 24.6 | 163.9 | 181.5 | 6.28 | 4211.2 | 554 | 0 | 0/0 | 0.17 (2) / 0.12 (6) |
| t20 | T_sea_R2__R1rest_ov1_r1off | 220.6 | 24.6 | 22.3 | 156.6 | 7.52 | 3674.5 | 260 | 192.8 | 0/0 | 0.45 (4.38) / 0.16 (4) |
| t20c | T_sea_R2__R1all_dense | 260.5 | 24.6 | 22.3 | 196.5 | 27.02 | 4197.6 | 490.3 | 103.8 | 0/0 | 0.24 (2) / 0.16 (4) |
| t20c | T_sea_R3__R1all_dense | 264.1 | 24.6 | 25.5 | 196.8 | 27.42 | 4197.6 | 490.3 | 264.9 | 0/0 | 0.24 (2) / 0.12 (5.41) |
| t18 | c_r1only_k18 | 244.2 | 24.6 | - | 202.5 | 32.67 | 4197.6 | 490.3 | 0 | 0/0 | 0.34 (2) |
| t18 | T_sea_R2__R1rest_ov1_k18 | 333.9 | 24.6 | 22.3 | 269.9 | 12.05 | 3674.5 | 260 | 192.8 | 0/0 | 0.32 (2) / 0.16 (4) |
| t18 | T_sea_R3__R1rest_ov1_k18 | 341.2 | 24.6 | 25.5 | 273.9 | 13.94 | 3703.6 | 266 | 455.6 | 0/0 | 0.35 (2) / 0.12 (5.41) |
| t18 | R_seaoff_R2__R1rest_ov1 | 410.6 | 18.8 | 62.8 | 311.9 | 38.42 | 3674.5 | 260 | 192.8 | 0/1 | 0.33 (2) |
| t18 | R_seaoff_R3__R1rest_ov1 | 416.5 | 18.8 | 52.8 | 327.7 | 48.16 | 3703.6 | 266 | 455.6 | 0/1 | 0.35 (2) / 0.29 (6) |
| t18 | R_seaoff_R2_off__R1rest_ov1 | 378.3 | 18.8 | 30.4 | 311.9 | 38.43 | 3674.5 | 260 | 192.8 | 0/1 | 0.33 (2) / 0.93 (10.93) |
| t18 | R_seaoff_R3_off__R1rest_ov1 | 395 | 18.8 | 31.3 | 327.7 | 48.16 | 3703.6 | 266 | 455.6 | 0/1 | 0.35 (2) / 0.32 (11.65) |
| t18 | T_sea_R3__R1all_md44off_k18 | 264.1 | 24.6 | 25.5 | 196.8 | 27.42 | 4197.6 | 490.3 | 264.9 | 0/0 | 0.24 (2) / 0.12 (5.87) |
<!-- /table:main -->

Notes:
- `c_r1only` (244.2) is the sweep's R1 alone (244.1) **[claim]**. The k18 control is the same **[claim]**.
- `T_sea_*__R1all`: the R1 runs over the sea after the big bit, so the surface is the control's surface
  **[claim]**, and the big bit is pure extra time.
- `T_plan_*`: op 44 bounded by the planner's tier-0 territory (section 3). It runs more feed out of the
  sea than in it, and the front grows by more than 100 min **[claim]**.
- `T_sea_R2__R1rest_ov1_r1off`: max depth off on the R1 (the depth rule breaks: peak 4.38 mm). Even then
  the front (220.6) is 65.3 min slower than `c_r1only_off` (155.3).

Extra-cut share (max depth auto against off): the R1 alone 202.5 / 113.6 min (88.9 min, 44 %). The big
bit in the sea after op 20: R3 25.5 / 25.5 (`T_sea_R3__R1all_md44off_k18`, no extra cut). The big bit
that also roughs the sea: R2 62.8 / 30.4 (32.4 min, 52 %), R3 52.8 / 31.3 (21.5 min, 41 %).

## 3. The planner tier-0 territory exists; its doc says it does not

The CAMPAIGN says "the planner's tier 0 has no boundary". That is true for the planner output
(`session/multitool.rs` ~1395-1418: tier 0 gets a disabled Stock boundary). But the boundary source
`PlannedTierRegions` with `tier: 0` resolves: `session/multitool.rs` ~1536-1612, the
`if recipe.tier == 0` arm, gives the complement of the finer tiers' owned islands (operator request
2026-08-27), with the border ring cleared. `require_fine_tier` refuses tier 0 only on the island
selection path (~1665). The doc of `PlannedTierRegions` in `compute/config.rs` ~735-740 says "this
variant is never emitted with `tier: 0`": the doc is out of date.

On this relief the complement is most of the board, not open ground: op 44 runs 171.9 min of R2 feed out
of the sea (split table). The R1 islands are many and small (`tier_islands`: 63 islands over the cap
of 24, `t20/stdout.log`).

## 4. The R1 region with a hole

- First proof run (stock rectangle as the outer loop, offset cascade): op 45 ran 29 min in
  "Generating scallop rings max_rings=352" with 1601 cavalier_contours panics and did not end; killed by
  PID. That log was overwritten by the second proof run (iso_field), so no metric holds it.
- Split region (`mkt.py` batch t20b: the R1 region cut at model x = 300 with a 0.1 mm slit, two loops with
  no hole, offset cascade): `T_sea_R2__R1split_ov1` refuses: "The scallop ring cascade reached its ring
  limit (352 rings) before it covered region 2 of 2; 69276 mm2 of the interior would stay uncut"
  **[claim]**. `T_sea_R2__R1split_ovr` logged 29497 cavalier panics in 30 s **[claim]**, then nothing
  for 6.5 min; killed by PID at 508 s of process time (`logfacts.py`, `metrics/logfacts.json`).
- Therefore the R1-rest variants use `iso_field = true`, with `c_r1only_iso` as their control.

## 5. Safety: op 44 bounded to the sea gouges along straight sea edges

- Where: the outer ring of op 44 along the north and east sea edges. These edges are straight and run
  4.9 mm inside the relief edge (`figs/gouge_T_sea_R2__R1rest_ov1.png`, `figs/gouge_T_sea_R3__R1all.png`).
- What: long straight G1 feeds. Example, `t20/T_sea_R3__R1all/T_sea_R3__R1all.nc` lines 30443-30453:
  `X231.963 -> X270.569` (38.6 mm) and `X300.178 Y50.432 Z13.585 -> X370.268 Y50.432 Z12.847` (70.1 mm).
- Proof without the simulator: a ball drop (R 3.0) on `relief_sheet_s1.stl` along the 70.1 mm feed puts
  the feed 1.525 mm under the tip Z (`gouge_drop.py`) **[claim]**. The simulator gives -1.527 mm
  (`gouge_look.py`). The two feed ends match the drop (13.585 / 13.575, 12.847 / 12.844), so the ring
  points are dropped and later points between them go.
- Not the cause: the DXF vertex density (t20c, a vertex every 0.5 mm: gouge unchanged **[claim]**) and the
  max-depth dressup (`T_sea_R3__R1all_md44off_k18`: gouge unchanged **[claim]**).
- Candidates for the lead (not proven): a step after the ring drop that merges points that are collinear
  in XY without a Z check (`dressup/condition.rs` "merges_collinear_dense_run";
  `toolpath.rs` `simplify_path_3d`), or a straight ring edge that the `FlatGroundStepover` sample bound
  (`finish/scallop.rs` ~597, `ring_generation.rs` ~573) does not split. The whole-board big bits of the
  sweep (`wide_finish_sweep_2026-12-19/metrics/*.json`) show at most 0.2 mm2 gouge: there the straight
  edges lie on the stock rectangle over flat ground.
- The heavy output of `t20/T_sea_R3__R1all` stays in `~/.cache/rs_cam_wide/territory/` as the evidence.

## 6. The border

<!-- table:border -->
| batch | variant | sea band 0-6 >0.2 | sea band >0.5 | sea band gouge | land band 0-6 >0.2 | mean uncut 0-1 mm inside the coast |
|---|---|---|---|---|---|---|
| t20 | c_r1only | 339.7 | 188.3 | 0 | 1217.3 | 0.262 |
| t20 | c_r1only_off | 339.7 | 188.3 | 0 | 1217.3 | 0.262 |
| t20 | c_r1only_iso | 305.2 | 157 | 0 | 398 | 0.219 |
| t20 | T_sea_R2__R1all | 339.7 | 188.3 | 103.8 | 1217.2 | 0.258 |
| t20 | T_sea_R2__R1rest_ov1 | 305.1 | 155.9 | 192.2 | 332.8 | 0.218 |
| t20 | T_sea_R2__R1rest_ovr | 306.7 | 158.7 | 294.4 | 333.8 | 0.218 |
| t20 | T_plan_R2_R1 | 377.9 | 221 | 0 | 873 | 0.29 |
| t20 | T_sea_R3__R1all | 339.7 | 188.3 | 264.8 | 1217.3 | 0.259 |
| t20 | T_sea_R3__R1rest_ov1 | 306.7 | 158.7 | 455.4 | 333.8 | 0.216 |
| t20 | T_sea_R3__R1rest_ovr | 306.3 | 158.3 | 296 | 357.8 | 0.217 |
| t20 | T_plan_R3_R1 | 376.1 | 222.9 | 0 | 1174.1 | 0.304 |
| t20 | T_sea_R2__R1rest_ov1_r1off | 305.1 | 155.9 | 192.2 | 332.8 | 0.218 |
| t20c | T_sea_R2__R1all_dense | 339.7 | 188.3 | 103.8 | 1217.2 | 0.258 |
| t20c | T_sea_R3__R1all_dense | 339.7 | 188.3 | 264.8 | 1217.3 | 0.259 |
| t18 | c_r1only_k18 | 339.7 | 188.3 | 0 | 1217.3 | 0.262 |
| t18 | T_sea_R2__R1rest_ov1_k18 | 305.1 | 155.9 | 192.2 | 332.8 | 0.218 |
| t18 | T_sea_R3__R1rest_ov1_k18 | 306.7 | 158.7 | 455.4 | 333.8 | 0.216 |
| t18 | R_seaoff_R2__R1rest_ov1 | 305.1 | 155.9 | 192.2 | 332.8 | 0.218 |
| t18 | R_seaoff_R3__R1rest_ov1 | 306.7 | 158.7 | 455.4 | 333.8 | 0.216 |
| t18 | R_seaoff_R2_off__R1rest_ov1 | 305.1 | 155.9 | 192.2 | 332.8 | 0.218 |
| t18 | R_seaoff_R3_off__R1rest_ov1 | 306.7 | 158.7 | 455.4 | 333.8 | 0.216 |
| t18 | T_sea_R3__R1all_md44off_k18 | 339.7 | 188.3 | 264.8 | 1217.3 | 0.259 |
<!-- /table:border -->

- A bright line along the coast (mean uncut 0.22-0.30 mm in the first 1 mm inside the sea) is in every
  variant, the control included (0.262). The territory does not make it; the foot of the coast wall
  does. The R1-rest variants and `c_r1only_iso` lower it to about 0.22 mm.
- The land band (0-6 mm outside the coast) over 0.2 mm falls from 1217 to 333 mm2 in the R1-rest
  variants; `c_r1only_iso` gives 398 mm2 with no territory. No step line at the hole edge shows in
  `figs/border_T_sea_R2__R1rest_ov1.png` or `figs/border_T_sea_R2__R1rest_ovr.png`.
- The sea band gouge is the section 5 defect.

## 7. Op time in and out of the sea

<!-- table:split -->
| batch | variant | op | in sea min | out of sea min |
|---|---|---|---|---|
| t20 | c_r1only | 20 | 10.74 | 13.85 |
| t20 | c_r1only | 45 | 32.67 | 169.84 |
| t20 | c_r1only_off | 20 | 10.74 | 13.85 |
| t20 | c_r1only_off | 45 | 23.28 | 90.3 |
| t20 | c_r1only_iso | 20 | 10.74 | 13.85 |
| t20 | c_r1only_iso | 45 | 41.22 | 254.35 |
| t20 | T_sea_R2__R1all | 20 | 10.74 | 13.85 |
| t20 | T_sea_R2__R1all | 44 | 22.33 | 0 |
| t20 | T_sea_R2__R1all | 45 | 27.02 | 169.48 |
| t20 | T_sea_R2__R1rest_ov1 | 20 | 10.74 | 13.85 |
| t20 | T_sea_R2__R1rest_ov1 | 44 | 22.33 | 0 |
| t20 | T_sea_R2__R1rest_ov1 | 45 | 12.05 | 257.82 |
| t20 | T_sea_R2__R1rest_ovr | 20 | 10.74 | 13.85 |
| t20 | T_sea_R2__R1rest_ovr | 44 | 22.33 | 0 |
| t20 | T_sea_R2__R1rest_ovr | 45 | 13.04 | 259.97 |
| t20 | T_plan_R2_R1 | 20 | 10.74 | 13.85 |
| t20 | T_plan_R2_R1 | 44 | 43.13 | 373.39 |
| t20 | T_plan_R2_R1 | 45 | 6.01 | 153.64 |
| t20 | T_sea_R3__R1all | 20 | 10.74 | 13.85 |
| t20 | T_sea_R3__R1all | 44 | 25.54 | 0 |
| t20 | T_sea_R3__R1all | 45 | 27.42 | 169.41 |
| t20 | T_sea_R3__R1rest_ov1 | 20 | 10.74 | 13.85 |
| t20 | T_sea_R3__R1rest_ov1 | 44 | 25.54 | 0 |
| t20 | T_sea_R3__R1rest_ov1 | 45 | 13.94 | 259.96 |
| t20 | T_sea_R3__R1rest_ovr | 20 | 10.74 | 13.85 |
| t20 | T_sea_R3__R1rest_ovr | 44 | 25.54 | 0 |
| t20 | T_sea_R3__R1rest_ovr | 45 | 14.77 | 261.56 |
| t20 | T_plan_R3_R1 | 20 | 10.74 | 13.85 |
| t20 | T_plan_R3_R1 | 44 | 55.45 | 108.45 |
| t20 | T_plan_R3_R1 | 45 | 6.28 | 175.23 |
| t20 | T_sea_R2__R1rest_ov1_r1off | 20 | 10.74 | 13.85 |
| t20 | T_sea_R2__R1rest_ov1_r1off | 44 | 22.33 | 0 |
| t20 | T_sea_R2__R1rest_ov1_r1off | 45 | 7.52 | 149.04 |
| t20c | T_sea_R2__R1all_dense | 20 | 10.74 | 13.85 |
| t20c | T_sea_R2__R1all_dense | 44 | 22.32 | 0 |
| t20c | T_sea_R2__R1all_dense | 45 | 27.02 | 169.48 |
| t20c | T_sea_R3__R1all_dense | 20 | 10.74 | 13.85 |
| t20c | T_sea_R3__R1all_dense | 44 | 25.54 | 0 |
| t20c | T_sea_R3__R1all_dense | 45 | 27.42 | 169.41 |
| t18 | c_r1only_k18 | 20 | 10.74 | 13.85 |
| t18 | c_r1only_k18 | 45 | 32.67 | 169.84 |
| t18 | T_sea_R2__R1rest_ov1_k18 | 20 | 10.74 | 13.85 |
| t18 | T_sea_R2__R1rest_ov1_k18 | 44 | 22.33 | 0 |
| t18 | T_sea_R2__R1rest_ov1_k18 | 45 | 12.05 | 257.82 |
| t18 | T_sea_R3__R1rest_ov1_k18 | 20 | 10.74 | 13.85 |
| t18 | T_sea_R3__R1rest_ov1_k18 | 44 | 25.54 | 0 |
| t18 | T_sea_R3__R1rest_ov1_k18 | 45 | 13.94 | 259.96 |
| t18 | R_seaoff_R2__R1rest_ov1 | 20 | 0 | 18.81 |
| t18 | R_seaoff_R2__R1rest_ov1 | 44 | 62.78 | 0 |
| t18 | R_seaoff_R2__R1rest_ov1 | 45 | 38.42 | 273.51 |
| t18 | R_seaoff_R3__R1rest_ov1 | 20 | 0 | 18.81 |
| t18 | R_seaoff_R3__R1rest_ov1 | 44 | 52.84 | 0 |
| t18 | R_seaoff_R3__R1rest_ov1 | 45 | 48.16 | 279.58 |
| t18 | R_seaoff_R2_off__R1rest_ov1 | 20 | 0 | 18.81 |
| t18 | R_seaoff_R2_off__R1rest_ov1 | 44 | 30.38 | 0 |
| t18 | R_seaoff_R2_off__R1rest_ov1 | 45 | 38.43 | 273.51 |
| t18 | R_seaoff_R3_off__R1rest_ov1 | 20 | 0 | 18.81 |
| t18 | R_seaoff_R3_off__R1rest_ov1 | 44 | 31.32 | 0 |
| t18 | R_seaoff_R3_off__R1rest_ov1 | 45 | 48.16 | 279.58 |
| t18 | T_sea_R3__R1all_md44off_k18 | 20 | 10.74 | 13.85 |
| t18 | T_sea_R3__R1all_md44off_k18 | 44 | 25.5 | 0 |
| t18 | T_sea_R3__R1all_md44off_k18 | 45 | 27.42 | 169.41 |
<!-- /table:split -->

## 8. What Stage 2 (nz-wanaka-21) needs

1. A fix of the section 5 gouge first. A bounded big-bit finish is not safe to emit before it. A sentry:
   a scallop on a region with a long straight edge over a sloped floor; a drop check of each emitted feed.
2. A cheap R1 region with a hole. Today it needs `iso_field` (+93 min here), or the cascade refuses or
   does not end. Without that, an R1-rest territory cannot win on time.
3. A territory rule that gives the big bit only open ground. The tier-0 complement gives it most of the
   board on a dense-valley relief; nz-wanaka-21 has more open ground and may give a different answer.
   Measure the R1 in-sea (open ground) share first: if it is near 16 % (32.7 / 202.5 here), the ceiling
   is again about 4 %.
4. Do not take the sea out of the rough. The R_seaoff variants lose 75.3-76.7 min against op 20 kept, and
   the regenerated op 20 has a rapid collision and centre-cut violations.

## 9. Open points

- The section 5 gouge (safety; for the lead).
- The `PlannedTierRegions` doc in `compute/config.rs` contradicts the tier-0 arm (section 3).
- The added R2 carries the name suffix "(catalogue: you may not own it)" from the sweep's `mkv.py`;
  the operator owns the R2. Cosmetic.
- The R_seaoff op 20 rapid collision and the 42 centre-cut moves come from the selection hole in op 20;
  not studied further.
- The CLI is a frozen build, not HEAD.
