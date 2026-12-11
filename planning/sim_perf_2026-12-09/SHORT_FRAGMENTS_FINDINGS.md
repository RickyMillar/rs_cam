# Short fragments of the tier 1 finish (rivmap100 tiered finish)

Date: 2026-12-11. Benchmark at HEAD f8454750b. Design only; no code changed.
Marks: [M] measured in a named file, [C] read in code (file, function), [I] inferred.

## 1. Recommendation (five lines)

1. Premise check: the short runs are not air cuts. Per mm they remove about what long runs remove (0.0248 to 0.0348 mm³/mm; 0.0345 for runs >= 30 mm) [M short_runs.json]. A minimum-length rule cuts real material. Do not add one.
2. The cost is not refused links: the relink keeps 1 331 of 1 348 tier 1 junctions as links [M stdout.log]. The cost is the lifted link and its plunge landing: tier 1 has 818 `entry_plunge` moves, 161.8 s, median 0.725 mm [M plunge_time.py].
3. Another session has an uncommitted landing split in `push_link_landing` (`finish/surface_link.rs`). It feeds the air part of each plunge leg at the link feed. Measure it on this benchmark first; it reaches every run, not only the short ones.
4. A generator-side "drop the air run" rule cannot use the snapshot read: `required_tip_z` errs high by more than the floor on any slope. A correct rule needs a stamp of the op's own cuts. It is large; defer it until item 3 is measured.
5. `territory_clip` is dead here because `pencil_claims = false`, and nothing says so. The decided design below is the small fix: the inert-dial finding names `territory_clip`. The tier map (`tier_islands`) owns tier 1 territory, not the clip.

## 2. The decided design (small): `territory_clip` without `pencil_claims` is reported

### 2.1 Defect

`InertClaimsDialFinding::of_config` (`compute/execute/findings.rs` about 274-294) returns `None` at once when `cfg.territory_clip` is `true` [C]. But the clip runs only inside `if let Some(cfg) = claims`, and `claims` is `None` when `pencil_claims` is `false` (`compute/execute/finish_3d.rs:130-136`, `cfg.pencil_claims.then(..)`) [C]. So `territory_clip = true` with `pencil_claims = false` steers nothing, and no finding says so. The lead's `tclip` run hit exactly this: `job.nc` byte-equal and no warning [M coordinator message; `~/.cache/rs_cam_simperf/terr/tclip/`].

### 2.2 Rules (one owner: `InertClaimsDialFinding`)

| Item | Owner | Change |
|---|---|---|
| Clip is live | `InertClaimsDialFinding::of_config` | live only when `cfg.territory_clip && cfg.pencil_claims`; replace the early return `if cfg.territory_clip` by this test |
| `territory_clip` inert | new field `territory_clip_inert: bool` on `InertClaimsDialFinding` (`compute/toolpath_stats.rs` about 1657) | `cfg.territory_clip && !cfg.pencil_claims` |
| `min_rest_depth_mm` inert | same struct, existing field | non-default AND the clip is not live (the S4 mask is its only consumer) |
| `claims_reference` inert | same struct, existing field | unchanged rule |
| Text | `dials()`, `keys()`, `message()` on the same struct | add "Territory Clip on" and the key `territory_clip`; `message()` names `pencil_claims` as the switch |
| Narration | `append_inert_claims_dial` (`trace/narrate.rs:1264`) | no change; it prints `message()` |

- The finding stays report-only. No geometry changes (compute rule K6: no finding refuses).
- The defaults stay silent: `territory_clip = false`, `pencil_claims = false` give `None`, as now.
- No legacy path: the early return goes away; there is one live test.

### 2.3 Edit list (gate after each step)

Run every cargo command through `scripts/cargo_lane.sh`, inside `timeout`.

1. Add `territory_clip_inert` to `InertClaimsDialFinding` and fill it in every struct literal (`rg -n "InertClaimsDialFinding \{" crates`).
   Gate: `cargo test -p rs_cam_core -q --lib compute` builds and passes.
2. Change `of_config` to the rules of 2.2. Update `dials()`, `keys()`, `message()` and the struct doc ("What inert means per dial").
   Gate: `cargo test -p rs_cam_core -q --test inert_claims_dial_f4`.
3. Add the sentry cases (4.1) to `tests/inert_claims_dial_f4.rs`.
   Gate: the same test, then `--test findings_transport_join_h21` and `--test air_cut_denominators_lh1` (both name the finding [C rg]).
4. Gate: `--test every_op_keeps_its_toolpath_g_opgolden` must stay byte-equal (no geometry change). Then `viz --lib`, `mcp`, and clippy as the root gates say.
   CAUTION: if the struct reaches the MCP wire, `crates/rs_cam_viz/tests/snapshots/mcp_wire_surface.json` changes. That file has uncommitted edits from another session (git status 2026-12-11). Stop and ask the lead before you re-bless it.

### 2.4 Sentry and injections

Sentry: `cargo test -p rs_cam_core -q --test inert_claims_dial_f4`, with new cases:

1. `territory_clip = true`, `pencil_claims = false`: `Some`, `territory_clip_inert == true`, `keys()` contains `territory_clip`.
2. Same, plus `min_rest_depth_mm` off its default: `min_rest_depth_inert == true` too.
3. `territory_clip = true`, `pencil_claims = true`, `min_rest_depth_mm` off its default: `None`.
4. All defaults: `None`.

Injections that must go red:

1. Keep the old early return `if cfg.territory_clip { return None; }`. Case 1 goes red.
2. Set `territory_clip_inert = cfg.territory_clip` (forget `!pencil_claims`). Case 3 goes red.
3. Leave `territory_clip` out of `keys()`. Case 1 goes red.
4. Test `min_rest_depth_inert` against `territory_clip` alone. Case 2 goes red.

### 2.5 Stop rules

1. Any G-OPGOLDEN row moves: stop. This change is report-only.
2. The MCP wire snapshot moves: stop and ask (see the caution in 2.3).
3. Do not edit `finish/surface_link.rs`. It has 243 uncommitted inserted lines from another session (`git diff HEAD --stat`, 2026-12-11).
4. Do not build the air-run drop (E7 candidate 3) from this file. It needs its own design.

## Evidence (for the lead)

### E1. Inputs and scripts

- `~/.cache/rs_cam_simperf/finish/short_runs.py` writes `short_runs.json` and `short_runs.png`.
- `~/.cache/rs_cam_simperf/finish/short_runs_junc.py` writes `short_runs_junc.json` (junction hop classes, per-mm classes).
- `/tmp/claude-1001/s/707812270604/scratchpad/plunge_time.py` prints tier 1 time per intent (scratch; the numbers are copied in E4).
- Sources: `keep/lead_01/job.nc`, `tp_9_*.json` (tier 1), `tp_8_*.json` (tier 0), `wldir/after/intents_s2.json`, per-move removed volume from `band/wldir/simulation.json` (toolpath 9, carved into the stock that tier 0 left), relink counters from `keep/lead_01/stdout.log`.
- The tier sections of `keep/lead_01`, `band/wldir` and `terr/tclip` `job.nc` are byte-equal for all 4 toolpaths [M python `sections()` equality].
- Cut run = maximal run of `finishing_cut` moves. Junction = the moves between two runs.

### E2. Question 1: where the short runs are

Totals [M short_runs.json]: 1 283 cut runs; 465 shorter than 3 mm. Their junctions take 201.9 s and their cuts 49.1 s. All junctions take 521.1 s. Short runs remove 18.25 of 1 039.99 mm³.

| Kind | Short | All runs | Junction s | Cut s | Plunges | mm³ |
|---|---|---|---|---|---|---|
| MidSteep | 379 | 986 | 152.3 | 40.4 | 236 | 12.715 |
| VerySteep | 65 | 202 | 29.5 | 6.9 | 37 | 5.418 |
| Shallow | 21 | 95 | 20.1 | 1.8 | 14 | 0.121 |

Length: < 0.3 mm 69; < 1 mm 155; < 2 mm 140; < 3 mm 101.

Position, first match wins [M short_runs.json `short_position*`]:

| Class | Runs | Junction+cut s | mm³ |
|---|---|---|---|
| band_edge < 1.0 mm (near another region kind) | 176 | 106.8 | 6.646 |
| territory_edge < 1.0 mm (tier 1 occupancy edge) | 138 | 62.7 | 1.088 |
| territory_edge < 2.5 mm | 41 | 24.4 | 6.558 |
| interior | 77 | 41.5 | 2.776 |
| board_edge < 1.5 mm | 33 | 15.6 | 1.186 |

- MidSteep short runs lie on 235 of 739 rings; 181 rings carry only one. Top rings by id: 1 (16 runs), 720 (13), 289 (12), 287 (8).
- 17 short runs are closed loops.
- 464 of 465 midpoints have a tier 0 cut point within 0.35 mm.
- Median distance to the occupancy edge: short 1.52 mm, long 2.12 mm.
- The PNG (read) shows short runs over the whole board. They sit on the rims of the many small holes in the tier 1 occupancy and on the band seams. No single cluster dominates [M short_runs.png].

### E3. Question 2: which step cuts a pass into runs

- MidSteep: `cut_mid_steep` (`finish/unified_finish/band_kernels.rs`) runs the iso-field rings. In `finish/scallop/research.rs`, `keep_point` keeps a ring point when the mesh is covered AND the point is inside the region polygon. `split_run_ranges(.., 1)` splits the ring at each refused point, with a minimum run of 1 point [C continuous branch; `geometry/point_runs.rs` `split_run_ranges`].
- Only the first run of a ring chains to the previous ring by the helical connector (hop <= 1.5·stepover). Every other run starts with a junction [C `scallop/research.rs`, the helical rule].
- The discrete branch uses `split_runs` with a minimum of 3 points [C `scallop/research.rs`].
- So the thresholds are geometric: the region polygon (decomposition, inside the tier 1 machining boundary = owned islands + `overlap_mm` 2.0) and mesh coverage. No length threshold exists.
- `finish_region` then calls `relink_fragments` per region (`unified_finish.rs` about 2258) with `boundary: Some(&region_set)`, `airborne_links_may_leave_territory: true`, `flush_ride: true`, `reorder: true`, and the op's input stock as `link_ceiling` [C].

### E4. Question 3: what a drop leaves, what a merge needs, which rule refuses

Relink counters, tier 1 (generate index 5) [M keep/lead_01/stdout.log line 23]: `fragments=1348 surface_links=1331 retract_links=3 too_far=3 off_surface=0 outside_boundary=0 slower_than_retract=0 ceiling_above_safe_z=0`. No link rule refuses in practice. The stage already links almost every junction. (Tier 0, index 4: 117 fragments, 107 links.)

Junctions before the short runs [M short_runs_junc.json, 464 with a previous run]:

- XY hop: < 1 mm 141; < 3 mm 190; < 10 mm 112; <= 25 mm 15; > 25 mm 6.
- 453 of 464 are in the same region as the previous run; 212 are on the same ring.
- Peak Z <= 2 mm for 457; 7 reach 5.0 mm. These are local lifted links, not retracts.
- 283 of 465 short-run junctions hold an `entry_plunge` [M short_runs.json `short_junction`]. The mean junction is 0.43 s (201.9 s / 465) [M, derived].

Where the junction time goes, all of tier 1 [M plunge_time.py on keep/lead_01]:

| Intent | Moves | s | mm |
|---|---|---|---|
| finishing_cut | 85 459 | 1 823.5 | 31 675.5 |
| linking | 4 810 | 336.5 | 4 800.5 |
| entry_plunge | 818 | 161.8 | 642.6 |
| rapid | 49 | 14.5 | 693.3 |
| entry_ramp | 167 | 7.7 | 73.4 |

- Plunge length: median 0.725 mm, p90 0.957 mm. The plunge rate is 642.6 / 161.8 = 3.97 mm/s, about F240 [M derived].
- The rule that makes a plunge: `landing_at` plunges when `required_tip_z - entry.z > FLUSH_EPS_MM` (0.15 mm) [C surface_link.rs, `landing_at`, `const FLUSH_EPS_MM`]. The lifted link clears by `MACHINED_GROUND_CLEARANCE_MM` = 0.5 or `PLUNGE_CLEARANCE_MM` = 2.0 [C toolpath.rs:35, :26].
- [I] A median plunge of 0.725 mm is about 0.5 mm of clearance plus about 0.2 mm of read stock. So most of the plunge leg is in air. The uncommitted landing split (`push_link_landing`, `LinkLanding::Plunge { stock_top_z }`, working tree of `finish/surface_link.rs`) feeds the part above `stock_top_z` at the link feed. If 0.5 of each 0.725 mm moves to the link feed, the plunge time falls by about 0.5 / 0.725 of 161.8 s, about 110 s, less the feed time of that air leg. This is a bound to measure, not a result.
- The link rules at HEAD are the same as in the working tree except for that split (the diff touches `LinkLanding`, `push_link_landing`, the `landing_at` doc and return value, and a `derive`) [C `git diff HEAD`].

What a drop leaves (per-mm classes). Reference: one cusp layer for R1 at h = 0.03 mm is (2/3)·h·s with s = 2·sqrt(2Rh - h²) = 0.486 mm, which gives 0.0097 mm³/mm [I; h = `DEFAULT_PLAN_CUSP_HEIGHT_MM`, `session/multitool.rs`]. "0" and "< 0.001 mm³" sit at the dexel quantisation of a 0.1 mm cell; they are one class (57 runs are exactly 0).

| Class | Runs | Junction s | Cut s | mm³ | MidSteep / VerySteep / Shallow |
|---|---|---|---|---|---|
| ~0 (< 0.001 mm³) | 207 | 95.6 | 15.9 | 0.041 | 166 / 27 / 14 |
| below one cusp layer per mm | 137 | 55.3 | 18.0 | 0.741 | 119 / 13 / 5 |
| at or above one cusp layer per mm | 120 | 51.0 | 15.1 | 17.471 | 94 / 24 / 2 |

[M short_runs_junc.json `vpm_class`]

- A drop of a run at the dexel floor leaves nothing measurable. A drop of a run above one cusp layer leaves a cusp-sized ridge.
- A merge needs nothing new from the link stage: it already links. A merge saves time only if the link lands without a plunge, which the landing rule decides.

### E5. Question 4: does a minimum-length or merge rule exist?

- No minimum run length exists in the finish path. `rg` for `min_run_len|min_fragment|MIN_RUN|drop_short|short_run` finds only the unit test `split_run_ranges_drops_short_runs` (`geometry/point_runs.rs:292`) [C].
- The closest dial is the tier map hole fill, `TierIslandParams::fill_holes_below_mm2` (`maps/tier_islands.rs`, type default 0.0, applied by `fill_small_holes`). The planner default is `DEFAULT_PLAN_FILL_HOLES_MM2 = 6_400.0` (`session/multitool.rs:121`) [C]. Its doc reports wanaka: 2 263 holes and 112 min of rings with no fill; 52 min at 6 400 mm² [C doc].
- This fixture has no `fill_holes_below_mm2` in its tier 1 islands block, so it reads 0.0. Its treatment is `slope_compensated`; the planner default is `Formed` [C fixture 713-718; `MultitoolPlanSpec::default`]. The fixture changed last on 2026-11-12 (5549190ed), before G-PLANDEFAULTS (f15c18842, 2026-12-06). The README line "every other dial at the planner default" is stale [I].
- [I] On the PNG most holes are far smaller than 6 400 mm² (80 × 80 mm). A fill at 6 400 closes nearly all of them. Tier 1 then grows over most of the board and re-cuts ground that tier 0 finished. The wanaka gain does not carry over without a measurement.
- The band overlap (`DEFAULT_OVERLAP_MM` 2.0, `maps/tier_islands.rs:117`) sends a band of tier 0 ground into tier 1. A band closes holes narrower than 2·overlap [C `BAND_RATIO_ADVISORY_BOUND` doc].

### E6. Question 5: `territory_clip` (coordinator request)

Why the `territory_clip = true` run is byte-equal and silent:

- `finish_3d.rs:130-136`: `claims = cfg.pencil_claims.then(|| unified_claims_config(..))`. With `pencil_claims = false`, `claims` is `None` [C].
- The clip and its "skipped" warning are inside `if let Some(cfg) = claims` in `unified_finish.rs` (classify gate, about 1993-2008) [C]. So no clip and no warning.
- `InertClaimsDialFinding::of_config` returns `None` as soon as `territory_clip` is `true` [C findings.rs]. So no finding either. Section 2 fixes this.

What the fixture needs for the clip to act on tier 1:

1. `pencil_claims = true`. This also adds the crease (pencil) node. Its one-op precedent cost +22.5% time for no quality gain [C `operation_configs.rs` doc of `pencil_claims`; `session/multitool.rs` module doc].
2. `claims_reference = "auto"` or `"machined_stock"`. `Auto` resolves to `MachinedStock` when a prior stock is in scope (`ClaimsReferenceResolution::resolve` in `unified_claims_config`) [C]. Tier 1 reads `from_remaining_stock`, so `auto` is enough [I].
3. `territory_clip = true`.
4. A reference stock in scope: the stock after tier 0 (the runner's `ComposedInputs::reference_stock`). With no enabled rest analysis, `unified_claims_config` floors `rest_field_params.min_valley_depth` at `min_rest_depth_mm` (0.02) [C finish_3d.rs about 268-270].

Is the planner meant to set them? No. The tier op config in `session/multitool.rs` (about 1290-1331) sets `intra_region_hookup_mm: 25.0` and `stock_to_leave 0` and takes `..defaults` for the rest, so `pencil_claims` and `territory_clip` stay `false` [C]. The module doc chooses one op per tier and cites the +22.5% cost [C].

Is the clip the right tool for tier 1 territory? No [I]:

- The clip is a rest-field cascade tool for finish over finish with pencil claims. It keeps points where the detector rest field reads at least `min_rest_depth_mm`.
- Tier 1 territory has an owner: `tier_islands` (owned islands + `overlap_mm`), resolved by `resolve_planned_tier_region_polys`. A second owner breaks the one-owner rule.
- The short runs sit within 0.35 mm of a tier 0 cut in 464 of 465 cases, and on the occupancy rims and band seams [M]. That is the shape of the tier map (small holes, the overlap band), not a rest depth.
- So the territory fix belongs in the tier map dials (hole fill, overlap), after the lead decides the fixture baseline (E5).

### E7. Question 6: ranked candidates (at most four)

| Rank | Candidate | Saving | Surface risk, how to measure | Size |
|---|---|---|---|---|
| 1 | Landing split (uncommitted, another session) | bound about 110 s of the 161.8 s of tier 1 plunges [I from M]; reaches all runs | none expected (the air leg is above `required_tip_z`, which errs high) [C its doc]; measure tier 1 time and flags after it lands | in progress elsewhere |
| 2 | Fixture to the planner defaults (`Formed`, a hole fill), or a fill near the hole sizes on the PNG | unknown on rivmap; wanaka rings 112 to 52 min; the territory_edge < 1.0 class holds 62.7 s | none on the surface; the risk is more tier 1 area and time. Measure total machine time and flags | small edit, but a baseline change: lead decision |
| 3 | Air-run drop by stamp (E8) | bound 111.5 s (207 runs), overlaps rank 1 (that junction time holds plunges) | <= floor if the measure is exact; needs the residual check against the same cell | large |
| 4 | `territory_clip` | 0 here; with `pencil_claims` on, the crease node adds cost | not measured | reject; ship only the finding (section 2, small) |

### E8. Why the snapshot read cannot drop an air run

- First draft: delete a fragment when `LinkCeiling::required_tip_z(x, y) - z <= floor` at every sample, with the floor `cell²/(2·tip_r)` = 0.005 mm at a 0.1 mm cell and R1 [C findings.rs `zero_removal_engagement_floor_mm`].
- `required_tip_z` reads `max_clearance_tip_z_for_profile`, which errs high three ways: `conservative_top`, a half-cell dilation, and the profile read at the cell-centre distance less the half-diagonal [C dexel_stock/mod.rs, doc "Conservatism"]. On a slope of angle θ the third term alone is about tan θ · (half-diagonal) = tan θ · 0.0707 mm at a 0.1 mm cell: 0.07 mm at 45°, 0.012 mm at 10° [I]. That is above 0.005 mm on every slope over about 4° [I]. A finer cell makes the ratio worse, because the floor scales with cell² and the error with cell.
- Field proof: among the 336 short runs that removed < 0.01 mm³, 187 junctions hold an `entry_plunge` [M short_runs.json `drop_lt0.01`]. A plunge means that `required_tip_z` read more than 0.15 mm of stock at the entry [C `landing_at`]. The read is far too high to certify air there.
- `reference_engagement_of_cutting_moves` is no better: it samples the tip column only, and its doc says a flank-only cut reads zero [C dressup/mod.rs:2376-2381]. A MidSteep ring cuts with its flank.
- The snapshot does not hold the op's own earlier cuts [C `landing_at` doc item 4]. Some of the 207 sim-zero runs are zero because an earlier tier 1 ring cut there [I].
- A correct rule stamps each fragment into a copy of the snapshot (the `dressup::OwnStockReplay` stamp) and reads the removed volume. Two conditions apply:
  - the drop is safe only if no later stage deletes or lifts a kept fed move (the same condition as `LiveChain`, `session::compute::later_stages_of`);
  - the machining-boundary clip runs after the relink, so it can delete the kept move that made a run "air" [I].
  This is a separate design.

### E9. Alternatives rejected

- A minimum run length (for example 3 mm): short runs remove 0.0248 to 0.0348 mm³/mm, the same as long runs; 120 short runs above one cusp layer per mm hold 17.47 mm³ [M]. A length rule leaves ridges.
- `ContourFilterRule` / `standing_near` (`compute/execute/standing_material.rs`): a level (waterline) rule with `FRESH_MATERIAL_THRESHOLD_MM` [C]; Unified Finish has `RestUse::Reference`, not `ContourFilter` (`territory.rs:268`) [C]. On a slope it keeps every point [I].
- A drop rule inside `relink_fragments`: its contract copies fragment interiors verbatim [C its doc]. A drop is a separate stage.
