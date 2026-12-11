# GEN route stage: design (read-only, HEAD 4c9c8413d)

## 1. Recommendation (five lines)

1. The 43-49.5 s window is not one route stage. It has three parts: A = the last region's relink plus `route_greedy` (4.0 s), B = the air-cut filter (1.25 s), C = the boundary clip (1.6 s) [M].
2. Step 1: an exact argmin bound in `route_greedy`. A candidate whose lower-bound cost is above the best cost so far gets no `build_surface_link`. Bit-identical. Expected saving 1.5 to 3.0 s.
3. Step 2: an edge grid for `maximal_inside_intervals`. It tests only the edges whose cells the move touches. Bit-identical. Expected saving about 1.3 s.
4. Step 3: run the per-region relinks in parallel after the serial band cuts, and merge the reports in region order. Bit-identical. Expected saving about 3.5 s (outside the window, 27-43.4 s).
5. Do not build a fragment-pair cache (gain about 0) or rayon in `route_greedy` before step 1 is measured. B is a separate brief. Steps 1 and 2 save 2.7 to 4.5 s, bit-identical, with derived bounds. Step 3 adds about 3.5 s [I], only if the stop rule R6 passes. Do not add the two figures as one claim.

## 2. The decided design

### 2.1 Step 1: exact argmin pruning in `route_greedy`

Owner: `crates/rs_cam_core/src/finish/unified_finish/region_routing.rs`.

- Split `choose_link` (441-550) in two. Do not change its arithmetic.
  - `fn retract_cost(from, to: &RegionPath, params, lk) -> (P3 /*retract_to*/, f64 /*retract_t*/)`: lines 452-466 moved out verbatim.
  - `choose_link(from, to, retract_t, ...)` keeps lines 468-549 and takes `retract_t` as an argument. It computes no retract time of its own.
- Add `fn surface_time_floor(from: P3, entry: P3, params: &UnifiedFinishParams, lk: &LinkKinematics) -> f64` in the same file. The single rule:
  - `v_cap = (params.feed_rate / 60.0).max(1e-6).min(lk.max_feed_mm_min / 60.0)`. This copies the fed-move speed cap in `digest_moves` (`machine/kinematics.rs`, the `MoveType::Linear` arm, about line 1124) [C].
  - `chord = |entry - from|` in 3D.
  - return `(chord * (1.0 - 1e-9) - 1e-6).max(0.0) / v_cap`.
  - No acceleration guard. `trapezoidal_time` (kinematics.rs:1791) returns `0.0` only for `accel <= 1e-9`. `MachineKinematics::effective_accel` (kinematics.rs:405-424) clamps the scalar and every per-axis value with `.max(1e-3)` and returns `lim.max(1e-3)`, so that case cannot occur on this path [C].
  - The call chain [C]: `surface_link_time` (kinematics.rs:1005) builds a toolpath with a rapid seed (move 0 gives no segment) and feeds; `compute_cycle_time` (881) calls `compute_cycle_time_breakdown` (1321); that calls `walk_junctions` (1229, call at 1341); `walk_junctions` calls `solve_move` (770, call at 1261) for each digest; `solve_move` takes `accel = effective_accel(dir)` and `ceiling = cruise_ceiling(v_command, ..)`, then calls `trapezoidal_time(length, v_in, v_out, ceiling, accel)`.
  - Proof [C+I]: each move time is `trapezoidal_time` with `v_cmd = ceiling <= v_command <= v_cap` (`cruise_ceiling` 749 only lowers; `trapezoidal_time` clamps `v_in` and `v_out` to `v_cmd`, and the peak is at most `v_cmd`, 1795-1814). So each move takes at least `length / v_cap`. The polyline length is at least the chord (triangle inequality). `digest_moves` skips moves of `1e-9` mm or less, so the margin `1e-6` mm covers up to 1000 skipped moves. The relative margin `1e-9` covers the sum rounding.
- `candidate_floor_j = if to.head_strip > 0 && to.entry.is_some() { min(retract_t_j, surface_time_floor(from, entry_j)) } else { retract_t_j }`. With no strippable entry the cost is exactly `retract_t_j` (choose_link `None` arm, 543-548) [C].
- The new loop in `route_greedy` (replace 382-411):
  1. For each unvisited `j`, compute `(retract_t_j, floor_j)`.
  2. Sort the unvisited `j` by `(floor_j, j)` with `f64::total_cmp`.
  3. Walk that list. Skip `j` when `floor_j > best_cost`. Call `choose_link` for the rest.
  4. Replace `best` when `cost < best_cost`, or when `cost == best_cost && j < best_j`. This is the old rule "strict `<` in index order keeps the earliest index" written as an explicit `(cost, index)` argmin.
- Why it is bit-identical: a skipped `j` has `cost_j >= floor_j > best_cost`, so it cannot win. The winner is always fully built by `choose_link`, so its `pts`, `landing`, `cost_s` and `alt_cost_s` are the old values. `alt_cost_s` reaches `RoutedLink` (unified_finish.rs:2367-2372) and the `tp_*.json` that `compare_runs.py` compares. The only other readers of `report.links` are `finish/unified_finish/tests.rs` 764-822 [C: rg in core, viz, cli, mcp].
- No legacy path: the old loop is deleted. No flag.

### 2.2 Step 2: an edge grid for the clip intervals

Owner: `crates/rs_cam_core/src/geometry/boundary.rs`.

- Add `pub(crate) struct ClipEdges<'b> { polygons: &'b [Polygon2], grid: EdgeGrid }`, built by `ClipEdges::new(polygons)`.
- `EdgeGrid` is the uniform grid of `geometry/edge_distance.rs` [C]: the fields `edges`, `starts`, `items`, `min_x`, `min_y`, `cell_x`, `cell_y`, `nx`, `ny`; the build `from_edges` (139-211) with `MAX_DIM` and `MAX_CELLS`; `build_csr` (214-265); `ix_of` (267-280); `for_each_cell` (294-332). Move these, unchanged, into a new private file `geometry/edge_grid.rs`. `EdgeDistanceField` holds an `EdgeGrid`; its query code does not change. Do not copy the grid.
- One stamping rule, the existing one: `for_each_cell` walks the edge column by column and stamps the cells it crosses plus a one-cell halo [C: 282-289]. Do not add a padded-bbox stamp.
- Add one query method: `EdgeGrid::edges_in_rect(lo: P2, hi: P2, out: &mut Vec<u32>)`. It visits the cells from `ix_of(lo)` to `ix_of(hi)` on each axis and pushes their edge ids. When the grid is empty (`from_edges` fell back, 159-163), it pushes every id. This keeps the linear scan for NaN or infinite extents.
- The v-carve and inlay grids (`ops/vcarve.rs`, `ops/inlay.rs` use `EdgeDistanceField`) keep their output, because their build and query do not change. Gate: `--lib edge_distance` stays green.
- The grid extent is the bbox of ALL edges. `from_edges` (144-156) already takes it over every ring [C]. Do not use `Polygon2::bbox()`: it covers the exterior only (polygon.rs:188), and a hole can poke outside the exterior (test at polygon.rs:2244) [C].
- Query pad: the move bbox grows by `pad = 1e-6 + 1e-8 * len_move` mm on each side. Reason: `segment_intersection_parameter` (975-991) accepts `t` and `u` in `[-1e-9, 1 + 1e-9]`, so an accepted hit lies up to `1e-9 * len` outside each segment [C]. On the edge side, the one-cell halo covers that offset, because a cell is far larger than `1e-9 * len_edge` [I].
- `maximal_inside_intervals(start, end, edges: &ClipEdges)` replaces the `boundaries: &[Polygon2]` argument. It calls `edges_in_rect` on the move's padded bbox, sorts and dedups the ids, and runs the same `segment_intersection_parameter` on each. The rest of the function (927-963) stays verbatim. It still calls `contains_point_eps` on `edges.polygons`.
- Why it is bit-identical: the output depends only on the SET of accepted `t` values. `sort_by(f64::total_cmp)` is a total order and `dedup_by` keeps the first of each run, so the push order does not matter [C: 927-936]. An edge that the grid skips has no accepted `t` [I, the pad argument above].
- Callers (each builds `ClipEdges` once, not per move):
  - `BoundaryPermit` (603-647): holds `ClipEdges` for `boundaries` and, in `AirborneLinkRoom`, for `room`. Built once in `clip_annotated_to_boundary_set_keeping_links` (404-461).
  - `compute/obstacle.rs` 1042 and 1256: build once per `entry.grown`.
  - `adaptive3d/centre_clip.rs` 231: build once beside `self.polygons`.
- Do not change `contains_point_eps`. Its share is 4 to 17 % of C (under 1 s) [M].

### 2.3 Step 3: parallel per-region relink

Owner: `crates/rs_cam_core/src/finish/composed.rs` (the sequence) and `crates/rs_cam_core/src/finish/unified_finish.rs` (the op).

- The trait has two implementors [C: `rg "impl.*ComposedSurfaceOp"`]: `UnifiedFinishOp` (unified_finish.rs:1830) and `SteepShallowOp` (steep_shallow.rs:688). Both get the new items.
- Split `ComposedSurfaceOp::cut_region` in two trait methods, and add the associated types `Cut` and `RegionDelta`:
  - `cut_region(&self, classified, region, memo, report, cancel) -> Result<Option<Self::Cut>, Self::Stop>`: the band cut. It stays serial, because `cut_shallow` shares the `shallow_grid` memo and the band kernels write `report` (unified_finish.rs 2105-2135) [C].
  - `finish_region(&self, classified, cut: Self::Cut) -> (Option<Self::Fragment>, Self::RegionDelta)`: it takes `&self` only. For Unified Finish it holds lines 2144-2299: the relink, the height-clip records, the band stats, `strippable_preamble` and `trailing_retracts`. It writes no `report`; it returns a `RegionDelta { relink: RelinkReport, airborne_links, dropped: Option<BandClipRecord>, clipped: Option<BandClipRecord>, band, move_count }`.
  - `absorb(report: &mut Self::Report, delta: Self::RegionDelta)`: the only writer of those report fields.
  - `SteepShallowOp` relinks in `link` (steep_shallow.rs:976-1004, `relink_fragments` at 991), not in `cut_region` (802-859) [C]. Its bodies are trivial: `type Cut = Self::Fragment; type RegionDelta = ();`, `finish_region` returns `(Some(cut), ())`, `absorb` does nothing. Its `cut_region` returns the fragment it returns now.
- `compose` (composed.rs 134-159):
  1. Serial loop: `cut_region` for each region; collect `Vec<Self::Cut>` in region order.
  2. `check_cancel(cancel)?`.
  3. `cuts.into_par_iter().map(|c| op.finish_region(&classified, c)).collect::<Vec<_>>()`. Rayon `collect` keeps the input order.
  4. Serial loop in region order: `absorb` each delta, push each fragment.
  5. `route` as before.
- Why it is bit-identical: `relink_fragments` takes no shared mutable state (`unified_finish.rs:2187`, args `tp, mesh, index, cutter, &rp`) [C]. It reads the snapshot ceiling (`finish/CLAUDE.md`: only `LaterStages::KeepChains` reads live chain stock) [C]. `absorb` adds the deltas in the old order, so every float sum in `RelinkReport::add` keeps its order.
- `tracing` lines inside `finish_region` interleave between regions. No output file reads them [I; `compare_runs.py` reads no log].

### 2.4 Step 4 (conditional): rayon over the surviving candidates

Only when the step 0 counter after step 1 shows that the sum over steps of the slowest surviving candidate is still 1 s or more less than the serial sum. Design: evaluate the first candidate in `(floor, j)` order serially to set `best`; then `par_iter` over the remaining candidates with `floor_j <= best_cost`; reduce by `(cost, j)` with `total_cmp`. Bit-identical by the same argmin rule.

## 3. Edit list (in order, one gate after each step)

Gate G (after each step): `~/.cache/rs_cam_simperf/bench.sh <out>` with `BASE=~/.cache/rs_cam_simperf/band/wlwin` prints `IDENTICAL`; `cmp <out>/job.nc band/wlwin/job.nc` is silent; `cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden` gives the same 36 lines; `cargo test -p rs_cam_core -q --lib -- finish::unified_finish finish::surface_link`. Wrap each cargo test in `timeout`. Run cargo through `scripts/cargo_lane.sh`.

0. Counters (temporary, `tracing::debug!`, removed in the step that reads them):
   - `route_greedy`: per step, the candidate count, the `choose_link` calls, the refusals by reason (no strippable entry, `build_surface_link` None, boundary, `AboveSafeZ`), the slowest candidate time and the step wall time.
   - `clip_walk` via `BoundaryPermit`: the moves, the summed ring edges per `allowed_intervals` call, the wall time.
   - `cut_region`: per region, the band-cut wall time and the relink wall time.
   - Gate G. Expected saving 0.
1. `surface_time_floor`, `retract_cost`, the new loop (2.1). Gate G plus the sentry S1. Expected saving: the A part of `route_greedy` is about 3.3 s [M: 43.4-46.7 s, no `clearance_scan` samples]. The floor prunes a candidate when its chord is above `best_cost * v_cap`. At `feed_rate` 3678 mm/min (fixture line 628ff) `v_cap` is 61.3 mm/s, so a best surface link of 0.2 s prunes every candidate farther than about 12 mm [I]. The region bbox centres give a mean candidate distance of 36 mm [I]. Estimate: 50 to 90 % of 3.3 s, so 1.5 to 3.0 s. The step 0 counter gives the real figure.
2. `EdgeGrid` extraction, `ClipEdges`, the new `maximal_inside_intervals` signature, the four callers (2.2). Gate G plus S2 and the geometry sentries (`--test boundary_clip_escape_f1 --test silhouette_boundary_has_no_holes_r1 --test skipped_boundary_offset_f8`, `--lib g_livelink`, `--lib edge_distance`). Expected saving: `maximal_inside_intervals` is 77 to 94 % of C = 1.6 s, so 1.2 to 1.5 s [M]. With a grid, a 0.5 mm move touches about one cell [I], so the residue is near 0.
3. `Cut`, `RegionDelta`, `finish_region`, `absorb`, the new `compose` (2.3). Gate G plus S3, `--lib -- finish::steep_shallow`, `--test steep_shallow_cuts_only_the_rest_w6_4_6` (the second implementor), and the finish sentries `a_link_between_regions_clears_standing_stock_b16`, `a_lifted_link_survives_the_boundary_clip_g_livelink`, `a_link_reads_the_live_stock_g_livelink`. Expected saving: the serial stretches between the push windows sum to about 7.2 s (27.2-30.9, 33.5-34.5, 36.5-37.5, 39.5-40.0, 41.0-41.4, 42.75-43.4) [M]. In parallel they take the longest one, about 3.7 s (the MidSteep region 778). Saving about 3.5 s [I]. The step 0 relink timer must show that the relink, not `refine_band_chords`, holds these stretches.
4. Only if the stop rule R4 allows it: rayon over candidates (2.4). Gate G.

## 4. Sentries and injections

- S1, `--lib -- finish::unified_finish::tests::route_greedy_pruning_is_exact` (new, in `unified_finish/tests.rs`): it keeps a verbatim copy of the old loop as a test oracle. It runs both over the existing multi-region fixtures of `unified_finish/tests.rs` (the ones at 764 and 821) and over synthetic regions. It asserts:
  - equal `order` and equal `JunctionChoice` fields bit for bit (`to_bits`);
  - `floor_j <= cost_j` for EVERY candidate of every step. The oracle builds all of them. One synthetic pair is a straight link over flat ground, so its cost is close to its floor; a floor that is 5 % too high breaks this assert directly;
  - the fixture set prunes at least one candidate, holds at least one exact tie in `cost_s`, and holds at least one step that a retract wins. Without these three cases I1 to I3 can stay green.
- S2, `--lib -- geometry::boundary::tests::clip_edges_match_linear_scan_bitwise` (in the `mod tests` at boundary.rs:1334) (new; template `edge_distance_matches_linear_scan_bitwise` in `geometry/edge_distance.rs`): a verbatim copy of the old `maximal_inside_intervals` against the new one. Inputs: random polygons with holes, a hole that pokes outside the exterior, moves on an edge, moves parallel to an edge at `1e-10` mm, zero-length moves. Compare with `to_bits`.
- S3, `--lib -- finish::unified_finish::tests::parallel_finish_keeps_region_order` (new, in `unified_finish/tests.rs`; `composed.rs` has no test module): `compose` against a serial reference loop on a fixture with three or more regions. Assert equal toolpath bytes, equal `RelinkReport`, equal `airborne_links`, equal `dropped_bands` and `clipped_bands` order.

Injections (each must turn its sentry red; record each run):

- I1 (S1): replace the tie rule `j < best_j` with `j > best_j`. The tie case goes red.
- I2 (S1): use `chord * 1.05` in `surface_time_floor` (a floor that is too high). The pruned winner goes red.
- I3 (S1): drop the `min(retract_t_j, ..)` in `candidate_floor_j`. A retract winner is pruned and goes red.
- I4 (S2): build the grid extent from `Polygon2::bbox()` (exterior only). The poking hole goes red.
- I5 (S2): set `pad = 0.0` and remove the one-cell halo in `for_each_cell` (`saturating_sub(1)` and `+ 1`). The on-edge and the near-parallel moves go red. Restore the halo; `--lib edge_distance` also goes red with it removed.
- I6 (S3): `absorb` the deltas in reverse order. The report order goes red.
- I7 (S3): collect with `par_bridge()` (no order). Red on most runs; run it five times.

## 5. Stop rules

- R1: Gate G not `IDENTICAL` after any step. Stop. Report the first byte or field that differs. Do not "fix" with a tolerance.
- R2: the step 0 counter puts `route_greedy` below 1 s of A. Drop steps 1 and 4.
- R3: the step 0 counter shows that one `allowed_intervals` call scans fewer than about 20 edges on average. Then the grid saves under 1 s. Drop step 2 and report the count.
- R4: after step 1 the counter shows that the surviving `choose_link` time is under 1 s. Drop step 4.
- R5: `LinkCeiling`, `RelinkParams` or `TriangleMesh`/`SpatialIndex` is not `Sync`, so step 3 needs `unsafe` or a lock. Stop and report. Do not add `unsafe`.
- R6: the step 0 relink timer shows that the relink holds under half of the serial stretches. Stop step 3 and report the split (cut vs `refine_band_chords` vs relink).
- R7: any change to `relink_fragments` or `build_surface_link` arithmetic. Out of scope. Stop.

## 6. Operator question (noted, not designed)

The linker never reverses a fragment and rotates no closed ring on this path (WATERLINE_DIRECTION_REPORT.md part 3, section 3.2). The links grew by 180.092 mm [M: same file, line 238]. The only cheap change that is exact for direction: declare `FragmentKind::ClosedLoop` for a fragment whose first and last points are equal. Then `rotate_closed_loop` (`surface_link.rs` 940-1000) enters it at the nearest point, and the cut direction (climb) stays. The estimate is about 12.5 mm less link per run [I: section 3.3]. It does not recover the 180 mm, because 176 of the 202 fragments are open arcs [M: section 3.2]. It changes the toolpath, so it is not bit-identical. Question for the operator: do you want this?

## Evidence (for the lead)

### E1. Premise correction: recording time equals log time

GEN_PUSHCUTTER_DESIGN.md E3 used "recording time = log time + 2.8 s". The profile shows an offset of about 0 [M: `~/.cache/rs_cam_simperf/gen_prof/perf.data`, t0 = 123379.447038, -F 199]:

- The drop-cutter phase ends at rec 46.70. The relink log line is at log 46.720 (`gen_prof/stdout.log` line 23).
- The swept simulation starts at rec about 49.7. "plan carve cache cleared" is at log 49.708.

### E2. The window, sliced by symbol [M: `perf report --time`]

| rec s | what | evidence |
|---|---|---|
| 42.5-42.7 | push cutter of the last VerySteep region | about 900 samples per 0.25 s (multi-core) |
| 42.7-43.4 | last region: `refine_band_chords` and relink | `clearance_scan` samples only at 42.93-43.38, `machined_under_disc` at 43.0-43.09 (ceiling reads of the relink) |
| 43.4-46.72 | `route_greedy` | 1 core; no ceiling samples: most candidates stop before `shape_under_ceiling` [I] |
| 46.75-48.0 | B: air-cut filter | `clearance_scan` 55.75 %, tapered `height_at_radius` 33.13 %, `ToolDefinition::height_at_radius` 6.54 %, `sample_is_air_for_tool` 0.39 %, `hash_one<&[u64; 6]>` 0.38 % |
| 48.0-49.6 | C: boundary clip | `maximal_inside_intervals` 77-94 %, `Polygon2::contains_point` 4-17 % |

Sub-phase A, rec 42.70-46.72, 845 samples: `edge_drop_by_profile` 45.7 %, `facet_drop` 18.7 %, tapered `drop_cutter` 15.8 %, `with_query` (point_drop_cutter) 7.6 %, `query_rect_into` 4.3 %, `clearance_scan` 1.8 %, `height_at_radius` 1.3 %, `route_greedy` self 0.12 %, `contains_point` 0. So about 96 % is `point_drop_cutter` work inside `build_surface_link` and `refine_track`.

B site: `sample_is_air_for_tool` (`dressup/air_cut.rs:81`) calls `max_clearance_tip_z_for_profile` → `clearance_scan` (`dexel_stock/mod.rs` 621, 673) [C]. The `[u64; 6]` hash is the `AirborneLinks` key [C: boundary.rs:639]. It runs in `apply_dressups` after "Skipping feed optimization" (`session/compute.rs:1060`) [C]. B is not in the route and needs its own brief.

C site: `session/compute/generation.rs` 1251 and 1709 call `clip_annotated_to_boundary_set_keeping_links` [C]. The tp_9 toolpath has 91106 moves and one boundary-clip item with `region_count` 11 [M: `tp_9_Finish_tier_1__R1_0_.json`]. `maximal_inside_intervals` loops over every edge of every ring for each move (910-925) [C]. The route and the relink never call it [C: rg, five callers].

### E3. route_greedy work

- 14 regions [M: stdout.log line 19]. The greedy has 13 steps with 13, 12, ..., 1 candidates: 91 `choose_link` calls [C: 380-416].
- Each call: `retract_link_time` (4 moves, cheap); then `build_surface_link` with `ceil(dist / sampling)` drops (`sampling` 0.5, fixture line 647), each followed by `refine_track` per chord with at least eight probes per chord (`chord_refine.rs` `refine_chord`, comment "at least EIGHT intervals") [C].
- Bbox-centre estimate: summed distance 3274 mm, mean 36.0 mm, max 82.4 mm, about 6549 drop samples before refinement [I: script on the region bboxes of tp_9].
- No hookup cap: unlike the relink (`hookup_distance` 25.0 mm, `too_far`), `route_greedy` prices every candidate at any distance [C].

### E4. The serial stretches 26-43 s [M: samples per 0.5 s]

A full core gives about 100 samples per 0.5 s at -F 199. Values: 26.0-30.5 about 105 each; 31.0-33.0 324 to 1790; 33.5-34.0 about 106; 34.5-36.5 368 to 1845; 37.0 105; 37.5-39.5 409 to 1847; 40.0-40.5 909 to 1760; 41.0 533; 41.5-42.5 765 to 1826. The machine has 24 cores (`nproc`). The single-core stretches hold `edge_drop_by_profile` 33-43 %, `facet_drop`, `drop_cutter`, and `clearance_scan` (14.44 % in 27.2-30.9): drop-cutter and ceiling work of `refine_band_chords` and the relink [I]. The order of the cuts is Shallow, MidSteep, VerySteep (BAND_ORDER) [C]; "Scallop toolpath complete" is at log 27.06, so 27.2-30.9 follows the MidSteep region 778 [I].

### E5. Alternatives, ranked by derived gain

| item | gain | bit-identical | verdict |
|---|---|---|---|
| (e') parallel relink after the cuts | about 3.5 s (outside the window) | yes | step 3 |
| (c) admissible argmin bound in `route_greedy` | 1.5-3.0 s | yes | step 1 |
| (d) edge grid in `maximal_inside_intervals` | 1.2-1.5 s | yes | step 2 |
| (a) rayon over candidates | without pruning: 13 steps x the slowest candidate, about 13 x 83 ms = 1.1 s left, so about 2.2 s [I: mean 36 ms per call = 3.3 s / 91; max distance 2.3 x mean]; it does not stack with (c) | yes | step 4, conditional |
| (e) parallel `cut_region` | the push windows already hold about 18 of 24 cores [M]; the `shallow_grid` memo and `&mut report` block it [C] | — | replaced by (e') |
| (b) cache by fragment-end pair | each greedy step has a new `from`, so no (from, to) pair repeats | yes | about 0; dropped |
| B air-cut filter | 1.25 s | — | separate brief |

Overlap with GEN_PUSHCUTTER_DESIGN.md [C: lines 212-217]: that design names the dips at 33, 34 and 37 s "the per-region serial refine and relink" and claims savings only from the 12 s push phase. It counts "6.5 s of a serial route" outside its window. So step 3 (the serial stretches) and steps 1-2 (43.4-49.6 s) do not count the same seconds as that design. The 33.4-34.4 s stretch holds `push_cutter_triangle_hull` at 7.7 % [M: perf report on gen_prof]. That is band work, not relink work, so R6 can fire there.

Rejected variant of (c): skip only the surface build when `floor > retract_t` inside `choose_link`. It changes the winner's `alt_cost_s` from `Some(surface_t)` to `None`, so `RoutedLink` and `tp_*.json` change. Rejected.

### E6. Files and line ranges

- `finish/unified_finish/region_routing.rs` 269-279 (`JunctionChoice`), 351-419 (`route_greedy`), 441-550 (`choose_link`).
- `finish/unified_finish.rs` 300-321 (`RoutedLink`), 2064-2300 (`cut_region`), 2187-2196 (relink call and totals), 2304-2515 (`route`), 2367-2372 (`report.links`).
- `finish/composed.rs` 60-110 (trait), 134-159 (`compose`).
- `machine/kinematics.rs` 749-765 (`cruise_ceiling`), 903-927 (`retract_link_time`), 1005-1019 (`surface_link_time`), 1097-1146 (`digest_moves`), 1791-1820 (`trapezoidal_time`).
- `geometry/boundary.rs` 404-461, 603-647, 881-991.
- `geometry/edge_distance.rs` 139-332 (grid to move into `geometry/edge_grid.rs`), `polygon.rs` 188-202, 301-359.
- `machine/kinematics.rs` 405-424 (`effective_accel`), 770-806 (`solve_move`), 881-888 (`compute_cycle_time`), 1229-1265 (`walk_junctions`).
- `finish/steep_shallow.rs` 688 (impl), 802-859 (`cut_region`), 976-1004 (`link`).
- `compute/obstacle.rs` 1042, 1256; `adaptive3d/centre_clip.rs` 231.
