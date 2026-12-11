# Finish path findings: where the machine time of the two-tier unified finish goes

Date: 2026-12-11. HEAD 230d298aa. Job `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`.
Evidence run: `~/.cache/rs_cam_simperf/mesh/lead_01/`. Read-only study; no code changes and no
rs_cam binary run. Marks: [M] measured from a file, [C] read in code, [I] inferred.

## Recommendation (five lines)

1. Measure the tier 1 territory first. The tier 1 MidSteep region alone takes 1978.5 s, 33% of the 5979 s job. 74% of the tier 1 cut area lies within 2.5 mm of its edge. The rest dial has no effect because `territory_clip = false`. One regeneration with changed dials gives the number, with no code change.
2. Split the landing plunge at the link clearance. The clearance part of the leg is in air and runs at the link feed. The part in stock keeps the plunge feed. This saves about 54 s on tier 1 and needs no feeds ruling. The change is small and stays in `surface_link.rs`.
3. Study the short fragments. 465 tier 1 cut runs are shorter than 3 mm. Their links and plunges take 203.0 s for 49.2 s of cutting.
4. Do not spend effort on the cut feed (8.3 s at F3000), the inter-region routes (12.6 s or less) or the waterline arc ends (4.0 s or less). On an open arc, no choice of entry end keeps climb.
5. The 55% air cut of tier 0 is not verified at the 0.10 mm cell. Measure it before you act on it.

## Premise corrections (read before the list)

- **Q2c. A rule that picks the entry end of an open arc cannot keep climb.** An open waterline arc at fixed Z
  that the tool enters at its other end runs in reverse. The spindle turns in one direction (M3), so climb
  becomes conventional [I, geometry]. Only a closed ring can change its start point and keep its direction.
  A closed-ring rotation saves about 12.5 mm [M `WATERLINE_DIRECTION_REPORT.md`, link_estimate]. The full
  +180.09 mm costs only +4.046 s [M same report]. The item ranks last with any rule. Conventional cutting
  on the open arcs is an operator decision, not a geometry fact.
- **Q2b. "81 of 91 routes take the boundary path" counts candidate evaluations, not retracts.** `route_greedy`
  (`region_routing.rs:400-448`, [C]) calls `choose_link` for each unvisited candidate at each step. Tier 1
  has 14 regions, so 13+12+...+1 = 91 evaluations. The 81 boundary refusals are 81 refused candidates. The
  emitted toolpath has 13 junctions between regions, and together they take 17.8 s. The 6 junctions with G0
  moves take 12.6 s [M, script].

## Ranked candidate changes

| # | Change | Expected saving (derived) | Surface risk | Toolpath moves | Size |
|---|---|---|---|---|---|
| 1 | Make the tier 1 territory smaller. The dials are `territory_clip` (the switch that makes `min_rest_depth_mm` live), `min_rest_depth_mm` against the tier 0 `scallop_height`, the island `overlap_mm` 2.0 and `margin_mm` 0.5. | Not measured. Bounds: tier 1 takes 2345.9 s on 6922 mm² of cut area (0.34 s/mm²) [M]. 343 of 771 rings remove less than 0.1 mm³ each (8.9 of 997.5 mm³) and take 276.0 s [M, sim cell 0.10 mm]. Each 10% less tier 1 area saves about 235 s [I, linear]. | A ridge of tier 0 rest can stay at the tier 1 edge if the overlap is too small. A rest threshold above the cusp height keeps tier 0 cusps. | Yes. Tier 1 cuts a smaller area. **Operator ruling** on the dials. | Dials and one regeneration. No code. |
| 2 | Split the landing leg after a lifted link at `required_tip_z`. A lifted leg starts at `required_tip_z + link_clearance` (doc of the lifted arm, `surface_link.rs`, [C]). The top part, the clearance, runs at the link feed. The part below `required_tip_z` keeps the plunge feed. | 54.2 s with the clearance at 0.5 mm (`MACHINED_GROUND_CLEARANCE_MM`) [M `probe4.py`]. 747 of 814 legs are 0.65 to 1 mm long, so most legs have the 0.5 mm clearance [I]. The mean part in stock is then 0.279 mm [M]. | Low. The feed in stock does not change. Note: the simulation removes only about 0.036 mm³ per plunge at the 0.10 mm cell. Thus the snapshot can overstate the stock at the entry. This study does not resolve that point. | Yes. Each of 814 landing legs becomes two moves. No feeds ruling. | Small: `push_link_landing` (`surface_link.rs:372-386`) and the retract arm (`surface_link.rs:1716`). |
| 3 | Fewer short fragments: merge a short cut run into its neighbour, or link to it without a lift. | Bound: 465 cut runs under 3 mm carry 203.0 s of junction time (links and plunges) for 49.2 s of cutting [M]. The real saving is not known. | A dropped run leaves a patch not finished. A rule must read the rest at the run. | Yes. **Operator ruling.** | Medium to large. The cause of the fragments in the MidSteep scallop region is not read. Study it first. |
| 4 | A higher plunge feed for the tapered ball (feeds rule). | Bound: all tier 1 plunges at F1000 save 98.6 s [M]. After #2, about 44 s is left [I]. A split nearer the entry (fixed 0.15 mm above it) saves 72.9 s, but then the link feed runs in stock [M `probe3.py`]. | Tip load. The plunge rate is the repo rule `material_plunge_base`. The only repo source is Sienci, plunge/feed 0.50 for tapered rows (`planning/extrapolation_2026-09-24/fetch/G10/parts/hobby_NOTES.md:18`). | Feeds only. **Feeds-contract ruling.** | Small code, large review. |
| 5 | Surface links between tier 1 regions in place of the boundary refusal. | 12.6 s or less (the 6 junctions with G0 moves) [M]. | The boundary refusal prevents gouges across excluded islands (`region_routing.rs:632-639`) [C]. | Yes. | Medium. Not worth it. |
| 6 | Waterline open arcs: rotate closed rings, or allow conventional. | Rotation: about 12.5 mm. The full order: 4.046 s [M]. | Conventional cutting on half of the arcs. | Yes. **Operator ruling** for conventional. | Small. Not worth it. |

Negative findings (not candidates):

- **Cut feed.** If every tier 1 cut ran at F3000 or more, the saving is 8.3 s [M]. The app agrees: "+3% at ×1.30" [M stderr]. The cuts are junction-bound. The median cut move is 0.338 mm. 10332 of 64299 tier 1 line-to-line junctions turn 45° or more in XY, and the Z direction reverses at 10286 junctions (6645 on tier 0) [M]. With `junction_deviation` 0.02 mm (`kinematics.rs` `junction_velocity`, [C]), a 30° turn allows 1010 mm/min at 500 mm/s² and 742 mm/min at 270 mm/s² [derived]. This time loss comes from the path shape and the machine. Larger accelerations or a larger junction deviation are machine settings, outside this study.
- **Smoothing within tolerance.** A Laplacian smoothing of the cut vertices, held to 0.015 / 0.03 / 0.05 mm, gives -0.9 / -3.3 / +26.4 s on tier 1 and -0.1 / -1.3 / -0.1 s on tier 0 after one pass. Three passes at 0.05 mm give -12.5 s (tier 1) and -2.1 s (tier 0) [M `smooth_probe.py`]. This is no evidence of a saving. The turns are real path shape, not noise.
- **Tier 0 air cut 55%.** The rough leaves 0.5 mm axially and 491 islands over 0.60 mm [M stderr]. The cell is 0.10 mm and the median bite is about 0.02 to 0.11 mm [M stderr]. A full-board finish must touch the surface. This is an open measurement, not a lever.

## Stop rules for the next step

- Before candidate 1: get an operator ruling on which dials can change. Do not change the planner code for it.
- Before candidate 2 or 3: re-run this script on a fresh run. If the junction split moves by more than 10%, read again.
- Do not state a saving for candidate 3 until the fragment cause is read in `unified_finish.rs` / `surface_link.rs`.

## Evidence (for the lead)

### Method

- Script: `/tmp/claude-1001/s/707812270604/scratchpad/finish_time.py` (output `out.json`), plus
  `feed_probe.py`, `smooth_probe.py`, `probe3.py`, `probe4.py` in the same folder.
- Move i of a toolpath = motion line i of its `job.nc` section after the M3 line. The script asserts the count
  against `move_count` of the tp JSON.
- Time: a copy of the planner in `machine/kinematics.rs` (`effective_accel`, `junction_velocity`,
  `plan_junction_speeds`, `trapezoidal_time`), with junction deviation 0.02 mm, axis accel [500, 500, 270]
  mm/s², rapid 10000 mm/min and a stop at each junction next to a rapid. No jerk term.
- Agreement with the app (`summary.json` `runtime_s`): tier 0 script 1222.49 s, app 1222.18 s. Tier 1
  script 2346.15 s, app 2345.91 s. The difference is less than 0.03% [M].
- Class: tier 1 by the simulation intent of each move (`~/.cache/rs_cam_simperf/wldir/after/intents_s2.json`).
  The tier sections of `wldir/s2/job.nc` and `lead_01/job.nc` are byte-identical (md5), so the intents apply
  [M]. Tier 0 has no intent file. It is classed by G-code only: G0, fed vertical-down (|dz| > dxy), fed
  vertical-up, other fed.
- Removed volume per intent and per ring: `wldir/after/vol_s2.json` (from `sim_vol_by_intent.py`). The cell is
  0.10 mm, and the app itself says that the tier 1 engagement is not measurable at this cell [M stderr].
- App numbers: `summary.json`, `stderr.log`, `stdout.log` of `lead_01`. Script numbers: the files above.

### Totals

| Toolpath | App s | Script s | Moves | Arcs |
|---|---|---|---|---|
| Face 5 | 820.0 | - | - | - |
| 3D Rough ladder 8 > 2 | 1591.2 | - | - | - |
| Finish tier 0 (R2.0) | 1222.18 | 1222.49 | 50048 | 1918 |
| Finish tier 1 (R1.0) | 2345.91 | 2346.15 | 91313 | 11443 |

### Tier 1 by intent [M]

| Intent | Moves | mm | s |
|---|---|---|---|
| finishing_cut | 85459 | 31675.5 | 1823.5 |
| linking (at feed) | 4810 | 4800.5 | 336.5 |
| entry_plunge (F240) | 818 | 642.6 | 161.8 |
| entry_ramp | 167 | 73.4 | 7.7 |
| entry_approach | 7 | - | 2.3 |
| rapid (12 G0 groups) | 49 | 693.3 | 14.5 |

- Link runs: 1304. By length: <1 mm 16 (1.7 s), <3 mm 745 (149.1 s), <10 mm 485 (153.2 s), <25 mm 53 (28.6 s), 25 mm or more 5 (3.9 s). 52 links lift more than 1 mm.
- All link moves at F10000: saves 46.1 s. The number of links is the lever, not the link feed.
- Plunges: 818 vertical legs. 814 follow a link, and 4 follow a rapid. Depth: 750 are under 1 mm (140.6 s), 68 are 1 to 2.5 mm (21.2 s). The mean depth is 0.79 mm. The removed volume is 29.77 mm³ in all, about 0.036 mm³ per plunge, so most of each leg is in air [I].
- Cut runs and the junction time before each: <1 mm 224 runs (99.8 s junction, 12.5 s cut); <3 mm 241 (103.2, 36.7); <10 mm 307 (130.4, 109.6); <30 mm 287 (107.4, 299.4); 30 mm or more 224 (81.4, 1365.4).
- Removed volume: finishing_cut 1039.99 mm³, entry_plunge 29.77, entry_ramp 0.016, linking 0.26 [M vol_s2].

### Tier 1 by region [M]

The junction moves between regions lie inside the move range of the next region (`outside_regions` = 0).
Do not add the per-region link sums to the junction table.

| Region (band) | Area mm² | s | Link s | Plunge s | Cut s |
|---|---|---|---|---|---|
| 5 MidSteep scallop | 6745.4 | 1978.5 | 250.8 (1002 runs, 3331.3 mm) | 120.5 (620 runs) | 1599.2 |
| 0,1,4,7,8 VerySteep waterline | 186+102+80+159+92 | 152.6 | 58.1 (1078.9 mm) | 30.1 | 62.1 |
| 2,3,6,9,10,11,12,13 Shallow raster | 169+115+139+124+373+56+1+101 | 215.2 | - | - | - |

Inter-region junctions: 13, total 17.8 s. The six junctions with G0 moves take 12.6 s together [M].

### Tier 0 [M]

| G-code class | Moves | mm | s |
|---|---|---|---|
| G0 (9 groups) | 24 | 446.4 | 9.9 |
| fed vertical-down | 3404 | 1907.3 | 125.1 |
| fed vertical-up | 3218 | 1839.7 | 111.0 |
| other fed | 43402 | 22674.4 | 976.5 |

- Regions: MidSteep scallop (9872 mm²) 1175.4 s; Shallow raster 29.1 s and 18.1 s.
- Relink (stdout): fragments 117, surface links 107, retract links 7, link rate 0.9386.
- F480 moves: 120 (208.5 mm, 27.2 s). `summary.json` counts 111 plunges. The 9 extra F480 moves are other fed moves at the plunge feed [I]. The mismatch is not resolved.
- Link time cannot be split from cut time without intents. The app reports air cut as 55% of tier 0 runtime [M stderr].

### Feeds [M]

- Tier 1 cut feeds: 240 to 3000 mm/min. 31386.3 mm of cut runs below F3000 and 289.2 mm at F3000. The stated feed is 3678, and `feed_max_rate` is 3000.
- The source of the feeds: "Adaptive feed modulation: cap only (ConstrainedMax, feed scale 1.00; no feed raised)" [M stderr]. Feed optimisation is skipped: "Phase 1 feed optimization only supports fresh stock" [M stdout].
- Mean cut feed by descent angle (tier 1): 0° 1660, ±45° 1461 / 1293, ±60° 1297 / 1201 mm/min. Moves steeper than 75° descend at F240 (58 moves, 33.3 mm, 8.3 s).
- Tier 0: 7754 moves are at F3000, most of them near horizontal. The mean feed is 2415 at 0°, and 1317 to 1637 on slopes from 45° to 75° down [M `feed_probe.json`].

### Tier overlap

- 0.5 mm cells touched by cuts: tier 0 36883, tier 1 27687, both 25478 [M]. Tier 0 covers the full board,
  so any tier 1 cell overlaps it. This number is not waste.
- Tier 1 regions: 14, total 8441.6 mm². Tier 0 regions: 3, total 10312.1 mm² [M tp JSON].
- An erosion of the tier 1 cut cells by 2.5 mm (`overlap_mm` 2.0 + `margin_mm` 0.5) leaves 1814.75 of
  6921.75 mm² [M]. So 74% of the tier 1 cut area lies within 2.5 mm of the edge of the tier 1 cut area. The
  territory is a set of narrow bands [I]. The share that the dilation adds is not known without the raw tier map.
- `territory_clip = false` on both tiers [M job]. With it false, `min_rest_depth_mm` has no effect
  (`compute/toolpath_stats.rs:1629-1634`, [C]). Tier 1 `min_rest_depth_mm` is 0.02, below the tier 0
  `scallop_height` of 0.03 [M job]. The doc comment records a T4 arm that moved the value above the coarse
  cusp height and got a byte-identical toolpath, because the clip was off [C].
- Tier 1 boundary: `planned_tier_regions`, tier 1, cell 0.4, tolerance 0.15, margin 0.5, `slope_compensated`,
  island `overlap_mm` 2.0, `max_regions_per_tier` 24 [M job]. `route_greedy` gets `machining_boundary` from
  `inputs.boundary` (`compute/execute/finish_3d.rs:173`) [C]. That this is the planned tier region set is [I].

### Waterline arcs (Q2a)

- 202 fragments in five waterline regions: 26 closed and 176 open arcs [M WATERLINE_DIRECTION_REPORT.md part 3].
  The cause: `cut_very_steep` passes the region polygon to the waterline (`band_kernels.rs:133-143`,
  `Some(region_set)`), and the region edge cuts the rings [C, as cited in that report].
- The waterline regions take 58.1 s of link time, 17% of the 336.5 s tier 1 link time [M].
- The relinker is forward-only and reverses no fragment. It rotates only `ClosedLoop` fragments
  (`surface_link.rs`, per the report) [C as cited].

### Other programs (Q4)

The repo holds no source on how Fusion, FreeCAD or Kiri:Moto link finish passes or order waterline arcs.
`WATERLINE_DIRECTION_DESIGN.md:12` states that the repo has no waterline source. The FreeCAD routed keep-down
link (`planning/adaptive_research_2026-10-23/R1_freecad_adaptive.md:292-304`) is for adaptive roughing only.
Ramp and plunge feed defaults (Vectric, Carbide Create, Fusion, Sienci) are in `hobby_NOTES.md:18-20`.

### Commands and inputs

- `python3 finish_time.py out.json`; `python3 feed_probe.py`; `python3 smooth_probe.py`; `python3 probe3.py`; `python3 probe4.py`
  (all in `/tmp/claude-1001/s/707812270604/scratchpad/`).
- Inputs: `lead_01/{job.nc, summary.json, stderr.log, stdout.log, tp_8_*.json, tp_9_*.json}`,
  `wldir/after/{intents_s2.json, vol_s2.json}`.
