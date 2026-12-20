# Tier 3: why a 3-tier ladder leaves twice the stock of a 2-tier ladder (2026-12-21)

Diagnosis only. No production code changes. HEAD da4ed5efd, CLI
`rs_cam_cli_da4ed5efd`, batches i (0.2 mm dev cell) and j (0.1 mm) of
`planning/rivmap_block_job/wide_finish_sweep_2026-12-19/`.

## Short answer

The extra stock is **not** in a gap between bands, and the ring cascade does
**not** drop it. It lies in cells that the tier map gives to a fine tier
(R1.5 or R1), but that **no fine tier owns**. `extract_tier_islands` builds the
raw mask of fine tier k as `label == k`. A 3-tier ladder cuts the one fine
band of a 2-tier ladder into two interleaved labels. Each label alone is
speckle (19002 and 9397 raw islands in i). The min-area filter and the cap of
24 islands per tier then drop most of it. A dropped cell goes to tier 0 (the
coarsest tool), never to a finer fine tier that can hold it. Tier 0 (R2 in i,
R1.5 in j) cannot reach those cells, so they stay uncut.

## Instruments

| File | Does |
|---|---|
| `tier3/tier3_regions_instrument.rs` | An ignored test. It calls `preview_multitool_plan` and `planned_tier_boundary_polys` with the dials of the job, writes the tier map, the per-tier cap report, the owned masks and the machining polygons. It runs `generate_scallop_rings` on each region and counts the G-RINGCAP warnings. To run it, I copied it to `crates/rs_cam_core/tests/`, built it in release, and deleted the copy. `crates/` is clean. |
| `tier3/devmap.py` | Loads the uncut (>0.2 mm, rim 3 mm eroded) and the R1-reach masks of a variant (the frame of `extract.py`). |
| `tier3/classify.py` | Registers the setup frame on the dev grid and classifies the extra uncut cells by label and by tier region. Writes `tier3/classify_<variant>_<flip|noflip>.json`. |
| `tier3/figs.py` | Draws the figures and measures the ring sweep. Writes `tier3/ringsweep_<variant>.json`. |

Frame. Setup "3 Front" is `FaceUp::Bottom`: setup (x, y) = stock (x, 400 − y)
(`compute/transform.rs`, `transform_point`). The dev grid is in the stock
frame, so setup y = row × cell. Control: with the other registration
(`classify_i_r2_r15_r1_noflip.json`) only 2406 mm² of the extra stock is in
the 2-tier R1 region, against 5855 mm² with the correct registration.

## Q1. Where is the extra stock? (i_r2_r15_r1 minus i_r2_r1)

![board](figs/tier3_i_r2_r15_r1_board.png)
![zoom](figs/tier3_i_r2_r15_r1_zoom.png)

Red: uncut > 0.2 mm only in the 3-tier ladder. Blue: tier 1 (R1.5) machining
set. Green: tier 2 (R1) machining set. Orange: a fine-label cell that no fine
region contains. Thin black line: the outline of the 2-tier R1 machining set.

Data: `tier3/classify_i_r2_r15_r1_flip.json`.

| Extra uncut stock (mm²) | uncut > 0.2 | R1-reachable > 0.2 |
|---|---|---|
| Total | 5930 | 3767 |
| In the 2-tier R1 machining set | 5855 (99 %) | 3725 |
| Outside every 3-tier machining region | **4244 (72 %)** | **3135 (83 %)** |
| of which label 1 (R1.5 holds) | 977 | 578 |
| of which label 2 (only R1 holds) | 2696 | 2372 |
| Inside a 3-tier machining region | 1686 | 632 |
| of which label-2 cells in the R1.5 band only | 643 | |
| of which in the R1 (tier 2) set | 827 | 354 |

Label coverage (tier map, 0.4 mm cell, sampled on the dev grid):

| Label | Label area | In a fine machining set | Tier 0 only |
|---|---|---|---|
| 3-tier label 1 (R1.5) | 11691 | 6463 | **5227 (45 %)** |
| 3-tier label 2 (R1) | 17407 | 11454 | **5954 (34 %)** |
| 2-tier label 1 (R1) | 29098 | 26376 | 2722 (9 %) |

Verdict: the extra stock is **outside** the uncut regions, but not in a gap
between two bands. It is in the territory that the 2-tier ladder machines
with R1 and that the 3-tier ladder leaves to R2. The figures show it: in the
zoom, the red valley floors at x 280..300 and x 340..370 lie in orange cells,
inside the black 2-tier outline and outside every blue or green region.

## Q2. Inside a region: do the rings cover it?

Each region is swept. A region cell counts as swept when a kept ring point is
within one flat stepover (`tier3/ringsweep_<variant>.json`).

| Variant, op (tool) | Regions | Region area | Unswept | Rings | Ring drops |
|---|---|---|---|---|---|
| i_r2_r15_r1, 45 (R1.5) | 24 | 13134 | 0 | 412 | 0 |
| i_r2_r15_r1, 50 (R1) | 24 | 32860 | 0 | 1032 | 1 inverted loop (region 23) |
| i_r2_r1, 45 (R1) | 24 | | | 1690 | 0 |
| j_r15_r1_r05, 45 (R1) | 24 | 5943 | 0 | | 0 |
| j_r15_r1_r05, 50 (R0.5) | 24 | 13080 | 0 | | 2 G-RINGCAP (region 19) |
| i_r3c_r2_r1, 50 (R1) | 24 | | | | 2 panic warnings |

The cascade does not stop early and does not lose regions. The residual
extra stock inside a 3-tier region (1686 mm² in i) has two parts:

- 643 mm²: label-2 cells inside the R1.5 band and outside the R1 band. R1.5
  cuts them but cannot hold them. That follows from the label-2 drop above.
- 827 mm²: inside the R1 set. This is 14 % of the extra stock. I did not
  trace it. Open point.

## Q3. Why does R2→R1.5→R1 leave a band that R2→R1 covers?

Dials (from `mkv.py`, same on each fine tier): `overlap_mm` 2.0,
`rim_erosion_mm` 0, `fill_holes_below_mm2` 6400, `coarseness` 1.0,
`max_regions_per_tier` 24, `max_close_raises` 0. Derived per tier (from the
cap report of the instrument): close radius = cusp radius × 0.5, min area =
(2 × cusp radius)² × 4.

Cap report (`tier3_regions_instrument.rs` output, tier map cell 0.4 mm):

| Variant, tier (tool) | Label area | Raw islands | After close | After min area | Kept | Cap drop | Owned |
|---|---|---|---|---|---|---|---|
| i_r2_r1, 1 (R1) | 30847 | 7536 | 3499 | 63 | 24 | 983 | 40069 |
| i_r2_r15_r1, 1 (R1.5) | 12212 | 19002 | 6953 | 81 | 24 | 2775 | **3846** |
| i_r2_r15_r1, 2 (R1) | 18635 | 9397 | 5923 | 162 | 24 | 4803 | 12460 |
| i_r3c_r2_r1, 1 (R3c→R2) | 15584 | 16762 | 1829 | 68 | 24 | 5032 | 13088 |
| i_r3c_r2_r1, 2 (R1) | 29590 | 7166 | 3367 | 66 | 24 | 1091 | 37233 |
| j_r1_r05, 1 (R0.5) | 14891 | 14563 | 14563 | 547 | 24 | 3957 | 4514 |
| j_r15_r1_r05, 1 (R1) | 10679 | 17489 | 11955 | 113 | 24 | 1906 | **1314** |
| j_r15_r1_r05, 2 (R0.5) | 13724 | 12031 | 12031 | 514 | 24 | 3662 | 4445 |

Every fine tier of every variant hits the cap of 24. In the 2-tier i ladder,
the R1 label is one band. The close and the hole fill join it, and the owned
area (40069) is larger than the label (30847). In the 3-tier i ladder, the
same band is two labels. On a valley wall the R1.5 cells and the R1 cells
alternate. Each label alone is speckle that the close (0.75 and 0.5 mm) does
not join. The R1.5 tier owns 3846 of 12212 mm². The cap drops 2775 mm², and
the min-area filter drops most of the rest (owned + cap drop = 6621 mm²; the
close changes the area, so the split is approximate).

The reach rule is the second half of the cause
(`crates/rs_cam_core/src/maps/tier_islands.rs`, `extract_tier_islands`,
line ~938): `raw_mask = base_labels == tier`. Tiers run finest first. The
`allowed` mask removes the cells that a finer tier owns. A cell that tier k
drops is owned by no fine tier and falls to the complement, that is tier 0,
whose op has no boundary. The finer tier never sees a dropped label-1 cell,
although the finer tool holds it. The coarser fine tier never sees a dropped
label-2 cell, although it cuts it better than tier 0.

R3c→R2→R1 (i) shows less loss (4950 mm² uncut) because its R1 label is again
one wide band (29590 mm², owned 37233).

## Q4. j_r15_r1_r05 (R1 tier 12.6 min)

![board j](figs/tier3_j_r15_r1_r05_board.png)

Control: j_r1_r05 (same R0.5, tier 0 = R1). The two tier 0 tools differ, so
this control shows where the 3-tier ladder leaves stock, not a like-for-like
band. Data: `tier3/classify_j_r15_r1_r05_flip.json`.

| j_r15_r1_r05 (mm²) | uncut > 0.2 | R1-reachable > 0.2 |
|---|---|---|
| Extra against j_r1_r05 | 5878 | 3028 |
| Outside every 3-tier machining region | **5578 (95 %)** | **2860 (94 %)** |
| of which label 1 (R1 holds) | 1750 | 876 |
| of which label 2 (only R0.5 holds) | 2841 | 1704 |

| Label | Label area | In a fine machining set | Tier 0 only |
|---|---|---|---|
| label 1 (R1) | 10184 | 2259 | **7926 (78 %)** |
| label 2 (R0.5) | 11405 | 3226 | 8178 (72 %) |
| j_r1_r05 label 1 (R0.5) | 12571 | 2471 | 10099 (80 %) |

The R1 tier owns 1314 mm² (12 % of its label) in 24 small patches. That is
why it runs 12.6 min. The figure shows the R0.5 tier also spends many of its
24 regions on the board rim strip and the river-edge strip: they are the
largest islands, so the cap keeps them first. The same starvation also hits
the 2-tier j_r1_r05 (80 % of the R0.5 label is tier 0 only), but there tier
0 is R1, which cuts most of those cells to within 0.2 mm.

## Cause

`extract_tier_islands` gives each fine tier the cells of its own label only
(`label == k`) and sends every cell that the min-area filter or the cap of
24 drops to tier 0. A ladder with two fine tools splits the fine band into
two interleaved labels. Each label alone is speckle, so the filter and the
cap drop 45 % (R1.5) and 34 % (R1) of the fine label area in i, and 78 % of
the R1 label in j. Tier 0 cannot reach those cells.

## Defect?

Yes. A safety rule of the ladder fails: adding an intermediate tool between
tier 0 and the finest tool must not shrink the area that some fine tool
machines. Here it shrinks the fine-owned area from 40069 mm² (i_r2_r1) to
3846 + 12460 = 16306 mm² (i_r2_r15_r1), and the uncut area doubles
(4590 → 10004 mm²). The ring cascade is correct; it machines what it gets.

## Owner

`crates/rs_cam_core/src/maps/tier_islands.rs`, `extract_tier_islands`
(the raw mask and the drop rule). Not `finish/scallop/`.

## Proposed fix

1. Hand down. A cell that a fine tier k does not own (dropped by the min
   area or the cap) and that a finer tier holds goes to the finer tier. In
   code: extract the fine **territory** first, as one band `label >= 1`, with
   the close, the hole fill, the min area and the cap of the finest tier.
   That is the same territory the 2-tier ladder gets. Then, inside that
   territory, run tiers 1..n−1 coarse to fine: tier k owns its large
   `label == k` islands (min area, cap) from the cells that no coarser fine
   tier took and that tier k holds (`label <= k`). The finest tier owns the
   remainder of the territory. A label-1 cell that tier 1 drops then goes to
   the finest tool, not to tier 0.
2. Budget. The cap of 24 keeps the largest islands. The rim strip and the
   river-edge strip use slots. Keep the cap, but apply it to the territory
   (one band) and not to the speckled label of each tier.
3. Report the hand-down in the cap report (area handed to a finer tier,
   area to tier 0) so the dropped area is visible in the trace.

This is a change of the planned regions. All multi-tier jobs move. The
2-tier ladders also move where the fine label is speckle (j_r1_r05).

## Red sentry design

Name: `tier_islands_intermediate_tool_does_not_shrink_fine_territory`
(in `maps/tier_islands.rs` tests).

- Fixture: a synthetic `TierMap`, 3 tiers, cell 0.4 mm, 200 × 200 cells.
  A fine band of 60 × 160 cells in the middle; the rest label 0. Inside the
  band, 4 × 4-cell blocks (2.56 mm²) of label 1 and label 2 in a
  checkerboard, with a 1-cell line of label 0 between all blocks. Cusp radii
  of R1 and R0.5 (cusp 1.0 and 0.5). `label_components` is 8-connected
  (`finish/finish_planner.rs`), so the label-0 lines keep two diagonal
  blocks of one label apart: their nearest cells are 2√2 = 2.83 cells apart,
  more than two close radii of either tier (2 × 1.25 cells for R1). Each
  block is under the derived min area of its tier (16 and 4 mm²). Assert
  these preconditions in the test from the cap report (`islands_after_min_area
  == 0` for both tiers at HEAD).
- Control: the same map with labels 1 and 2 merged to 1 (2 tiers, cusp of
  the finest tool).
- Assert 1: `owned(tier 1) ∪ owned(tier 2)` of the 3-tier map is at least
  the owned set of tier 1 of the 2-tier control (cell count, no tolerance).
- Assert 2: no cell with label ≥ 1 inside the fine band is owned by no fine
  tier.
- Assert 3: with 30 separate small blobs of label 1 next to label-2 area
  (more than the cap of 24), every label-1 cell is owned by tier 1 or
  tier 2.

At HEAD, Assert 1 and 2 are red: each label alone is a field of 16-cell
specks that the close does not join, so both tiers drop the band and it
falls to tier 0. In the control the close of the finest tier (0.25 mm =
0.625 cells, 1.25 cells across) bridges the 1-cell label-0 lines, and the
band is one island.

## Open points

- 827 mm² of the extra stock in i is inside the R1 (tier 2) machining set.
  I did not trace it.
- i_r3c_r2_r1 op 50 logs 2 panic warnings. I did not trace them.
- The j control has a different tier 0 tool, so the j numbers show where the
  stock is, not how much the fix recovers. A re-run of batch j after the fix
  is the measure.
