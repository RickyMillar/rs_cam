# Design: row 23 (the rapid check at the tool rim) and row 25 (the fast descent of 3D Rough)

Date 2026-12-26. Code read at commit 2cea5620b. Marks: [C] read in the code, [M] measured (file named), [I] inferred.
Scratch root `S` = `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/design2325/`.

## 1. Recommendation

1. **Row 23: repair it.** Known wood under the tip is a strike with no cell tolerance. The tolerance stays only for wood whose height the cell does not know.
2. Row 23 result: at a 0.5 mm cell the silent contacts go from 24 to 0 of 167, with 0 false strikes. No new line shows on a real program [M].
3. **Row 25: the wood is real, but the fault is the descent speed, not the width.** The tool goes down 7.5 mm at a Z rate of 959 mm/min. The plunge rate is 300 mm/min [M].
4. Row 25 repair: one step rule holds each descent into wood at the plunge rate. The cost is 21.5 s of 734 s on the test shelf, and 43 s of 1292 s on rivmap100 at DPP 2 (strategy changed to geodesic) [M].
5. A second fault came out: the perimeter sweep never enters the step rule, so it cuts full slots at full feed. Send it through the same rule (step 25-C).

## 2. Decided design

### 2.1 Row 23

One owner for each rule:

| Rule | Owner |
|---|---|
| Is the height of a sub-sample known? | `DexelGrid::sub_sample_tops` (`src/stock/dexel.rs`) |
| Is there wood in the footprint, and is it known? | `TriDexelStock::wood_in_footprint` (`src/dexel_stock/mod.rs`) |
| Strike, undecided or clear | `RapidClearanceCheck::verdict` (`src/stock/collision.rs`) |
| The text of the information line | `undecided_rapid_row` (`src/compute/simulate.rs`) |

```rust
// stock/dexel.rs. No default arm: each reader names the three cases.
pub enum SubSampleTop {
    Uncut,     // not cut by the running toolpath; the earlier replays left the cell whole: the bound IS the wood top
    Unknown,   // not cut by the running toolpath; an earlier toolpath cut a part of the cell: the bound is only a limit
    Cut(f32),
}
// dexel_stock/mod.rs
pub(crate) enum FootprintWood { None, Unknown, Known }
// stock/collision.rs: a private field of `UndecidedRapid`, copied to its record
pub enum UndecidedWhy { NarrowWood, EarlierWood }
```

- `sub_sample_tops`: a sample that is not `Cut` is `Uncut` when `base >= conservative_top`, else `Unknown`.
  With no record, `base` is the ray top of the cell.
- `wood_in_footprint` returns `Known` at the first `Uncut` or `Cut` sample that stands over the cutter.
  It returns `Unknown` when only `Unknown` samples do so. The tool height rules do not change.
- `verdict`, in place of the block `if pz < high - tolerance`:

```rust
if pz < high - low_channel_epsilon_mm(high) {
    match stock.wood_in_footprint(px, py, pz, radius, self.cutter) {
        FootprintWood::Known => return RapidVerdict::Strike,
        FootprintWood::Unknown if pz < high - tolerance => return RapidVerdict::Strike,
        FootprintWood::Unknown => why = Some(UndecidedWhy::EarlierWood),
        FootprintWood::None => { why.get_or_insert(UndecidedWhy::NarrowWood); }
    }
}
```

- `verdict` returns `Undecided` at the end when `why` is set. `own_cut_proves_clear` does not change.
- `undecided_rapid_row` stays one row for each toolpath. `NarrowWood` keeps the text of today.
  `EarlierWood` says that an earlier toolpath cut a part of the cell, so the height of the wood is not known.
- `RAPID_CLEARANCE_TOLERANCE_CELLS` stays, with one reader (the `Unknown` arm). Its doc comment must say so.

### 2.2 Row 25

One pure function decides each lifted step. It replaces the two branch bodies of `let large_z = match ctx.step_split` (`clearing.rs:4688`).

```rust
// adaptive3d/clearing.rs
pub(super) enum StepVerdict { Cut, Capped { factor: f64, source: FeedCapSource }, Split }
pub(super) struct StepRead { shape_split: bool, deep: bool, load: f64, ceiling: f64, in_engaged_run: bool, factor: f64, outer: Option<f64> }
pub(super) fn step_verdict(read: &StepRead) -> StepVerdict
```

`factor` is the answer of `capped_step_factor`, which does not change. The rules, in order:

1. Not in an engaged run: `Split` when `shape_split && (deep || load > ceiling)`, else `Cut` (as today).
2. `Split` when `(shape_split && deep) || load > FULL_SLOT_LOAD` (as today).
3. `Cut` when `load <= 0`: the step meets no wood over the dexel allowance.
4. `Capped` when `factor < outer.unwrap_or(1.0)`, else `Cut`.

- Rule 4 is the repair. Today a step with `load <= ceiling` goes out at full feed at any slope [C].
  `capped_step_factor` already holds the plunge rate, but the code calls it only over the ceiling.
- Source: over the ceiling, `CappedSplit3d` when `shape_split`, else `StockRead3d` (as today).
  At or under the ceiling, a new variant `FeedCapSource::DescentRate3d`. The trace then names the true reason.
- A climb, a flat step under the ceiling and a descent in air do not change. The rule adds no constant.
- **Step 25-C.** Move the `AdaptiveSegment::Cut` arm of `plan_and_emit_region` (engaged read, air runs, step loop) into one function `emit_lifted_cut`.
  The 2D plan calls it. The two `sink.emit(ctx, Adaptive3dSegment::Cut(path_3d))` calls of the perimeter sweep in `clear_one_region` call it also (exterior and holes).
  The direct emission goes away.

### 2.2b Limit L2

L1 = the plunge rate (2.2). L2 = `max(plunge_rate, ramp_feed x sin(ramp_angle))`.

**Result: do not adopt L2.** In the measured jobs L2 is equal to L1, so it saves 0 s. 2.2, 3, 4.2 and 5 do not change.

1. **The source prints an angle only** [C `planning/feeds_contract_2026-11-03/research/sources_entry_rules/easel_toolpath_ramping.txt:13`]: 20 degrees softwood, plywood, MDF; 5 degrees hardwood. It prints no feed and no Z rate. The ramp feed has a different owner (`feeds/ramp.rs`, `resolve_ramp_feed`). So the product is not a printed limit, and nothing printed permits it on a steeper descent.
2. **The job values are not 20 degrees** [C `S/r25/*.toml`]. Each stock is WhiteOak, which is hardwood in `EntryMaterialClass::of`.

| Job | Feed / plunge / ramp feed | Entry | `ramp_feed x sin`: 5 / 10 / 20 degrees |
|---|---|---|---|
| shelf, D 18 | 1000 / 300 / 600 | ramp, rule angle 5 | 52 / 104 / 205 |
| `riv2_geo`, `riv2_cp`, D 6, DPP 2 | 2400 / 500 / none (the entry runs at 500) | helix, stated 10 | with 2400 assumed: 209 / 417 / 821 |
| `riv8_geo`, D 6, DPP 8 | 2400 / 500 / 2400 | helix, stated 10 | 209 / 417 / 821 |

3. **Counts** [M `S/r25/l2.py`, on the replay of E6]. Each cell: descents over the limit; their median / max Z rate now; added seconds in wood.

| Run | L1 | L2, job values, and L2 hardwood 5 | L2 if the stock was softwood (20) |
|---|---|---|---|
| shelf | 46; 854 / 964; 21.5 s (2.9 %) | same as L1 | same as L1 (205 < 300) |
| `riv2_geo` | 1411; 1060 / 2282; 43.0 s (3.3 %) | same as L1 | 960; 1313 / 2282; 14.5 s (1.1 %) |
| `riv8_geo` | 1895; 1242 / 2282; 95.0 s (32.0 %) | same as L1 | 1425; 1441 / 2282; 36.2 s (12.2 %) |
| `riv2_cp` | 706; 1051 / 2245; 25.9 s (1.6 %) | same as L1 | 485; 1236 / 2245; 7.9 s (0.5 %) |

   If only descents of 20 degrees or less keep their feed (the printed angle), the four costs at 20 are 21.5, 39.7, 90.9 and 22.9 s. So the saving of L2 comes from descents steeper than the printed angle.
4. **Descents that L2 leaves:** none at 5 or 10 degrees. At 20: 0, 451, 470 and 221. The worst five by Z rate x area are in `riv8_geo`: 16 to 23 degrees, Z rate 657 to 804, area 12.1 to 14.2 mm2, width 6.0 mm, depth 6.3 to 8.0 mm (n3171, n7254, n6774, n2189, n5677).
   The app's 20 degree ramp in a full slot has Z rate 821, but one lap goes down 2 mm at most (`ENTRY_CLEARANCE`), so it meets about 12 mm2 at 2 mm depth [I]. The five are worse: 3 to 4 times the depth. At DPP 2 the worst five (`riv2_geo` 7.6 to 12.0 mm2, `riv2_cp` 7.9 to 9.6 mm2, 2 mm deep) are not worse.
5. **The 7.5 mm drop of `p22f2`** (73.5 degrees, Z rate 959): L2 holds it at 300, at 5 and at 20 degrees. This is true only because 600 x sin(20) is under 300. A ramp feed over 877 at 20 degrees gives a higher limit.
6. `max_ramp_angle_deg` has no effect here: each job tool states `centre_cutting = yes` [C `tool/body.rs`].

**The 32 % is not a stored job.** `mkriv.py` changed the strategy of both `riv*_geo` runs from `contour_parallel` to `geodesic_adaptive`. Each project in `planning/fixtures/rivmap100/` states `contour_parallel` [C]. I did not measure geodesic on a stored job, or contour_parallel at DPP 8 by this method.

**The decision that stays with the lead.** Two rules in the code disagree:
- `capped_step_factor` (D65): a steep step goes down no faster than the plunge that it replaces. L1 extends this rule.
- `MotionClass` (`machine/kinematic_utilization.rs`): only a descent within 15 degrees of vertical is a plunge; on a ramp a Z rate over the plunge rate "is not a hazard". By this rule L1 has no descent to hold: the steepest are 74.6, 73.0, 72.0 and 69.3 degrees [M], and the `p22f2` drop is also free.

Recommendation: keep L1. It holds the drop and adds no constant. If the DPP 8 cost is not acceptable, measure `VerticalRateLimit` (`feeds/vertical.rs`: axial chip x rpm x flutes, and the Z axis rate) as the next limit. It is an existing owner with a source for D 3 to 12.7 mm; the 18 mm tool has no claim and keeps the plunge rate. I did not compute its value for WhiteOak, and it can free a 73 degree descent.

## 3. Edit list

Run each cargo command through `scripts/cargo_lane.sh` with `timeout`.

| Step | Edit | Gate |
|---|---|---|
| 23-A | `SubSampleTop::Unknown` in `stock/dexel.rs`; `wood_in_footprint` treats it as `Uncut` for now | `--lib` tests of `stock::dexel` and `dexel_stock`; no result moves |
| 23-B | `FootprintWood`; the new block in `verdict`; `UndecidedWhy` | new sentry (4.1); `g_rapidrim`, `g_rapidplungetol`, `g_staletop`, `g_rapid6497` |
| 23-C | the second text in `undecided_rapid_row` | core `--lib`, viz `--lib`, mcp |
| 25-A | extract `step_verdict` with the rules of TODAY | `adaptive3d_emission_byte_parity`, `every_op_keeps_its_toolpath_g_opgolden`: byte equal |
| 25-B | rules 3 and 4; `DescentRate3d` in `mod.rs` and `compute/catalog/cuts.rs` | new sentry (4.2); `p22f2`, `p22a`, `p29_3`, `s7_4`; only Geodesic Adaptive goldens move |
| 25-C | `emit_lifted_cut`; the sweep calls it | sweep claim of 4.2; `a_geodesic_slice_cuts_no_full_slot_sweep_p22f`; `the_exemption_list_only_shrinks_p29_3` |

- Do 25-B and 25-C as two commits. Each one moves goldens, and the lead must see the two causes apart.
- `dressup/` is not in this list. Another agent owns it now.
- 25-C can close the exemption row `U-PerimeterSweep` (`limits/exemptions.rs`). Remove the row only if the sentry proves the cap.

## 4. Sentries and injections

### 4.1 `a_rapid_reads_known_wood_with_no_tolerance_g_rapidrim2.rs`

Tools: flat, ball, tapered ball. Cells: 0.2 mm and 0.5 mm. Truth comes from exact geometry, not from the grid.

- Claim 1: a wall that the running toolpath left, 0.1 mm to 1.1 mm over the tip and 0.3 mm inside the rim, is a `Strike`.
- Claim 2: the same wall 0.05 mm outside the rim is never a `Strike`.
- Claim 3: wood of an earlier toolpath in a cell cut in part, under the tolerance, is `Undecided(EarlierWood)`. It is not `Strike` and not `Clear`.
- Claim 4: a wall 0.035 mm inside the rim at a 0.5 mm cell, 1.0 mm over the tip, is `Undecided(NarrowWood)`.

| Injection | Must go red |
|---|---|
| Put `- tolerance` back on the candidate line | claims 1, 3, 4 |
| `sub_sample_tops` gives `Uncut` for `Unknown` | claim 3 (a false strike) |
| `FootprintWood::Unknown` under the tolerance gives `Clear` | claim 3 |
| `FootprintWood::None` gives `Clear` | claim 4 |

### 4.2 `a_descent_into_wood_holds_the_plunge_rate_g_dropfeed.rs`

Fixture 1: the shelf of `p22f2`. Fixture 2: a small mesh whose log says `shipped sweep`.
A stock replay in the test, finer than the planner cell, gives the wood of each move.

- Claim 1: no fed move of the slice that meets wood over 0.5 mm has a Z rate over the plunge rate. Today 46 moves break it.
- Claim 2: no `DescentRate3d` cap lies on a move that removes nothing.
- Claim 3: on fixture 2 no uncapped sweep move has a chip area over the pass ceiling.
- Unit test of `step_verdict`: one row for each rule of 2.2, and one row for a descent with slope 0.25.

| Injection | Must go red |
|---|---|
| Rule 4 only when `load > ceiling` (the law of today) | claim 1 |
| Remove the `plunge_rate` term of `capped_step_factor` | claim 1 |
| Remove rule 3 | claim 2 |
| Rule 4 only when `shape_split` | the slope 0.25 row |
| The sweep calls `sink.emit(Cut)` directly | claim 3 |

## 5. Stop rules

Stop and report to the lead. Do not adjust a number to pass.

1. 23: a false strike on one of the 22 gate programs, the 51 design16k programs or the 18 nut jobs.
2. 23: the simulation of the largest gate program gets slower by more than 1 %.
3. 25-A: one byte moves.
4. 25-B: the added fed time is over 23 s on the shelf, over 54 s on `riv2_geo` or over 102 s on `riv8_geo`. These are the limits with all fast descents, air included.
5. 25-B: a point moves by more than the cut tolerance, or a golden moves that is not Geodesic Adaptive.
6. 25-C: the number of entries rises. A full slot can read a little over `FULL_SLOT_LOAD` because of the cell, and rule 2 then splits it.
7. 25-C: the added time is over 35 s on `riv2_geo`.

## Evidence (for the lead)

### E1. Row 23: why the check is silent

- The check opens a candidate only when the tip is more than 2.207 cells under `conservative_top` (`collision.rs:613`, `verdict`) [C].
  The tolerance pays for a cell bound that charges the whole cell square. The sub-sample read of row 5d has no such error, so known wood does not need it [I].
- **What an `Uncut` sample at `conservative_top` does.** `Uncut` covers two cases today [C]:
  - No earlier toolpath cut the cell. The bound is the true top of the wood, so a strike is correct.
  - An earlier toolpath cut a part of the cell. The bound stays at the old top, because only one stamp over all 16 samples lowers it. The sample then shows wood that can be gone.
- A strike on the second case with no tolerance adds false strikes: 1592 to 2386 (set 1, 0.5 mm), 2 to 8 (gate, 0.2 mm), 6 to 11 (gate, 0.5 mm) [M `S/ana2.py`]. Hence `Unknown`.

### E2. Row 23: numbers

Truth: the exact replay (`r2.c`, 0.05 mm). The emulator `S/e.c` agrees with the real check on 334 of 334 readings [M `S/val.py`].
"Line" = the rapid goes in the information line. D = this design. C = D without the line for `None` under the tolerance.

| Set | Cell | Rapids | True | Now | C | D |
|---|---|---|---|---|---|---|
| 1: 167 changed programs | 0.2 | 15300 | 167 | 165 strikes, **2 silent** | 167, 0 silent | 167, **0 silent** |
| 1 | 0.5 | 15300 | 167 | 140 strikes, 3 lines, **24 silent**; 330 false lines | 163, 3 lines, 1 silent; 330 | 163, 4 lines, **0 silent**; 478 |
| 2: 51 of design16k | 0.2 | 2165 | 0 | 0 | 0 | 0 |
| 2 | 0.5 | 2165 | 0 | 33 lines | 33 | 48 lines |
| 3: 22 gate programs | 0.2 / 0.5 | 423 / 437 | 0 | 0 | 0 | 0 |
| 4: 18 nut jobs | both | 326 | 0 | 0 | 0 | 0 |

- False strikes: 0 in each set, now and with D. The added lines lie in programs that already show the line (10 in set 1, 1 in set 2). One row shows for each toolpath, so no program gets a new row.
- The 4 lines on true contacts have the wood 0.012 to 0.035 mm inside the rim. The sample pitch is 0.125 mm at this cell, so no sample sees it.
- **Worst case: count all cut wood as wood of an earlier toolpath.** D adds no false strike over today in any set. It adds lines:
  300 to 334 (set 1, 0.2 mm), 3065 to 6117 (set 1, 0.5 mm), 307 to 636 (set 2, 0.5 mm), 0 to 6 (set 3, 0.2 mm). This is a limit, not a forecast.
- **Small clearance test** (`S/low.py`, 214 runs): each vertical rapid down that ends under the stock top goes 0.40 or 0.47 mm lower. The true clearance is then 0.10 or 0.03 mm. D gives 0 false strikes. Lines go from 48 to 58, in set 2 at 0.5 mm only.
- **Cost.** D adds at most 92 footprint reads (0.2 mm) and 3128 (0.5 mm) for 15300 rapids of set 1, and 6 for the gate set. One read costs at most 0.9 to 4 ms (`design_5d_false_rapid.md` section 11), so the gate set pays 6 to 24 ms in total [I]. No storage is added.

Limits of this evidence: most programs have one toolpath, so the `Unknown` arm has little real data. Only vertical rapids were lowered.

### E3. Row 23: alternatives rejected

- Keep the sample levels across toolpaths: exact, but 8 B for each cell and 64 B for each edge cell.
- Lower `conservative_top` at `end_toolpath`: it changes the link heights, so it changes motion.
- Rule C: one contact stays silent, and two thresholds stay in one function.

### E4. Row 25: what the move is

Move 1122 of the triage is move 1142 after S1 (`fix_5_s0_s1_report.md:156`). The base CLI gives the same reading on the shelf: ae 11.25, ap 7.50, ratio 1.33 [M `S/r25/out/`].

- The move goes from (92.16, 44.40, 20.0) to (92.16, 46.62, 12.5). It goes down off the shelf edge: 7.5 mm over 2.22 mm, at F 1000 with no cap [M `S/r25/shelf.rep`, n = 1131].
- **Exact geometry of the move:** width 10.6 to 12.7 mm, depth up to 17.5 mm, volume 333 mm³. The wood is real.
- The chip area is 36 to 53 mm². The pass ceiling is 117.5 mm², so the load is lawful (0.31 to 0.45).
  The rectangle 11.25 x 7.5 = 84 mm² is not cut: the two maxima lie at different places.
- The unlawful number is the Z rate: 959 mm/min, 3.2 times the plunge rate.
- **Stage: the step loop of `plan_and_emit_region`** (`clearing.rs:4311`, loop from about 4600). The trace puts the move in the cut of "Pass 11 keep-down link", after a `stock_read_3d` cap at 1125, and only the step loop makes that cap [M `S/r25/out/tp_1_adaptive3d1.json`]. The branch is `deep || load > ceiling` = false [I, from the exact area].
- `lift_to_level` (`clearing.rs:3753`) raises the 2D path onto the shelf. That makes the steep step [C].
- **Not the S3-small class.** S3-small acts on wood that stands over the one-pass limit after a level, and not after the last level. This fixture has one level, and 17.5 mm is under the 18 mm pass [C `complete_level.rs`].
- **What the repair does to `p22f2`.** The test goes green because it skips each move with a `feed_cap` [C]. The width stays 10.6 to 12.7 mm. Do not report the repair as a width repair.

### E5. Row 25: origin

The commit is **not proven**. The test was green on 2026-11-10 (`P22b.md`) and red in the first December log. `triage.md` names e038bb5d2 (2026-12-08) as probable.
A proof needs builds, which this task does not permit. The lead can bisect with `p22f2`. The missing descent limit is older than that commit (D65, P22f-2a) [C].

### E6. Row 25: real jobs and cost

Base CLI, only Face 5 and 3D Rough of the rivmap100 fixture, exact replay at 0.05 mm (`S/r25/*.r2`, `cnt.py`). D 6, F 2400, plunge 500.

| Run | Fed time | Fast descents into wood | Median / max Z rate | Added, wood only | Added, all fast descents |
|---|---|---|---|---|---|
| shelf (D 18, plunge 300) | 734 s | 46 | 854 / 964 | 21.5 s | 22.8 s |
| `riv2_geo`: geodesic, DPP 2 | 1292 s | 1411 | 1060 / 2282 | 43.0 s | 53.6 s |
| `riv8_geo`: geodesic, DPP 8 | 297 s | 1895 | 1242 / 2282 | 95.0 s | 101.3 s |
| `riv2_cp`: contour_parallel, DPP 2 | 1630 s | 706 | 1051 / 2245 | 25.9 s | 34 s |

- The two `riv*_geo` runs use the real map with the strategy changed to geodesic (`mkriv.py`). `riv2_cp` is the stored job. The added time is in wood.
- DPP 8 pays 32 % of its fed time. This is the largest cost, and the lead must know it before 25-B.
- Programs on disk (`S/r25/sd.out`, upper limit with air): `adaptive3d.nc` 11 moves, +1.4 s. `rivmap100_live_0925.nc` (contour_parallel) 672 moves, +53.4 s. The 18 mm back rough `base.nc` 0.

### E7. Row 25: the perimeter sweep

- When `grown_outlines` refuses, `clear_one_region` (`clearing.rs:4037`) sends the lifted ring as one `Cut`. It reads no load, and it sets no cap [C].
- `riv2_geo` cuts 392 mm at F 2400 over 1.5 times the ceiling area: width 6.0 of 6, depth 2.0, 4.6 times the ceiling [M `riv2_geo.r2`]. The seven longest runs lie at level Z 6, before the first `stock_read_3d` cap of a region there. The log says `shipped sweep` for the two regions of that level.
- `riv8_geo` keeps the grown outline on its large region, and it has only 3.3 mm of such cuts. The two runs agree with the cause. No tag on a move names the sweep, so the stage is [I], strong.
- Cost of a cap on the 392 mm: 25 s with the measured areas, 35 s if each one is a full slot (arithmetic).
- The code knows this slot: `GEODESIC_SWEEP` in `cuts.rs:345` and the exemption `U-PerimeterSweep`. No limit caps it before the simulation.

### E8. What stays open

1. **ContourParallel has the same descent fault** (706 moves on `riv2_cp`). `level_contour.rs::run_feed_cap` caps only over the ceiling, with one factor for the whole run. `emit_runs` can also reverse the run after the cap is computed, so a climb becomes a descent. The repair must read each move after `emit_runs` sets the direction. It needs its own row.
2. `waterline_cleanup` (`clearing.rs:2413`) sends its runs with no cap. Not measured.
3. `step_load` reads the planner stock before the open run is stamped. It can read wood that the run already cut, and cap a step in air. Claim 2 of 4.2 and stop rule 4 watch this.
4. The commit of origin of row 25.
5. The fed times come from distance and feed. They hold no acceleration.

## Lead rulings, 2026-12-26

1. Row 23: accepted. It starts after the app build.
2. Row 25-B: L1, the plunge rate. The job of the fixture (contour_parallel, DPP 2, oak) pays 1.6 % for the same rule in row 28.
   Geodesic pays 3.3 % at DPP 2. The 32 % at DPP 8 is a changed job; each added second there is in wood. The operator knows
   the number and can refuse it before the commit.
3. `MotionClass` names a move for the reports. Its doc "is not a hazard" is wrong for a descent into deep wood. 25-B limits
   that sentence to the entry ramps that `feeds/ramp.rs` resolves, and names `step_verdict` as the owner of the slice descents.
4. 25-C (queue row 27) and ContourParallel (row 28) follow, each one a commit.
