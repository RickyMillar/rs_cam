# Mesh on request, Stage 1 (the mesh family): implementer report

Date: 2026-12-11. Base: HEAD `55ec71f16`, branch `master`. Design:
`MESH_ON_REQUEST_DESIGN.md`. The implementer made no commit.

Verdict: PASS. Every gate is green. The core `--lib` red set is the 8 names
of HEAD. The benchmark is `IDENTICAL` and `job.nc` is byte-equal. The
benchmark RSS falls by about 240 MB.

## 1. What the stage builds

- A request field `reads: SimReads` replaces `model_mesh`. The two values are
  `Viewer { deviation_model: Option<Arc<TriangleMesh>> }` and `Batch`. The
  field has no default, so the compiler makes each caller choose.
- `SimulationResult.display: Option<SimDisplay>` replaces `mesh` and
  `deviations`. `SimDisplay { mesh: Arc<StockMesh>, deviations: Option<Vec<f32>> }`.
- Under `Batch`, the run does not call `finish_group`. It builds no composite
  mesh, no drill cylinders and no per-vertex deviations. Every other result
  field is bit-equal to the `Viewer` run (sentry check 2).
- `SimulationLoad.display: SimReadsKind` carries the kind into the preflight.
  Under `Batch`, the preflight books no composite mesh and no scrub terms.
  The stride cap and the index-stride floor are 1, so a batch run never
  degrades its stride.
- The memo key (`GlobalKey`) holds the kind. A snapshot of one kind misses
  for a request of the other kind (miss reason `"reads"`).

## 2. Files and line ranges (present tree)

| File | Lines | Change |
|---|---|---|
| `crates/rs_cam_core/src/compute/simulate.rs` | 405-515 | `SimReads`, `SimReadsKind`, `builds_display` (453), `kind`, `deviation_model`, `SimDisplay`, `SimulationRequest.reads` (513) |
| same | 826-828 | `SimulationResult.display` |
| same | 2995-3006 | `finish_group` only under `builds_display` |
| same | 3083-3097 | the display products only under `builds_display` |
| same | test module | requests and readers ported |
| `crates/rs_cam_core/src/compute/sim_prefix.rs` | 48-49, 112-113, 930-1005, unit tests | `GlobalKey.reads`, miss reason `"reads"`, the deviation-model key reads `reads.deviation_model()` |
| `crates/rs_cam_core/src/budget/estimate.rs` | 29-34, 170-180, 330-345, 384, 554, 645-658, 922-930 | `SimulationLoad.display`, no `Default`, gated terms, cap and floor, `estimate_simulation_bytes(.., display)` |
| `crates/rs_cam_core/src/session/compute.rs` | 2595-2620 | `build_sim_request` writes `SimReads::Batch`, no model argument |
| `crates/rs_cam_core/src/session/compute/simulation.rs` | 45, 293, 385 | docs and the call site |
| `crates/rs_cam_core/src/session/compute/simulation_preflight.rs` | 15-70 | `plan_simulation_need(last_setup, reads)`; the doc "same request, same number" |
| `crates/rs_cam_core/src/compute/plan_carve.rs`, `source_stock.rs` | destructure, one test | `reads: _`; test uses `Batch` |
| `crates/rs_cam_core/src/metrology/union_coverage.rs` | 67 | doc only |
| `crates/rs_cam_core/src/budget/CLAUDE.md` | Invariants | one line: the same request gives the same number; only `Viewer` books the display terms (3,473 characters) |
| `crates/rs_cam_cli/src/project.rs` | 616-623 | `plan_simulation_need(last_setup, SimReadsKind::Batch)` |
| `crates/rs_cam_viz/src/controller/events/simulation.rs` | 376-425 | `core_simulation_request` writes `SimReads::Viewer { deviation_model }` |
| `crates/rs_cam_viz/src/controller/events/compute.rs` | adopt path, 1228-1236 | unpacks `display` into the view mesh and the deviations; the GUI preflight passes `SimReadsKind::Viewer` |
| NEW `crates/rs_cam_core/tests/a_batch_run_builds_no_display_mesh_mor.rs` | all | the sentry, 5 checks |

The other changed files are tests and one bench (`benches/hot_paths.rs`);
section 9 lists them.

## 3. The owner map

- THE rule: `SimReadsKind::builds_display` (`compute/simulate.rs:453`).
- The run reads it: `simulate.rs:2997` (`finish_group`) and `simulate.rs:3085`
  (the display products).
- The preflight reads it: `estimate.rs:336` (`estimate_cells`: composite mesh
  and scrub), `estimate.rs:653` (`display_stride_cap`), `estimate.rs:927`
  (`index_stride_floor`).
- `SimulationNeed::of_request` copies `request.reads.kind()` into the load
  (`estimate.rs:554`). No function takes a `bool` that repeats the choice.

## 4. Callers and the value each passes

| Caller | Value |
|---|---|
| GUI simulation lane `core_simulation_request` (`viz controller/events/simulation.rs:421`) | `Viewer { deviation_model }` (the first model mesh) |
| GUI preflight (`viz controller/events/compute.rs:1235`) | `SimReadsKind::Viewer` |
| Session door `build_sim_request` (`core session/compute.rs:2619`), so also MCP `run_simulation` through the session, plan carve, and every session test | `Batch` |
| Session preflight `simulation_need` | `Batch` (from the request) |
| CLI `project` preflight (`cli project.rs:622`) | `SimReadsKind::Batch` |
| CLI simulation (through the session door) | `Batch` |
| Core tests that pin the display mesh or deviations (R1, s5, s0, devmodel, cdev, perf4, tier_trial_350, playback frame, stride D, budget B1-B3, a16m) | `Viewer` |
| Other core tests and `benches/hot_paths.rs` | `Batch` |
| Viz tests that build a lane request | `Viewer { deviation_model: None }` |

No CLI command sets `Viewer`.

## 5. MCP tools that return or draw simulated stock

| Tool | Path after the change | Proof |
|---|---|---|
| `run_simulation` (GUI) | GUI lane, `Viewer`; the view keeps the mesh and the deviations | viz `compute::worker::tests::the_gui_and_the_session_build_one_need` (the captured GUI request is `Viewer`); viz `controller::tests::session_keeps_only_what_it_reads_w2e::the_session_copy_holds_no_mesh_checkpoints_or_deviations_after_adopt_w2e` (the view mesh is not empty after adopt) |
| `screenshot_simulation` | reads `SimulationResults.mesh` (the `Viewer` display) or a checkpoint mesh (`app/mcp/simulation.rs:249-339`); unchanged | the two tests above prove that the view mesh arrives; no test drives the PNG path (it needs a GPU) |
| `sim_scrub_toolpath` | checkpoint stocks and `build_mesh_at_stride` (scrub lane); unchanged | viz `app::simulation::scrub_tests` (5 tests, for example `two_scrubs_in_a_row_give_the_stock_of_the_second_target`) |
| `get_cut_trace` | `results.cut_trace`; not a display product, the same under both kinds | viz `app::mcp::tests::the_cut_trace_reports_the_capped_moves_g_b`; core sentry check 2 (`cut_trace` field hash equal) |
| `inspect_stock` | the session stock configuration; reads no simulation | not affected |
| `compare_rest_with_fresh` | `session/rest_fresh.rs`: a fresh-twin generation, no simulation mesh | core `--test a_rest_op_slower_than_fresh_is_told_r3` (in the core `--test` set; not run by name in this stage) |
| `inspect_simulation` / jump to a toolpath | `SimulationResults` of the GUI lane | viz `controller::tests::inspect_simulation` (3 tests, in viz `--lib`) |

## 6. Breaks (no shim, no alias)

1. `SimulationRequest.model_mesh` is gone; `reads: SimReads` is required.
2. `SimulationResult.mesh` and `.deviations` are gone; read `display`.
3. `SimulationLoad` has no `Default`; a literal names `display`.
4. `estimate_simulation_bytes(..)` takes `display: SimReadsKind` last.
5. `ProjectSession::plan_simulation_need(last_setup, reads)` takes the kind.
6. `build_sim_request` has no model argument and always writes `Batch`.
7. The session door no longer computes per-vertex deviations or a display
   mesh. A session reader that wants a mesh calls
   `SimCheckpointMesh::build_mesh` on a kept checkpoint.
8. The CLI preflight number is lower than the GUI number for the same
   project (operator decision 2026-12-11).

## 7. Moved pins and texts

| Test | Old | New | Why |
|---|---|---|---|
| `sim_prefix_memo_s5` P1(d) session test | `deviations.is_some()` | `result.display.is_none()` | the session door is `Batch` |
| `one_memory_preflight_for_every_surface_c::the_session_door_degrades_before_it_refuses` | the session door degrades at stride 2 | the session need has cap 1 and no stride saving; a viewer twin of the need degrades at stride 2; the run under the tight room has `display_degrade: None` and the same cut record | a batch run has no display to degrade |
| viz `the_gui_and_the_session_build_one_need` | the two needs are equal | session `Batch`, GUI `Viewer`; equal after the session need takes `Viewer` | the kinds differ by design |
| `a_plan_carve_is_the_simulated_prior_stock_p2` identity | `Arc::ptr_eq(&after.mesh, ..)` | `Arc::ptr_eq` on the last checkpoint | a batch run has no display mesh |
| `drill_metrics_pr2`, `a_pocket_cuts_past_open_sides_opensides`, `a_step_chamfer_stops_short_of_a_wall_chamferclear` | the session display mesh | `checkpoints.last().build_mesh()` | session door is `Batch`; one Z group, so the mesh is the same (sentry check 1, fixture B) |
| `wanaka_step5_mc_revalidation` (ignored) | the session display mesh | `checkpoints.last().build_mesh()` | as above; see section 11 |
| viz `session_keeps_only_what_it_reads_w2e` | `mesh` empty and `deviations` none | `display.is_none()` | one field now |

No golden file and no stamp kernel changed.

## 8. Sentry and injections

The sentry `a_batch_run_builds_no_display_mesh_mor` has 5 checks:

1. A viewer run builds the display mesh of HEAD bit for bit (FNV-1a hashes
   recorded at `55ec71f16` on fixture A and fixture L) and the deviations. On
   one Z group the on-demand door gives the same mesh. A viewer run with no
   model builds the same mesh and no deviations.
2. A batch run builds no display; each other field hash (from an exhaustive
   destructure, so a new field breaks the build) equals the viewer run.
3. The batch estimate is lower by exactly
   `cells*G*mesh_cell_bytes() + cells*(2*dexel_cell_bytes() + scrub_top_list_bytes())`
   minus the other terms (all from the `size_of` functions); a tight room
   admits the viewer at stride 2 and the batch at stride 1.
4. The memo hits for the same kind and misses for the other kind.
5. The session door need is `Batch` and its run has no display.

The first copy of the sentry (before the code) is
`/tmp/claude-1001/s/707812270604/scratchpad/sentry_step0.rs`.

Each injection ran alone. The runner restored the four files with
`command cp -f` and confirmed each restore with `cmp`.

| Injection | Red check | Result line |
|---|---|---|
| I1 `finish_group` and `display: Some` under `Batch` | check 2 (and check 5) | `test result: FAILED. 3 passed; 2 failed` |
| I2 deviations under `Viewer { None }` | check 1 | `test result: FAILED. 4 passed; 1 failed` |
| I3 `GlobalKey` without `reads` | check 4 | `test result: FAILED. 4 passed; 1 failed` |
| I4 `estimate_cells` ignores `display` | check 3 | `test result: FAILED. 4 passed; 1 failed` |
| I5 `build_sim_request` writes `Viewer` | check 5 | `test result: FAILED. 4 passed; 1 failed` |
| I6 `finish_group` skips the lateral append | check 1 | `test result: FAILED. 4 passed; 1 failed` |
| I7 `display_stride_cap` ignores `Batch` | check 3 | `test result: FAILED. 4 passed; 1 failed` |

I2 note: under `Batch` no model exists (the type holds it), so I2 is the
first form of the design: deviations with no model. Check 1 got the no-model
clause for this.

## 9. Gate lines

Core tests ran with `--features heavy-tests,research,test-support`.

- `a_batch_run_builds_no_display_mesh_mor`: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s`
- `one_memory_preflight_for_every_surface_c`: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.92s`
- `memory_budget_core_b1_b2_b3`: `test result: ok. 13 passed`
- `a_display_stride_degrades_before_a_refusal_d`: `test result: ok. 3 passed`
- `sim_prefix_memo_s5`: `test result: ok. 21 passed`
- R1 `a_resume_at_the_first_changed_entry_is_the_cold_run_r1`: `test result: ok. 6 passed`
- P2 `a_plan_carve_is_the_simulated_prior_stock_p2`: `test result: ok. 12 passed`
- `a_run_holds_no_stored_column_deviations_cdev`: `test result: ok. 2 passed`
- `folder_maps_name_real_files_f140`: `test result: ok. 4 passed`
- `stock_carries_across_setups_s0`: `test result: ok. 9 passed`
- `drill_metrics_pr2`: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- setter scans of `nets.sh`: `setters_are_crate_private_wp15b` `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s`; `setters_have_rows_wp15a` `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s`
- `a_pocket_cuts_past_open_sides_opensides` (needs `step`, added): `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.86s`
- `a_step_chamfer_stops_short_of_a_wall_chamferclear` (needs `step`): `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.83s`
- core `--lib`: `test result: FAILED. 2972 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 174.52s`. The 8 red names are the 8 names of `core_lib_red_at_head.txt` (6 `adaptive3d`, `column_deviations_pointwise_against_flat_model`, `the_envelope_meets_its_time_budget`), nothing else.
- viz `--lib` (`-j 2 -- --test-threads 2`): `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 60.69s`
- `rs_cam_mcp`: `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.31s` and one empty binary
- `rs_cam_cli`: 22 binaries, each `test result: ok.`, 129 passed, 0 failed.
- `check --workspace --all-targets` with the three features: exit 0, no warning (it covers `check -p rs_cam_core --tests --benches`).
- full clippy (`--workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -- -D warnings`): exit 0. The first run found an unfulfilled `#![expect(clippy::indexing_slicing)]` in the new sentry; I removed it.
- `rustfmt --edition 2024 --check`: clean on every changed `.rs` file.
- Folder `CLAUDE.md` sizes: `budget/` 3,473; `compute/` 3,994 and `session/` 3,988 (not changed). All at 4,000 or fewer.

## 10. Benchmark

Profiling build of `gates.sh` lines 9-12, then
`BASE=$HOME/.cache/rs_cam_simperf/band/wlwin ~/.cache/rs_cam_simperf/bench.sh /home/ricky/.cache/rs_cam_simperf/mesh/run_0N`.

| Run | `uptime` before | Compare | `job.nc` | Wall | Max RSS (KiB) |
|---|---|---|---|---|---|
| run_01 | load 4.32, 3.34, 3.78 | `IDENTICAL` | byte-equal | 0:53.46 | 952,456 |
| run_02 | load 4.05, 3.47, 3.79 | `IDENTICAL` | byte-equal | 0:53.07 | 937,980 |
| lead_01 (base) | | | | 0:53.88 | 1,193,080 |
| lead_02 (base) | | | | 0:53.99 | 1,174,800 |

The saving is 240,624 KiB (run_01 vs lead_01) and 236,820 KiB (run_02 vs
lead_02), about 236 MiB or 20 %. The design expected 1.00 to 1.04 GB; the
measured peak (about 0.94 to 0.95 GB) is lower than that. The run book
(`job.runbook.html`) is equal to `lead_01` after the removal of the build
stamp. `summary.json` is byte-equal to the base. The `tp_*.json` files
differ from every base only in the `elapsed_us` timing fields. The compare
tool reported no preflight or memory line difference.

## 11. Differences from the design

- `wanaka_step5_mc_revalidation` (ignored, not run): the design says "each
  group"; the port reads the last checkpoint `build_mesh()` only. The lead
  runs wanaka; check this reader there.
- `drill_metrics_pr2`, `a_pocket_cuts_past_open_sides_opensides` and
  `a_step_chamfer_stops_short_of_a_wall_chamferclear` read the session
  display mesh; the design reader search did not name them. They now read
  `checkpoints.last().build_mesh()`.
- The internal snapshot field `SimPrefixSnapshot::model_mesh: Option<MeshKey>`
  keeps its name (it is private and keys the deviation model).
- Check 1 has an extra clause (a viewer run with no model builds no
  deviations) so that I2 has a red check.

## 12. Open points

- No test drives the `screenshot_simulation` PNG path; the proof is that the
  view mesh arrives (section 5).
- `a_rest_op_slower_than_fresh_is_told_r3` did not run by name in this stage.
- Stage 2 (`StockKeep`) is not in this stage. Batch runs keep every run-book
  stock.
- The `step` feature gates two changed tests; the brief's feature set does
  not turn it on. I ran them with `step` added.
