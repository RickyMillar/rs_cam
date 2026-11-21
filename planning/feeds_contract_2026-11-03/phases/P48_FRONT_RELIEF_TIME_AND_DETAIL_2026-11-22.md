# P48: the front relief, time against detail (2026-11-22)

Operator request (2026-11-22, away all day): look at what the roughs leave before
the front finish, then find more detail for a similar time, or less time for the
same detail. Cache the stock before the finish.

Result: one job setting in the proposal, two core defects found and fixed, and a
table of options for the operator. The operator file is not changed (sha256
`ee6869be015b633b...`).

| Commit | What |
|---|---|
| `ba74376e1` | this note (first form), the instruments, `containment = "center"` on "Front scallop finish" |
| `bd7769144` | core: the cycle-time walk plans the junction speeds (Finding 4) |
| `556e7ab5b` | core (SAFETY): each chord of a lead over a surface probe holds the leave (Finding 3) |

## Instruments (folder `p48/`)

- `front.py`: the stock that the front G-code leaves, against
  `relief_sheet_s1.stl` (flipped by the `FaceUp::Bottom` row). Cell 0.2 mm. The
  front G-code X, Y are the node coordinates: the finish tips sit on the target
  with p5 0.000 mm; a shift of (18.5, 8.5) gives p5 -2.97 mm. `replay` keeps a
  snapshot after each op; `replay_from` starts from a snapshot (the cache).
- The cache: `p48_base.npz` in the scratchpad (not in git; 0.2 mm float32).
  `s2` = the stock after "Front bulk rough 18 mm", `s3` = after "Front 3D rough".
  Rebuild: `python3 front.py replay <front .nc of the proposal> <out.npz>`
  (about 15 minutes; the G-code of the `c708f25c2` run was used).
- `ideal.py`: the best surface the R1 tapered ball can leave (morphological
  opening of the target by the tool shape). "Above the tool limit" = the stock
  less this surface.
- `optime.py`: the time of each op by `rs_cam_cli nc-time --machine
  shapeoko_pro_xxl_scylla`. `variant.py`, `screen.py` (finish ops alone,
  modulation off, 49 s a run), `full.py` (the whole front setup, cap-only, about
  255 s a run), `fin_eval.sh`, `rough_eval.py`, `maps.py`, `compare.py`,
  `reach.py`. Specs in `specs/`.

## Base (the proposal before P48)

Front 9 353.1 s on the old binary, 9 331 s on the binary of `556e7ab5b`. The
scallop finish is 63 % of the front.

| Stage | Wood left over the relief |
|---|---|
| after "Front 3D rough" | mean 1.273, p50 1.056, p90 2.319, p99 3.461 mm |
| after "Front scallop finish" | mean 0.090, p50 0.046, p90 0.183, p99 1.043 mm; > 0.5 mm on 2.3 % |

## Finding 1: the finish leaves a lip on the relief edge wall (job setting, applied)

The relief is a recessed panel. Its edge is a wall of about 6 mm over 3 mm. The
finish had `containment = "inside"` on the `edge_outer` boundary, so the tool
disc stayed inside the boundary and did not reach the wall. Of the wood left more
than 0.5 mm above the R1 tool limit (1 847 mm2), 1 802 mm2 is within 3 mm of the
relief edge. The section at Y 200 shows steps up to 1.5 mm at the top of the
wall (`p48/compare_finishes.png`).

With `containment = "center"`: the edge band wood over 0.5 mm goes from about
1 940 to 183 mm2 (all four sides); the replay finds no cut outside the relief.
The proposal has it. Front on the new binary: 8 685 s against 9 331 s,
0 collisions, 0 rapid collisions.

## Finding 2: the 3D rough leaves ladder terraces (load only, not applied)

"Front 3D rough" (6 mm flat, depth per pass 5.532 mm) cuts levels at 19.47 and
13.94. The valleys between them stay at Z 19.5 (8 912 mm2 of stock at that one
level), up to 2.5 mm over the relief where the 6 mm tool fits. The R1 finish
cuts up to 4.6 mm deep there (force reading 4.63 mm; deflection 0.018 mm
against 0.2 mm).

The product report (`geom.rough_left_stock`, full text read): 3 298 level areas
with stock and no cut; 3 051 under Min Region Cut Length (15 mm), 247 where the
geodesic field does not fit; 1 555 still hold stock on 3 388 mm2 of tool-centre
area, the tallest 3.86 mm over its level floor; 1 929 short cut groups dropped.

| 3D rough | rough time (old binary) | above the 6 mm limit > 1 mm |
|---|---|---|
| proposal (depth 5.532, Min Region Cut Length 15) | 1 887 s | 12 116 mm2 |
| depth per pass 2.766 | 2 451 s | 7 077 mm2 |
| Min Region Cut Length 5 | 2 522 s | 10 874 mm2 |
| Min Region Cut Length 0 | 3 727 s | 9 573 mm2 |

So the dropped short groups hold about 2 500 mm2 of the 12 116; the rest
(about 9 600 mm2) are ladder terraces between levels, which a level rough
leaves by design. Every arm costs 560 to 1 840 s. The finish path does not read
the rough, so the finish time does not change; these arms change only the
finish load. Not applied. The 6 mm bar of this table is strict: it counts a
terrace between levels as a miss.

## Finding 3 (SAFETY, fixed in `556e7ab5b`): the lead chords cut into the relief

The replay showed the finish up to 0.71 mm under the relief on 17 mm2 (needle
peaks of the mesh), the base included. The cause: `apply_lead_in_out` lifted each
lead sample to the probe, but the straight chords between samples (about one
lead radius, 2 mm) passed through peaks between them. With leads off: 0.0 mm2.
With more ring starts (`intra_pass_hookup_mm = 0`): 50.7 mm2, -0.90 mm. No
warning named it: every 3D finish op is `ModelGougeRule::Exempt`.

The fix sends every lead chord through the P40 kernel. Real job, leads on, after
the fix: 0.0 mm2, deepest -0.034 mm (the chord tolerance), the same detail. Open:
the 3D finish ops still have no model gouge guard.

## Finding 4 (fixed in `bd7769144`): a higher feed gave a longer cycle time

The first form of this note said the finish is bound by the Z acceleration
because a 58 % higher feed gave no gain. That was wrong. The cycle-time walk had
no reachability pass: a move into a sharp corner had to slow to the corner speed
inside its own 0.2 mm, and the trapezoid of that move was non-physical. A 26
degree zigzag of 0.2 mm moves took 17 s at F3000 and 25 s at F8000; the front
finish 87 min at F2317 and 106 min at F5000. After the fix the zigzag gives 40,
18, 15, 14, 14 s at F1000 to F8000. The fix also moved link decisions: "Front 3D
rough" went from 57 805 to 67 001 moves (it leaves the same wood: > 2 mm on
16 948 against 16 992 mm2). Both setups: 0 collisions, 0 rapid collisions,
one-pass replay class 0 (bars 4.666 and 6.032) on old and new G-code. "1 Back"
9 701.4 s (was 9 768.8 s).

## Time against detail (binary of `556e7ab5b`, whole front setup, cap-only)

Detail from the replay on the cache (`s3`), center containment, R1 tapered ball.

| Finish | Finish time | Front total | Mean left | Left > 0.1 mm | Left > 0.5 mm |
|---|---|---|---|---|---|
| today: inside, h 0.10, 2 317 mm/min | 5 746 s | 9 331 s | 0.090 | 23.9 % | 2.28 % |
| **proposal: center, h 0.10, 2 317** | **5 100 s** | **8 685 s** | **0.069** | **21.8 %** | **0.52 %** |
| center, h 0.075, 2 317 | 5 651 s | 9 236 s | 0.060 | 18.1 % | 0.42 % |
| center, h 0.13, 2 317 | 4 799 s | 8 384 s | 0.080 | 28.7 % | 0.64 % |
| center, h 0.10, 3 657 at 24 000 rpm | 4 274 s | 7 859 s | 0.069 | 21.8 % | 0.52 % |
| center, h 0.075, 3 657 at 24 000 rpm | 4 701 s | 8 286 s | 0.060 | 18.1 % | 0.42 % |

The tool limit itself (R1 everywhere it fits): > 0.1 mm on 7.6 %, > 0.5 mm on
0.21 %. Smaller scallop heights from the old binary: h 0.07 mean 0.058, > 0.1 mm
16.9 %; h 0.15 mean 0.087, > 0.1 mm 32.0 %.

The feed 3 657 mm/min at 24 000 rpm is what Suggest picks today for this tool:
the row `spetool-tapered-hardwood-parallel-2000-2f` (a 2.0 mm tool, as the R1
is). The stored 2 317 at 18 000 comes from `amana-tapered-hardwood-parallel-
1587-2f-zrn-v8` (a 1.587 mm tool). At 3 657 the finish rows: chip 0.0762 against
0.0762, deflection 0.019 against 0.2 mm, power 0.089 against 1.5 kW, no move held.
Not applied: the operator picks the feed and the scallop height.

- More detail for less time than today: h 0.075 at 3 657 (8 286 s, mean 0.060).
- The same detail as the proposal, faster: h 0.10 at 3 657 (7 859 s).
- Proposal as committed: h 0.10 at 2 317 (8 685 s).

## Tried and refused

| Lever | Result |
|---|---|
| R3 ball everywhere + R1 on tier 1 islands (`planned_tier_regions`, ladder [7, 4]) | R3 3 676 s + R1 13 286 s (old binary): the islands cover most of the relief and fragment. A 6 mm ball leaves > 0.1 mm on 35 % of the relief. |
| `continuous`, `segment_merge_tolerance` 0.05, arc fit 0.02, `inside_out`, `tolerance` 0.02 / 0.1 | 5 199 to 5 303 s against 5 239 s (old binary): no useful change. |
| V20 pencil after the R1 (`rest_depth`, reference the R1) | Full 83 m, 5 371 s. Valleys over 0.3 mm only: 761 s, > 0.1 mm 21.8 % to 21.6 %, new gouges to -1.16 mm; the op warns `compat.tool_kind_refused` (it needs a ball). |
| Flat-area finish on the lakes | The lakes are not flat: 2.5 % of the relief is under 0.5 degrees. |

## Open

- The 3D finish ops have no model gouge guard (`ModelGougeRule::Exempt`). The
  Allowance rule (leave = `stock_to_leave`, tolerance = the op tolerance) is the
  candidate; the blast radius on the golden fixtures is not measured.
- `containment = "inside"` on a 3D finish whose boundary is the part edge leaves
  the edge band uncut and gives no finding.
- The operator file has the same finish settings (inside, leads on).
- The operator picks the scallop height and the feed (table above).
