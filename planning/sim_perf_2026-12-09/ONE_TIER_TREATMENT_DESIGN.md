# One tier treatment: design (2026-12-12)

Operator ruling 2026-12-12: the tier map treatment is not a user choice. The
product has one planner behaviour. Marks: [C] read in the code (file:line),
[M] measured (file named), [P] proved here, [I] inferred.

## 1. Recommendation (five lines)

1. Keep `formed` as the only residual. Delete `Raw` and `SlopeCompensated`, the
   `ResidualTreatment` enum, and every `treatment` field.
2. The 1320 mm2 loss does not come from the formed criterion. It comes from the
   island stage. That stage gives every tier 1 component under 16 mm2 (and
   every island over the cap) back to the big ball.
3. New island rule: a cell that the map labels for a fine tier stays with that
   tier. A small component becomes a "speck". It is owned and it gets a band of
   the tier tool's cusp radius. The cap demotes an island to a speck. The cap
   never drops it. One `union_all` merges all machining bands of a tier.
   This union also changes plans with no specks (2.2 item 6).
4. On the rebuilt rivmap100 map, tier 0 ground with a relative residual above
   0.15 mm falls from 269 mm2 (formed today) and 272 mm2 (SC today) to 1 mm2
   [M]. The tier 1 time is open: the estimate is 2233-2546 s against
   2345.907 s base [I].
5. Land the deletion and the island rule as one stage. The deletion alone is
   "formed today", and that run is the regression.

## 2. The decided design

### 2.1 The criterion (one owner: `maps/tier_map.rs`, `formed_walk`)

- Label of a cell = the coarsest ladder tool k with
  `formed_k − formed_finest ≤ tolerance_mm`.
  `formed_k(p) = min over cells c, |p − c| ≤ radius_k, of tip_k(c) + h_k(|p − c|)` [C tier_map.rs:229-247, `formed_walk` :1129-1190].
- `compute_tier_map` (tier_map.rs:1205) calls `formed_walk` with no match.
- `TierMapParams` (tier_map.rs:~483) has no `treatment` field.
  `TierMap` (tier_map.rs:~520) has no `treatment` field.
- Delete these items: `ResidualTreatment` (tier_map.rs:209-248), `raw_walk` (:792),
  `compensated_walk` (:872), `reference_gradient` (:839) and
  `MAX_COMPENSATED_GRADIENT_SQ` (:285). Also delete each helper that the
  compiler then reports dead (`tier_for` :696, `classify_cell` :731,
  `reference_drop` :649 when `formed_walk` does not call them).
- Move `cl_offset_bias_mm` (:317), `slope_bias_scale` (:293) and
  `MAX_COMPENSATED_SLOPE_DEG` (:277) to `maps/reach_map.rs`. Move their lib
  tests (tier_map.rs:1319-1367) with them. The only users are the reach map
  docs (reach_map.rs:40, :70, :1256) and `tests/reach_map_p5.rs:35,166` [C].
  Do not change their behaviour.
- Update the module doc of `tier_map.rs`. The T2 section describes a deleted
  arm. Keep one paragraph that tells why the tool-centre residual has a slope
  bias, and why the formed residual has none.

### 2.2 The island rule (one owner: `maps/tier_islands.rs`, `extract_tier_islands`)

Per fine tier k, after the close and the hole fill (tier_islands.rs:965-986):

1. `comps` = the 8-connected components (no change).
2. `islands` = the comps with `cells·cell_area ≥ min_region_area_mm2`, sorted
   largest first (the sort at :1000 does not change).
3. `specks` = the comps under the min area, plus each island after position
   `max_regions_per_tier`. The cap moves islands into `specks`. Delete the
   `kept.truncate` at :1018-1030.
4. Ownership: `owned_mask` holds the islands AND the specks. The finest-first
   partition (:1037-1050) does not change. It only gets more cells.
5. Owned polygons: one per island and one per speck (offset 0).
6. Machining polygons:
   - each island is grown by `overlap_mm` (no change, :1085-1100);
   - each speck is grown by `speck_band_mm(cusp_radius_k)`;
   - then `machining = Polygon2::union_all(&machining)` [C polygon.rs:433,
     `geo::unary_union`].
   This union is a deliberate GLOBAL change, not a speck detail:
   - Today the per-island bands overlap each other. On the rebuilt map, the
     23 formed island bands make 3 connected pieces, and the 12 SC bands make
     1 [M speckpieces2.py].
   - The scallop gives each region its own ring set (finish/scallop.rs:1162-1166
     [C]). So today the planner cuts each band overlap twice [I].
   - `RegionSet` states "disjoint by construction" (geometry/region_set.rs:14
     [C]). Today the tier source breaks that contract. The union restores it.
   - With the specks, formed gives 8 pieces [M], not 23 + 105 polygons.
   - Rejected, narrow rule a: keep the island polygons and add each speck
     group as its own polygon. Formed: 23 island polygons plus 105 speck
     groups [M speckpieces2.py]. Each region is its own ring set and its
     own links.
   - Rejected, narrow rule b: merge a speck group only into the island bands
     it touches. Formed: 95 of 105 groups touch a band, 10 stand alone
     (77 mm2) [M speckpieces2.py]. The bands still overlap each other.
   - Preconditions [C]: the tier boundary is `containment: Center` and
     `offset: 0.0` (session/multitool.rs:1411-1416, `tier_boundary`). So
     `effective_boundary_reported` does not shrink a band, and
     `RegionSet::processed` keeps every piece (it applies `largest_by_area`
     only when the offset is not 0, geometry/region_set.rs:130-133).
   - Holes survive the union: `multipolygon_to_polygons` calls
     `Polygon2::from_geo_polygon`, which keeps the interiors
     (polygon.rs:2313-2321, :265-268). `RegionSet::contains` tests the holes
     (`PolygonSlabs`, polygon.rs:2113-2122). Holed island regions are a
     current input (tier_islands.rs:341 doc: one island with 2 263 holes).
   - The union also changes plans with no specks (fewer, larger regions).
     The lead run of section 6 measures it.
7. New function, the only owner of the speck band:

```rust
/// The band (mm) a speck of a fine tier is grown by. A ball tool cuts a point
/// at horizontal distance up to its tip radius from the tool axis (contact on
/// the ball part, slope below 90° − taper). With `containment = center` the
/// axis must reach the speck grown by that radius, or the speck is not cut.
pub fn speck_band_mm(cusp_radius_mm: f64) -> f64 { cusp_radius_mm.max(0.0) }
```

8. `TierCapReport` (tier_islands.rs:~470-540): rename by meaning. No legacy
   names stay:
   - `dropped_area_mm2` → `demoted_area_mm2`;
   - `dropped()` → `demoted()`;
   - `truncated()` → `demoted_any()`.
   Add the field `specks: usize` and `speck_area_mm2: f64` to `TierIslandSet`.
9. `max_close_raises` and the raise loop do not change. A raise still merges
   first. Default 0 [C DEFAULT_MAX_CLOSE_RAISES].
10. `coarse_skips_fine_islands` (default `false`, session/multitool.rs:294
    [C]) does not change. With the dial on, tier 0 takes the complement of
    every `owned_mask` (session/multitool.rs:1553-1560 [C]). The specks are
    owned, so they become holes in the tier 0 complement too. This is the
    rule: the fine tool finishes an owned cell, and the coarse tool skips it.
    The complement gets more holes; its region-cap warning (near :1602)
    still reports a truncation. No new code.
11. Rewrite the module doc section "What a dropped island means" (:88-94). The
    new rule: no labelled cell goes back to a coarser tool. The coarseness
    dial and the min area only choose between the 2.0 mm blend band and the
    cusp-radius band.

### 2.3 The fields that go (the stated break)

| Surface | Today | After |
|---|---|---|
| Project file | `[...planned_tier_regions] treatment = "raw"/"slope_compensated"/"formed"` [C compute/config.rs:747] | The field does not exist. An old file loads. Serde ignores the key [I]. The recipe re-plans as the one behaviour. |
| Core spec | `MultitoolPlanSpec::treatment` [C session/multitool.rs:188, default :288] | Deleted. |
| Core recipe | `PlannedTierRecipe::treatment` [C session/multitool.rs:1433] | Deleted. |
| Tier map cache key | `treatment` [C maps/tier_map_cache.rs:110,125] | Deleted (memory only, no file). |
| GUI planner state | `treatment` in `TierMapKeyEcho` and in the dialog state [C rs_cam_viz/src/state/multitool_planner.rs:157,202,262,351,385] | Deleted. No UI row shows it today [C rg of ui/]. |
| MCP | not a parameter [C rs_cam_viz/tests/generate_all_fixpoint_parity.rs:256-259]; the bridge seeds it from the core default [C rs_cam_viz/src/app/mcp/generation.rs:774-777] | Delete the seed line. The pin at :256 stays. |
| MCP cap report | `dropped`, `dropped_area_mm2` [C rs_cam_viz/src/mcp_bridge.rs:1483-1484], `{prefix}_truncated` [C rs_cam_mcp/src/response.rs:417] | Renamed `demoted`, `demoted_area_mm2`, `{prefix}_demoted`. Wire break; state it in the commit. |
| CLI | no flag [C rg of rs_cam_cli] | No change. |

Break statement for the commit:
- an old project file with any `treatment` value re-plans tier regions with
  the formed residual and the speck rule on its next generation;
- the rivmap100 benchmark fixture and the `t3b_r10` test fixture
  (`crates/rs_cam_core/tests/fixtures/t3b_r10_scallop_islands_2026-09-08_e4d817e9.toml:1692`)
  are such files, so the benchmark baseline moves;
- two MCP cap keys change their names.

## 3. Edit list (one stage, in this order; a gate after each step)

Caution: do not commit between steps. Steps 1-6 land as one change.

1. `maps/tier_islands.rs`: the speck rule (2.2). Rename the cap report.
   Update `rs_cam_viz/src/ui/multitool_planner.rs:920-925` and its tests at
   :1014-1100, `rs_cam_viz/src/mcp_bridge.rs:1483-1484`, and
   `rs_cam_mcp/src/response.rs:417,656,674,837`.
   Gate: `cargo test -p rs_cam_core -q --lib tier_islands`, then the
   sentries `tier_islands_i1`, `tier_islands_speck_weld` and
   `a_small_hole_in_a_fine_island_is_filled_g_holefill`. Then
   `cargo test -p rs_cam_mcp -q`.
2. `maps/tier_map.rs`: the one criterion (2.1). Move the bias helpers to
   `maps/reach_map.rs`. Delete the variant tests at tier_map.rs:1441-1464.
   Gate: `--test tier_map_walk_t1`, `--test tier_map_cache_t3` (with
   `test-support`), `--test reach_map_p5`, and
   `--test a_formed_residual_has_no_slope_bias_g_formed`.
3. `maps/tier_map_cache.rs:110,125`: delete the key field. Gate:
   `--test tier_map_cache_t3`.
4. `compute/config.rs:747`, `session/compute/generation.rs:329,357,1592,1611`,
   `session/multitool.rs` (:177-188 field and doc, :288, :645, :871, :962,
   :981, :1408, :1433, :1679, :1796, and the sentry :2192-2198). Gate:
   `cargo test -p rs_cam_core -q --lib multitool`, and the planner sentries
   `the_planner_is_one_command_f040`, `planned_tier_regions_boundary_o2`,
   `multitool_plan_emission_o1` and `multitool_preview_u1`.
5. Viz: `state/multitool_planner.rs` (delete the field and the test lines
   :512, :537), `app/mcp/generation.rs:774-777`. Gate:
   `cargo test -p rs_cam_viz -q --lib` (alone, `-j 4`, `--test-threads 2`).
6. Tests (a literal goes; each moved number is reported, not re-pinned):

| Test | Rule |
|---|---|
| `tier_map_slope_t2.rs` | Delete the file. Its subject is gone. |
| `a_formed_residual_has_no_slope_bias_g_formed.rs` | Delete the `Raw` arms. Keep the formed assertions. Rename the tilted-plane test to the formed half only. |
| `tier_map_walk_t1.rs`, `tier_map_cache_t3.rs`, `tier_islands_i1.rs` | They use `TierMapParams::default()` (today `Raw`, tier_map.rs:492). Labels and `drop_call_count` pins can move: report. |
| `multitool_preview_u1.rs:91,145,165`, `band_cell_ownership_g2.rs:174`, `valley_branch_falsifier_h1.rs:1514`, `zone_coherence_census.rs:747`, `banded_raster_costed_f2.rs:683`, `job_rows_recommend_and_preview_wp14a.rs:176`, `tier_band_overlap_g_overlapfill.rs:108,568,582,1096` | Delete the literal. Report every moved assertion. |
| `maps/tier_islands.rs:1377`, `maps/rest_heatmap_mesh.rs:625` (both in `#[cfg(test)]` [C rest_heatmap_mesh.rs:483]) | Delete the literal. |
| The other `TierMapParams` users (`catchment_basin_census_w0`, `graded_raster_e1`, `graded_raster_tier0_e2`, `reach_map_residual_p5_1`, `spacing_prize_split_f1`, `thin_organic_island_widths`, `valley_prize_census_h0`, `wanaka_region_capture_f1`) | Compile them. Report every moved assertion. |

   Gate: the new sentry (section 4), clippy on the workspace, `cargo fmt
   --all -- --check`.
7. Docs: `maps/CLAUDE.md` (the G-FORMED line names one criterion; add the new
   sentry; delete `tier_map_slope_t2`). `session/multitool.rs` doc of the plan
   defaults. Then the lead runs (section 6).

## 4. The sentry and the injections

New file `crates/rs_cam_core/tests/a_fine_speck_stays_with_the_fine_tool_g_onetier.rs`.
Copy the plan-then-simulate frame of `tests/tier_arcfit_burial_f4.rs`.

The relief (a flat plate, top z = 0, a synthetic mesh):
- 6 square pockets 3 × 3 mm, depth 1.0 mm (the specks);
- 6 slots 3 × 16 mm, depth 1.0 mm, 6 mm apart (the islands);
- the ladder: a ball R2.0 and a ball R1.0 (not tapered, so the numbers below
  hold exactly);
- the spec: tolerance 0.15, cell 0.4, `max_regions_per_tier = 4`, other
  dials at the plan default.

Layout (each gap is edge to edge):
- slots S1..S6 in a row, 3 mm apart. Two 2.0 mm bands overlap over a
  3 mm land (2 + 2 > 3). No weld: the close radius is 0.5 mm.
- pocket P1 sits 2.0 mm from the end of S1. Its 1.0 mm band meets the 2.0 mm
  band of S1 (1 + 2 > 2). No weld (2.0 > 2 × 0.5).
- pockets P2..P6 stand 8 mm or more from every other feature.

Derivation [P] (top z = 0, slot floor z = −1, y across the slot, |y| ≤ 1.5):
- R2 in a 3 mm gap rests on the two rims. Its centre is at
  `z = 2 − (2 − sqrt(4 − 1.5²)) = 1.323`, and its tip at −0.677.
  `formed_R2(y) = 1.323 − sqrt(4 − y²)`.
- R1 (diameter 2) touches the floor for |y| ≤ 0.5. Toward a wall it leaves a
  1 mm fillet: `formed_R1(y) = −sqrt(1 − (|y| − 0.5)²)` for 0.5 ≤ |y| ≤ 1.5.
- The relative residual `formed_R2 − formed_R1` is 0.323 at y = 0, 0.387 at
  0.5, 0.445 at 0.81, 0.437 at 1.2, 0.331 at 1.4, 0.13 at 1.49, and 0 at
  the rim. It GROWS toward the walls and stays above 0.15 for about
  |y| < 1.48.
- The grid over-read is at most `0.4²/(4·1.0) = 0.04` (E1). 0.323 − 0.04 >
  0.15, so the grid labels the core of each slot.
- A slot island is about 3 mm wide and at least 14 mm long: more than
  2.4 × 14 = 33.6 mm2, above the 16 mm2 min area (`(2·1.0)²·4`,
  tier_islands.rs:159-162, :378-380).
- A pocket is a speck by its footprint. Outside the pocket both tools sit on
  the flat top, so the residual is 0. A 3 mm span holds at most 8 cell
  centres at cell 0.4. So the label holds at most 8 × 8 × 0.16 = 10.24 mm2,
  below 16. The close and the hole fill do not grow a convex label.
- The pocket centre: R2 rests on the four edge midpoints at 1.5 mm, so the
  residual is 0.323 there too.
- So today: the min area drops the 6 pockets, and the cap 4 drops 2 slots.

Assertions:
1. Plan, no simulation: take the set that the generator receives. That is
   the tier 1 `RegionSet` after `processed` and after
   `effective_boundary_reported` (the path of session/compute.rs:169-180 and
   session/compute/generation.rs:366-369), not `TierIslandSet::machining`
   alone. Every cell with label 1 is inside that set. Its 8 points at distance `speck_band_mm(1.0)` are
   inside it too. No two machining polygons of tier 1 overlap (the layout
   makes S1-S6 and P1-S1 overlap before the union).
2. Simulation (cell 0.1): on each feature's centre floor (pocket: the central
   0.6 × 0.6 mm; slot: the central strip 0.6 × 10 mm) the deviation (stock top
   − model) is ≤ 0.15. Today these floors read about 0.32 [P].
3. `TierCapReport::demoted()` is 2 for tier 1. The tier owns all 12 features.
4. Load test: a TOML string with `treatment = "raw"` and one with
   `treatment = "slope_compensated"` under `planned_tier_regions` both load.

Injections that must go red (each one breaks one term):
1. Restore the min-area drop (specks not owned) → assertions 1 and 2 go red
   on the pockets.
2. Restore `kept.truncate(max_regions_per_tier)` → assertions 2 and 3 go red
   on 2 slots.
3. `speck_band_mm` returns 0.0 → assertion 1 goes red (the offset points).
4. Delete the `union_all` call → assertion 1 goes red (S1..S6 bands and
   the P1 band overlap).
5. Put `#[serde(deny_unknown_fields)]` on `BoundarySource` → assertion 4 goes
   red.
6. Set `containment: BoundaryContainment::Inside` in `tier_boundary`
   (session/multitool.rs:1415) → assertion 1 goes red on the pockets (a
   1.0 mm band less the R1 radius is empty).

Keep `a_formed_residual_has_no_slope_bias_g_formed` as the slope sentry of the
criterion. The compiler holds the "no choice" rule: no type names a treatment.

## 5. Stop rules

- Steps 1-6 land together or not at all. Do not ship the deletion alone.
- A moved pin in an existing test: report the test, the old and the new
  value. Do not re-pin. The lead decides.
- Do not change `DEFAULT_OVERLAP_MM`, `MIN_REGION_AREA_TOOL_DIAMETERS_SQ`,
  `DEFAULT_MAX_REGIONS_PER_TIER`, `DEFAULT_PLAN_CELL_MM` or any tolerance.
- If the new sentry takes more than 60 s, stop and report. The lead then puts
  it behind `heavy-tests`.
- If a change makes the tier boundary containment other than `Center` or
  its offset other than 0, stop. The union then needs a new design.
- If `Polygon2::union_all` fails on an input, or returns a polygon that does
  not contain an input cell, stop and report.
- Lead gate after runs 1 and 2 of section 6. Stop if one of these is true:
  - the rivmap100 tier 1 time is above 2345.907 s (base);
  - the whole-part area above 0.15 mm is above 1549 mm2 (base).
  The lead decides. The operator rule "more efficient, no new flag" is not
  met. Report the base-only zone and the tier 0 ground in every case.
- Do not run the fixture writer before the gate passes and the feed decision
  is made.

## 6. The lead runs

Build the profiling CLI from the change (the `gates.sh` form named in
`FIXTURE_REPLAN_CHECKS.md` setup). Use the UNCHANGED committed fixture
`planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`. Its recipe holds
`treatment = "slope_compensated"` (:711). The new binary ignores that key and
re-plans the tier regions at generation (session/compute/generation.rs:329-361
[C]). So runs 1 and 2 compare like for like with base.

1. Project run, the `run.sh` form:
   `~/.cache/rs_cam_simperf/replan/run.sh planning/fixtures/rivmap100/rivmap100_tiered_finish.toml ~/.cache/rs_cam_simperf/treat/run_onetier`
   (it runs `target/profiling/rs_cam_cli project "$P" --output-dir "$O"
   --resolution 0.1 --summary --sim-artifact --emit-gcode "$O/job.nc"` under
   `systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=0`).
   Read the tier 1 time and moves against base 2345.907 s / 91313 and formed
   1920.010 s / 75122.
2. Surface: `target/profiling/rs_cam_cli variants --base <file> --setup "Setup 1"
   --keep-through 8 --variant onetier=<file> --output-dir <dir> --deviations`
   on a temporary copy with `[job.simulation] resolution_mm = 0.1`
   (`--resolution` refuses, `FIXTURE_REPLAN_CHECKS.md` open point 1). Compare
   `deviations.bin` with `replan/var/base` and `replan/var/formed`.
   - Gate: whole-part area above 0.15 mm ≤ 1549 mm2 (base).
   - Report: the base-only zone (1320 mm2; cells above 0.15: base 105,
     formed 324 [M FIXTURE_REPLAN_CHECKS.md]) and the tier 0 ground.
3. The wanaka front relief, the R1 tier, against the 60.3 min / 5.7 % row of
   `planning/multitool_2026-11-26/FINDINGS.md:273`. It is the other measured
   relief of the formed default.
4. LAST, after the gate and the feed decision of `FIXTURE_REPLAN_CHECKS.md`
   open point 5: rewrite the benchmark fixture tier chain with
   `cargo test -p rs_cam_core --test tier_band_overlap_g_overlapfill -- --ignored write_rivmap100_tiered_finish_fixture`
   (it plans with `MultitoolPlanSpec::default()` and tolerance 0.15,
   tests/tier_band_overlap_g_overlapfill.rs:502-524).

## Evidence (for the lead)

### E1. The three treatments and their claims [C]

| Treatment | Per cell | Claim |
|---|---|---|
| `Raw` | `drop_z(k) − drop_z(finest) ≤ tol` (tier_map.rs:696-727) | Tip planes differ by less than tol. Biased up on slopes by `(R_k − R_f)(sec θ − 1)`. |
| `SlopeCompensated` | raw minus `(R_k − R_f)(sec θ − 1)`, θ from the finest drop plane over one cell; abstains above 75° (:277, :285, :872-949) | Removes the bias of a sphere on a plane. Not exact on curves or for the cone part. |
| `Formed` | `formed_k − formed_finest ≤ tol` (:1129-1190; `profile_kernel` :962 uses the shaft radius) | The surfaces the tools leave differ by less than tol. No slope bias. Grid over-read up to `cell²/(8R)` on an axis and `cell²/(4R)` on a diagonal; largest for the finest tool, so it errs toward the coarse tool (:1118-1128). |

All three claims are RELATIVE to the finest tool. None compares with the model.

How the default moved [C git]:
- 2026-12-06 f15c18842 (G-PLANDEFAULTS): the default became `Raw`. Its
  message: SC "gave two steep land areas to the big ball; Raw covers them
  (R1 52 min, 8.1 % over 0.1 mm, against 59 min and 13 %)". Before that, the
  MCP planner hard-coded SC. The rivmap100 fixture was written then, so it
  stores `slope_compensated`
  (planning/fixtures/rivmap100/rivmap100_tiered_finish.toml:711).
- 2026-12-06 evening a860b5ca6: the default became `Formed`
  (session/multitool.rs:288). Measured on the wanaka front only [M
  `planning/multitool_2026-11-26/FINDINGS.md:262-279`]: planner raw 70.3 min /
  6.2 % over 0.1 mm; formed 60.3 min / 5.7 %; formed at Set feeds 50.4 min.
- FINDINGS.md:230-233 [M]: SC made "rings with an empty inside", region holes
  (grey cells > 0.5 mm from any R1 pass: compensated 16.4 %, raw 0.04 %).

### E2. Where a user or an agent chooses the treatment today [C]

- GUI: no UI row. The dialog state carries the core default
  (rs_cam_viz/src/state/multitool_planner.rs:157, :202, :262).
- MCP: not a parameter (rs_cam_viz/tests/generate_all_fixpoint_parity.rs:256-259);
  the bridge seeds the core default (rs_cam_viz/src/app/mcp/generation.rs:774-777).
- CLI: none.
- Project file: `BoundarySource::PlannedTierRegions::treatment`
  (compute/config.rs:747). The file is the only real choice: a hand edit or
  an old file.
- Core tests and one display test: rest_heatmap_mesh.rs:625 (in `#[cfg(test)]`).

### E3. Data and the rebuild check

Data [M]: `~/.cache/rs_cam_simperf/replan/var/{base,formed,fill}/deviations.bin`
(1101 × 1101, cell 0.1, origin −5, −5; dev grid then top grid), footprints
`replan/T_base.npy`, `replan/T_formed.npy`. Scripts under
`~/.cache/rs_cam_simperf/treat/`: `morph.py` (dense tip planes and formed
surfaces R2/2.9° and R1/5.7° on the 0.1 grid), `zones.py`, `map04.py` (the
0.4 mm map grid, formed and SC labels), `islands.py` (the island pipeline),
`claim.py`, `cause2.py`, `options.py`, `specks.py`, `b10.py`.

Rebuild against the runs [M islands.py]:

| | raw label | islands | real run | machining | footprint agree |
|---|---|---|---|---|---|
| SC | 1548 mm2 | 12 | 11 | 7022 | 7014 (mach-only 7) |
| formed | 2500 mm2 | 23 | 25 | 6553 | 6524 (mach-only 29) |

The footprint-only rest (914 mm2 for SC) is the 1 mm sample dilation ring.
The rebuild is close enough to rank the options. It is not exact.

### E4. Why `formed` loses the 1320 mm2, and what got better [M]

`FIXTURE_REPLAN_CHECKS.md` zones: base-only 1320 mm2 (cells > 0.15: 105 →
324). Formed-only 681 mm2 (192 → 106). New > 0.15: 428; gone: 284.

The 324 mm2 that are > 0.15 in the base-only zone after `formed`
(`cause2.py`):
- SC labels say tier 0 on 241 of them. SC cut them only because its 2 mm band
  covered them (215 band, 83 owned).
- A, 140 mm2: formed labels them tier 1. The min area or the cap drops them
  back to tier 0. This is the island stage.
- B1, 72 mm2: the dense R2 formed gap ≤ 0.15, so the tier 0 pass leaves more
  than the tool form (pass excess).
- B2, 79 mm2: R2 gap > 0.15 but exact `formed_R2 − formed_R1 ≤ 0.15`. R1
  also leaves material (mean R1 gap 0.117). This is the relative claim.
- B3, 33 mm2: the exact residual > 0.15 but the 0.4 grid reads ≤ 0.15. This
  is the documented grid over-read (bound `0.4²/(4·1.0) = 0.040`).
- Slope: < 45° on 163, 45-75° on 161, > 75° on 0.

The cells that got better: 87 mm2 went from > 0.15 to ≤ 0.15. Formed labels
50 of them tier 1; SC labels 11. 48 are formed-owned; on 63 the R2 gap is
> 0.15. So formed won where its label is right and the SC label is wrong.

Whole-part per cell [M claim.py]: cells labelled tier 0 where the dense R2
gap is > 0.15: SC 2141 mm2, formed 806 mm2. Per cell, formed is the better
criterion.

### E5. Is `slope_compensated` right? No [M]

- Per cell it mislabels 2.7 times the area that formed does (E4).
- It looks right on rivmap100 because it makes many sliver islands, and each
  carries a 2 mm band. The bands cover the specks. The cost is 425.9 s of
  tier 1 time (2345.907 against 1920.010 s, FIXTURE_REPLAN_CHECKS.md).
- The base run's 1549 mm2 above 0.15:
  - frame edge (3 mm band): 20;
  - tier 0 ground: 310, of which the R2 tool form leaves > 0.15 on 254;
  - inside the tier 1 footprint: 1219, of which the R1 tool form leaves
    > 0.15 on 814. No tier map fixes those 814 mm2: R1 cannot reach.
- Pass excess (dev − tool form gap) in tier 1 ground: p50 0.015 / p90 0.070
  at 0-45°, p50 0.016 / p90 0.071 at 45-75°.

### E6. The options on the rebuilt map [M options.py, specks.py, b10.py]

Metrics in tier 0 ground (inner part, 3 mm edge excluded), mm2.
"rel" = `gap2 − gap1 > 0.15` (the claim fails); "gap2" = R2 form > 0.15;
"sim" = cells > 0.15 in the formed run where only tier 0 cut / those cells.

| Option | machining | pieces | rel | gap2 | sim |
|---|---|---|---|---|---|
| SC today (drop) | 7022 | 1 | 272 | 376 | 150/850 |
| formed today (drop) | 6553 | 3 | 269 | 433 | 438/1899 |
| **formed + speck band 1.0** | **7622** | **8** | **1** | **48** | **72/1086** |
| SC + speck band 1.0 | 8075 | 2 | 6 | 23 | 10/436 |
| formed, no drop, band 2.0 | 8368 | 1 | 0 | 13 | 21/547 |
| formed, tol − 0.03, drop | 7405 | | 130 | 233 | 267/1406 |
| formed, tol − 0.03 − 0.04, drop | 8468 | | 29 | 56 | 73/649 |

Speck band sweep, formed, tol 0.15 (machining / pieces): band 0: 6841 / 96;
0.4: 7113 / 44; 1.0: 7622 / 8; 2.0: 8368 / 1.

Specks today [M specks.py]: formed 278 components (371 mm2); 174 of them
reach outside every kept band (288 mm2), at p50 3.7 mm and p90 6.3 mm from
the nearest island. So most specks are not near an island band. A "merge into
the nearest band" rule does not catch them.

Why band 1.0 and not 2.0: 1.0 is derived (2.2 item 7). 2.0 is the blend band,
plan F2, still open (maps/CLAUDE.md). Band 1.0 already brings "rel" to 1 mm2.

Why not "SC + speck band": it costs 453 mm2 more machining than formed + speck
band, and per cell SC is the worse criterion (E4). The lead can revisit only
with a measured run.

Why not subtract the grid bound or the scallop from tol: each costs area and
fixes classes B1-B3 only partly (row "tol − 0.03 − 0.04": rel 29). A finer map
cell costs one full drop plane per tool per cell (tier_map.rs `formed_walk`
doc). Not chosen; the rest (B1, B2) is not a label error.

### E7. Cost and the benchmark estimate [I]

- The planner already plans with `formed` (session/multitool.rs:288), so the
  GUI and MCP plan cost does not change. The speck rule adds polygon
  extraction for each speck and one `union_all`.
- Project wall time [M FIXTURE_REPLAN_CHECKS.md]: base 40.98 s, formed 39.41 s.
- Tier 1 time from machining area: base 2345.907 s / 7022 mm2 = 0.334 s/mm2;
  formed 1920.010 / 6553 = 0.293 s/mm2. At 7622 mm2: 2233 s (formed rate) to
  2546 s (base rate). Base is 2345.907 s. The result is open. The 8 pieces
  (against 1 and 3) add links; `TIER_SCALLOP_HOOKUP_MM` makes a long link
  cheap (session/multitool.rs:~128), but the fixture tiers are
  `unified_finish`.
- Quality: tier 0 ground "rel" 269 → 1 mm2; sim-known > 0.15 cells 438 → 72
  mm2 (formed run cells). The surface must not get worse than base (1549 mm2
  above 0.15): a lead run decides (section 6).

### E8. Open points

1. The efficiency half of the operator rule is not proved. Run 6.1.
2. `cause2.py` slope-band percentiles printed NaN; this file quotes only the
   counts from those rows.
3. The serde ignore of the old `treatment` key is inferred: `BoundarySource`
   has no `deny_unknown_fields` (compute/config.rs:659-661) and
   `session/load_report.rs` has no unknown-key report [C rg]. The sentry
   assertion 4 proves it.
4. The 814 mm2 that R1 cannot reach is a strategy or a tool question, not a
   tier map question.
5. The union of 2.2 item 6 changes plans that have no specks. Today the
   overlap of two island bands gets two ring sets [I]. Runs 6.1 and 6.2
   measure the net effect. `speckpieces2.py` holds the two rejected narrow
   rules [M]: (a) no merge, 105 speck groups as extra polygons; (b) touch
   merge, 10 stand-alone groups (77 mm2). `speckpieces.py` counts the speck
   band cells outside every island band: formed 88 pieces, 1068 mm2.
