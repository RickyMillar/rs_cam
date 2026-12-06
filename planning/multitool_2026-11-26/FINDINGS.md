# Multi-tool finishing on the wanaka front relief (study, 2026-11-26)

Job: `planning/rivmap_block_job/nz_wanaka_21_lead_proposal.toml`, setup "3 Front", white oak, simulation
cell 0.2 mm. The lead session ran this study. Status: measured in simulation only; nothing was cut.

## Instruments

- `rs_cam_cli variants` (new, not committed): one shared prefix, then one clone of the session for each
  variant. A batch of 3 variants takes 85 s with the prefix through op 19 (a plain `project` run of one
  variant takes about 5 min).
- `mkvariant.py`, `make_set*.py`: write the variant project files (`variants/`).
- `score.py`: fed length, time at the stated feeds, and `nc-time` under two machine profiles: "now"
  (1200/1200/550 mm/s2, junction deviation 0.1) and "a500" (500/500/270, junction deviation 0.1).
- `quality.py`: reads `deviations.bin` of a variant. Reference = the surface that an ideal R1 ball reaches
  (grey closing of the relief). It prints the share of cells that stand more than a bar above it.
- `census.py`: reach of each tool shape on the relief height map (no stepover). `valley_proto.py`: a
  prototype valley pass planned on the simulated stock.

## Results

Times in minutes, now / a500. Quality = share of cells more than 0.1 mm above the R1-reachable surface,
and the 90th percentile of that height.

| Finish (after the 6 mm rough unless noted) | Fed m | Time | > 0.1 mm | p90 mm |
|---|---|---|---|---|
| R1 iso-scallop rings 0.075 (the cut of 2026-11-25) | 185 | 78.6 / 108.6 | 7.2 % | 0.088 |
| R1 rings 0.10 | 162 | 71.6 / 98.1 | 12.4 % | 0.109 |
| R1 rings 0.15 | 137 | 67.2 / 90.0 | 23.9 % | 0.150 |
| R1 raster, stepover 0.38 (after the big-ball raster) | 289 | 86.3 / 101.3 | 4.3 % | 0.072 |
| R1 raster 0.45 | 243 | 72.5 / 85.4 | 8.2 % | 0.092 |
| R1 raster 0.50 | 219 | 65.1 / 76.8 | 11.3 % | 0.106 |
| R1 raster 0.60 | 182 | 54.0 / 64.0 | 18.0 % | 0.135 |
| R1 raster 0.76 | 144 | 42.6 / 50.6 | 28.6 % | 0.187 |
| R3.175 ball rings 0.075, alone | 94 | 32.5 / 44.1 | 47.5 % | 0.481 |
| R3.175 ball raster 1.33, alone | 80 | 21.2 / 24.2 | 56.4 % | 0.619 |
| R3.175 rings, then R1 rings over the whole board | 94 + 187 | 32.5 + 83.1 | 6.2 % | 0.082 |
| R3.175 rings, then the app's pencil (3 offset passes) | 94 + 81 | 32.5 + 192.1 | 40.5 % | 0.349 |
| R3.175 rings, then the valley prototype (bar 0.1, smoothed lines) | 94 + 73 | 32.5 + 46.9 / 44.1 + 58.8 | 17.5 % (own stamp simulation) | |
| R3.175 rings, then R1 rings in the planned tier regions | 94 + 202 | not finished (17 min of generation, 7 534 retracts) | | |

Whole front setup (face, 18 mm bulk rough, labels, the rows below, outline):

| Sequence | Time now / a500 | > 0.1 mm |
|---|---|---|
| Today: 6 mm rough + R1 rings 0.075 | 150.0 / 193.9 | 7.2 % |
| 6 mm rough + R1 raster 0.45 | 143.9 / 170.7 | 8.2 % |
| Big-ball raster 1.33 (in place of the 6 mm rough) + R1 raster 0.45 | 126.0 / 143.7 | 7.7 % |
| Big-ball raster 1.33 + R1 raster 0.50 | 118.5 / 135.1 | 10.6 % |
| Big-ball raster 1.33 + R1 raster 0.38 | 139.8 / 159.6 | 4.3 % |
| 6 mm FLAT raster 1.5 (tool 0 of the job, in place of the adaptive rough) + R1 raster 0.45 | 125.6 / 142.0 | 8.2 % |
| 6 mm flat raster 2.0 + R1 raster 0.45 | 120.2 / 136.0 | 8.2 % |

## Findings

1. The finish is limited by acceleration, not by feed or load. 185 m at 3657 mm/min is 50.6 min; the
   machine model gives 78.6 min now and 108.6 min at a500. The lower F words of the exported file are the
   reach of the machine (a run with feed modulation off gives the same time, 78.3 min). Smoothing the path
   inside 0.04 mm gains 9 to 12 %; the path is rough at the scale of the terrain.
2. Straight raster lines keep their speed. At equal quality the R1 raster (0.45) takes 72.5 / 85.4 min
   against 78.6 / 108.6 min for the rings: 8 % less now, 21 % less at a500.
3. A ladder of ball tools cannot win much on this relief. With no stepover a R3.175 ball shapes 64 % of
   the ground as well as the R1 (bar 0.075); on the simulated stock 45 % of the cells still need the R1 at
   a bar of 0.1, and the region grows to 62 % of the board after conditioning. The ground it cannot shape
   is a dense network of valley lines. A path along those lines is short and curved, so the machine is
   slow on it (73 m in 46.9 min, and the surface is worse: 17.5 % over 0.1 mm). Big ball + valleys is
   32.5 + 46.9 min against 78.6 min for the R1 alone.
4. The planner's fine tier fails as built: the iso-scallop rings in the planned regions cut 202 m (more
   than the whole board) with 7 534 retracts, and the generation takes 17 min. The pencil op takes
   192 min (3 638 retracts) and removes little.
5. The app capped a 6 mm ball-nose finish at 0.04 mm/tooth (about 1 400 mm/min). The row
   `amana-ball-hardwood-scallop-6000-2f` is a x0.2 reduction with no named source; the chart prints
   0.127 to 0.178 mm/tooth, and the Amana ZrN chart prints 0.178 to 0.229 for a 6.35 mm tip. With that cap
   a larger tool is slower than the R1 (68.9 min against 78.6). This is a probable cause of the earlier
   "multi-tool is worse" results; the 2026-09 study ran its R1 tier at 782 mm/min.
6. A big-ball raster does the work of the 6 mm adaptive rough in 21 / 24 min against 38 / 50 min. The R1
   then meets less depth than today (peak 3.6 mm against 7.2 mm). The app has no depth bound for a ball
   (the row has no number); power and deflection are within their bounds. The 6 mm flat end mill of the
   job does the same as a raster at 1.5 mm: 20.8 / 22.6 min, R1 peak depth 6.8 mm, no new tool. Its own
   peak depth is 6.0 mm (the adaptive rough reads 4.7 mm against a cap of 3.0 mm); power 0.21 of 0.85 kW.
7. Defects seen: the S5 prefix memo never hits on a mesh project (`session/compute/simulation.rs:280`
   makes a new model `Arc` on each call); `deviations` reads the first mesh model, not the model of the
   op; the 3D raster has no `stock_to_leave` and no angle, and at a 2.0 mm stepover the big ball cuts up to
   0.1 mm below the model on 0.06 % of the cells (0.58 mm at the worst cell; the baseline has 0.78 mm).

## Limits of this study

- Times are `nc-time` predictions. No wall-clock run backs the acceleration model on a raster.
- The big tool is modelled as a tapered ball with a 6.35 mm tip so that the printed chart row applies.
- The quality figure reads a 0.2 mm cell; a cusp below about 0.05 mm is at the limit of the grid.
- One relief. A relief with wide smooth ground gives the ladder more.
- About 3.6 % of the cells inside the mask hold no sample in every run (the same cells, within 0.1 %); the
  figures on one common mask are equal to the table. The raster covers the same XY box as the rings
  (98.9k against 98.5k mm2) and its lowest Z is the same (13.03 mm).
- The raster is a zigzag: it cuts climb and conventional on alternate lines. The simulation does not
  model fuzz in oak. The variant files are study files (hand-typed feeds, no provenance): do not export them.

## Addendum 2026-11-27: the paths were drawn, and the territory split

The operator did not accept "valleys are everywhere" (the sea, the lakes, the valley floors), and asked
for a look at the paths. Pictures: `territory.png`, `paths_window.png`, `paths_board.png`, `paths_territory.png`.

Where each R1 file spends its time (today's acceleration):

| R1 pass after the big ball | Cut runs between retracts | Cutting | Plunges at 240 mm/min |
|---|---|---|---|
| Today: rings, whole board | 124, median 804 mm | 183 m, 63 min at the stated feeds | 7 min |
| Planner regions at valley scale, rings | 14 632, median 10 mm | 178 m, 80 min | 317 min |
| Pencil, 3 offset passes | 3 637, median 14 mm | 58 m, 28 min | 98 min |
| Land territory (regions closed at 4 mm), raster, row link off | 1 134 | 191 m, 55 min | 54 min |
| Land territory, raster, row link on (`hookup_mm` 3 to 10) | 138 to 207 | 194 m | about 6 min |

1. The open ground is real: 17 to 22 % of the board (the sea, the wide valley floors) in 3 to 5 large
   pieces is more than 1.5 to 3 mm from any cell the big ball cannot reach. On the land, 55 % of the cells
   need the R1, in lines a few mm apart. The earlier sentence was wrong for the sea and right for the land.
2. The planner finds that open ground correctly. The time goes to the ENTRIES, not to the cut. Regions at
   valley scale give runs of 10 mm, and each run starts with a ramp or plunge at 240 mm/min. A link between
   two raster rows 0.45 mm apart retracts to Z 30.5 and plunges 13.7 mm at 240 mm/min (3.4 s), over ground
   the big ball has cut already.
3. With the regions closed at 4 to 6 mm (`close_radius_mm`, `min_region_area_mm2` 400) and the row link on,
   the split works in the app: big-ball raster 1.33 (21.2 / 24.2 min) + R1 raster 0.45 on the land
   (67.0 / 80.9 min) = front 120.4 / 139.2 min, 8.7 % over 0.1 mm. Without the split: 126.0 / 143.7.
4. At a 70 % feed override (the cut of 2026-11-25) the ring finish reads 91.8 min, at 60 % 102.2 min
   (78.6 at 100 %). The raster reads 72.5 min at 100 % and 100.8 min at 70 %. So the raster wins only if
   it runs calm at full feed; that needs a test on the machine.
5. Work that follows: (a) a link of a rest pass goes down at rapid to just above the machined stock, and
   a short gap stays on the surface (the stock is known); (b) the planner closes its regions at a coarse
   scale by default and turns the row link on; (c) a raster tier (`TierStrategy` has none).

## Addendum 2026-11-27 (later): the link programme "G-LIVELINK" (uncommitted)

Valley-scale planner regions, R1 rings after the big ball, today's acceleration. Zero collisions and the
same quality figures in every row.

| Step | Time | Retracts |
|---|---|---|
| As first run (lead arcs on, copied from the job's finish op) | 690 min | 18 919 |
| Lead arcs off, ramp feed = cut feed (settings only) | 251 min | 5 500 |
| Lift over machined ground one cell, not 2 mm | 195 min | 5 496 |
| Lift 0.5 mm (operator ruling) + taut string (upper convex hull of the required heights) | 191 min | 5 493 |
| Link reach 40 mm: the kernel accepts 10 820 of 10 830 links, a later stage cuts them again | 191 min | 6 085 |
| The boundary clip keeps a recorded lifted link whole + sloped link ends + a skim is not a plunge | 112 min | 1 555 |

Land-only raster on remaining stock: 74.7 -> 67.0 -> 67.9 -> 64.7 min (226 -> 64 retracts).

Open after this: (1) 1 555 retracts remain although the kernel reports 9; a later stage still cuts links
(lead arcs, the air-cut bridge, an arc fit that changes a recorded move). (2) The ring pass does not fill
its regions: on the cells the big ball cannot reach, the share over 0.1 mm goes from 93 % to 63 % only;
`valley_rest_window.png` shows whole bands left untouched. This is a coverage defect of the ring pattern in
thin regions, not a link cost. (3) Only Drop Cutter and Waterline read the live stock, and only with no
boundary clip. (4) Pencil and the 2.5D ops do not use the shared link kernel. (5) The R0.5 pencil after the
R1 finish needs a 0.1 mm cell; not run yet. Pictures: `links_side_view.png`, `paths_window_links2.png`.

## Addendum 2026-12-05: committed state

- Committed: `rs_cam_cli variants` (c073291da) and the link programme G-LIVELINK (226db817b).
- The air filter (`filter_air_cuts`) deleted fed lifted links as air; it now keeps a link that the kernel
  recorded (`Produced::airborne_links`). A first blanket exemption of every `Linking` move turned a 19 mm
  rapid of `bore/rest` into a feed; the committed rule is scoped to the record.
- Valley rings with the air-filter fix: 1 334 retracts remain in the export although the kernel keeps all
  but 12 links. The stage that makes them is not found.
- Ring fill in thin regions: one cause found and patched (an inward step of a whole stepover skips the
  strip before a collapse; a half-step fill ring fixes it). On the real job: share over 0.1 mm 32 % -> 22 %,
  but +35 m of path (112 -> 150 min). A second cause leaves rings with an empty inside (paths_window_links3.png).
  NOT committed: `ring_fill_wip.patch` and `ring_fill_wip_test.rs.txt` hold it.
- The planner's valley-scale region is one piece of 40 900 mm2 with 2 263 holes. Recommendation: fill holes
  below an area limit in `maps/tier_islands.rs`; the land-only split (regions closed at 4 mm) already works.
- `variants/` is not committed: `python3 make_set<N>.py` writes it again from the job file.

## Addendum 2026-12-05 (later): hole fill in the planner regions (d19ab812b)

`TierIslandParams::fill_holes_below_mm2` (off by default). R1 rings in the valley-scale planner regions
after the big ball, link programme on, today's machine profile:

| Hole fill limit | Time | Retracts | Over 0.1 mm |
|---|---|---|---|
| none | 112 min | 1 555 | 32 % |
| 25 mm² | (see results/fill25) | | 28.5 % |
| 100 mm² | 102 min | 1 412 | 26 % |
| 400 mm² | 85 min | 1 034 | 22 % |
| 1 600 mm² | 73 min | 721 | 17 % |
| 6 400 mm² (cap 24 or 200: identical) | 59 min | 361 | 13 % |
| 25 600 mm² | 53 min | 5 | 8.2 %, but not valid: the sea and the land close into one square region and the cascade stops at max_rings, leaving a 40 mm square uncut (`rest_fill25600.png`) |
| whole-board R1 rings (today) | 79 min | 125 | 7.2 % |

Open: at 6 400 mm² two land areas get no R1 path although they hold ground the big ball cannot reach
(`paths_fill2.png`); not the region cap. Next: find why; then the planner can default to a hole fill.

## Addendum 2026-12-06: the slope correction was the cause; raw treatment

The two empty land areas at 6 400 mm² come from `ResidualTreatment::SlopeCompensated`: on steep ground it
reads the big ball's residual as small, and gives those cells to the big ball. With `treatment = "raw"`
(variant `n_valley_rings_fill6400_raw.toml`) the land is covered (`paths_fill5_raw.png`):

| R1 pass after the big ball | Time | Retracts | Over 0.05 / 0.1 / 0.2 mm | Collisions |
|---|---|---|---|---|
| 6 400 mm² fill, slope-compensated | 59 min | 361 | - / 13 % / - | 0 |
| **6 400 mm² fill, raw** | **52.0 min** | **53** | **28.0 / 8.1 / 0.9 %** | **0** |
| land-only raster | 64.7 min | 64 | - / 8.8 % / - | 0 |
| whole-board R1 rings (today) | 79 min | 125 | - / 7.2 % / - | 0 |

Finish total: big ball 32.5 + R1 52.0 = 84.5 min, against 6 mm rough 37.9 + R1 78.6 = 116.5 min (-28 %).
Simulation only, today's profile (the a500 times of this batch are not valid: the profile was not read).
Open: small R1 fragments in the sea (probably raw-residual false positives, not checked); planner defaults
(raw, a hole fill, no lead arcs, link reach 40 mm) need the operator's go-ahead; `ref_cache.npz` (25 MB)
is not committed.

## Addendum 2026-12-06 (later): the planner end to end (f15c18842 + be77472b6)

GUI plan on the front setup: tools [7, 4], strategies [scallop, scallop], cusp 0.075 mm, every other dial at
the plan default (cell 0.4, tolerance 0.05, overlap 2.0, raw, hole fill 6 400 mm², Suggest feeds). The two
tiers were copied into the variant file (`$S/e2e/planner_tail.toml`) and run on the same runner:

| | Hand (f6400raw) | Planner |
|---|---|---|
| Big ball | 32.5 min | 34.5 min |
| R1 | 52.0 min, 157.5 m, 53 retracts, F3657 S24000 | 74.5 min, 176.0 m, 178 retracts, F2743 S18000 (Suggest) |
| over 0.05 / 0.1 / 0.2 mm | 28.0 / 8.1 / 0.9 % | 21.9 / 6.2 / 0.7 % |

Most of the gap is the Suggest feed; the tighter tier tolerance (0.05 against 0.075) adds 18.5 m and the
better surface. Found and fixed: a re-plan put the chain after "Outline profile with tabs" (be77472b6).
Open: the planner's feed source (Suggest vs the job's finish op) is an operator decision.

## Addendum 2026-12-06 (agents): export retracts, ring fill, strategy per zone

**Export retracts (fixed, 28a993585 G-LINKKEEP).** Segment merge dropped the taut-string vertices of a
lifted link; the merged chord had no `airborne_links` key, so the boundary clip cut it into retracts at each
step of the tier edge. Op 45 of f6400raw: the kernel refused 5 links, the export had 52 lifts; merge off: 5.
Arc fit had the same hazard. Both passes now keep a recorded link whole. Traces: `$S/agent_retracts/`.

**Ring fill (not committed).** On the current recipe the fill adds 1.4 min and 1.6 m and leaves the over-0.1
share at 8.10 % (base 8.11 %). The "rings with an empty inside" (`paths_window_links3.png`) were region
holes from the slope-compensated treatment, not a cascade defect: grey cells > 0.5 mm from any R1 pass,
compensated 16.4 % against raw 0.04 %. Raw is the default since f15c18842. `ring_fill_wip.patch` stays.

**Strategy per zone (no rule; a clear per-tier result).** Matched batches (territory and prior pass fixed,
one tier's operation changed; scripts `make_set_zone1.py`, `zone_time.py`, `zone_analysis.py`,
`zone_tier0.py`; outputs `$S/agent_zone/`):

| R1 tier | Time | Over 0.1 mm |
|---|---|---|
| scallop rings 0.075 | 52.0 min | 8.6 % |
| raster 0.45 | 71.0 | 8.4 % |
| iso-scallop 0.075 | 76.7 | 7.3 % |
| scallop rings 0.05 | 62.1 | 5.1 % |
| unified 0.076 | 103.9 | 5.1 % |
| scallop rings 0.035 | 73.5 | 3.2 % |

| Big-ball tier (its own ground) | Time | Over 0.1 mm |
|---|---|---|
| iso-scallop 0.075 | 32.5 | 5.2 % |
| raster 1.33 | 21.2 | 5.3 % |
| scallop 0.075 | 27.2 | 0.8 % |
| raster 1.00 | 28.3 | 0.9 % |

The filled R1 territory is one region with about 95 % of the moves; a per-island choice can gain under
1 min, and 40 mm tiles of the big region favour raster in 3 of 46 (7 % at most). In the R1 tier plain
scallop beats unified by about 40 % at equal quality. The earlier "raster 21 vs rings 32.5" compared raster
with iso rings at a rougher surface. Not known: the big-ball tier under unified, the planner's own cusp
0.03 and grid 0.4 / tol 0.05, an unfilled territory, any other relief. An older result on another part
(`SUPERSEDED_CONCLUSIONS.md` row 2) found scallop 2.94x slower than the band mix.

## Addendum 2026-12-06 (evening): formed residual + clip-edge fix; the planner beats the hand recipe

Fixes: 5ff808a10 G-FORMED (`ResidualTreatment::Formed`, opt-in: the residual from the formed surface, the
plan-time form of census.py's grey closing) and 51098ca7a G-CLIPEDGE (the boundary clip deleted the seed
ring's diagonal steps, which lie ON the region edge, and walked a retract for each: 371 lifts where the
kernel refused 14). Binary at 51098ca7a, same runner, R1 file:

| R1 tier | Time | Fed | Retracts | over 0.05 / 0.1 / 0.2 % |
|---|---|---|---|---|
| hand recipe (raw, cell 0.25, tol 0.075, F3657) | 51.0 min | 157.7 m | 7 | 28.0 / 8.1 / 0.9 |
| planner raw, Suggest F2743 | 70.3 | 175.2 | 9 | 21.9 / 6.2 / 0.7 |
| planner formed, Suggest F2743 | 60.3 | 149.0 | 16 | 22.4 / 5.7 / 0.7 |
| **planner formed, Set F3657 S24000** | **50.4** | **149.0** | **16** | **22.4 / 5.7 / 0.7** |

The planner's big-ball tier is 34.5 min (continuous scallop) against the hand 32.5. Total finish with the
planner, formed and Set feeds: 34.5 + 50.4 = 84.9 min at 5.7 % over 0.1 mm, against today's 116.5 min at
7.2 %. Picture `$S/clipedge/cmp.png`: the R1 tier covers the land, the lake and the sea go to the big ball.
Before f15c18842 the planner R1 tier was 74.5 min with 178 retracts. Simulation only.

## Addendum 2026-12-06 (night): the R0.5 pencil rest finish after the R1 finish

R0.5 tapered ball pencil (`detector = "rest_depth"`, reference R1, mvd 0.1) after the as-cut whole-board R1
finish; simulation cell 0.1 mm (base `$S/pencil/base_r01.toml`, set16 recipe). Quality against the relief
(quality.py, 0.1 mm cache `$S/pencil/ref_cache_01.npz`):

| | Pencil time | over MODEL > 0.1 / 0.2 mm | over R1-reach > 0.1 |
|---|---|---|---|
| R1 only | - | 18.65 / 5.23 % | 8.05 % |
| + pencil 1 pass (rest_cell 0.5) | 8.8 min, 5.4 m, 92 retracts | 18.50 / 5.08 % | 7.91 % |
| + pencil 3 passes (rest_cell 0.5) | 16.9 min, 11.4 m, 104 retracts | 18.46 / 5.06 % | 7.89 % |

About 10.6 % of the surface holds stock the R1 cannot reach (over model minus over R1-reach); the pencil
removes 0.15 points of it. At `rest_cell_mm = 0.1` the pencil emits 22.5 mm: 19 590 valley branches are
routed Refused because the reach test subtracts the cutter width twice (the cross-section is measured on the
pencil's own tool-offset surface, then `solve_reach` subtracts the width again); at a 0.5 mm cell the rim is
one cell away and the branches pass (agent trace, `$S/agent_pencil/`, picture `rest_mask_skel.png`). The fix
is in the canonical reach policy (`surface/reach.rs`): needs an operator ruling.
Trap found: `--deviations` measures against the project's FIRST mesh (here the back target), so its `dev`
grid is not the relief; quality.py registers top_z against the relief itself and is the instrument to use.

## Addendum 2026-12-06 (night 2): the operator's acceleration (500/500/270), ridges, cusp sweep

The a500 profile in the scratchpad had been rebuilt with the per-axis array unchanged (a multi-line TOML
array the regex missed), so every "a500" column since the reboot equalled "now". Fixed; numbers below are
at 500/500/270. Front finish, planner recipe (formed, Set feeds: big ball 3999 / 12000, R1 3657 / 24000):

| Cusp | Big ball | R1 | Total | over 0.1 (R1-reach) | flat (<10 deg) over 0.05 / p90 |
|---|---|---|---|---|---|
| as cut 2026-11-25 (6 mm rough + R1 0.075) | 53.0 | 108.6 | 161.6 | 7.2 % | - |
| 0.075 | 32.2 | 65.0 | 97.2 | 5.7 % | 17.1 % / 0.066 |
| 0.05 | 39.0 | 79.4 | 118.4 | 3.0 % | 10.3 % / 0.051 |
| 0.035 | 46.4 | 94.8 | 141.2 | 1.7 % | 6.4 % / 0.041 |
| big ball 0.03, R1 0.075 | 50.0 | 64.9 | 114.9 | 5.3 % | 12.6 % / 0.058 |
| big ball 0.03, R1 0.05 | 50.0 | 79.3 | 129.3 | 2.9 % | 8.8 % / 0.046 |

Ridges: the as-cut file steps over ~0.80 mm on the flat sea (target 0.76), so its flat ridges are the
designed ~0.08 mm cusp; no spacing bug. Ridge height grows with slope (offset rings are spaced in plan, so
the cusp grows ~1/cos^2): over 0.1 mm 3.6 % on 0-10 deg, 9.7 % on 20-30 deg (planner R1). A finer big ball
alone does not pay: an equal 0.05 cusp is better for less time. The big ball's peak cut (planner, after the
18 mm rough at 4.17 mm steps) is ap 5.85 x ae 6.0 mm: a coarser rough makes these deeper.

## Addendum 2026-12-06 (night 3): flush ride vs taut lift (operator: "following terrain in mountains is a lot of accel")

Agent experiment (`$S/agent_flush/`, reverted): ride flush only where the hop's samples lie within X of the
straight chord, else take the taut lift. On the planner R1 tier (cusp 0.05): 723 links; 31 flush (0.24 m,
~0.1 min), 688 lifted taut strings (3.56 m, ~3.2 min at a500, about 4 % of the tier). All 31 flush rides are
within 0.048 mm of a straight line (the flat Z 25.0 face): the material-top test already sends rough terrain
to the taut lift. X = 0.2 and 0.05 gave byte-identical G-code. The big-ball tier is one continuous chain with
no relink links. No change. Picture `side_view.png`. Open (minor): hull vertices are not rounded.
