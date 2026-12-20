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
