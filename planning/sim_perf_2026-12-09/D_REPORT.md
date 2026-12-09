# Item D: the display stride as a degrade. Report

Date: 2026-12-10. HEAD: `e8b9f0d13`. Implementer: one Opus agent. No commit.
Copies and logs: `~/.cache/rs_cam_simperf/d/` (`orig/` holds the HEAD copies
of every edited file, `logs/` the test output).

## Summary

When the memory preflight refuses a simulation at display stride 1 and a
larger stride fits, the GUI run takes the smallest such stride. The result,
the timeline banner and the MCP reply state it. A job that fits at stride 1
does not change. A job that does not fit at any stride gets the refusal of
today, with the same value and the same text. The session door and the CLI
are not changed (ruling 1).

## Deviations from the brief (the lead decides)

1. The ledger reads the stride in the request. It does not call the
   decision a second time (ruling 4 says "uses the decision function").
2. Viz has one production request site with `display_stride: 1`, not two.
3. The request of core sentry (2) is built by hand, not from a session job.
4. The CLI has no `display_degrade` field, so ruling 7 has nothing to check.
5. MCP has no typed reply, so the `rs_cam_mcp` change is a feature token only.
6. One existing viz pin moved (section "Moved pins").
7. `plan_preflight_refusal` is now `pub(crate)`, so that the test can call it.
8. Open point 0: the playback preview mesh ignores the stride, so the
   estimate books too little at `k > 1` during playback. I did not fix it.

## Paths

| Path | Change |
|---|---|
| `crates/rs_cam_core/src/budget/estimate.rs` | the stride-aware estimate and the decision function |
| `crates/rs_cam_core/src/budget/CLAUDE.md` | the `estimate.rs` line names `preflight_display_stride` (40 lines) |
| `crates/rs_cam_core/tests/a_display_stride_degrades_before_a_refusal_d.rs` | the new core sentry (3 tests) |
| `crates/rs_cam_viz/src/compute/mod.rs` | the trait method `preflight_simulation` is replaced by `preflight_display_stride` (default `Ok(1)`) |
| `crates/rs_cam_viz/src/compute/worker.rs` | the worker impl calls the core decision; the ledger books the bytes at the request stride |
| `crates/rs_cam_viz/src/controller/events/simulation.rs` | the run builder sets `display_stride` from the decision |
| `crates/rs_cam_viz/src/controller/events/compute.rs` | `plan_preflight_refusal` uses the decision (now `pub(crate)` for the test); the session copy keeps `display_degrade`; the MCP reply gains `display_degrade`; new `shown_display_degrade` |
| `crates/rs_cam_viz/src/compute/worker/tests.rs` | new viz test, `CapturingBackend`, one moved pin |
| `crates/rs_cam_viz/src/controller/tests/session_keeps_only_what_it_reads_w2e.rs` | `lane_artifacts_at` (a stride input), `land_run` states the stride of the checkpoint, new test `the_session_copy_states_the_display_stride_of_the_run_d` |
| `crates/rs_cam_mcp/src/server.rs` | feature token `simulation_display_degrade` |

No other file changed. `budget/mod.rs` needs no export: viz uses the
`budget::estimate::` path.

## The stride-aware estimate and its source

- `SimulationLoad::estimate(cells)` keeps its formula. It now calls the
  private `estimate_cells(cells, cells)`.
- `SimulationLoad::estimate_at_stride(rows, cols, stride)` calls
  `estimate_cells(rows * cols, display_mesh_blocks(rows, cols, stride))`.
  Only the mesh terms (`composite_mesh` and the two meshes of `scrub`) read
  the stride. The scrub dexel term does not.
- `display_mesh_blocks(rows, cols, k) = rows.div_ceil(k) * cols.div_ceil(k)`.
  Source: `stock/dexel_mesh_mc.rs`, `marching_cubes_on_blocks` step 1
  (`block_rows = rows.div_ceil(k)`, `block_cols = cols.div_ceil(k)`), and
  `emit_envelope`, which reserves per block what `mesh_cell_bytes` counts
  per cell. Every byte size stays a `size_of`.
- `SimulationNeed::grid_dims()` gives rows and columns. Each is `grid_cells`
  of one axis at the effective cell (a zero extent on the other axis counts
  one column). So the dexel rounding stays in `grid.rs`, which I did not
  own. The core test asserts `rows * cols == need.cells()` for six grids,
  one of them clamped by the ceiling.
- `SimulationNeed::bytes_at_stride(k)` and `display_stride_cap()`
  (`max(rows, cols)`). `SimulationNeed::bytes()` is unchanged.
- The proof that stride 1 equals today: `display_mesh_blocks(r, c, 1) = r * c
  = cells`. The core test keeps the HEAD formula as `estimate_of_today` and
  asserts `bytes() == bytes_at_stride(1) == bytes_at_stride(0) ==
  estimate_of_today` for 6 grids x 4 loads.

### Bytes per cell, G = 1

Source: a temporary test (removed after the run) printed
`dexel_cell_bytes() = 29`, `mesh_cell_bytes() = 98`, and
`estimate_at_stride(4000, 4000, k).total() / (4000 * 4000)` with no moves
and no trace. The formula is `(2E + G + 1) x 29 + (G + 2) x 98 / k²` in the
limit of a large grid.

| E | k = 1 | k = 2 | k = 4 |
|---|---|---|---|
| 4 | 584 | 363.5 | 308.375 |
| 9 | 874 | 653.5 | 598.375 |

So a stride saves at most `3 x 98 = 294` bytes per cell at G = 1. The
dexel terms, not the mesh, limit what a stride can save when E is large.

## The decision function and its three callers

`budget::estimate::preflight_display_stride(budget, baseline_bytes, need)
-> Result<u32, PreflightRefusal>`:

1. It calls `preflight_simulation`. `Ok` gives `Ok(1)`.
2. On `Err(refusal)`: if the cap is below 2 or the estimate at the cap does
   not fit, it returns that same `refusal`.
3. Else `display_stride_for` proposes the first candidate. It counts
   `ceil(cells / k²)`, which is never more than the real block count, so no
   smaller stride fits. The candidate doubles until it fits (at most up to
   the cap), then a bisection finds the smallest stride that fits. The
   estimate does not grow with `k`, so the answer is the smallest.
4. Both the preflight and the search use one private test, `fits_beside`.

The three viz callers:

- The run builder (`controller/events/simulation.rs`, `submit_simulation_for_groups`):
  `Ok(stride)` sets `core.display_stride`; `Err` reports the refusal of
  today.
- `plan_preflight_refusal` (`controller/events/compute.rs`): `.err()` of the
  same decision. It does not refuse a plan that a stride makes fit.
- The ledger (`compute/worker.rs`, `submit_simulation`): it books
  `need.bytes_at_stride(request.core.display_stride)`. It reads the stride
  that the builder put in the request; it does not decide a second time.
  The request stride is what runs, so the ledger and the run cannot
  disagree, also when the budget changes between submit and admit.

Request sites: viz has ONE production site with `display_stride: 1`, the
builder itself (`controller/events/simulation.rs`, near line 428). The
other viz hits are test fixtures: `app/simulation.rs:1007` is inside
`mod tests` (line 909) under `#[cfg(test)]` (line 902); the rest are in
the controller tests and the worker tests. The
"second" site of the earlier report, `session/compute.rs:2614`, is core
`build_sim_request`, and it stays at 1 (ruling 1).

## How MCP states the stride

- The `run_simulation` reply (`notify_mcp_simulation_complete`) gains
  `"display_degrade": {"stride": k, "message": <describe()>}`. The key is
  absent at stride 1.
- The source is `AppController::shown_display_degrade`
  (`#[cfg(any(feature = "mcp", test))]`): the stride of the
  first view checkpoint, the same read as the banner in
  `ui/sim_timeline.rs`. I did not edit the banner.
- The session copy: `core_simulation_from_lane` now sets
  `display_degrade: core.display_degrade` (one line). So `simulation_result()`
  states the stride too. The reply still reads the view, not the session:
  a run whose epoch is stale is shown in the view but not adopted by the
  session, and the reply must still state the stride of the run it reports.
  When the session adopts the run, the two values are equal.
- `rs_cam_mcp`: the reply is untyped JSON; no wire type and no schema pin
  holds it. Per `rs_cam_mcp/CLAUDE.md` I added the `build_info().features`
  token `simulation_display_degrade`. `mcp_wire_surface_pin` stays green
  (the snapshot did not move).
- The words: `DisplayMeshDegrade::describe` is unchanged (ruling 5). No GUI
  text was added.

## CLI `summary.json`

No change. `rg -n "display" crates/rs_cam_cli/src` finds no
`display_degrade` and no `display_stride`; `SimulationResult` is not
serialised into the summary. So the "existing field" of ruling 7 does not
exist in the CLI output: the benchmark summary does not carry it at any
stride. The CLI runs through the session door at stride 1.

## Moved pins

- `memory_budget_core_b1_b2_b3`: no value moved (14 passed, no edit).
- `compute::worker::tests::the_preflight_refuses_a_simulation_that_cannot_fit_and_names_the_cell`
  (viz): its limit was `baseline + fixed + (need - fixed) / 2`. At E = 1,
  G = 1 the grid part per cell is `4 x 29 + 3 x 98 = 410` bytes, and at the
  cap only `116` stay, so a stride now makes that run fit. The limit is now
  `baseline + bytes_at_stride(cap) - 1`. The test still asserts the same
  refusal text, the need, the limit and "the finest simulation cell that
  fits". This is the intended move: that job is refused today and fits with
  a stride (OR6).

## Sentries

- Core, `crates/rs_cam_core/tests/a_display_stride_degrades_before_a_refusal_d.rs`:
  1. `the_decision_takes_the_smallest_stride_that_fits_or_refuses_as_today`:
     `estimate(2) <= allowance < estimate(1)` gives 2 (and today refuses); a
     budget at stride 1 gives 1; unlimited gives 1; a budget at
     `estimate(5)` gives the smallest fitting `k`; one byte under the cap
     estimate gives `Err` equal to `preflight_simulation`'s refusal.
  2. `a_degraded_run_cuts_as_the_full_run_and_states_its_stride`: three
     raster passes; the stride comes from the decision (baseline 0, limit
     `bytes_at_stride(2)`). Equal cut trace (serialised bytes), equal prior
     stocks, equal checkpoint stocks and final stock by bits;
     `display_degrade == for_stride(2)`; fewer mesh vertices. Non-vacuity:
     more than 100 samples, removed volume above 10 mm³.
  3. `stride_one_gives_the_bytes_of_today_for_every_grid`.
  Deviation: the request of test 2 is built by hand (the fixture of
  `sim_prefix_memo_s5`), not from a session job. Core has no public door
  from a session to a `SimulationRequest` (`build_sim_request` is private),
  and the session door is fixed at stride 1 by ruling 1.
- Viz, `compute::worker::tests::a_larger_display_stride_runs_what_stride_one_refuses_d`:
  1. The builder, through a `CapturingBackend` that answers with the core
     decision: no Warning, one request, `display_stride == 2`, and the
     request need equals the need of the budget.
  2. The ledger, on `ThreadedComputeBackend`: a running request at stride
     2 reserves exactly `bytes_at_stride(2)` (then the lane is cancelled).
  3. `plan_preflight_refusal` on `ThreadedComputeBackend` with the default
     session: `None` at a limit that only stride 2 fits; at one byte under
     the cap estimate, `Some` of `preflight_refusal_message("Generate All",
     <today's refusal>)`.
  A full run through the controller is not in this test: the drain discards
  a result whose toolpath id the session does not hold, and the fixture
  request has no session toolpath.
- Viz, `controller::tests::session_keeps_only_what_it_reads_w2e::the_session_copy_states_the_display_stride_of_the_run_d`:
  a lane answer at stride 1 and at stride 2 lands through the drain. The
  session copy `display_degrade` and `shown_display_degrade()` both equal
  `DisplayMeshDegrade::for_stride(stride)`.
- No test: the reply key `display_degrade` in
  `notify_mcp_simulation_complete` itself (only its source,
  `shown_display_degrade`, is pinned).

## RED and injections

- RED before the implementation (the decision as a stub that returned
  `preflight_simulation(..).map(|()| 1)`; the estimate already existed):
  `test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
  (tests 1 and 2 red; test 3 green).
- Injection 1, the decision returns `Ok(1)` always:
  - core: `test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
  - viz: `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 716 filtered out; finished in 0.00s`
    (it fails at the test's own check of the decision, line 3532).
  - Extra injection, the builder ignores the decision (`Ok(_stride) => {}`):
    viz `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 716 filtered out; finished in 0.00s`,
    "the request takes stride 2, left: 1, right: 2".
- Injection 3, the session copy line back to `display_degrade: None`:
  viz `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 717 filtered out; finished in 0.00s`
  ("stride 2, left: None, right: Some(DisplayMeshDegrade { stride: 2, .. })").
- Injection 2, the test request lets the stock read the stride
  (`resolution *= stride`): core
  `test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s`,
  "the cut trace reads the stride".
- Each file was restored with `command cp -f` from
  `~/.cache/rs_cam_simperf/d/` and the test was run green again.

## Test results (after the implementation)

Core (`~/.cache/rs_cam_simperf/d/run_core.sh`, verbatim from `logs/core_tests.txt`):

```
== a_display_stride_degrades_before_a_refusal_d
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
== memory_budget_core_b1_b2_b3
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
== sim_prefix_memo_s5
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
== checkpoint_mesh_ab_m2
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
== checkpoint_mesh_on_demand_m2
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
== sim_peak_memory_g_simmem
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.30s
== a_rerun_releases_the_old_simulation_g_simmem
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
== one_body_for_every_reader_p22_0c
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.78s
== checkpoint_deviations_use_the_stated_model_g_devmodel
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
== stock_changes_apply_to_the_stock_s3
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
== generation_plan_is_the_edge_walk_w0b
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
== the_planner_is_one_command_f040
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
== save_keeps_the_simulation_wp17
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
== drill_cycle_time_integration_g_drilltime
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
== a_trace_lists_each_capped_move_s7_4c
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
== lateral_scrub_playback_stock_g_lateralscrub
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
== the_scrub_stock_is_the_mapped_local_stock_a
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.43s
== tier_trial_350
test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s
== stock_carries_across_setups_s0
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
== column_deviation_is_the_same_and_fast_perf4
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
== adopt_simulation_stores_prior_stocks
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
== sim_identity_setup_playback_frame
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
== feed_optimization_refusals_wp18
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
== a_late_simulation_does_not_refill_the_core_d7
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
== dependency_edges_are_the_walker_dep1
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
== lib budget::
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 2941 filtered out; finished in 2.00s
== lib session::rest_stock::tests
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2963 filtered out; finished in 0.00s
== lib dexel_mesh
test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 2934 filtered out; finished in 0.11s
== lib stock_mesh
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 2962 filtered out; finished in 0.00s
```

The test binaries above are every core binary that
`rg -l "display_stride|preflight_simulation|SimulationLoad|display_degrade" crates/*/src crates/*/tests`
names. None has `required-features`.

Other crates:

- `rs_cam_cli` (`-q -j 4`), verbatim:

```
test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.09s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.03s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.14s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.10s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.73s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.60s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.23s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.68s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.04s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.84s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.06s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.90s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.74s
```

- `rs_cam_mcp`:
  `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.24s`,
  `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`.
- `rs_cam_viz --lib -j 2 -- --test-threads 2`:
  `test result: ok. 715 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.59s`.
  The two known unstable tests did not hang or fail in this run.
- `rs_cam_viz --test mcp_wire_surface_pin`:
  `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s`.
- `rs_cam_viz --test mcp_authoring_surface`:
  `test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s`.
- After the last edits: core sentry
  `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s`;
  viz `-- a_larger_display_stride_runs_what_stride_one_refuses_d the_preflight_refuses_a_simulation_that_cannot_fit session_keeps_only_what_it_reads`
  `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 712 filtered out; finished in 0.11s`.
  The whole viz `--lib` run (715 passed) was before the w2e test was
  added; the w2e test then ran in the filtered run above.
- Bit nets of 6.1: only `sim_prefix_memo_s5` ran. The only core source
  change is `budget/estimate.rs`, which no simulation code reads.

Format: `rustfmt --edition 2024 --check` is clean on every file I edited,
except `crates/rs_cam_mcp/src/server.rs`. That file has two diffs (an
import order at line 15 and an `assert!` at line 5274) that are also in
`git show HEAD:` of the file; they are not mine and I did not format the
file. The write-mode run touched only the two test files; `git status
--short -- crates/` lists only my files.

Clippy (the full lint of the root `CLAUDE.md`), after the last edit:
`Finished`, no warning. (An earlier run found two unfulfilled `expect`
entries in the new core test; I removed them.) I did not build viz without
the `mcp` feature; `shown_display_degrade` has the gate
`#[cfg(any(feature = "mcp", test))]` for that build.

## Open points

0. For the lead, a gap in the estimate (found at the end, not fixed: it
   is a change to the decided formula). The scrub term books two display
   meshes at stride `k`. During playback (`playback.playing`), the display
   mesh is the preview `dexel_stock_to_entry_surface_mesh`
   (`app/simulation.rs:400,432`), and that preview ignores the stride: it
   holds one vertex per grid cell (`stock/dexel_mesh.rs`, the capacities
   `cells * 3` `f32` positions, `cells * 3` `f32` colours,
   `(rows - 1)(cols - 1) * 6` `u32` indices), about 12 + 12 + 24 = 48
   bytes per cell. The paused mesh (`dexel_stock_to_mesh_strided`,
   `app/simulation.rs:437`) and the checkpoint mesh
   (`SimCheckpointMesh::build_mesh`, `compute/simulate.rs:658`) do take
   the stride. So at `k > 1` the estimate books too little while the
   playback runs: per cell `2 x 98 / k²` booked against about
   `98 / k² + 48`, so about 24.5 bytes short at `k = 2` and 43 at `k = 4`
   (G = 1). At stride 1 the estimate stays an upper bound (`2 x 98 > 98 +
   48`). The guard stays the net. A fix: book the second scrub mesh at the
   larger of the strided mesh and the preview (a `size_of` term from
   `dexel_mesh.rs`), or let the preview take the stride.
1. For the operator: the session door has no preflight. `ProjectSession::run_simulation`
   (and so the CLI and the core MCP route) reads no budget, no idle
   baseline and refuses nothing before a run; only the guard stops a run
   during the run. So the degrade exists only in the GUI. A preflight at
   the session door needs a design: where the budget and the baseline come
   from, and which `SessionError` carries the refusal.
2. The doc of `SimulationRequest::display_stride` (`compute/simulate.rs`,
   not owned) says "the preflight picks it with `display_stride_for`". The
   decision is now `budget::estimate::preflight_display_stride`. A one-line
   doc fix is due.
3. The estimate uses one grid size for all G meshes (the largest grid), as
   before. A stride is computed for that grid.
4. The S5 prefix key holds `display_stride`. A plan whose rounds decide
   different strides (the moves grow each round) misses the prefix memo at
   the change, with the miss reason `"display_stride"`.
5. `rs_cam_mcp/CLAUDE.md` and the product docs need a line for the token
   `simulation_display_degrade` and the reply key. I did not own them.
6. The lead runs the benchmark job identity check (6.2). The benchmark fits
   at stride 1, so it must give `IDENTICAL`.

## Earlier findings (the first implementer, before the rulings)

The first implementer stopped before any edit. Its points, with the ruling
that settled each:

- The session door had no budget, no baseline and no refusal; the CLI
  calls the session door. Ruling 1: no preflight at the session door in
  this item.
- `SimulationResult::display_degrade` already existed (`None` at stride 1,
  `Some` above). The sentence `DisplayMeshDegrade::describe` already
  existed and is pinned. Ruling 5: keep it.
- The GUI banner in `ui/sim_timeline.rs` already shows the sentence from
  the view checkpoints. Ruling 5: no new GUI text.
- Viz has three preflight callers (builder, `plan_preflight_refusal`, the
  ledger). Ruling 4: all three use the decision.
- The session copy set `display_degrade: None`. Ruling 6: a one-line change
  if possible (done).
- The S5 prefix key already holds `display_stride`; no change was needed.
- The real mesh size at stride `k` is `rows.div_ceil(k) * cols.div_ceil(k)`
  blocks, not `ceil(cells / k²)`, so the estimate needs rows and columns
  (ruling 3); `display_stride_for` gives a lower bound only, so the
  estimate confirms (ruling 2).

## Lead review and gates (2026-12-10)

- The lead read the diff. The deviations 1 to 7 of the implementer are
  accepted.
- The lead closed open point 0 (the estimate gap). The scrub term now books
  ONE mesh at the stride and one mesh at `rows x cols`
  (`SimulationLoad::estimate_cells`): the playback preview mesh does not
  read the stride, and a full mesh term is an upper bound of it. At stride
  1 the estimate does not change. So the table of this report changes: the
  bytes per cell at G = 1, by arithmetic from the formula (dexel 29 B, mesh
  98 B; the stride divides `(G + 1) x 98`):

| E | stride 1 | stride 2 | stride 4 |
|---|---|---|---|
| 4 | 584 | 437 | 400.25 |
| 9 | 874 | 727 | 690.25 |

  The gain of the degrade is smaller than `REVIEW.md` section 3 gave
  (874 to 173 B). The grids are the larger part; item A and W2 reduce them.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, two runs (the
  CLI never degrades).
- Nets of 6.1: green. `rs_cam_core --lib`: 2941 passed, the same 8 red as
  at HEAD. `rs_cam_viz --lib`: 716 passed. `rs_cam_mcp`: green. The new
  sentry, `memory_budget_core_b1_b2_b3` and `--lib budget::`: green after
  the lead change. Format and the full lint: clean.
- Not seen on screen: no GUI run exercised the degrade. The viz lib test
  and the core sentry hold it.
