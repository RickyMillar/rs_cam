# Wide block front finish sweep (2026-12-19)

Subject: the front finish of `nz_wanaka_wide.toml` (setup "3 Front", white oak, 3D relief).
Binary: `rs_cam_cli` built from HEAD 096785660 (scratch copy). Each run is
`rs_cam_cli variants --setup "3 Front" --keep-through 20 --jobs 1 --emit-gcode --deviations --summary --memory-limit 16GiB`.
The base project is not changed. `mkv.py` writes each variant (`variants/<batch>/`), `run_batch.sh` runs a
batch, `extract.py` writes `metrics/<batch>.json`, and `tabulate.py` prints the table below and asserts every
number in this file. Run `python3 tabulate.py`: it must print `ALL ASSERTED`.

## Recommendation

**One tier: the R1 x 6 x 20 tapered ball (tool 4) finishes the full relief. Remove the R3 tier (op 44).**
Variant `c_r1only`.

- Front total: {c_r1only.front} min against {a_base.front} min now (`a_base`). The finish ops take
  {c_r1only.finish} min against {a_base.finish} min.
- The bite peak is {c_r1only.bite} mm. The vendor row is `spetool-tapered-hardwood-parallel-2000-2f`
  ({c_r1only.row} mm). This row is a finishing row (`pass_role` finish, derived, grade b). The bite stays in
  the row. The chip load is at the row bound ({c_r1only.chip} of {c_r1only.chip_bound} mm/tooth).
- The contact height peak is {c_r1only.contact} mm. All variants have a contact height peak above the row
  (the steep walls of the relief set it, not the bite). Operator ruling 2026-12-09 (ROADMAP.md, "TWO
  READINGS"): the option limits the bite; the contact height stays the subject of the vendor depth finding.
- Collisions 0, rapid collisions 0.
- Surface against the target: uncut area over 0.5 mm is {c_r1only.u05} mm² against {a_base.u05} mm² now.
  The uncut area that an R1 can reach (over 0.2 mm) is {c_r1only.ur1} mm² against {a_base.ur1} mm² now.
  The uncut area over 0.2 mm is {c_r1only.u02} mm² against {a_base.u02} mm² now. Gouge {c_r1only.gouge} mm².
- Extra cuts from max depth ("auto", 2.0 mm): {r1.extra} min (`c_r1only` minus `d_r1only_off`).
  Do not set it to "off": the bite peak goes to {d_r1only_off.bite} mm, over the row.
- Bits: tool 4 only (owned). The front has one tool change less.

Edit for `derive_wanaka_wide.py` (front section, the loop `for tid in (44, 45)`):

- Make only op 45. Give it the boundary of op 44 (`enabled = false`, `source = "stock"`,
  `containment = "center"`, `offset = 0.0`) in place of `planned_tier_regions`, and
  `planner_origin = {plan_id = 0, tier = 0, tier_count = 1}`. Name: "Finish one tier scallop (R1.0)".
- Keep the other op 45 values as they are now: tool 4, scallop height 0.05, tolerance 0.05,
  feed 3657, plunge 240, 24000 rpm, `intra_pass_hookup_mm` 40, `iso_field` false,
  `bottom_z` = relief floor - 0.2, `max_depth_of_cut = "auto"`.
- Ops 18, 20 and 24 do not change. The front rough depth per pass stays 4 (Findings 3 and 4).

## Runner-up

**Keep the two tiers [R3, R1]. Set op 44 `max_depth_of_cut = 3.0` and feed 1680, plunge 839, 21000 rpm.**
Variant `d_t0md3_f1680`.

- Front total {d_t0md3_f1680.front} min. Tier 0 takes {d_t0md3_f1680.t0} min against {a_base.t0} min now.
- The feed is the top of the chip band of row `amana-ball-hardwood-scallop-6000-2f` (0.04 mm/tooth x 2 flutes
  x 21000 rpm). The plunge keeps the ratio of the applied feeds (682/1365).
- The tier-0 bite peak is {d_t0md3_f1680.bite0} mm. This is over that row ({d_t0md3_f1680.row} mm). But that row is not a
  finishing row: it is `pass_role` semi_finish, derived, grade c, and its notes say "The reduction factor has
  no named source" and "This row's midpoint is x0.21 of the printed midpoint". The printed Amana chart
  gives 1 x D depth.
  The lead must rule if a 3 mm bite on the 6 mm ball is acceptable.
- Surface: the same as now (the extra cuts do not change the last pass; Findings 2).
- Use it if the R1 must not machine the open areas (for example to keep its edge for the valleys).

## Results

All times are the summary.json `runtime_s` ("wall clock" basis, the machine model) in minutes.
"tiers" lists the scallop ops in their order. "bite peak" is the sim_triage line "crosses material an upstream
op left standing ... peaking at X mm"; the median bite in brackets names the op (see "Traps").
"contact height" is the `vendor_axial` limit row of summary.json; the vendor row depth is in brackets.
Uncut areas come from deviations.bin (cell 0.2 mm, the relief 3 mm in from the sampled edge,
{relief} mm²). "R1-reachable" is material over the grey closing of the target with an R1 ball.

TABLE

How to run again (each step writes `variants/<batch>/`, then `run_batch.sh` runs it, then
`extract.py <batch> [output dir]` writes `metrics/<batch>.json`):

- `a`, `b2`, `c`, `d`: `run_batch.sh <batch> 20`. `b`: `run_batch.sh b 18` (the rough op changes).
  The first `d` run refused its catalogue variants (Defects and traps 3 and 4); `d2` and `d3` are the re-runs.
- `d3`: the base is `variants/d3/d_r3_r1_r05.toml` (0.1 mm cell; Defects and traps 4), keep-through 20,
  output `~/.cache/rs_cam_wide/sweep/d3b`.
- `probe`: `rs_cam_cli project --apply-suggest --setup "3 Front" --memory-limit 16GiB --summary` on
  `variants/probe/feeds_probe.toml`; its stderr is `metrics/feeds_probe_stderr.log`.

Variants:

- `a_*`: the base prefix. `a_base`: the project now (tier 0 and tier 1 max depth "auto"). `a_t0off`: tier 0
  "off". `a_t0md2`, `a_t0md3`: tier 0 at 2 or 3 mm. `a_off_off`: both tiers "off".
- `b_d2`, `b_d3`: the front rough (op 20) at depth per pass 2 or 3 (now 4). `b_r6d2`, `b_r6d1`: a rest op with
  the 6 mm flat (tool 0, adaptive3d on the remaining stock, depth per pass 2 or 1, leave 0.3 axial, the feeds of
  the back rest op 2) after op 20.
- `c_r1only`: one tier, tool 4. `c_t0sc10`: tier 0 scallop 0.1 (now 0.05), "off". `c_ov05`, `c_ov10`:
  islands `overlap_mm` 0.5 and 1.0 (now 2.0). `c_cell02`: planner `cell_mm` 0.2 (now 0.4). Tier 0 is "off"
  in `c_t0sc10`, `c_ov05`, `c_ov10`, `c_cell02` (only the last pass sets the surface).
- `d_t0md3_f1680`: the runner-up. `d_r1only_off`: one tier, tool 4, "off". `d_r2_r1`, `d_r15_r1`,
  `d_r3_r15_r1`: tier sets with an R2 or R1.5 tapered ball from the catalogue (needs a bit you may not own).
  Tier 0 is "off".

## Findings

1. Max depth on tier 0. The row `amana-ball-hardwood-scallop-6000-2f` has a {a_base.row} mm depth. With "auto" the
   R3 tier takes {a_base.t0} min; with "off" it takes {a_t0off.t0} min. The extra cuts cost {t0.extra} min.
   Most of the extra time is air and links: the tier-0 rapid distance is {a_base.rapid0} mm with "auto" and
   {a_t0off.rapid0} mm with "off". A stated 2 mm gives {a_t0md2.t0} min, a stated 3 mm {a_t0md3.t0} min.
2. Max depth does not change the surface. The surface metrics of the five `a_*` variants are equal.
   The option adds layers above the last pass only.
3. The 18 mm rough is not the cause. A rough at depth per pass 2 (`b_d2`) costs {b_d2.rough} min against
   {a_base.rough} min, and the R3 tier with "auto" still takes {b_d2.t0} min. The bite peak of the R3 tier does
   not go under {a_base.row} mm. The 18 mm flat cannot enter the valleys, and the terraces on steep walls stay.
4. A 6 mm rest op is not worth it. `b_r6d2` adds {b_r6d2.rest} min and the R3 tier with "auto" still takes
   {b_r6d2.t0} min. The front total goes up ({b_r6d2.front} min).
5. The R1 can finish the full relief. `c_r1only` is faster than any two-tier set whose bites stay in their
   rows, and it leaves less uncut material over 0.5 mm.
6. Scallop 0.1 on tier 0 (`c_t0sc10`) saves time on tier 0 ({c_t0sc10.t0} min) but leaves more uncut
   material: {c_t0sc10.u02} mm² over 0.2 mm, {c_t0sc10.ur1} mm² R1-reachable.
7. The planner dials change little. Overlap 0.5 or 1.0 mm and cell 0.2 mm change tier 1 by less than
   2 min. Overlap 0.5 mm gives the smallest uncut area over 0.5 mm of the two-tier R3 sets
   ({c_ov05.u05} mm²).
8. Tapered R2 or R1.5 as tier 0 (needs a bit you may not own): no gain. `d_r2_r1` takes {d_r2_r1.front} min
   and leaves {d_r2_r1.u02} mm² over 0.2 mm. `d_r15_r1` takes {d_r15_r1.front} min (a little less than the
   recommendation) but leaves {d_r15_r1.u02} mm² over 0.2 mm. With "off" their tier-0 bites peak at
   {d_r2_r1.bite0} and {d_r15_r1.bite0} mm, over their rows. With "auto" they get extra cuts, as the R3 does.
   The speeds come from `rs_cam_cli project --apply-suggest` (`metrics/feeds_probe_stderr.log`).
9. Where the R1 cannot reach. The target has {r1.unreach} mm² that an R1 ball cannot reach by more than
   0.2 mm, and {r05.unreach} mm² that an R0.5 ball cannot reach. By the definition of the closing, this material is in the concave places that are narrower than the ball (the valley bottoms).
   An R0.5 tier removes a part of it. R05_RESULT

## Defects and traps

1. Trap: the sign of `deviations.bin` for a flipped setup. `deviations.json` says "column top z minus model z".
   For "3 Front" (`face_up = "bottom"`) the uncut material has a negative value. Reproduction: run
   `a_base`, register `relief_sheet_s1.stl` on the grid (a shift in x and y, and z mirrored about the stock
   top), and compare
   (top_z - model z) with dev: they have opposite signs. `extract.py` uses uncut = -dev. Possible defect in the
   doc string or in the frame of dev.
2. Trap: the sim_triage line "crosses material an upstream op left standing" has no op name. It is only in
   the stderr text, not in summary.json, and the lines are not in op order. This sweep names the op by its
   median bite (the larger tool has the larger median bite) and checks it on variants where one op does not
   change.
3. Trap: a new op or a new tool in a variant must carry the id that `AddToolpath` or `AddTool` gives it (one
   more than the largest id). Else the CLI refuses the variant. `mkv.py` writes these ids.
4. Trap: `variants` refuses a variant whose `job.simulation.resolution_mm` differs from the base. An R0.5 tier
   needs a 0.1 mm cell (the CLI refuses 0.2 mm: "the rest tool's TIP radius / 5"). The R0.5 run uses a base copy
   at 0.1 mm.
5. Possible defect: in the feeds probe, an Inside selection boundary on `lake_pocket_0.dxf` refuses the
   tapered balls with "a 6.000 mm tool" (R0.5 x 6 x 20). The tool width is the shank, not the tip.
   Reproduction: `rs_cam_cli project --apply-suggest --setup "3 Front" variants/probe/feeds_probe.toml`. Not
   checked: the boundary can also be too small for the tip.
6. Defect: in the run `d_r3_r1_r05` (base `variants/d3/d_r3_r1_r05.toml`, 0.1 mm cell) one worker thread
   panics in `cavalier_contours` 0.7.0 (`polyline/pline.rs:139`: "index out of bounds: the len is 0 but the
   index is 1"). The run goes on and ends with exit 0, so the panic does not show in the result. Reproduction:
   `rs_cam_cli variants --base variants/d3/d_r3_r1_r05.toml --setup "3 Front" --keep-through 20
   --variants-file variants/d3/variants.json --jobs 1 --deviations --summary --memory-limit 16GiB`. The op that
   panics is not known (the line has no op name). It is not known if an op lost a part of its path.
7. Not in scope, in the base: op 20 (front bulk rough) has {safety.moves} moves that push the non-centre-cutting
   centre into wood (worst {safety.worst} mm over the tip). Ops 18 and 20 have "Simulated cut outside the safe
   envelope" warnings. All variants carry them (`b_d2` and `b_d3` with other values).

## Open points

- [R1, R0.5] (the recommendation plus an R0.5 rest tier) is not measured. It needs a bit you may not own and
  a 0.1 mm cell.
- A small area stays over the target by more than {maxuncut.min} mm in every variant (the "max uncut" column), also with the
  R0.5. Its place and cause are not examined.

- The lead must rule the runner-up bite (3 mm on a semi-finish row with no source for its reduction).
- The R1-only finish runs the R1 for {c_r1only.finish} min in oak. The wear of one R1 over that time is not
  measured.

## Batches e, f, g (2026-12-20): owned-bit ladders, every tier in its own row

The operator owns the R3 ball, R2, R1.5, R1 and R0.5 tapered balls. `mkv.py` batches f and g (`ladder()`):
every tier max depth "auto" (R2 4.0, R1.5 3.0, R1 2.0, R0.5 1.0 mm rows); the R3 ball (tool 7) at the
printed Amana v7 hardwood 1/4 in row (5486 mm/min, 18000 rpm) and a stated 6 mm (under 1 x D). Base
`planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml`, keep-through 20, release CLI copy
`rs_cam_cli_head` (as batches a-d). Numbers from `metrics/{e?,f,g}.json` (extract.py) and the CLI
`variants.json` (front = ops 18 + 20 + tiers + 24). Batch e: the R3 tier with chart feed, stated 3 / 6 mm:
tier 134.0 / 113.9 min, front 280.1 / 260.0 min (R1 tier after it 104.4).

| variant (cell) | front min | over 0.2 mm2 | over 0.5 mm2 | R1-reachable over 0.2 mm2 |
|---|---|---|---|---|
| c_r1only (0.2) | 244.1 | 4198 | 490 | 772 |
| f_r2_r1 (0.2) | 263.1 | 4668 | 394 | 1021 |
| f_r15_r1 (0.2) | 274.5 | 7054 | 508 | 1769 |
| f_r3c_r2_r1 (0.2) | 294.2 | 5058 | 448 | 1311 |
| f_r3c_r15_r1 (0.2) | 306.6 | 6836 | 515 | 1719 |
| f_r2_r15_r1 (0.2) | FAILED: tier 2 ring cap (352 rings, 85 731 mm2 uncut) | | | |
| g_r1_r05 (0.1) | VOID (R1 tier at the R3 feeds, see defect 2); estimate with h_r1_01: 32.2 + 200.7 + 41.6 + 9.5 = 284.0 | 3116 | 186 | 238 |
| g_r2_r1_r05 (0.1) | 258.4 | 8757 | 842 | 4287 |
| g_r15_r1_r05 (0.1) | FAILED: tier 2 ring cap (499 rings, 27 788 mm2 uncut) | | | |

Finding: on this relief the R1 alone is the fastest AND the cleanest of the 0.2 mm set. No owned ladder wins.

Defects to examine (not examined):
1. A planner tier >= 1 with a large region fails at the ring cap; G-RINGLIMIT switches only a whole-board tier 0
   to iso_field.
2. WITHDRAWN (batch h, 2026-12-20): the cell does not change the R1 finish. R1 alone (op 45) at 0.1 mm:
   200.7 min with max depth auto, 113.6 off (0.2 mm: 202.4 / 113.6). The 379.9 of g_r1_r05 is a DEFECT OF
   mkv.py: `tiers()` clones tier 0 from op 44 (the R3 op) and swaps the tool, and `tier_set()` sets the
   feeds of catalogue tools only, so the R1 tier 0 ran at the R3 feeds (1365 mm/min, not 3657). Only
   g_r1_r05 has an owned tool other than the R3 in tier 0; its row is void.
3. In f_r3c_*, the sim_triage peak of tier 1 (R2 or R1.5, "auto") is 5.38 mm in both, over the 4.0 / 3.0 rows.
4. g_r2_r1_r05 (R0.5 last) leaves more over 0.2 mm than the R1 alone.

## Batches i, j (2026-12-21): every ladder again on one binary, after the fixes of 2026-12-20

Release CLI built from HEAD da4ed5efd (seed ring, entry feeds 1-5, no retry cap, inverted offset ring).
`mkv.py` fix: `tier_set()` gives an owned tool in a planner tier the feeds of the base op that runs it
(defect 2 of batch g; j_r1_r05 is valid). Base: `fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml`
(batch i, 0.2 mm cell) and `variants/j/j_base_ladder_01.toml` (the same at 0.1 mm, batch j); keep-through
20. A ladder base must hold ops 44 and 45 (a variant adds no op id). Numbers from `metrics/{i,j}.json`.

| variant (cell) | front min | tier min | over 0.2 mm2 | over 0.5 mm2 | R1-reachable over 0.2 mm2 |
|---|---|---|---|---|---|
| i_r1only (0.2) | 244.2 | 202.5 | 4198 | 490 | 772 |
| i_r2_r1 (0.2) | 268.9 | 120.4 / 106.8 | 4590 | 393 | 984 |
| i_r15_r1 (0.2) | 282.8 | 181.7 / 59.3 | 6987 | 501 | 1740 |
| i_r2_r15_r1 (0.2) | 235.3 | 120.4 / 18.4 / 54.8 | 10004 | 1017 | 4529 |
| i_r3c_r2_r1 (0.2) | 295.6 | 113.9 / 32.7 / 107.2 | 4950 | 444 | 1247 |
| i_r3c_r15_r1 (0.2) | 308.9 | 113.9 / 93.1 / 60.1 | 6755 | 508 | 1677 |
| j_r1only (0.1) | 242.7 | 201.0 | 4288 | 527 | 867 |
| j_r1_r05 (0.1) | 424.3 | 340.1 / 42.5 | 3105 | 186 | 238 |
| j_r15_r1_r05 (0.1) | 281.4 | 184.2 / 12.6 / 42.9 | 8624 | 624 | 3181 |
| j_r2_r1_r05 (0.1) | 266.0 | 120.7 / 58.0 / 45.6 | 8562 | 812 | 4143 |

- Every variant generates: no ring-cap refusal. No collision; worst gouge -0.180 mm (j_r2_r1_r05, as g).
- R1 alone is the same as c_r1only (244.2 against 244.1 min, the same surface). It stays the best
  0.2 mm plan.
- The 2-tier ladders are 2-8 min slower than batch f, and slightly cleaner: the entry feed rule holds the
  plunges of tier 0.
- j_r1_r05 (now at the R1 feeds) is the cleanest plan (over 0.5 mm: 186 mm2, R1-reachable 238), but it
  takes 424.3 min. Its R1 tier takes 340.1 min, against 201.0 alone. The R1 as tier 0 of a ladder is
  NOT the R1 alone: examine (tier 0 boundary and dials).
- OPEN DEFECT: the two ladders that refused before (i_r2_r15_r1, j_r15_r1_r05) now generate, but their
  middle tier barely runs (18.4 / 12.6 min) and they leave about twice the stock. Diagnosis:
  `planning/territory_finish_2026-12-20/tier3_starved_middle_2026-12-21.md`.

## Batch k (2026-12-21): tier 0 at the strategy of the R1 alone

`tiers()` clones tier 0 from op 44, and the planner makes a whole-board tier iso_field (G-RINGLIMIT,
`session/multitool.rs`), with lead in/out and a 3 mm hookup. The R1 alone (op 45) runs the offset cascade
with no lead and a 40 mm hookup. Batch k (`mkv.py same_strategy`) gives a non-R3 tier 0 the three keys of
op 45; everything else is as batches i and j. Numbers from `metrics/{k,k01}.json`.

| variant (cell) | front min | tier min | over 0.2 mm2 | over 0.5 mm2 | R1-reachable over 0.2 mm2 | worst gouge mm |
|---|---|---|---|---|---|---|
| R1 alone, i_r1only (0.2) | 244.2 | 202.5 | 4198 | 490 | 772 | -0.066 |
| k_r2_r1 (0.2) | 229.6 | 81.0 / 106.9 | 4406 | 407 | 900 | -0.051 |
| k_r15_r1 (0.2) | 215.4 | 114.0 / 59.6 | 6692 | 530 | 1678 | -0.130 |
| k_r2_r15_r1 (0.2) | 196.0 | 81.0 / 18.4 / 55.0 | 9413 | 1010 | 4072 | -0.053 |
| k_r1_r05_01 (0.1) | 289.5 | 201.0 / 46.8 | 3357 | 225 | 426 | -0.072 |
| k_r15_r1_r05_01 (0.1) | 213.2 | 112.6 / 12.7 / 46.2 | 8259 | 674 | 3086 | -0.158 |
| k_r2_r1_r05_01 (0.1) | 230.3 | 80.8 / 58.2 / 49.6 | 7951 | 795 | 3644 | -0.180 |

- The iso field costs the R2 tier 0 39.4 min (120.4 to 81.0) and the R1.5 67.7 min (181.7 to 114.0).
  The R1 as tier 0 now equals the R1 alone (201.0 min).
- R2→R1 (k_r2_r1) is 14.6 min faster than the R1 alone, with less uncut over 0.5 mm (407 against 490),
  but more over 0.2 mm (4406 against 4198) and more R1-reachable (900 against 772).
- R1→R0.5 (k_r1_r05_01) is the cleanest plan: over 0.5 mm 225, R1-reachable 426; +45.3 min on the R1
  alone at 0.1 mm (242.7, j_r1only).
- The 3-tier rows without the R3 still starve their middle tier (open defect above).
- CORRECTED 2026-12-21: the planner's whole-board iso switch is NOT only compensation for the inverted
  offset ring. On the 2026-12-07 wanaka case the offset cascade still reaches the ring cap at HEAD (cusp
  0.05: 154 rings, 4 914 mm2; cusp 0.075: 128 rings, 4 640 mm2), because the ring budget
  (`finish/scallop/research.rs` ~386) uses the flat-ground stepover and a ring on relief steps less. The
  switch stays until the budget is derived from the smallest step the loop takes.
  `planning/territory_finish_2026-12-20/iso_switch_retire_2026-12-21.md`. Of the 39.4 min on the R2 tier
  0, the iso field alone is 25.0 min (x02: R2->R1 268.9 -> 244.0); hookup and lead give the other 14.4.

## Batch k3 (2026-12-21): the R3 ladders, the R3 tier 0 at the R1-alone strategy

The R3 ball at the printed chart row (5486 mm/min, stated 6 mm), as batch f. `same_strategy(r3=True)`;
k3_r3_r1_iso keeps the planner's iso field on the R3 tier as a control. Numbers from `metrics/k3.json`.

| variant | front min | tier min | over 0.2 mm2 | over 0.5 mm2 | R1-reachable over 0.2 mm2 | worst gouge mm |
|---|---|---|---|---|---|---|
| k3_r3_r1_iso | 260.6 | 113.9 / 104.9 | 4095 | 513 | 883 | -0.085 |
| k3_r3_r1 | 270.8 | 124.1 / 105.0 | 4097 | 608 | 899 | -0.046 |
| k3_r3_r2_r1 | 305.9 | 124.1 / 32.7 / 107.4 | 4808 | 486 | 1142 | -0.050 |
| k3_r3_r15_r1 | 319.5 | 124.1 / 93.1 / 60.6 | 6678 | 514 | 1625 | -0.057 |

- On the R3 the iso field wins: 10.2 min faster and 95 mm2 less over 0.5 mm. On the R2 and R1.5 (batch k)
  the offset cascade wins by 39 and 68 min. The strategy is a per-tool choice, not one rule.
- No R3 ladder beats the R1 alone (244.2) or R2→R1 (229.6).

## Batch m (2026-12-21): half the cusp (the flats of the last wanaka cut showed cusps)

R1 alone and R2→R1 (tier 0 at the R1-alone strategy) at cusp 0.05 and 0.025 mm: the op scallop height
and the tier map tolerance. 0.1 mm cell (base `variants/j/j_base_ladder_01.toml`) so the measure resolves
the finer cusp. Release CLI from ef294a1eb (the derived ring bound). Numbers from `metrics/m.json`.

| variant | front min | tier min | over 0.05 mm2 | over 0.1 mm2 | over 0.2 mm2 | over 0.5 mm2 | R1-reachable over 0.1 mm2 |
|---|---|---|---|---|---|---|---|
| m_r1only_c050 | 242.7 | 201.0 | 28289 | 13894 | 4288 | 527 | 3734 |
| m_r2_r1_c050 | 228.6 | 80.8 / 106.1 | 29249 | 14635 | 4411 | 428 | 4352 |
| m_r1only_c025 | 318.7 | 277.0 | 22736 | 10862 | 3346 | 402 | 1598 |
| m_r2_r1_c025 | 299.7 | 115.3 / 142.7 | 22313 | 10472 | 3016 | 318 | 1254 |

- Flat-ground stepover at cusp h: 2 sqrt(2 R h - h^2). R1: 0.624 mm at 0.05, 0.444 at 0.025; R2: 0.889 and
  0.630. The R2 at the half cusp steps as the R1 does now.
- Half the cusp costs the R1 alone 76.0 min (+31 %) and R2→R1 71.1 min. At the half cusp R2→R1 is 19.0 min
  faster than the R1 alone AND cleaner at every height (over 0.05 mm 22313 against 22736 mm2).
- Gouge over 0.05 mm: 0.1 mm2 in all four (one spot); worst -0.149 mm in m_r2_r1_c025 (-0.071 R1 alone).
- About 17 % of the relief stays over 0.05 mm in every plan. Over 0.1 mm most of it is out of R1 reach
  (m_r2_r1_c025: 1254 of 10472 mm2 is R1-reachable).

## Batch n (2026-12-21): the R3 ladders at the half cusp, and the planned regions

0.1 mm cell, cusp 0.025 (op scallop height and tier map tolerance), CLI from ef294a1eb. Numbers from
`metrics/n.json`; the regions from `planning/territory_finish_2026-12-20/tier3/tier_regions_map_only.rs`
and `plot_regions.py` (figures `figs/regions_r2_r1_cusp.png`, `figs/regions_r3_c025.png`).

| variant | front min | tier min | over 0.05 mm2 | over 0.1 mm2 | over 0.5 mm2 | worst gouge mm |
|---|---|---|---|---|---|---|
| m_r2_r1_c025 (batch m) | 299.7 | 115.3 / 142.7 | 22313 | 10472 | 318 | -0.149 |
| m_r1only_c025 (batch m) | 318.7 | 277.0 | 22736 | 10862 | 402 | -0.071 |
| n_r3_r1_iso_c025 | 341.0 | 160.2 / 139.1 | 23229 | 10520 | 374 | -0.063 |
| n_r3_r1_off_c025 | 356.5 | 175.6 / 139.1 | 22495 | 10555 | 380 | -0.063 |
| n_r3_r2_r1_iso_c025 | 362.4 | 160.2 / 16.1 / 144.4 | 23708 | 10659 | 303 | -0.097 |

- The R3 reaches the half cusp first on 782 cm2 (the sea and the open flats); the R1 gets 544 cm2 and
  its planned regions cover 941 cm2 of the land. The R2 reaches first on 913 cm2 and leaves the R1
  412 cm2 (planned 901 cm2). The R3 tier takes 160 min to buy what the R2 gets in 115.
- In R3->R2->R1 the R2 tier owns 100 cm2 in 24 regions (the starved middle tier, still open at HEAD).
