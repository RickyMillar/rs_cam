# GEN_ROUTE_STAGE report: steps 0 to 3

Design: `planning/sim_perf_2026-12-09/GEN_ROUTE_STAGE_DESIGN.md`. HEAD 91524aac9.
Reference: `BASE=$HOME/.cache/rs_cam_simperf/band/wlwin`. The agent made no
commit. All logs are in `~/.cache/rs_cam_simperf/route/`.

## Result per step

| Step | Result | Benchmark gate | generate_s |
|---|---|---|---|
| 0 (counters) | pass | IDENTICAL, `cmp` same (s0_debug) | 36.844 (load 2.96) |
| 1 (exact route pruning) | pass | IDENTICAL, `cmp` same (s1_debug) | 35.499 (load 3.08) |
| 2 (edge grid for the clip) | pass | IDENTICAL, `cmp` same (s2_debug) | 35.503 (load 3.75) |
| 3 (parallel region finish) | pass | IDENTICAL, `cmp` same (final_01, final_02) | 32.544, 32.937 |

Final timing, no counters, profiling build, default `RUST_LOG`:

| Run | `uptime` load (1, 5, 15 min) | generate_s | simulate_s | Elapsed | Max RSS KB |
|---|---|---|---|---|---|
| final_01 | 3.53, 5.61, 4.31 | 32.544 | 9.950 | 0:54.84 | 1197856 |
| final_02 | 6.71, 6.26, 4.62 | 32.937 | 9.986 | 0:55.35 | 1198768 |
| reference win_01 | (see wldir) | 38.80 | | | |
| reference win_02 | (see wldir) | 38.41 | | | |

The saving is about 5.9 s of `generate_s` (about 15 %). The load on the
machine was high during final_02, so the numbers are an upper bound.

## Files and line ranges (at the end of the stage)

All paths are under `crates/rs_cam_core/src/`.

- `finish/unified_finish/region_routing.rs`: the doc "# Exact pruning" on
  `route_greedy` (from line 348); the pruned loop in `route_greedy`;
  `RankedCandidate` 463; `pruned_walk_order` 479; `retract_cost` 497;
  `candidate_floor` 529; `surface_time_floor` 571 (the proof doc of the
  floor); `choose_link` 605 (new parameter `retract_t`).
- `finish/unified_finish/tests.rs`: S3 `s3_fingerprint` 834,
  `parallel_finish_keeps_region_order` 859; S1 helpers `oracle_route` 1067,
  `route_greedy_pruning_is_exact` 1141,
  `pruned_walk_order_keeps_the_old_nan_rules` 1279.
- `geometry/edge_grid.rs` (NEW, 300 lines): `EdgeGrid`, `push_ring` 50,
  `for_each_cell` 229, `edges_in_rect` 273, `edge` 297. One stamp rule and a
  one-cell halo.
- `geometry/edge_distance.rs`: `EdgeDistanceField` reads `EdgeGrid`.
- `geometry/boundary.rs`: `ClipEdges` 910; the grid-based
  `maximal_inside_intervals` 966; `BoundaryPermit.boundaries` and
  `AirborneLinkRoom.room` hold `ClipEdges`; S2 test helper `scan_intervals`
  2471 and `clip_edges_match_linear_scan_bitwise` 2597.
- `geometry/mod.rs`: `mod edge_grid;`.
- `geometry/CLAUDE.md`: one file-map line for `edge_grid.rs` (3105 chars).
- `compute/obstacle.rs`, `adaptive3d/centre_clip.rs`: they hold
  `ClipEdges<'static>`.
- `finish/composed.rs`: assoc types `Cut` 66 and `RegionDelta`;
  `finish_region` 107; default serial `finish_regions` 115; `absorb` 127;
  `compose` 174 (doc with the determinism argument); `finish_in_parallel` 210.
- `finish/unified_finish.rs`: `UnifiedCut` 1831, `UnifiedRegionDelta` 1845,
  `BandClipEntry` 1859; `type Cut` 1869; `finish_region` 2185;
  `finish_regions` 2364 (calls `finish_in_parallel`); `absorb` 2375.
- `finish/steep_shallow.rs`: `type Cut` 693, `finish_region` 865, empty
  `absorb` 873.

## Step 0: counts and times (s0_debug, counters in place)

- Tier 1 `route_greedy`: 91 calls, 81 boundary, 10 surface-costed,
  route_s 3.585. Tier 0 route_s 0.315.
- Clip: 91112 moves, 6538 boundary edges, 76776 interval calls, 4 room
  edges, 2892 room calls, clip_s 1.637.
- Relink time per region (s): 0.123, 0.040, 0.019, 0.083, 0.053, 0.007,
  0.017, 0.001, 4.372 (region 8, MidSteep, cut_s 7.815), 0.604, 0.433, 0.405,
  0.193, 0.294. The sum is about 6.64 s.
- Stop rules R2, R3 and R6 pass. The step 3 saving estimate from these
  numbers is about 2.3 s (one long region holds 4.37 s of the 6.64 s).
- Step 3 removed all counters. `rg -i simperf crates/` finds nothing.

## Step 1: exact route pruning

- s1_debug: route_greedy calls 53, route_s 1.878 (saving 1.71 s). Tier 0
  route_s 0.150.
- `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 2987 filtered out; finished in 9.41s`
- Injections (each restored with `command cp -f`, `cmp` confirmed):
  - I1 (old order, no NaN rule): red, "case 6 arm 0: the order".
  - I2 (floor too high): red, "the floor 2.1457026199610243 is above the
    cost 2.126859697244502 (candidate 3)". The floor <= cost assert catches
    it before a winner difference.
  - I3 (floor without the retract term removed): red, "the floor
    1.6321763994160767 is above the cost 1.2192700969389356 (candidate 1)".

## Step 2: edge grid for the clip

- Geometry lib run (filter `geometry:: g_livelink`):
  `test result: ok. 178 passed; 0 failed; 0 ignored; 0 measured; 2813 filtered out; finished in 6.96s`
- After the near-touch case: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2990 filtered out; finished in 6.70s`
- s2_debug (load 3.75): clip_s 1.667 to 0.729 (saving 0.94 s; the design
  said 1.2 to 1.5 s). Elapsed 0:58.91, RSS 1152852 KB.
- Injections:
  - I4 (grid extent from the exterior ring only): green,
    `test result: ok. 6 passed`. I4 cannot go red: `ix_of` clamps the stamp
    and the query to the border cell, so an edge outside the extent goes to
    the border cell, and a query there finds it.
  - I5 as designed (no pad, no halo), before the near-touch case: green.
  - I5 (no pad and no halo) after the near-touch case: red,
    "near-touch: [(0.0, 0.5000000005), (0.6, 1.0)] vs [(0.0, 0.5), (0.6, 1.0)]",
    `test result: FAILED. 5 passed; 1 failed`.
  - I5 pad only removed: green (the halo covers it). I5 halo only removed:
    green (the pad covers it). Each one alone is enough; the test catches
    the removal of both.
  - All files restored, `cmp` confirmed.

## Step 3: parallel region finish

- `cargo check -p rs_cam_core --lib`: exit 0, no warning. `UnifiedFinishOp`
  is `Sync` (R5 pass).
- S3: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2991 filtered out; finished in 16.04s`
- S3 arms: ceilings [None, 10.0, 20.0] times hookup [default, 25.0] on
  `steep_cone_fixture`. One arm or more has two regions that each have an
  airborne link or a clip record (the test asserts it).
- Injections:
  - I6 (absorb in reverse order): red, "arm 2, hookup 6, line 2790".
  - I7 (`par_bridge`, no order): red in 4 of 5 runs (arm 2, line 2790); run
    4 green. `composed.rs` restored, `cmp` confirmed.

## Final gates

- Core `--lib`, whole: `test result: FAILED. 2969 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 167.21s`.
  The 8 red names are the 8 names of
  `~/.cache/rs_cam_simperf/base_nets/core_lib_red_at_head.txt` (6 adaptive3d,
  `column_deviations_pointwise_against_flat_model`,
  `the_envelope_meets_its_time_budget`). No new red.
- `--test every_op_keeps_its_toolpath_g_opgolden`:
  `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 5.95s`.
  The failure body is the same as `wldir/gates/opgolden.log` (`diff` empty;
  the same 36 change lines).
- Integration sentries (all ok):
  - `a_lifted_link_survives_the_boundary_clip_g_livelink`: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.53s`
  - `a_link_between_regions_clears_standing_stock_b16`: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.67s`
  - `a_link_reads_the_live_stock_g_livelink`: `test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s`
  - `boundary_clip_escape_f1`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
  - `folder_maps_name_real_files_f140`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
  - `silhouette_boundary_has_no_holes_r1`: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
  - `skipped_boundary_offset_f8`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
  - `steep_shallow_cuts_only_the_rest_w6_4_6`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.76s`
- rustfmt `--edition 2024 --check`: the 11 edited `.rs` files pass.
- `rs_cam_viz --lib` (`-j 2 -- --test-threads 2`): `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 59.35s`
- `rs_cam_mcp`: `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.30s` (doc tests: 0).
- `rs_cam_cli`: `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.07s`,
  and 24 more binaries, all `ok` (log `final_cli.log`).
- Full clippy, first run: exit 101, 3 errors in the S1 test code of
  `finish/unified_finish/tests.rs`: `too_many_arguments` on `oracle_route`
  (8/7) and two `manual_is_multiple_of`. One fix: `oracle_route` takes
  `surface: (&TriangleMesh, &SpatialIndex)`, and the two lines use
  `is_multiple_of`. The core instructions do not allow an `#[expect]` for
  `too_many_arguments` in a test module. The fix does not change test logic.
- Full clippy, second run: exit 0 (only the known future-incompat note for
  `nom` and `quick-xml`).
- S1 again after the fix: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 2990 filtered out; finished in 9.05s`

## Differences between the design and the code

1. `ClipEdges` holds `Cow` polygons. `BandEntry` and `CentreClip` own them
   (`ClipEdges<'static>`); the clip walk borrows them.
2. `edges_in_rect` returns all edge ids when the query rectangle is not
   finite.
3. `retract_cost` returns `f64`.
4. `compose` calls the trait method `finish_regions`, not `into_par_iter`
   directly. Reason: `SteepShallowOp` is not `Sync` (`ComposedRest` holds a
   `Box<dyn Fn>`). The default method is serial. `UnifiedFinishOp` overrides
   it with `composed::finish_in_parallel`, which holds the rayon code.
5. `UnifiedCut` carries `region_set` and `area_mm2`. The area is now
   computed for each region (a pure computation).
6. The cancel flag is not polled during the parallel relinks. `compose`
   calls `check_cancel` one time before them.
7. I4 cannot go red (see step 2). I5 needs the new near-touch case in S2.
   The design claim that the `edge_distance` tests go red without the halo
   is false: they stay green with the halo removed.
8. The step 3 saving estimate is about 2.3 s, not 3.5 s. The measured
   step 3 saving is about 2.6 to 3.0 s (35.50 to 32.54 / 32.94), under
   different load.

## Skipped, and why

- The `ClosedLoop` fragment kind: lead decision, not done.
- Part B (the air-cut filter): it needs its own brief.
- The `--no-default-features` (serial) arm of `finish_in_parallel` is not
  compiled in this stage.
- `alt_cost_s` does not reach `tp_*.json`; the agent did not add it.

## Open points

- The boundary refusal: 81 of 91 tier 1 routes take the boundary path
  (step 0). The cause is not examined.
- The clip saving (0.94 s) is below the design range. The remainder is
  probably the linear `contains_point_eps` midpoint check in the clip.
- Region 8 (MidSteep) holds 4.37 s of relink time and 7.8 s of cut time.
  It now sets the floor of the parallel finish.

## Closing obligations (coordinator message after the first report)

### 1. The cancel

Cancel polls of the region loop at HEAD (`git show HEAD:<file>`):

- `finish/composed.rs` `compose`: before `classify` (line 138), before each
  region (line 143; the region does its cut and then its relink), then
  `route(.., cancel)`.
- The cut sub-kernels poll inside their own loops (`cut_very_steep`,
  `cut_mid_steep`, the raster and scallop kernels).
- The relink (`finish/surface_link.rs`, `relink_fragments` and its link
  loop) has NO poll. `surface_link.rs` does not name a cancel at HEAD or
  now. So no poll exists inside one relink, at HEAD or now.

The first step 3 version polled one time after the last cut and before all
relinks. The fix:

- `ComposedSurfaceOp::finish_regions` takes `cancel` and returns
  `Result<Finished<Self>, Cancelled>` (new alias `Finished<O>`).
- The default (`finish_serially`, Steep and Shallow, and the build without
  `parallel`) polls before each cut, as the HEAD loop did.
- `finish_in_parallel` cannot poll on a pool thread: `CancelCheck` has no
  `Sync` bound, and the sentry `project_curve_is_the_same_in_parallel_perf2`
  uses a cancel that is not `Sync` (a `Cell`) on purpose. So the calling
  thread polls between batches, the same pattern as `ops/project_curve.rs`
  (lines 26-37, 683-708). A batch holds `rayon::current_num_threads()` cuts
  in cut order. A cancel gives `Err(Cancelled)` at the first poll after the
  flag, whatever the thread timing, so the result is deterministic.
- `compose` lost its single poll before the finish. The finish polls now.

The agent did not add a `Sync` supertrait to `CancelCheck`. That change
edits `interrupt.rs` (not in the brief) and breaks the design of the
`perf2` sentry.

Worst-case time between two polls, from the step 0 relink times (region 8:
4.372 s; the sum of all 14 relinks: about 6.64 s):

| Version | Worst gap in the finish |
|---|---|
| HEAD | one relink: about 4.37 s (region 8), plus the tail of its cut after the last kernel poll |
| first step 3 version | the whole parallel phase: at least 4.37 s; about 6.64 s on one pool thread |
| now | one batch, which is about its longest relink: about 4.37 s with free cores; one relink on one pool thread (the HEAD order) |

A cost: when the pool has fewer threads than regions, a batch waits for its
slowest relink before the next batch starts.

New tests in `finish/composed.rs` (`mod tests`, test op `ProbeOp`):

- `a_cancel_before_the_finish_stops_the_finish`: the last region cut sets
  the flag; `compose` returns the cancel error and no region finish runs.
  It runs on one thread and on the pool.
- `the_pool_finish_polls_the_cancel_per_batch` (feature `parallel`): a pool
  of two threads polls three times for five cuts.
- `the_pool_finish_keeps_cut_order_when_cut_zero_ends_last` (feature
  `parallel`): see section 3.

Injections (each restored with `command cp -f`, `cmp` RESTORED):

- C1, no poll in the pool batch loop: red,
  `the_pool_finish_polls_the_cancel_per_batch` (`left == right`) and
  "parallel true: no cancel error".
- C2, no poll in `finish_serially`: red, "parallel false: no cancel error",
  `test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 2992 filtered out; finished in 0.00s`.

### 2. The build without the `parallel` feature

HEAD `[features]`: `default = ["parallel"]`, `parallel = ["rayon"]`.
`cargo check -p rs_cam_core --no-default-features`: exit 101, 10 errors,
all `error[E0433]: cannot find module or crate rayon`, in 7 files that this
stage does not change (`git diff --quiet HEAD` true for each):
`dexel_stock/band.rs`, `dexel_stock/band_batch.rs`,
`dexel_stock/simulation.rs`, `dexel_stock/swept.rs`, `stock/dexel.rs`,
`surface/pushcutter.rs`, `surface/slope.rs`. So HEAD does not compile
without default features. The agent did not fix it. None of the errors is
in a file of this stage, but rustc can stop at these resolution errors
before it type-checks the serial arm, so this check does not prove that arm.

### 3. I7

I7 replaces `into_par_iter()` with `into_iter().par_bridge()`. `par_bridge`
is not indexed: each rayon split takes the next items from a shared
iterator under a lock, and the collect joins the splits in split order. So
the result order depends on which split takes which cut, which is thread
timing. The S3 run that stayed green had the splits take the cuts in order.

A test cannot make that race give the wrong order on every run without
control of the rayon scheduler. The correct code (an indexed collect) has
no race: it writes each result at the index of its cut. So the sentries do
not give a false red; only the fault they catch is a race.

The agent added the probe test
`the_pool_finish_keeps_cut_order_when_cut_zero_ends_last`. On a pool of two
threads, `finish_region` of cut 0 returns only after cut 1 is done. It
asserts the fragment order and the delta order `[0, 1]`.

- I7 (`par_bridge`) on the probe test, 5 runs: red 1 of 5
  (`left: [1, 0]`).
- I8 (a collect in completion order through an `mpsc` channel), 3 runs:
  the probe test is red 2 of 3, S3 (`parallel_finish_keeps_region_order`)
  red 3 of 3 ("arm 2, hookup 6, line 2790"). The probe test can miss: cut 1
  sets its done flag before its result goes into the channel, so cut 0 can
  send first.
- I6 (absorb in reverse order) is a fixed reorder, and S3 catches it on
  every run.

### Gates after the closing changes

- `--lib -- unified_finish`: `test result: ok. 35 passed; 0 failed; 0 ignored; 0 measured; 2960 filtered out; finished in 23.89s`
- `--lib -- composed`: `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 2992 filtered out; finished in 0.00s`
- Benchmark `final_cancel_01` (`uptime` load 5.29, 5.48, 4.25): IDENTICAL,
  `cmp` same; generate_s 33.907, simulate_s 10.240, Elapsed 0:57.37, max
  RSS 1172404 KB. The load was higher than for final_01 (32.544 at 3.53).
  This run does not isolate the cost of the batches.
- Core clippy (`--all-targets --features heavy-tests,research,test-support -- -D warnings`):
  - run 1: 3 `type_complexity` errors on the new return types; the fix is
    the alias `Finished<O>`.
  - run 2: 3 `doc_lazy_continuation` errors (a doc line that starts with
    "1."); the fix is a reworded doc.
  - run 3: exit 0. The benchmark ran before the doc fix; the doc fix
    changes no code.
- rustfmt `--edition 2024 --check`: `composed.rs`, `unified_finish.rs`,
  `unified_finish/tests.rs` pass.
- The agent did not run the whole core `--lib`, viz, mcp, cli or the
  workspace clippy again after the closing changes.
