# Waterline direction S4 to S6: report

Base: HEAD `8d037258a` (S1 and S2 are committed). Design:
`WATERLINE_DIRECTION_DESIGN.md` S4, S5 and S6. The source of the window is
`~/.cache/rs_cam_simperf/pcw/step3_full.patch`. Logs:
`~/.cache/rs_cam_simperf/wldir/` (`s4g/`, `s5g/`, `s6g/`).

## Verdict per step

| Step | Result |
|---|---|
| S4 parameter | PASS. job.nc is byte-equal. simulation.json differs only in two config hashes (explained below). |
| S5 sort | PASS. job.nc is `cmp`-equal to S4, and the simulation sha256 is equal to S4. Nothing moves. |
| S6 window | STOP. The code is in the tree and the sentry is green. Injection 3 (a pad of 1 cell) stays green. Design stop rule: "Stop when an injection stays green." |

I did not run these items because of the stop: the S6 benchmark, the S6
timings, the step-0 fiber counts, and the final gates (the lib filters, the
core `--lib` whole, viz/mcp/cli at S6, the full clippy,
`folder_maps_name_real_files_f140`).

## S4: the `climb` parameter

Files and line ranges (the tree at the stop):

- `crates/rs_cam_core/src/compute/operation_configs.rs`:
  - `HELP_WATERLINE_CLIMB` and `fn default_waterline_climb` (~2085-2093) are the one owner of the default (`true`).
  - `WaterlineConfig.climb` (~2140).
  - `UnifiedFinishConfig.waterline_climb` (~2947).
  - `params_at` passes `waterline_climb` (~3086). The doc of `params_at` now says "25 fields, this takes 13". It said 23/12, but the true count before my edit was 24/12.
- `crates/rs_cam_core/src/finish/unified_finish.rs`: `UnifiedFinishParams.waterline_climb`.
- `crates/rs_cam_core/src/finish/unified_finish/band_kernels.rs` (~128): `climb: params.waterline_climb`.
- `crates/rs_cam_core/src/compute/execute/finish_raster.rs` (~325): `climb: cfg.climb`.
- `crates/rs_cam_core/src/ops/waterline.rs`:
  - `WaterlineParams.climb`.
  - `in_cut_order` (71) is the one cut-order rule. `false` reverses the ring, then calls `rotate_right(1)`, so the start point stays.
  - `waterline_level_rings` maps each contour through `in_cut_order`. This occurs before the stock-to-leave lift, the split, the floor and the chain.
  - The test `a_conventional_ring_is_the_exact_reverse_g_wlclimb` (1827) and its helper `segments_without_material` (1797).
- GUI: `crates/rs_cam_viz/src/ui/properties/operations/surface_3d.rs` has the rows "Climb" (Waterline) and "Waterline climb" (Unified Finish), through `check_param`.
- MCP: `crates/rs_cam_viz/src/mcp_server.rs` (~1188). The `set_toolpath_param` text names `climb` and `waterline_climb`. The op schema and `get_toolpath_params` get the field from the `OpParams` derive.
- Forced edits (`climb: true` in a `WaterlineParams` literal):
  - `benches/hot_paths.rs`
  - `tests/param_sweep.rs`
  - `tests/waterline_shared_finish_setup_c3.rs`
  - `tests/a_helical_waterline_cuts_a_stack_with_one_entry_d69.rs`
  - `tests/waterline_sees_material_above_the_flute_top_g_flutetop.rs`
  - `tests/a_turning_descent_holds_the_core_dwell_rule_p22_0c.rs`
  - `tests/a_waterline_widens_its_step_on_a_vertical_wall_w2.rs`

Break: `WaterlineParams` and `UnifiedFinishParams` have a new required
field. A struct literal without `..Default::default()` does not compile.
Old project files load because of `#[serde(default = "default_waterline_climb")]`.

Unit test, the injections and the gates:

- `--lib -- waterline`: `test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out; finished in 0.13s`
- Design injection 3 (invert `in_cut_order`): red. First failure: "climb: a segment has the material on its left". `test result: FAILED. 0 passed; 1 failed`.
- Design injection 4 (drop `rotate_right(1)`): red. First failure: "ring 0: the first point moves".
- After each injection, I restored the file from a copy and checked it with `cmp`.
- `--test every_op_conforms_w4`: `test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.76s`.
  - The one failure is the known check6 text: "adaptive3d/schema: the required param `contour_each_level` names no field the config holds; a write to it writes nothing".
  - The panic message is equal to the full-gate baseline.
  - check6 joins every defect into one message, so a new defect from my fields would show in it.
- opgolden: `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 6.80s`. The log is equal to `wldir/gates/opgolden.log` (the same 36 lines), with the thread id and the time removed.
- `--test an_old_waterline_loads_helical_w1b`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- `--lib -- round_trip roundtrip`: `test result: ok. 54 passed; 0 failed; 0 ignored; 0 measured; 2933 filtered out; finished in 0.02s`
- viz `--lib`: `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 59.71s`
- mcp:
  - `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.29s`
  - `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- cli (six binaries, all ok):
  - `ok. 88 passed`
  - `ok. 4 passed`
  - `ok. 2 passed`
  - `ok. 2 passed`
  - `ok. 1 passed`
  - `ok. 1 passed`

Benchmark against `band/wldir`:

- The result is `NOT IDENTICAL`. The only differences are:
  - `/trace/provenance/operation_config_hashes/8`: 1559844085375653276 != 8015551369784618148
  - `/trace/provenance/operation_config_hashes/9`: 17995987013531553264 != 10836576366386915390
- These are the two unified finish tiers. `compute_operation_config_hash` (`compute/simulate.rs` ~1412) hashes the serde-json form of the config. The new `waterline_climb` key therefore moves the hash. This change is expected and is not a motion change.
- job.nc is byte-equal (`cmp`).
- The simulation sha256 of S4 is `82f2f1f8e874e6df890c066a8a1bb5e25fffc8cb66ec2ccd6e426c6bf36bf643`, in both S4 runs.
- From S5 on, the reference is `wldir/s4`.

Docs updated:

- `FEATURE_CATALOG.md`:
  - The Waterline row has a "Cut direction" sentence. It names `WaterlineConfig::climb`, the GUI "Climb", the MCP `climb`, `in_cut_order` and the lib sentry.
  - The Unified Finish row has a sentence on `waterline_climb`.
- There is no `docs/` folder.
- I did not add a sentry name to `ops/CLAUDE.md`. That file holds 3996 characters, and the limit is 4,000.

## S5: the sort

Code:

- In `ops/waterline.rs`:
  - `GridScope` (385)
  - `run_order_key` (401)
  - `RunFilter.grid` (436ff)
  - In `waterline_level_rings` (657ff): the `debug_assert!`, `around`, and `runs.sort_by(run_order_key)` (790).
  - `waterline_toolpath_at_levels` sets `AroundBoundary` when `boundary_regions` is `Some`.
- `finish_raster.rs` (585, 640): `grid: GridScope::Whole`.
- The code is equal to the patch text.

Gates:

- `--lib -- waterline`: `test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out; finished in 0.13s`
- Benchmark `wldir/s5`:
  - job.nc is `cmp`-equal to `wldir/s4/job.nc`.
  - The simulation sha256 is `82f2f1f8...bf643`, equal to S4.
  - Against `band/wldir`, the same two config hashes differ, and nothing else differs.
  - The `tp_*.json` files differ only in `debug_trace` `elapsed_us`/`start_us`. The two S4 runs differ in the same way.
- Nothing moves against S4. I did not need `order_only.py`.

## S6: the window (STOPPED)

Code in the tree:

- `ops/waterline.rs`:
  - `FiberGrid` (1342)
  - `NodeWindow` (1404)
  - `waterline_contours_with_cancel` (1508) with `window: Option<&NodeWindow>`
  - The window in `waterline_level_rings`. `in_cut_order` wraps the output of the windowed call.
  - `log_push_work` (336), and its call under `tracing::enabled!(DEBUG)`.
- `surface/pushcutter.rs`:
  - `fiber_query_candidates_in` (152)
  - `ReadRect` (173)
  - `FiberWindow::of(.., read)` (194)
  - `push_cutter_fiber_in` (246)
  - The `read` parameter on `push_cutter_fiber_over` and on `batch_push_cutter_with_cancel` (321).
- `adaptive3d/clearing.rs` (~2230) passes `None`.
- Tests (from 1964):
  - `window_params` (with `climb: true`), `level_runs`, `WindowCase`, `WindowSeen`, `check_window_case`, and `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow`.
  - I did not copy the patch's `pedestal_mesh`. The module already holds the same mesh.
- Break: `waterline_contours_with_cancel`, `batch_push_cutter_with_cancel` and `push_cutter_fiber_over` have a new parameter.

Differences from the design and the patch:

- I deleted `a_sorted_level_keeps_its_run_set`, as the design S6 permits. `g_pcwindow` compares the window runs with the sorted whole-grid runs, in order and bit for bit. I also deleted `run_bits`, because only that test used it.
- My one fix attempt added a sixth case, "the ring order is not the run order":
  - It uses the pedestal and three regions: right, top and left of the wall ring.
  - `WindowSeen.weave_out_of_order` asserts that, at one level at least, the whole-grid weave gives its runs out of the run order.
  - Without this case, injection 6 stays green. In the five patch cases, the weave order is already the run order.

Sentry:

- `--lib -- waterline` (before the fix): `test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out; finished in 0.36s`
- `-- g_pcwindow` after the fix: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2987 filtered out; finished in 0.26s`

Injections:

- The scripts are in `/tmp/claude-1001/s/707812270604/scratchpad/` (`inject.py`, `inject2.py`, `run_inj*.sh`).
- After each injection, the script copied the file back from the scratchpad and checked it with `cmp`. Each log shows "restoreN OK".

The results:

1. A node at the window origin + k·s:
   - My first form put the node at the first lattice row of the window + k·s. All the test coordinates are exact binary values, so no bit moved and the test stayed green. That form does not match the design.
   - The design form (1b) puts the origin at the region bbox lo. It is red: "a wall ring crosses the region edge z 2.5 run 0 point 0: window [-8.000000000000002, -2.6000000000000014, 2.5], whole grid [-8.000000000000002, -2.5, 2.5]".
2. The window ends as fiber p1/p2: red. "a wall ring crosses the region edge z 2.5 run 0 point 0: window [-8.0, -2.5, 2.5], whole grid [-8.000000000000002, -2.5, 2.5]".
3. A pad of 1 cell (`saturating_sub(1)`, `saturating_add(1)` in `NodeWindow::span`): **GREEN** before the fix and after it. `test result: ok. 1 passed`. This is the stop.
4. The free ring pushed: red. A panic in `contour_extract.rs:270`: "a weave chain is open at [-7.828427124746192, 6.0]".
5. A `ReadRect` reach from the tip radius:
   - My first form used `cutter.radius()`. `TaperedBallEndmill::radius` is `shaft_diameter / 2` = 3.0, which is the same as the reach. The test stayed green. That form does not match the design.
   - The design form (5b, a tip radius of 1.0 for the test tool) is red: "a tapered shaft wider than the tip z 1: the window gives 0 runs, the whole grid 1".
6. The sort removed:
   - On the five patch cases: green.
   - After the fix (the sixth case): red. "the ring order is not the run order z 2.5 run 1: point count".

Why injection 3 can stay green (for the lead to decide):

- With a pad of 1, the window starts at `floor - 1`, and the nodes from `floor` up are pushed.
- An edge that holds a point inside the regions has both of its nodes at `floor` or higher. Its crossing is therefore the whole-grid crossing.
- A crossing on the edge from `floor - 1` to `floor` lies at an X below `col_x(floor)`, and `col_x(floor)` is at or below the bbox lo. That point is outside the regions, and the split drops it.
- Therefore a pad of 1 can be sufficient. If so, the design claim "red on the bbox-edge-on-a-lattice-line case" is too strong.
- One case stays open: a crossing exactly on a node (t = 1) on that lattice line. The lattice-line case does not show it red.
- The lead decides one of these:
  1. Pad 2 stays as a margin, and the design text changes.
  2. A new case must show pad 1 red.

## Timings

| Run | uptime before | generate_s | Elapsed |
|---|---|---|---|
| S4 run 1 (`wldir/s4`) | load 4.73, 3.86, 4.38 (not low) | 48.116 | 1:11.49 |
| S4 run 2 (`wldir/s4_t2`) | load 1.87, 4.01, 4.48 (1-min low, 5-min and 15-min not low) | 45.485 | 1:07.85 |
| S5 (`wldir/s5`) | load 3.18, 3.17, 4.08 (not low) | 46.185 | 1:08.88 |

I did not run S6, so I did not measure the fiber counts. The
`log_push_work` debug line is in the tree for that measurement.

## Format and folder files

- `rustfmt --edition 2024 --check` is clean on every changed `.rs` file.
- I changed no folder `CLAUDE.md`.

## Open points

1. Injection 3 is green (see above). The lead decides the pad or a new case.
2. These S6 items remain:
   - The benchmark: `cmp` against `wldir/s5/job.nc` and the sha `82f2f1f8...bf643`.
   - Two timed runs at low load.
   - The fiber counts (`RUST_LOG` debug, "waterline push work").
   - The final gates of the brief.
3. The design text should give the exact form of each injection. The forms "window origin" and "tip radius" each have a form that changes no bit on these fixtures.
4. The `params_at` doc count was wrong at HEAD (23/12, but the true count was 24/12). It now says 25/13.

---

# Part 2 (2026-12-11): the window pad, and the end of S6

This part follows the lead ruling on injection 3. Verdict: **S6 passes.**
The pad is 2, with a proof. A new sentry case shows pad 1 red.

## The pad: `WINDOW_PAD = 2`, with its proof

The pad is now the named constant `WINDOW_PAD` in `ops/waterline.rs`. The
proof is in the doc comment at the constant. Here is the same proof, on the
X axis. The Y axis is the mirror, with rows.

1. **One lattice.** The X fibers (rows, at `row_y`) and the Y fibers
   (columns, at `col_x`) come from one `FiberGrid`. There is no offset
   between the two fiber sets.
2. **What a cell reads.** A node reads its X fiber and its Y fiber at that
   node (`build_boolean_grid`). A cell reads its 4 nodes and its 4 edges
   (`fiber_marching_squares`). An edge holds a point only when its two nodes
   differ. The point of the horizontal edge `(k, k+1)` is the first interval
   end of its X fiber in `[col_x(k) - 1e-10, col_x(k+1) + 1e-10]`
   (`find_interval_boundary_x`), else the edge midpoint.
3. **Pushed fibers.** A pushed fiber keeps its global ends. Inside the read
   rect it keeps its whole-grid intervals (`ReadRect`). So a pushed node, and
   an edge between two pushed nodes, give the whole-grid value and point.
4. **No stage reads across the clip edge.**
   - `chain_oriented` links segments by lattice edge. It drops a point that
     is bit-equal to the point before it.
   - The split keeps a point by a test of that point only (`RunFilter::inside`).
     The windowed path (`waterline_toolpath_at_levels`) has `keep: None` and
     `outer_floor_z: None`. Thus `bridge_air_stretches` and `outer_contours`
     do not run on a windowed level. (S5 sets `GridScope::Whole` on both
     `finish_raster` filters that have a web or a rest mask.)
   - `floor_contour` reads only its run. The whole flag reads only the
     contour length. A contour that touches the ring has a point outside the
     region bbox, so it is partial in both grids.
5. **The bound.** The runs keep their bits when every edge that can hold a
   point with `x >= lo` has two pushed nodes. Let `f = floor((lo - x_min) / s)`
   (`whole_steps`). Such an edge `(k, k+1)` has `col_x(k+1) + 1e-10 >= lo`,
   so `k + 1 >= f`. The case `k + 1 = f` is possible: the 1e-10 slack, or a
   `col_x(f)` that rounds a few ulps above `lo`. So node `f - 1` must be
   pushed, and the ring must be at `f - 2`. With the ring at `f - 2`, a ring
   edge holds only `x <= col_x(f - 1) + 1e-10 < lo`. The `hi` side is the
   mirror, with `ceil` (`steps`).

**Pad 1 fails.** Put the region bbox `lo` ON a node where an interval ends
exactly (t = 1). The pedestal wall at X 5.0 plus the ball radius 3.0 gives
the interval end 8.0. That is lattice column 63: `x_min = -20.0 - 3.0 - 0.5
= -23.5`, and `-23.5 + 63 * 0.5 = 8.0`. With pad 1, the ring is column 62
(X 7.5) and is free. The ring edge (7.5, 8.0) then gives the crossing 8.0,
inside the region. The whole grid has node 7.5 blocked, so it has no
crossing on that edge.

The new case "the region edge lies on a wall offset node" has the region
`rectangle(8.0, -3.0, 12.0, 3.0)` and levels 2.5, 5.0 and 7.5. The test
asserts that `col_x(63)` has the bits of 8.0, and that the oracle has a run
point on X 8.0 (non-vacuity).

## The six injections (final forms)

The sentry is `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow` (7
cases). Logs: `~/.cache/rs_cam_simperf/wldir/s6g/`. After each run, the
script copied both files back from the copies outside the repo, and `cmp`
showed them equal.

| # | Final form | Result | First failure |
|---|---|---|---|
| 1b | the window lattice origin at the region bbox lo | red | "a wall ring crosses the region edge z 2.5 run 0 point 0: window [-8.000000000000002, -2.6000000000000014, 2.5], whole grid [-8.000000000000002, -2.5, 2.5]" |
| 2 | the window fibers with the window span, not the global ends | red | "a wall ring crosses the region edge z 2.5 run 0 point 0: window [-8.0, -2.5, 2.5], whole grid [-8.000000000000002, -2.5, 2.5]" |
| 3 | `WINDOW_PAD = 1` | red | "the region edge lies on a wall offset node z 2.5: the window gives 2 runs, the whole grid 1" |
| 3' | `WINDOW_PAD = 0` (for reference) | red | "the region touches the grid edge z 2.5 run 0: point count" |
| 4 | no free ring (the ring fibers pushed) | red | `contour_extract.rs:270` "a weave chain is open at [-7.828427124746192, 6.0]" |
| 5b | the read rect reach = the tip radius 1.0 | red | "a tapered shaft wider than the tip z 1: the window gives 0 runs, the whole grid 1" |
| 6 | no run sort (`runs.sort_by(run_order_key)` removed) | red | "the ring order is not the run order z 2.5 run 1: point count" |

Logs: `final_inj1b.log`, `final_inj2.log`, `inj3_pad1.log`, `inj3_pad0.log`,
`final_inj4.log`, `final_inj5b.log`, `final_inj6.log`. The sentry is green at
pad 2: "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2987
filtered out; finished in 0.30s" (`pad2_green.log`).

After the injection runs I made two lint edits to the test, with no change
to its logic: `let cases = [..]` (was `vec![..]`), and
`#[expect(clippy::panic, ..)]` on `check_window_case`. The waterline lib run
after these edits: "test result: ok. 16 passed; 0 failed; 0 ignored; 0
measured; 2972 filtered out; finished in 0.37s".

## The S6 benchmark

- `wldir/s6` and `wldir/s6_t2`: `simulation.json` sha256
  `82f2f1f8e874e6df890c066a8a1bb5e25fffc8cb66ec2ccd6e426c6bf36bf643`.
  This is the sha of `wldir/s5`, so S6 is IDENTICAL to S5.
- `job.nc` of both runs is `cmp`-equal to `wldir/s5/job.nc`, and to
  `band/wldir/job.nc`.
- Against `band/wldir`, `compare_runs.py` lists exactly two keys, the two
  hashes that S4 moved (the new `waterline_climb` key in the unified finish
  config):
  - `/trace/provenance/operation_config_hashes/8`: 1559844085375653276 != 8015551369784618148
  - `/trace/provenance/operation_config_hashes/9`: 17995987013531553264 != 10836576366386915390
- The lead makes the new reference.

### Timings

| Run | `uptime` before → after | generate_s | simulate_s | Elapsed | RSS (kB) |
|---|---|---|---|---|---|
| S5 (`wldir/s5`) | 3.18, 3.17, 4.08 | 46.185 | — | 1:08.88 | 1142040 |
| S6 (`wldir/s6`) | 7.91, 4.48, 3.46 → 9.24, 7.60, 4.99 | 38.595 | 10.498 | 1:03.20 | 1134848 |
| S6 (`wldir/s6_t2`) | 8.89, 7.60, 5.03 → 7.28, 8.46, 5.99 | 39.079 | 10.151 | 1:01.95 | 1105240 |

The load was high during both S6 runs (another session). The S6 runs are
about 7 s faster in `generate_s` than S5, at a higher load.

### Fiber counts

A third run (`wldir/s6_fibers`, with
`RUST_LOG=info,rs_cam_cli::project=debug,rs_cam_core::ops::waterline=debug`)
gives five "waterline push work" lines (op index 5). Its sha and `job.nc`
are also equal to S5. The whole grid is 215 x 215, so 430 fibers per level.
Before S6 every level pushed 430 fibers.

| Levels | Window rows | Window cols | Fibers per level, before | after | work_share |
|---|---|---|---|---|---|
| 20 | 98..=154 | 77..=107 | 430 | 84 | 0.0423 |
| 21 | 164..=201 | 145..=180 | 430 | 70 | 0.0331 |
| 20 | 75..=120 | 99..=133 | 430 | 77 | 0.0386 |
| 13 | 175..=202 | 114..=150 | 430 | 61 | 0.0256 |
| 14 | 81..=114 | 30..=65 | 430 | 66 | 0.0299 |

Total over 88 levels: 37840 fibers before, 6407 after (16.9 %).
`work_share` also counts the shorter query length of each fiber.

## The final gates

Logs: `~/.cache/rs_cam_simperf/wldir/s6g/final/`.

| Gate | Result |
|---|---|
| `--lib -- marching_squares waterline pushcutter unified_finish steep_shallow ramp adaptive3d` | "test result: FAILED. 252 passed; 6 failed; 7 ignored; 0 measured; 2723 filtered out; finished in 33.89s". The 6 are the 6 `adaptive3d` names of the expected red list. |
| core `--lib` | "test result: FAILED. 2966 passed; 7 failed; 15 ignored; 0 measured; 0 filtered out; finished in 214.00s". The 7 are on the expected list. The 8th expected name, `feeds::envelope::tests::the_envelope_meets_its_time_budget` (a time budget), passed in this run. No other name is red. |
| viz `--lib` | "test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.71s" |
| mcp | "test result: ok. 40 passed ..." and "test result: ok. 0 passed ..." |
| cli | all ok: 88, 4, 2, 2, 1, 1, 3, 2, 2, 9, 2, 1 passed |
| `--test folder_maps_name_real_files_f140` | "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s" |
| full clippy | exit 0, no warnings (`clippy4.log`) |
| rustfmt `--check --edition 2024` | clean on every changed `.rs` file |
| folder `CLAUDE.md` | none changed; ops 4000, compute 3994, finish 3884, adaptive3d 3794, geometry 2957, surface 2374 characters |

### The clippy fixes (four runs)

The first full clippy run was red. Each error came from S4 or S6:

1. `struct_excessive_bools` on `UnifiedFinishConfig`: `waterline_climb` is
   its fourth bool. I put `#[expect(clippy::struct_excessive_bools, reason =
   ..)]` on the struct, as `gcode/post.rs` and `compute/execute/volumetric.rs`
   do. An alternative is a two-variant cut direction enum. The operator
   ruling names a bool field, so I kept the bool. The lead can decide.
2. `clippy::panic` and `useless_vec` in the new sentry (see above).
3. `E0063` missing field `climb` in three test files that only a
   heavy-tests or research build compiles: `perf_golden_sim_metrics.rs`,
   `air_cut_family_calibration_w5bf4.rs` and
   `retract_intent_move_type_census_w6.rs`. I added `climb: true,` to each
   literal, as in the seven other test files of S4. These three files were
   clean in `git status` before my edit. A scan of every `WaterlineConfig`,
   `UnifiedFinishConfig`, `WaterlineParams` and `UnifiedFinishParams`
   literal found no other literal without the field.

## Breaks (part 2)

- None new. `WINDOW_PAD` is private. The pad value (2) did not change.

## Open points (part 2)

1. **The read rect has a 1e-10 gap (not a pad question).** The contact
   tests of `pushcutter.rs` accept a contact up to `envelope + 1e-10`.
   `FiberWindow::of` admits a triangle only within `reach` of the read rect.
   So a triangle at a distance in `(reach, reach + 1e-10]` from the rect
   edge can block the edge node in the whole grid, but the window drops it.
   With pad 2 the rect edge is node `f - 1`. This changes a run only when it
   coincides with a t = 1 crossing on `col_x(f)` within 1e-10. Step 3 of the
   proof depends on the `ReadRect` claim. A fix: widen the read rect query
   by the same contact slack. That slack is a literal `1e-10` in six places
   of `pushcutter.rs` and has no name. I did not change it.
2. The new reference for `band/wldir` (the two hash keys) is for the lead.
3. The `struct_excessive_bools` expectation, or an enum (see above).

---

# Part 3 (2026-12-11): the read rect slack (open point 1 of part 2)

## Finding: open point 1 of part 2 was wrong

`FiberWindow::of` clips with `reach = fiber_lateral_reach_mm(cutter)`. That
value is the envelope radius plus `PUSH_QUERY_SLACK_MM` (1e-3 mm,
`surface/pushcutter.rs`). This constant is the one named slack of the
query band. Its doc lists the comparison slacks of the contact tests, and
the constant absorbs them. Part 2 compared the contact slack with the bare
envelope radius. The read clip already adds the named slack. Thus no
contact that a test accepts lies outside the clip.

## What changed

- `surface/pushcutter.rs`: a doc paragraph on `FiberWindow::of` with the
  derivation. There is no code change. The window already uses the shared
  named constant (through `fiber_lateral_reach_mm`). I did not name the
  1e-10 literals of the contact tests. The window does not need them, and
  the ruling forbids a change to the contact tests.

The derivation, along the fiber (the only direction that the read clip
makes tighter than the band of the whole grid):
- `vertex_push` and `edge_push_single` accept `perp_dist <= w + 1e-10`.
  This slack is lateral. Along the fiber, the half-length of the contact
  interval is `sqrt(w² - perp²) <= w <= envelope`.
- `facet_push` puts the cutter location at the contact point plus an
  offset of at most the envelope radius. `Triangle::contains_point_xy`
  (`geo.rs`, `EPS = -1e-8`) lets the contact point lie up to
  `1e-8 · triangle_scale` outside the triangle.
- The fiber-parameter slack of `facet_push` (`-1e-8..=1 + 1e-8`) acts only
  at the fiber ends. A windowed fiber keeps its global ends.
- So an accepted contact lies within `envelope + 1e-8 · triangle_scale` of
  its triangle bbox. `PUSH_QUERY_SLACK_MM` = 1e-3 mm is larger than this
  for a triangle scale under 1e5 mm.

## Injection 7: the read clip without the slack

The form: `r.x_lo - (reach - PUSH_QUERY_SLACK_MM)` and the three other
sides, so the clip is at the bare envelope radius. Result: **green**.
`--lib -- waterline pushcutter`: "test result: ok. 30 passed; 0 failed; 0
ignored; 0 measured; 2958 filtered out; finished in 0.40s"
(`s6g/inj7_slack.log`). The restore was `cmp`-equal.

No case in the tree shows this injection, and I did not build one. Without
the slack, a contact can fall outside the clip only through the barycentric
slack of `contains_point_xy`. That needs a facet that is almost vertical:
the overshoot is at most `1e-8 · triangle_scale`, about 2e-7 mm on a 20 mm
triangle. A windowed run then changes only when a lattice node falls in
that sliver, and the change reaches a point inside a region only with a
crossing at t = 1 on `col_x(f)`. That needs two coincidences at f64
resolution, so I keep the derivation comment as the proof.

## Gates (part 3)

Logs: `~/.cache/rs_cam_simperf/wldir/s6g/final2/`.

| Gate | Result |
|---|---|
| pcwindow | "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2987 filtered out; finished in 0.28s" |
| `--lib -- waterline` | "test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out; finished in 0.40s" |
| `--lib -- pushcutter` | "test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 2974 filtered out; finished in 0.01s" |
| benchmark `wldir/s6_slack` | sha `82f2f1f8…bf643`, equal to `wldir/s6`: IDENTICAL. `job.nc` `cmp`-equal to `wldir/s6/job.nc`. Against `band/wldir`: only `operation_config_hashes/8` and `/9`. generate_s 42.345, Elapsed 1:06.89, RSS 1158840 kB; load 6.60 before, 3.77 after. |
| clippy core (`-p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings`) | exit 0, no warning |
| rustfmt `--check --edition 2024` | clean (`pushcutter.rs`, `waterline.rs`) |

The lead accepted the `struct_excessive_bools` expectation on
`UnifiedFinishConfig`.

## Open points (part 3)

- None from this part. Open point 1 of part 2 is closed (it was wrong, see
  above). The new `band/wldir` reference is for the lead.
