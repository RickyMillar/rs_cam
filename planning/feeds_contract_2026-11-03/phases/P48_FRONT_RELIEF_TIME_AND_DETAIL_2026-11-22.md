# P48: the front relief, time against detail (2026-11-22)

Operator request (2026-11-22, away all day): look at what the roughs leave before
the front finish, then find more detail for a similar time, or less time for the
same detail. Cache the stock before the finish. No code changed in P48. One job
setting changed in `nz_wanaka_21_lead_proposal.toml`. The operator file is not
changed (sha256 `ee6869be015b633b...`).

## Instruments (folder `p48/`)

- `front.py`: the stock that the front G-code leaves, against
  `relief_sheet_s1.stl` (flipped by the `FaceUp::Bottom` row). Cell 0.2 mm. The
  front G-code X, Y are the node coordinates: the finish tips sit on the target
  with p5 0.000 mm; a shift of (18.5, 8.5) gives p5 -2.97 mm. `replay` keeps a
  snapshot after each op; `replay_from` starts from a snapshot (the cache).
- The cache: `p48_base.npz` in the scratchpad; `s2` is the stock after "Front
  bulk rough 18 mm", `s3` the stock after "Front 3D rough" (before the finish).
- `ideal.py`: the best surface the R1 tapered ball can leave (morphological
  opening of the target by the tool shape). "Above the tool limit" is the
  stock less this surface.
- `optime.py`: the time of each op by `rs_cam_cli nc-time --machine
  shapeoko_pro_xxl_scylla`. On the whole front file it gives 9 370 s; the
  project run gives 9 353.1 s.
- `variant.py`, `screen.py` (finish ops alone, modulation off, 49 s a run),
  `full.py` (the whole front setup, cap-only, 255 s a run), `fin_eval.sh`,
  `rough_eval.py`, `maps.py`, `compare.py`, `reach.py`. Specs in `specs/`.

## Base (the proposal before P48)

Front 9 353.1 s. Per op (nc-time): face 282, engrave 35, bulk rough 612, 3D rough
1 887, scallop finish 5 883, profile 676. The finish is 63 % of the front.

| Stage | Wood left over the relief |
|---|---|
| after "Front 3D rough" | mean 1.273, p50 1.056, p90 2.319, p99 3.461 mm |
| after "Front scallop finish" | mean 0.090, p50 0.046, p90 0.183, p99 1.043 mm; > 0.5 mm on 2.3 % |

## Finding 1: the finish leaves a lip on the relief edge wall (job setting)

The relief is a recessed panel. Its edge is a wall of about 6 mm (Z 25 to about
18.5) over 3 mm. The finish had `containment = "inside"` on the `edge_outer`
boundary, so the tool disc stayed inside the boundary and did not reach the
wall. Of the wood left more than 0.5 mm above the R1 tool limit (1 847 mm2),
1 802 mm2 is within 3 mm of the relief edge. The section at Y 200 shows steps
up to 1.5 mm at the top of the wall (`p48/compare_finishes.png`).

With `containment = "center"`:

- the edge band wood over 0.5 mm goes from about 1 940 to 183 mm2 (all four sides);
- the finish time goes from 5 883 to 5 239 s (rapids 16.5 m to 4.0 m);
- the replay finds no cut outside the relief (0 cells).

The proposal now has `containment = "center"` on "Front scallop finish". The
whole front setup of the proposal: 8 709 s (was 9 353.1 s), 0 collisions, the
same warnings as before.

## Finding 2: the 3D rough leaves terraces in the river valleys (load only)

"Front 3D rough" (6 mm flat, depth per pass 5.532 mm) cuts levels at 19.47 and
13.94. The valleys between them stay at Z 19.5 (8 912 mm2 of stock at that one
level), up to 2.5 mm over the relief where the 6 mm tool fits. The run already
warns `geom.rough_left_stock` (1 548 places). The R1 finish then cuts up to
4.6 mm deep there (force reading 4.63 mm; deflection 0.018 mm against 0.2 mm).

| 3D rough | rough time | left > 2 mm | above the 6 mm limit > 1 mm |
|---|---|---|---|
| depth per pass 5.532 (proposal) | 1 887 s | 16 992 mm2 | 12 116 mm2 |
| depth per pass 2.766 | 2 451 s | 12 704 mm2 | 7 077 mm2 |

The finish path does not depend on the rough, so the finish time does not
change. A smaller depth per pass lowers only the finish load. Not applied.

## Time against detail (center containment, R1 tapered ball)

| Scallop height | Finish time | Front total (est.) | Mean left | Left > 0.1 mm | Left > 0.5 mm | > 0.1 mm above the tool limit |
|---|---|---|---|---|---|---|
| 0.10 inside (base) | 5 883 s | 9 353 s | 0.090 | 23.9 % | 2.28 % | 13.7 % |
| 0.07 | 6 030 s | 9 500 s | 0.058 | 16.9 % | 0.41 % | 6.1 % |
| **0.075** | **5 809 s** | **9 280 s** | **0.060** | **18.1 %** | **0.42 %** | **7.3 %** |
| **0.10 (proposal now)** | **5 239 s** | **8 709 s** | **0.069** | **21.8 %** | **0.52 %** | **11.5 %** |
| 0.13 | 4 924 s | 8 394 s | 0.080 | 28.7 % | 0.64 % | 19.0 % |
| 0.15 | 4 793 s | 8 263 s | 0.087 | 32.0 % | 0.79 % | 22.9 % |

The tool limit itself (R1 everywhere it fits): left > 0.1 mm on 7.6 %, > 0.5 mm
on 0.21 %. "Front total" = 8 709 s + (finish time - 5 239 s).

- More detail for the same time: h 0.075 (5 809 s against 5 883 s).
- Less time for better detail: h 0.10 (the proposal now), -644 s.
- Fastest at about the old mean: h 0.13, -959 s, but more cusp area.

## Tried and refused

| Lever | Result |
|---|---|
| R3 ball (6 mm) everywhere + R1 on tier 1 islands (`planned_tier_regions`, ladder [7, 4]) | R3 3 676 s + R1 13 286 s: the islands cover most of the relief and fragment. A 6 mm ball leaves > 0.1 mm on 35 % of the relief; this terrain is finer than R3. |
| Feed 3 657 mm/min at 24 000 rpm (Suggest now picks the 2.0 mm row `spetool-tapered-hardwood-parallel-2000-2f`; the stored feed is from a 1.587 mm row) | 5 331 s against 5 239 s: no gain. The finish is bound by the Z acceleration (270 mm/s2) on terrain, not by the feed. |
| `continuous = true`, `segment_merge_tolerance` 0.05, arc fitting 0.02, `direction = "inside_out"`, `tolerance` 0.02 / 0.1 | 5 199 to 5 303 s: no useful change. |
| V20 pencil after the R1 (`detector = "rest_depth"`, reference the R1) | Full: 83 m, 5 371 s. Valleys over 0.3 mm only: 761 s, left > 0.1 mm 21.8 % to 21.6 %, new gouges down to -1.16 mm. The pencil also warns `compat.tool_kind_refused` (it needs a ball). The ideal V20 reaches 7 210 mm2 more than the R1, but this op does not deliver it. |
| Flat-area finish on the lakes | The lakes are not flat: 2.5 % of the relief is under 0.5 degrees. |

## Open

- Small peaks of the mesh are clipped by 0.1 to 0.7 mm over 17 mm2 (base and
  every variant; needle tips of the STL). Not investigated further.
- `containment = "inside"` on a 3D finish whose boundary is the part edge leaves
  the edge band uncut and gives no finding. A candidate for a warning.
- The operator picks the scallop height (0.075 or 0.10 or 0.13).
