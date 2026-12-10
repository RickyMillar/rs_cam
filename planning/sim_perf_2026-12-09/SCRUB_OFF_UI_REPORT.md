# Sim perf: the scrub stock map leaves the UI thread (follow-up to item A)

Base: HEAD 1eb223928. Implementer stage report. No commit.

## What I built

The frame maps no stock. A scrub reset (a backward scrub or a group
crossing) sends the build of the start stock to the existing analysis lane.
The drain installs the answer. The forward stamp then continues from it.

### The request and the answer (`crates/rs_cam_viz/src/compute/`)

- `worker.rs:263` `ScrubStockRequest { generation, source }`.
- `worker.rs:273` `ScrubStockSource`, with three arms:
  - `Checkpoint { checkpoint: Arc<SimCheckpointMesh>, stock_bbox }`
  - `CarriedStart { start: Arc<TriDexelStock>, frame, stock_bbox }`
  - `Fresh { stock_bbox, cell_size }`
  Each arm holds an `Arc` or a box. The UI thread copies no grid.
- `worker.rs:299` `ScrubStockSource::build` calls the three functions that
  the frame called before, on the same inputs:
  - `SimCheckpointMesh::scrub_stock`
  - `stock_carry::map_stock_to_global`
  - `TriDexelStock::from_bounds`
- `worker.rs:320` `ScrubStockResult { generation, stock: Result<TriDexelStock, ComputeError> }`.
- `worker.rs:432` the new variant `AnalysisRequest::ScrubStock(Box<..>)`. It
  books no ledger estimate. The simulation estimate already counts the scrub
  working set (`rs_cam_core/src/budget/estimate.rs:196-205`, the scrub term).
- `worker.rs:1575` `submit_analysis`:
  - A scrub submit drops only a queued scrub, goes to the queue FRONT and
    cancels nothing.
  - A simulation or collision submit now keeps queued `PlanCarve` AND
    `ScrubStock` requests. A carve submit keeps queued `ScrubStock` requests.
    Without this, a dropped scrub leaves the playback in `Waiting` forever.
- `worker.rs:1922` the lane job builds the stock and always sends the answer.
  It reads no cancel flag. The next dequeue resets the flag.
- `worker.rs:1830, 1961` a panic of the build sends an `Err` with the
  generation, so the wait closes.
- Each `match` on `AnalysisRequest` names the new variant: the estimate, the
  `carve_upto` match and the label "Scrub stock". The label does not start
  with "Simulation", so `app.rs:609` `analysis_simulating` does not read a
  scrub as a simulation.
- `mod.rs:436` `ComputeMessage::ScrubStock(Box<ScrubStockResult>)`.
- `mod.rs:480` trait method `submit_scrub_stock`, with a default no-op body
  (the precedent is `submit_plan_carve`). `worker.rs:1431` overrides it.

### The one owner of the open request (`state/simulation.rs`)

- `:1237` `enum ScrubStock { Ready, Waiting(ScrubWait) }`, on
  `SimulationPlayback::scrub_stock`.
- `:1248` `ScrubWait { generation, start: ScrubStart, group, resume_move }`.
- `:1262` `enum ScrubStart { Carried, Checkpoint(usize), Fresh }`.
- `:1803` `release_live_stock` sets `Ready`. The adopt of a new result
  (`controller/events/compute.rs:1066`) and `release_for_new_run` go through
  it. `invalidate_simulation` sets `playback = Default` (`Ready`). A project
  open makes a new `SimulationState` (`Ready`).

### The generation counter (`controller.rs:253`)

`AppController::next_scrub_generation: u64`, monotonic, as
`next_job_request_id`. It lives on the controller, not on the playback. A
project open replaces the simulation state, and an answer from the old
project must not match a new request.

### The controller (`controller/events/compute.rs`)

- `:459` `request_scrub_stock` raises the generation, submits and sets
  `Waiting`.
- `:450` the drain arm calls `:484` `adopt_scrub_stock`. Only the open
  generation installs the stock: `live_stock`, `live_sim_move = resume_move`,
  `live_stock_group = Some(group)`. These are the values that
  `app/simulation.rs:268-296` gave at HEAD. Any other generation is dropped.
- An `Err` answer closes the wait and leaves no live stock. The next frame
  does not ask again in a loop: see "Differences".

### The frame (`app/simulation.rs`)

- `:568` `step_live_stock<B>(&mut AppController<B>) -> LiveStep` is the
  frame-free half of `update_live_sim`. It has the old early returns, the
  checkpoint choice and the carried rule. `:539` `LiveStep::{Idle, Waiting,
  Stepped(ActivePlaybackGroup)}`.
- A reset computes the source and the key. If a request with the same key
  and group is open, the function returns `Waiting`. Else it sends a new
  request (`:736`) and returns `Waiting`. While it waits, no forward stamp
  runs and no remesh runs. The viewport keeps the mesh that it shows.
- No reset, but a request is open (the operator scrubbed forward again in
  the same group): the request goes (`Ready`). The forward stamp runs on
  the stock in hand, as at HEAD. A late answer is then dropped.
- The "nothing changed" early return also sets `Ready`: the shown stock is
  the stock at the playhead.
- `:749` `forward_stamp` is the HEAD forward-stamp block, moved without a
  change of logic.
- `:862` `carried_group_start_stock` now returns the `ScrubStockSource`, not
  the stock.
- `:131` `update_live_sim` returns `true` while a request is open.
  `app.rs:1392` then calls `ctx.request_repaint()`. `app.rs:907`
  `needs_pump_tick` is true while a request is open: the answer can sit in
  the channel after the lane goes idle.

The fresh-stock arm (`TriDexelStock::from_bounds`) moved to the same request
(design point 4). The MCP reader `app/mcp/simulation.rs` is not changed.

## Differences from the design

1. The scrub request goes to the FRONT of the analysis queue and never
   cancels the running job. A scrub can still wait behind a running
   simulation, collision check or carve (open point 1).
2. The cancel flag: a lane cancel while a scrub build runs does nothing to
   the build. The next dequeue resets the flag, as for every job.
3. The `Err` path (a panic of the build) sets `live_stock = None` and
   `live_stock_group = None`. The next frame then asks again once. A build
   that panics each time asks once per frame. I kept this, because a panic in
   `scrub_stock` is a defect, and the lane logs each one with
   `tracing::error!`. The lead can decide a stronger rule.
4. The "nothing changed" early return and the "no reset" path close an open
   request. The design names only "the newest request wins". These two
   paths keep the HEAD route of the stamped cells (item A route difference).
5. A checkpoint index with no checkpoint (it cannot happen with a
   consistent result) keeps the HEAD behaviour: the stock stays, the group
   is claimed, the forward stamp runs.

## Tests (`crates/rs_cam_viz/src/app/simulation/scrub_tests.rs`, new)

The fixture is a Top group of two grooves and a second group of two grooves
in a 20 x 10 x 8 mm stock. The simulation runs on a real
`ThreadedComputeBackend` lane. The stock config goes through `apply` before
the results are installed.

- `a_backward_scrub_to_a_flipped_checkpoint_builds_the_frame_stock_off_the_ui_thread`
  (`FaceUp::Bottom`: the checkpoint is global, so the map resamples). The
  scrub goes to the end, then back to checkpoint 2 + 5 moves, through the
  real analysis lane. While the request is open, `live_sim_move` stays at
  the end and the stock stays. After the answer, the live stock equals
  `cp.core.scrub_stock(&stock_bbox)` plus a `simulate_toolpath_range` of
  entry 3 over moves 0..5. The test compares the stock box, the Z rays and
  the X and Y grids.
- `a_backward_scrub_to_a_lateral_checkpoint_builds_the_frame_stock_off_the_ui_thread`
  (`FaceUp::Front`, a local checkpoint: a clone). The test has the same
  steps. A non-vacuity assert checks that the fixture gives the frame kind
  it names.
- `two_scrubs_in_a_row_give_the_stock_of_the_second_target`. A held backend
  (`HeldScrubs`) keeps each request and sends only the answers that the test
  puts out. Scrub A (checkpoint 2), then scrub B (checkpoint 0). The answer
  of A arrives while B is open: the state stays `Waiting(B)` and no stock is
  installed. Then the answer of B arrives: the stock is checkpoint 0 plus 4
  stamped moves.
- `a_release_or_an_edit_drops_an_open_scrub_request`. The doors are
  `release_live_stock`, `release_for_new_run`, `invalidate_simulation` and a
  project open (`SimulationState::new()`). Each door sets `Ready`. The late
  answer then installs no stock and claims no group.
- `the_frame_maps_no_stock`, a source sentry. It scans `app/simulation.rs`
  up to the first `#[cfg(test)]`, with each `//` comment cut. It finds no
  `scrub_stock(` (but it lets `request_scrub_stock(` pass), no
  `map_stock_to_global(` and no `from_bounds(`. Anchor: the scanned code
  contains `fn update_live_sim` and `request_scrub_stock(`.

## Injections (each copy restored with `command cp -f` from my own copy outside the repository, `cmp` clean)

1. Accept an old generation (`if false && wait.generation != result.generation`
   in `adopt_scrub_stock`). The two-scrub test goes red:
   ```
   assertion `left == right` failed: the drain drops the answer of an old generation
     left: Ready
    right: Waiting(ScrubWait { generation: 2, start: Checkpoint(0), group: 0, resume_move: 23 })
   test result: FAILED. 5 passed; 1 failed; ...
   ```
2. A map call in the frame (`let _injected = cp.core.scrub_stock(&stock_bbox);`
   in `step_live_stock`). Run together with injection 3:
   ```
   assertion `left == right` failed: the frame calls `scrub_stock(`
     left: 1
    right: 0
   ```
3. The lane builds an unmapped checkpoint stock (`(*checkpoint.mesh_stock).clone()`
   in `ScrubStockSource::build`). The flipped test goes red with
   `the scrub stock: the Z rays differ`. The lateral test stays green, as it
   must: a lateral checkpoint stock is a clone at HEAD too.
   `test result: FAILED. 4 passed; 2 failed; ...`

Green after the restore:
`test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 721 filtered out` (`app::simulation::`).

## Moved pin

- `app/simulation.rs` test `the_scrub_resumes_a_bottom_setup_from_the_carried_top_stock`:
  old `carried_group_start_stock(&results, 1, &bbox).expect(..)` (a stock);
  new `.expect(..).build()`. The reason: the helper returns the build request
  now, because the frame maps no stock. The asserts do not change.

## Gates

- `test -p rs_cam_viz -q --lib -j 2 -- --test-threads 2`:
  `test result: ok. 725 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 62.64s`
- The nine named viz `--test` binaries (`component_contracts_up2`,
  `cycle_time_basis_g_timeest`, `cut_metric_cards_read_the_gate_g_cutcards`,
  `the_sim_row_offers_its_visibility_control_ur3`,
  `keyed_pin_panel_reads_the_real_strips_g_pinpanel`,
  `the_simulation_page_is_summary_first_dc6`,
  `the_gui_run_book_reads_the_view_checkpoints_runbook`,
  `a_collision_is_the_same_warning_on_every_surface_q6`, `overlays_registry`),
  `-j 2`, exit 0:
  ```
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.29s
  test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.62s
  test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
  test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
  test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.25s
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
  ```
- `test -p rs_cam_mcp -q -j 4`:
  `test result: ok. 40 passed; 0 failed; ...` and `test result: ok. 0 passed; ...`
- The full clippy, first run: exit 101, `this lint expectation is unfulfilled`
  at `app/simulation.rs:132` (`clippy::indexing_slicing` on `update_live_sim`).
  The index code moved to `step_live_stock`, which has its own expectation.
  I removed the attribute (one fix). Second run: exit 0, no warning
  (`Finished dev profile ... in 2m 20s`).
- `cargo fmt --all -- --check`: exit 0.
- The lib and the `--test` runs came before the removal of the attribute.
  The removal changes no code that runs.
- `rustfmt --edition 2024 --check`: clean on each changed file. I formatted
  only `app/simulation.rs` (with its child `scrub_tests.rs`) and
  `compute/worker.rs`. `git status` showed no other file changed.

## Breaks

- `ComputeBackend` gains `submit_scrub_stock` (defaulted). `ComputeMessage`
  gains `ScrubStock`: each exhaustive match must name it (four in
  `compute/worker/tests.rs`, one in the drain).
- `SimulationPlayback` gains the field `scrub_stock`: each struct literal
  must set it (the two literals are updated).
- `update_live_sim` returns `bool`. `carried_group_start_stock` returns
  `Option<ScrubStockSource>`.
- Behaviour: a backward scrub shows the old stock for the build time, then
  the new stock. At HEAD the frame stopped for that time.

## Open points

1. A scrub waits behind a running simulation, collision check or carve. It
   goes to the queue front, but the lane runs one job at a time.
2. The scrub build books no ledger estimate. HEAD booked none either. The
   simulation estimate counts the scrub working set (estimate.rs:196-205).
   For a moment, two grids exist: the shown live stock and the new one.
   The scrub term in the estimate names at most two grids, so this is
   inside the estimate. I measured nothing (the operator forbids it today).
3. The `Err` path asks again once per frame for a build that always panics
   (difference 3).
4. The screenshot check and the timing are not mine.

## Stage 2: a failed build holds its target (lead review)

This stage replaces difference 3 and open point 3. A build that fails each
time now asks once per target.

### What I built

- `state/simulation.rs:1248` new arm `ScrubStock::Failed(ScrubFailure)`.
  `:1253` `ScrubFailure { start, group }` holds the start stock and the
  group that `Waiting` held.
- `controller/events/compute.rs:505` `adopt_scrub_stock`, the `Err` answer
  of the open generation: it logs `tracing::error!` once and sets `Failed`.
  It keeps `live_stock`, `live_sim_move` and `live_stock_group`, so the view
  keeps the stock it shows. Stage 1 dropped the live stock here.
- `app/simulation.rs:735-749` `step_live_stock`, the reset, has one match on
  the field:
  - `Waiting` for the same start and group: `LiveStep::Waiting`, no new request.
  - `Failed` for the same start and group: `LiveStep::Idle`. There is no
    request, no forward stamp and no remesh. `update_live_sim` returns
    `false`, so no repaint loop occurs. `needs_pump_tick` reads only `Waiting`.
  - Any other state: a new request.
- The drop doors clear `Failed` as they clear `Waiting`:
  `release_live_stock` (the adopt of a new result, `release_for_new_run`),
  `invalidate_simulation` and a project open set `Ready`. The "nothing
  changed" early return and the "no reset" forward path also set `Ready`.

### Test

`app/simulation/scrub_tests.rs:485` `a_failed_scrub_build_asks_once_per_target`
(held backend, new helper `HeldScrubs::fail`). The steps:

1. Scrub back to checkpoint 2 + 3. The frame sends one request.
2. A failed answer arrives. The state is `Failed`.
3. Four frames run, the last at a playhead one move later in the same target.
   Each frame returns `Idle`. The request count stays at 2 (one claim and one
   scrub). `live_sim_move` stays at the end, and the live stock stays.
4. A scrub to checkpoint 0 + 4 asks again (count 3). Its answer gives the
   frame stock: checkpoint 0 plus 4 stamped moves.

### Injection

"Ask again on Failed": the `Failed` guard becomes `if false && ..` in
`step_live_stock`. Restored from my own copy, and `cmp` is clean.
```
thread 'app::simulation::scrub_tests::a_failed_scrub_build_asks_once_per_target' panicked at crates/rs_cam_viz/src/app/simulation/scrub_tests.rs:515:9:
a failed target opens no request
test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 721 filtered out
```
Green after the restore:
`test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 721 filtered out; finished in 0.70s`.

### Gates

- `test -p rs_cam_viz -q --lib -j 2 -- --test-threads 2`:
  `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 75.99s`
- The full clippy: exit 0. `cargo fmt --all -- --check`: exit 0.

### Breaks and open points

- `ScrubStock` gains the arm `Failed`. Each exhaustive match must name it.
- A failed target clears only when the start stock or the group changes, or
  through a drop door. A playhead move inside the same target does not ask
  again. This is the rule in the lead brief.

## Lead gates (2026-12-10)

- On stage 1: job identity `IDENTICAL` (two runs), nets as at HEAD, core
  `--lib` 2953 passed with the same 8 red, viz `--lib` 725, mcp, format and
  the full lint green. Stage 2 changes viz only; its gates are the agent's
  (viz `--lib` 726, lint, format).
- Not checked: the pause on screen, and a screenshot of a backward scrub.
