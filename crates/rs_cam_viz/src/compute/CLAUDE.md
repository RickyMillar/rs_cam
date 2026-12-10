# viz `compute/` — the worker lanes

The background workers that run generation, simulation, reach maps and core
`Job` rows off the UI thread. The entry point is `compute::worker`.

## Files

- `mod.rs` — the lane facade and the request and result types.
- `worker.rs` and `worker/` — the worker loop, the per-operation execute
  helpers and the test fixture builder.

## Invariants

- The worker calls the core door. It does not re-implement generation. A
  worker result must agree with `ProjectSession` for the same inputs.
- A toolpath result arrives with the revision it was computed for. The
  controller rejects a result whose revision no longer matches.
- Simulation and collision carry a SIMULATION-EPOCH stamp instead, taken at
  submit and read back from `ProjectSession::simulation_epoch` (W0c, W4).
  Neither falls back to a live read. An unstamped simulation reaches the core
  not at all and reads `EditedSince`; an unstamped collision reads
  "Not checked". A holder verdict is a safety claim, so it never guesses when
  it was measured.
- A generation-input change drops the affected result. It does not paint a
  stale label over a live one.
- A heavy job with an estimate waits in its queue while another heavy job
  runs and RSS + reserved + estimate > limit.
- A file goes where `ArtifactPolicy` says (cut trace off; tests: `temp_dir()`).
- P2: a plan carve (`AnalysisRequest::PlanCarve`, the lane `PlanStockCache`, cleared by `clear_plan_carve_cache` at plan end; R1: the S5 prefix snapshot stays between runs; a project open drops it, `drop_prefix_snapshot`) is never replaced: a later simulation or collision waits behind it (`a_later_analysis_submit_waits_behind_a_plan_carve_p2`).
- A scrub stock build (`AnalysisRequest::ScrubStock`) goes to the queue front, cancels nothing, and no other submit drops it; the drain drops an old generation.

## Sentries

- `cargo test -p rs_cam_viz -q --lib generate_all_plan_g_genplan`
- `cargo test -p rs_cam_viz -q --test generate_all_fixpoint_parity`
- `cargo test -p rs_cam_viz -q --test export_parity_core_vs_gui_p0`
- `cargo test -p rs_cam_viz compute::worker::tests::`

## Do not

- Do not run a heavy job on the UI thread or write into `target/`.
