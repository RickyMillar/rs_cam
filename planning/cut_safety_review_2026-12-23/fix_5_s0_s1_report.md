# Repair 5, stages S0 and S1: a 3D Rough takes no layer deeper than one pass

Status on 2026-12-24: S0 is complete and waits for the lead review. S1 is not started. No file under `src/` is changed.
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
4. No case on remaining stock is red, so S4 turns no row.
5. The standing wood is only an upper bound. The test does not accept more wood because it is in `left_stock`. This is stricter than the design.

## Limits of the cases

- `small, centre cutting` with Geodesic Adaptive depends on a tie of the drop cutter on the diagonal of a wall triangle. With the other diagonal it read 3.34 mm. `slot 6 mm` shows the same cause.
- `island` is smaller than in `findings_D.md`, to keep the test below 60 s.
- `sweep wall, wide stock` is a new case that I found.

## Not run

- viz `--lib`, the workspace clippy and the other core tests: S0 changes only test files.
- The exact P44 lib path on the points. The session form of the case reads 3.00 mm; the lib test reads 3.52 mm.
- The 12.544 mm of `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` on the points.
