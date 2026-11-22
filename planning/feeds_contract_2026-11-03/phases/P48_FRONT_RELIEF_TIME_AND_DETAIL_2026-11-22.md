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
| `1d168f71c` | core: the lead closing chord ends at the generator's cut start (Finding 3, second part) |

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
the fix: 0.0 mm2, deepest -0.034 mm (the chord tolerance), the same detail.

Second part (`1d168f71c`): the review compared golden G-code dumps with and
without the chord hold. All changes were lead geometry except one site on
`steep_shallow/rest_regions`: the closing chord into the first cut put a lifted
point 0.27 mm outside the region, arc fit started the cut arc there, and the
boundary clip dropped the whole arc and re-entered with a 3.6 mm straight
plunge into stock (a 1.6 mm side bite at F500; 2.3 mm of cut lost). The chord
now ends at the generator's cut start; the site starts with its rest ramp. The
test `a_lead_arc_over_a_surface_holds_the_leave_p48` goes red with the hold
removed (checked). Real job after the second part: gouge 0.0 mm2, deepest
-0.036 mm. Open: the 3D finish ops still have no model gouge guard; the clip
drops an arc that crosses the boundary instead of splitting it
(`geometry/boundary.rs` `clip_walk`).

## Finding 4 (fixed in `bd7769144`): a higher feed gave a longer cycle time

The first form of this note said the finish is bound by the Z acceleration
because a 58 % higher feed gave no gain. That was wrong. The cycle-time walk had
no reachability pass: a move into a sharp corner had to slow to the corner speed
inside its own 0.2 mm, and the trapezoid of that move was non-physical. A 26
degree zigzag of 0.2 mm moves took 17 s at F3000 and 25 s at F8000; the front
finish 87 min at F2317 and 106 min at F5000. After the fix the zigzag gives 40,
18, 15, 14, 14 s at F1000 to F8000. The fix also moved link decisions: "Front 3D
rough" went from 57 805 to 67 001 moves (it leaves the same wood: > 2 mm on
16 948 against 16 992 mm2), and on the new clock its old motion takes 1 825 s,
its new motion 2 017 s (+192 s). Cause (agent A/B, evidence in
`scratchpad/inv/`): `adaptive3d/level_contour.rs` `merge_short_gaps` asks
`retract_saves_time` whether to feed through a gap between two runs of a wall
or region contour. The corrected clock prices short jagged gaps lower, so 294
gaps flipped to feed. A merged run is measured with its air gap included, so
short standing pieces that Min Region Cut Length (15 mm) would drop now ship
through air links (shipped runs 332 to 450, shipped length 13.1 to 19.8 m). The
rule prices a retract, but the real alternative is often no cut. The old clock
already let 62 runs become 332 this way. Fix options change how the dial
measures a run (P44): an operator ruling. Not changed. Both setups: 0 collisions, 0 rapid collisions,
one-pass replay class 0 (bars 4.666 and 6.032) on old and new G-code. "1 Back"
9 701.4 s (was 9 768.8 s).

## Time against detail (binary of `556e7ab5b`, whole front setup, cap-only)

Detail from the replay on the cache (`s3`), center containment, R1 tapered ball.

| Finish | Finish time | Front total | Mean left | Left > 0.1 mm | Left > 0.5 mm |
|---|---|---|---|---|---|
| today: inside, h 0.10, 2 317 mm/min | 5 746 s | 9 331 s | 0.090 | 23.9 % | 2.28 % |
| **proposal: center, h 0.10, 2 317** | **5 100 s** | **8 685 s (8 705.7 s on `1d168f71c`)** | **0.069** | **21.8 %** | **0.52 %** |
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
Not applied: the operator picks the feed and the scallop height. Limits of the
feed option: its gain exists only in the integrator corrected today, which
assumes look-ahead over the whole program (a controller has a finite block
buffer); no wall clock on the machine backs it; the chip row reads "within"
against the same vendor row that gives the feed.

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

- Operator ruling: how Min Region Cut Length measures a merged run (Finding 4,
  the +192 s on "Front 3D rough").
- The 3D finish ops have no model gouge guard (`ModelGougeRule::Exempt`). The
  Allowance rule (leave = `stock_to_leave`, tolerance = the op tolerance) is the
  candidate; the blast radius on the golden fixtures is not measured.
- `containment = "inside"` on a 3D finish whose boundary is the part edge leaves
  the edge band uncut and gives no finding.
- The operator file has the same finish settings (inside, leads on).
- The operator picks the scallop height and the feed (table above).

## Update 2026-11-22 evening: the feed cap of 4000 mm/min and the cut files

Operator rulings this evening:

- The front finish is centre containment, scallop 0.075, 3657 mm/min at 24000 rpm (the 8286 s row).
  Both job files have it.
- The machine states `max_cutting_feed_mm_min = 4000.0` (the job files and the machine library
  `~/.config/rs_cam/machines/shapeoko_pro_xxl_scylla.toml`, backup `.bak_2026-11-22_p48`). The
  lead found no maker data for a belt drive on 48 V drivers (web search, owner forum reports only). The owner reports in hardwood stay
  at or below about 2500 mm/min for roughs and 4000 mm/min for a 3D finish. Test cuts are open.
- Suggest then lowers the rpm to keep the vendor chip at the cap (rationale `rpm_lowered_for_feed_ceiling`).
  Suggest is applied to every op of both files except the two drills (1000 mm/min, 18000 rpm, kept)
  and the finish (it agrees).

Cut files (release CLI of `1d168f71c`, `project --setup <name> --emit-gcode`, the core export
door, cap only, 0.2 mm), from the PROPOSAL file, in `~/Downloads/wanaka21_2026-11-22_feedcap4000/`:

| File | Collisions | Largest feed | Time (nc-time) |
|---|---|---|---|
| `1_Back.nc` | 0 | 3999 | 10110 s |
| `1b_Clamp_pads.nc` | 0 | 3999 | 25 s |
| `3_Front.nc` | 0 | 3999 | 9013 s |

The operator file is NOT the source: its back setup has 30 holder or shank collisions on
"Lake pocket 2 mm, 11 lakes" (measured on the file before the feed apply too). The proposal back
(lake relief band, lake outline channel, cavity rest pocket, V-bit flute limit) has 0.

Warnings in the files: the warning set of each run equals the set of the earlier proposal runs
(`back_new.log`, `full_Nn075f.log`), so no warning is new. They include: the two face passes and
the clamp pads touch no modelled stock (not measured on the real board); "Pin drill" has 30 mm of wood over its 25 mm
flute; "Day strip slit V60" 6.05 mm over its 5.5 mm flute; the force-budget envelope (advisory)
on the roughs; `geom.rough_left_stock` on the roughs. A single-setup export lists the ops of the
other setups as `export.op_left_out` in its header: those lines are expected.

Checks on the shipped files (lead, after the export):

- `summary.json` of each run: `collision_count` 0, `collision_checks_failed` 0,
  `rapid_collision_count` 0, `awaiting_prior_stock` [], export `refused` null,
  `machine_safety_findings` 0, `machine_safety_errors` 0, `feeds_cautions` [].
- `3_Front.nc` replayed by `p48/front.py` against `relief_sheet_s1.stl`: gouge > 0.05 mm 0.0 mm2
  (deepest -0.040 mm); after the finish mean wood 0.060 mm, p99 0.371 mm, 0.4 % over 0.5 mm.
- `1_Back.nc` replayed by `p37/gapmap.py` against `back_target_s1.stl`, compared with the earlier
  proposal file `back_new.nc`: the cuts under that target after the bulk rough, the rest rough and the
  cavity pocket are 9.7 / 73.4 / 78.2 mm2 against 9.4 / 73.1 / 78.3 mm2 (deepest the same,
  -2.573 / -3.596 mm). Those areas are the features of the other models of the op (hollow, lakes,
  pockets), not of the back target.
- The proposal save dropped `selection = toolpath_model` (the default) from ids 40, 41, 25, 27;
  the cavity pocket (id 40) path covers the same box at the same floor.
- The 18 mm roughs keep the vendor chip (about 0.18 mm/tooth) at the lower rpm. The cap lowers
  the speed, not the force: the advisory force-budget rows stay (peak depth 4.17 mm against 2.35 mm).
