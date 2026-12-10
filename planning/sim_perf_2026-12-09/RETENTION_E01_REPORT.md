# RETENTION edits 0 and 1: report

Stage: `RETENTION_DESIGN.md` section 3, edits 0 and 1. Base: HEAD `f95e69345`. No commit.

## 1. Changed files

| File | Lines (new tree) | What |
|---|---|---|
| `crates/rs_cam_core/src/compute/simulate.rs` | 2087-2321 | New private `SimMemoryCensus`, `vec_bytes`, `log_sim_memory`, `log_loop_memory` (before `push_checkpoint`). |
| `crates/rs_cam_core/src/compute/simulate.rs` | 2763-2776 | `census_on = tracing::enabled!(tracing::Level::DEBUG)`; the line `"before first group"`. |
| `crates/rs_cam_core/src/compute/simulate.rs` | 2993-3005 | The line `"after group"`, after `finish_group`, before the carry takes `group_stock`. |
| `crates/rs_cam_core/src/compute/simulate.rs` | 3099-3131 | `let result = SimulationResult {..}`; the line `"after run"`; `Ok(result)`. |
| `crates/rs_cam_cli/src/project.rs` | 739-756 | Edit 1: `plan_carve_stats` read, then `plan_cache.clear()`, before `if opts.closing_simulation`. A debug line gives the RSS before and after the clear. |
| `crates/rs_cam_cli/src/project.rs` | old 775 | The second `let plan_carve_stats = plan_cache.stats();` is gone; the `info!` reads the local. Fields and message are unchanged. |

No public type changed. No file outside the two above changed.

## 2. The RUST_LOG target

`rs_cam_core::compute::simulate=debug` (the default target: the module path).

The lead line: `RUST_LOG=info,rs_cam_cli::project=debug,rs_cam_core::compute::simulate=debug`. The `rs_cam_cli::project=debug` part turns on the `plan carve cache cleared` line.

The events are inside the `run_simulation_memoized{cancel=false}` span, so the subscriber prints that span name before the target. A grep for `sim memory` finds every line.

## 3. The line format

Message: `sim memory`. One line at each of these points:

- `stage="before first group"`: after the resume decision, before the group loop.
- `stage="after group"` with `group=<ordinal>`: after `finish_group` of that group (the column deviations and the composite mesh are done), before `run.carry` takes the group stock.
- `stage="after run"`: after `SimulationResult` is built, before the return.

| Field | Meaning | Byte source |
|---|---|---|
| `stage`, `group` | the point, the group ordinal (absent before and after) | - |
| `entries_done` | `run.boundaries.len()` (`result.boundaries.len()` at the end): the entries carved so far, restored ones included | - |
| `held_grids` | distinct `Arc<TriDexelStock>` by `Arc::as_ptr` over `checkpoints[].mesh_stock`, `prior_stocks.values()`, `run.carry`, the loop local `carried_stock`, and the pending S5 snapshot of each of these | - |
| `held_grid_bytes` | the sum over the distinct grids, each once | `budget::estimate::held_stock_bytes` (the owner that `SimPrefixCache::admits` reads through `estimated_snapshot_bytes`) |
| `held_overflow_bytes` | the overflow pools of the same distinct grids (z, x, y). `held_grid_bytes` already holds them: do not add the two | `DexelGrid::overflow_bytes` |
| `group_stock_bytes` | the live group stock | `held_stock_bytes` |
| `mesh_bytes` | the composite (display) mesh: `vertices`, `indices`, `colors`, `material_slots` | `capacity * size_of::<element>()` |
| `deviations_len`, `deviations_bytes` | the per-vertex `Vec<f32>`; only `after run` has it | `capacity * size_of::<f32>()` |
| `column_deviations_len`, `column_deviations_bytes` | `run.column_deviations` (the result's at the end) | `capacity * size_of::<ColumnDeviation>()` |
| `cut_samples_len`, `cut_samples_capacity`, `cut_samples_bytes` | `run.cut_samples`; at the end `cut_trace.samples` | `capacity * size_of::<SimulationCutSample>()` |
| `span_path_bytes` | the heap of `span_path` of every sample | sum of `span_path.capacity() * size_of::<SpanId>()` |
| `drill_samples_len`, `drill_samples_bytes` | `drill_samples_all` (the trace's at the end) | `capacity * size_of::<DrillSample>()` |
| `drill_summaries_len`, `drill_summaries_bytes` | `drill_summaries_all` | `capacity * size_of::<DrillToolpathSummary>()` |
| `marks_len` | R1 marks of the group (small; length only) | - |
| `snapshot_group_stock_bytes`, `snapshot_mesh_bytes`, `snapshot_column_deviations_bytes`, `snapshot_cut_samples_bytes`, `snapshot_span_path_bytes`, `snapshot_drill_samples_bytes` | the pending S5 snapshot (`PrefixState` deep copy at the last entry). Zero when the run holds none. Its grids are in `held_*` | as the rows above |
| `rss_bytes` | process RSS | `budget::ProcessRss::used_bytes` (`memory-stats`) |

Each size is `size_of` of the real type. The code types no byte count. Per-sample vectors of the trace that grow with the run: `cut_samples` (with `span_path`), `drill_samples_all`. `drill_summaries_all` grows per drill toolpath. The other `PrefixState` vectors grow per entry or per finding; the line does not log them.

The CLI line of edit 1: `plan carve cache cleared held=<bool> rss_before_bytes=<u64> rss_after_bytes=<u64>` (target `rs_cam_cli::project`, debug).

Cost when debug is off: one `tracing::enabled!` check per run in `simulate.rs`, one in `project.rs`. The census code does not run.

## 4. Gate results

1. `cargo test -p rs_cam_core -q --test sim_prefix_memo_s5`: `test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.76s`
2. `cargo test -p rs_cam_core -q --test a_plan_carve_is_the_simulated_prior_stock_p2`: `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.11s`
3. `cargo test -p rs_cam_cli -q`: exit 0; 22 `test result: ok.` lines, 129 passed, 0 failed. The first: `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.60s`.
4. Full clippy (`--workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -- -D warnings`): exit 0, no warning (only the future-incompat note of `nom` and `quick-xml`).
5. `rustfmt --edition 2024 --check` on both files: clean. `git status --short -- crates/` after it shows only the two files.
6. Profiling build (the `gates.sh` line, `timeout 900`): exit 0.

## 5. The small run

Job: the `bench.sh` command for `rivmap100_tiered_finish` (the script names no `rivmap100_memory_small`), run by hand under `systemd-run --user --scope -q -p MemoryMax=6G -p MemorySwapMax=0`. Output: `~/.cache/rs_cam_simperf/ret01/`. I did not run `compare_runs.py` (the lead runs the `IDENTICAL` check). `simulation.json` is removed as `bench.sh` does; its hash is in `ret01/simulation.json.sha256` (`37a077db...4625`).

Max RSS 1,223,836 kB; wall time 1:07.06.

The P2 line is byte-equal to `p2b/run_01` (after the timestamp):
`INFO rs_cam_cli::project: P2 plan carve cache over the generation plan lookups=3 hits=2 entries_reused=3 misses=0`

Sample lines (timestamp and span kept):

```
50.021097973s DEBUG rs_cam_cli::project: plan carve cache cleared held=true rss_before_bytes=286470144 rss_after_bytes=271921152
58.864029723s DEBUG run_simulation_memoized{cancel=false}: rs_cam_core::compute::simulate: sim memory stage="after group" group=0 entries_done=4 held_grids=5 held_grid_bytes=103081245 held_overflow_bytes=44160 group_stock_bytes=20616249 mesh_bytes=116582736 deviations_len=0 deviations_bytes=0 column_deviations_len=1002000 column_deviations_bytes=49201152 cut_samples_len=825809 cut_samples_capacity=1325968 cut_samples_bytes=381878784 span_path_bytes=14107720 drill_samples_len=0 drill_samples_bytes=0 drill_summaries_len=0 drill_summaries_bytes=0 marks_len=4 snapshot_group_stock_bytes=20616249 snapshot_mesh_bytes=0 snapshot_column_deviations_bytes=0 snapshot_cut_samples_bytes=237832992 snapshot_span_path_bytes=14107720 snapshot_drill_samples_bytes=0 rss_bytes=1169068032
59.004816315s DEBUG run_simulation_memoized{cancel=false}: rs_cam_core::compute::simulate: sim memory stage="after run" entries_done=4 held_grids=5 held_grid_bytes=103081245 held_overflow_bytes=44160 group_stock_bytes=0 mesh_bytes=116582736 deviations_len=2428808 deviations_bytes=9715232 column_deviations_len=1002000 column_deviations_bytes=49201152 cut_samples_len=825809 cut_samples_capacity=1325968 cut_samples_bytes=381878784 span_path_bytes=14107720 drill_samples_len=0 drill_samples_bytes=0 drill_summaries_len=0 drill_summaries_bytes=0 marks_len=0 snapshot_group_stock_bytes=0 snapshot_mesh_bytes=0 snapshot_column_deviations_bytes=0 snapshot_cut_samples_bytes=0 snapshot_span_path_bytes=0 snapshot_drill_samples_bytes=0 rss_bytes=1169629184
```

What the rivmap line shows (derived from the line above; not the wanaka verdict):

- `size_of::<SimulationCutSample>()` = 288 B (381878784 / 1325968, and 237832992 / 825809).
- The cut-sample `Vec` has a capacity of 1.61 times its length (1,325,968 for 825,809). The slack is 144 MB of the 382 MB. E3 books the samples by length only. On wanaka this slack can be a large part of the gap.
- The logged owners after group 0 sum to 958.0 MB; RSS is 1169.1 MB; the rest is 211 MB (18.1 %).
- The pending S5 snapshot holds a second copy of the samples (`snapshot_cut_samples_bytes` = length times 288 B, 238 MB) and one group grid. On rivmap `snapshots_stored=1`, so `sim_cache` in `project.rs` keeps it until the walk returns. On wanaka_c, `stdout.log` gives `snapshots_stored=0 size_refusals=1`, so this owner was not live at that peak.

## 6. Differences between the design and the code

- Design: the held grids are "distinct `Arc`s in `prior_stocks` and `checkpoints`". Code: the set also holds `run.carry` and the loop local `carried_stock`. The carry is the one grid that can belong to no checkpoint (a group with no carved entry). `SimPrefixCache` estimate counts the carry too.
- Design: "after each entry at `trace` level". Not done: the brief asks for one debug line per group. A per-entry line is an open point if the wanaka groups are too coarse for the S1 times (457 s, 585-595 s).
- Design: "the overflow-pool bytes". `held_grid_bytes` already holds them; the line gives them as a separate field, not as an addend.
- The design names the composite mesh only. The `after run` line also gives the per-vertex `deviations`.
- The design line numbers: the closing simulation of `project.rs` started at line 739 (design: 736); the stats print was at 775 (design: 775). `plan_carve.rs:137` `clear` is correct.
- Brief: `rustfmt --check --edition 2021`. `simulate.rs` uses let-chains, which need edition 2024. I used `--edition 2024` (the workspace edition).
- Brief: "the count of distinct held grids ... across `prior_stocks` and the checkpoints". The snapshot grids join the same distinct set, so a grid that the run and the snapshot share counts once.

## 7. Breaks

None. No public type, output file, metric or stock bit changes. The order of `plan_cache.clear()` and the closing simulation changes: the plan stock is freed before the run, not at the end of the walk.

## 8. Open points

- RSS after `plan_cache.clear()` can stay high: the allocator can keep a freed block in its heap. The code has no way to measure that without libc. On rivmap the RSS fell 14.5 MB (286.5 to 271.9 MB) for one 20.6 MB grid. If the logged owners do not reach the wanaka RSS, freed heap that the allocator keeps is the main open point.
- The `sim_cache` (S5) snapshot lives until the walk returns when it is stored. Clearing it after the closing simulation is outside this brief.
- The cut-sample capacity slack (see section 5). `append_samples` and the trace assembly own the growth. A `shrink_to_fit` or an exact reservation is a later item; it changes no bit.
- `span_path_bytes` reads the capacity of each sample. Small `Vec` allocations have allocator overhead per block that the line does not count.
