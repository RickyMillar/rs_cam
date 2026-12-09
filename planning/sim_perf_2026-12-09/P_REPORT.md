# P2: a plan step carves the prior stock — the report (2026-12-10)

Base: HEAD `53f3a573a`. The change is in the tree and is not committed.
Design: `P_DESIGN.md` (2.4 to 2.7), with the four lead rulings of the
brief.

## Stage 1: core and CLI

### What was built

1. `compute/plan_carve.rs` (new, 614 lines).
   - `carve_prior_stock(request, upto, cache, cancel)` gives the stock
     before `upto` and its `SourceStock`. It makes no trace sample, no
     checkpoint, no mesh, no deviation, no playback stock and no feed
     modulation. It stores nothing in the session.
   - `PlanStockCache` holds the running stock of one walk: the group
     stock, the S0 carry, the resume point, and one key per step.
   - The key (`RequestKey`, `CarveStepKey`) destructures
     `SimulationRequest`, `SimGroupEntry` and `SimToolpathEntry` with no
     `..` (R7). Each `_` field has a reason comment. A carve key holds the
     id, `carve_digest`, a digest of the retract intents (`carve_digest`
     holds no intent), `hash_tool`, and a weak pointer to the drill
     operation.
   - A resume needs an equal request head, and the held steps must be a
     prefix of the new walk. Else the carve starts from the first group.
2. The session (`session/`).
   - `PlanSnapshot { stock, source }` and the slot
     `ProjectSession::plan_stocks: HashMap<ToolpathId, PlanSnapshot>`.
   - `Command::AdoptPlanStock(AdoptPlanStockArgs { upto, stock, source })`.
     The arm refuses a record that is not current
     (`SessionError::StalePlanStock { upto, miss }`, new). It inserts
     through `with_effects(None, ..)`. It does not touch `simulation`,
     `simulation_epoch` or `simulation_runs`. Registry row at the end of
     stage 1: `gui: Skip`, `mcp: Skip`, `cli: Reached`. Stage 2 sets
     `gui: Reached`.
   - `ProjectSession::carve_plan_stock(upto, opts, cancel, cache)` builds
     the request as `run_simulation_memoized` does (`simulation_groups`,
     `resolution_mm`, `build_sim_request` with no mesh), calls
     `carve_prior_stock`, and applies `AdoptPlanStock`. It returns
     `PlanCarveReport` (counts, stock, record), or `None` when the request
     holds no slot.
   - THE read rule: `current_prior_snapshot(id)` in `rest_stock.rs`. It
     tries the simulation snapshot, then the plan snapshot, each through
     `source_is_current`. `snapshot_is_current` and the generator
     (`session/compute.rs`, the prior-stock read) read through it.
     `refresh_source_pointers` also refreshes the plan records.
   - The plan slot clears in `release_simulation` (a new run) and in
     `drop_simulation` (every edit that drops the simulation).
3. The CLI (`rs_cam_cli/src/project.rs`).
   - `Step::Simulate` calls `carve_plan_stock` with one `PlanStockCache`
     per walk. The blocked and `skip_current` skips and the
     `over_budget` error map stay.
   - `PlanWalk` has the new fields `carves` and `carve_s`. `simulations`
     counts the closing run only. The `generation plan counts` line has
     `carves` and `carve_s`. A new info line gives the cache counts
     ("P2 plan carve cache over the generation plan").
   - The debug line `plan simulation finished` is renamed to
     `plan carve finished`. It also gives `entries_carved`,
     `entries_reused` and `slot`. `HANDOVER.md` 6.3 names the old line;
     a timing run now reads the new line.
   - The closing simulation does not change (constraint 7).
   - `variants.rs`: the record has `carves` and `seconds.carve`; the
     prefix has `carve`. `rough_score.rs`: `resolution_mm` is set when
     the walk simulated or carved.
4. Small changes in `simulate.rs` and `sim_prefix.rs` that let the carve
   call the simulation code. No logic changed:
   - `group_start_stock` takes `Option<&CarrySource>` and is
     `pub(crate)`;
   - the new `carve_drill_entry` (the drill arm of `carve_entry` calls
     it);
   - `group_obstacle_views`, `StockChangeSourceKey`, `hash_tool` and
     `hash_group_scalar` are `pub(crate)`.
5. `rs_cam_viz/src/app/mcp/commands.rs`: the new row is named in the two
   exhaustive `CommandId` matches beside `AdoptSimulation`. This is a
   compile fix, so it is in stage 1.
6. The folder files `compute/CLAUDE.md`, `session/CLAUDE.md` and
   `rs_cam_cli/CLAUDE.md` name the slot, the read rule, the command and
   the sentry (40 lines or fewer each).

### The carve and what it calls of `simulate.rs`

Per group, from the resume point to the group of the slot:

1. `group_start_stock(carry, request, group, local_bbox, lateral, ..)`:
   a fresh stock, the S0 carry, or a fresh lateral stock.
2. `apply_group_stock_changes(&mut stock, None, group, stock_bbox.min)`
   (S3). Ruling 2: item A is not in the tree, so the carve builds no
   playback twin. The global argument is `None`, because the local stock
   does not read the global one.
3. Each entry before the slot:
   - a drill entry: `carve_drill_entry(.., StockCutDirection::FromTop)`;
   - a milled entry: `simulate_toolpath_with_lut_metrics_rapid_checked`
     (the metric route of `carve_entry`, ruling 1) with the same LUT
     (`tool::body::cut_table`), radius, direction, id and sample step
     (`trace_sample_step_mm`) as the simulation, `checks: None`, no span
     paths, no transit moves, `capture_arc_engagement: true`, and the
     cancel flag. The carve drops the samples.
4. After a group that is not lateral: the new carry
   (`CarrySource { group_ordinal, stock, frame }`).

At the slot: `Arc::new(stock.clone())`, then `snapshot_sources` with a
one-key map gives the record.

`end_toolpath` row: the metric route calls `end_toolpath()` on each exit
of `metric_walk`. The carve takes that route, so it calls it too. R1 did
not fire, and R3 does not apply (ruling 1).

### The sentry

`crates/rs_cam_core/tests/a_plan_carve_is_the_simulated_prior_stock_p2.rs`.
It compares the stock by `rays()` / `rays_eq` on each grid, plus
`conservative_top` bits, `machined`, the frame fields and the materials,
and the record by `SourceStock: PartialEq` (ruling 3).

Request fixtures (each slot, a cold cache each time, against
`prior_stocks[upto]` of `run_simulation_memoized` with memo `None`):

| Fixture | What it holds |
|---|---|
| `top_zero_origin` | a pocket and a slope ramp, flat tool, origin at zero |
| `top_odd_origin` | the same at a non-zero origin |
| `ball_and_bull_slope_fine` | ball and bull nose on a slope, cell 0.25 |
| `arcs` | G2 and a descending G3 |
| `pair_whole_cells` | Top and Bottom groups, phantoms (2, id 90) and (1, id 91) |
| `pair_fractional_extent` | the same with a fractional stock extent |
| `stock_changes_s3` | stock changes applied before a group |
| `drill_top_and_bottom` | drill entries in both groups |
| `added_material` | an added stock change |
| `lateral_between_z_groups` | a lateral group between two Z groups, phantom (0, id 92) |
| `rapid_through_stock` | a rapid through uncut stock (a flush), an empty Bottom group with phantom (0, id 93) |

The metric-route carve equals the simulated prior stock by bits on every
fixture and every slot. No cell differs.

Tests in the file (12):

- `every_cold_carve_is_the_simulated_prior_stock`;
- `the_flush_fixture_strikes_the_stock` (non-vacuity: the rapid
  collides);
- `a_resumed_carve_is_the_cold_carve` (one cache; asserts hits > 0 and
  entries reused > 0);
- `a_changed_tool_misses`, `changed_moves_miss`, `a_changed_frame_misses`,
  `a_changed_stock_change_misses` (a warm cache, then a changed request:
  the carve must equal the simulation);
- `no_slot_carves_nothing`, `the_slot_list_names_each_prior_stock`;
- session: `the_plan_walk_with_the_carve_generates_what_the_simulation_walk_does`
  (the restres chain with 1, 2 and 3 rest pockets; each carve equals a
  full simulation of a clone; each result has the same `carve_digest` as
  the walk with full simulations);
- session: `a_carve_leaves_the_simulation_state_as_it_found_it`
  (constraint 3: with a stored simulation, the same mesh `Arc`, epoch and
  run; with no simulation, none stays, and the plan stock seeds the rest
  generation; an edit clears the plan stock);
- session: `a_stale_plan_stock_is_refused` (`StalePlanStock`, and nothing
  is stored).

### Injections (each RED once, then restored with `command cp -f`, `cmp` clean)

| Injection | Result |
|---|---|
| Leave out the S3 apply | RED: 3 failed (`a_changed_stock_change_misses`, `a_resumed_carve_is_the_cold_carve`, `every_cold_carve_is_the_simulated_prior_stock`); `test result: FAILED. 6 passed; 3 failed` |
| Leave out the S0 carry | RED: 4 failed; for example "pair_whole_cells: ... z grid: 1046 cells differ in their segments" |
| Drop the tool from the key | RED: `a_changed_tool_misses`, "z grid: 222 cells differ"; `test result: FAILED. 8 passed; 1 failed` |
| Skip the key compare | RED: 4 miss tests (moves 145 cells, tool 222, stock change 319, frame 2092) |

The outputs are in `~/.cache/rs_cam_simperf/p2/inj/`.

### Test results (stage 1)

Sentries:

```
a_plan_carve_is_the_simulated_prior_stock_p2   test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.44s
sim_prefix_memo_s5                             test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.80s
rest_stock_identity_g_restres                  test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
stock_carries_across_setups_s0                 test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
stock_changes_apply_to_the_stock_s3            test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
lateral_scrub_playback_stock_g_lateralscrub    test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
a_plan_resimulates_after_an_upstream_change_w1_5b test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
generation_plan_is_the_edge_walk_w0b           test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
fresh_generation_ignores_simulation_b19        test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s
feed_modulation_has_three_modes_p32            test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.57s
command_registry_completeness                  test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
retract_intent_move_type_census_w6 (test-support) test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.02s
```

Nets (`nets.sh ~/.cache/rs_cam_simperf/p2/nets`), each `exit=0`:

```
a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope  ok. 3 passed; 0 failed
a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope         ok. 0 passed; 0 failed; 2 ignored
a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan      ok. 5 passed; 0 failed
the_simulation_meets_the_swept_volume_g_simscan               ok. 0 passed; 0 failed; 9 ignored
swept_stamping_s1                                             ok. 9 passed; 0 failed; 1 ignored
band_stamping_determinism_s3                                  ok. 5 passed; 0 failed
sub_cell_stamping_fa                                          ok. 6 passed; 0 failed
dexel_stock_z_frame_f024                                      ok. 2 passed; 0 failed
playback_band_dispatch_s6                                     ok. 7 passed; 0 failed
sim_trace_sample_rate_g_simmem                                ok. 1 passed; 0 failed
stock_changes_apply_to_the_stock_s3                           ok. 17 passed; 0 failed
a_helix_inside_the_core_leaves_a_post_g_simcore               ok. 5 passed; 0 failed
a_split_descent_strikes_like_one_move_g_simcore               ok. 5 passed; 0 failed
rest_stock_identity_g_restres                                 ok. 7 passed; 0 failed
sim_prefix_memo_s5                                            ok. 21 passed; 0 failed
lib the_six_cell_loops                                        ok. 1 passed; 0 failed; 2973 filtered out
```

Core lib: `test result: FAILED. 2951 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 154.73s`.
The 8 reds are the 8 known reds, and no other:
the four `planner_sim_dexel_parity_*`,
`a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`,
`a_fresh_level_cuts_the_band_of_a_sweep_region_p43`,
`compute::simulate::tests::column_deviations_pointwise_against_flat_model`,
`feeds::envelope::tests::the_envelope_meets_its_time_budget`.

CLI (`--no-fail-fast`): 21 binaries, 127 passed, 0 failed (exit 0).
Main lines: `test result: ok. 88 passed; 0 failed; ...; finished in 6.68s`
(the bin), and each test binary `ok`.

MCP: `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.25s`
and `test result: ok. 0 passed; 0 failed; ...` (doc).

Viz registry scans (because of the new row):
`command_registry_surfaces` `ok. 3 passed`,
`command_surface_completeness` `ok. 17 passed`,
`mcp_core_arm_describes_every_row` `ok. 5 passed`.

`rustfmt --edition 2024 --check`: clean on every changed file. Full
clippy (`--workspace --all-targets` with the three features, `-D
warnings`): `Finished`, exit 0.

### Changed test expectations (stage 1)

| Test | Old | New | Why |
|---|---|---|---|
| `rs_cam_cli/tests/the_cli_reads_the_feed_modulation_switch_p31.rs` (`in_process`) | the twin walk simulated after each generation (2 runs); toolpath 1 warned "simulation run 2" | the twin walks the core plan, carves at each Simulate step, then runs the closing simulation; toolpath 1 warns "simulation run 1" | the CLI now runs one simulation. The feed numbers in the text did not change (3797 and 3891 mm/min, 41/72 and 23/32 moves). Only the run number moved, as P_DESIGN 2.4 says. |
| `rs_cam_cli/tests/the_summary_prints_the_emitted_feeds_p30_1.rs` | the twin walk as above; record of toolpath 1 `"simulation_run": 2` | the twin walks as the CLI; `"simulation_run": 1` | the same cause. Every other field of the record was equal (the feeds 866 to 1000 mm/min, 32 moves). |
| `a_plan_resimulates_after_an_upstream_change_w1_5b.rs` | 2 tests | a third test, `one_walk_with_the_plan_carve_generates_every_row_p2` (three setups, S0 carry; 2 carves, no stored simulation, the same `carve_digest` per row as the walk with full simulations) | P_DESIGN 2.6 item 9 asks for a carve arm. The old tests do not change. |

### Expected benchmark observables (stage 1, CLI)

The lead runs the benchmark (`compare_runs.py --allow-reports`). Expected:

- The G-code feed words: byte-equal (P_DESIGN 2.4). The two CLI tests
  above show the same on the S6 fixture: equal feeds, a new run number.
- The G-code header "(feeds: capped from simulation run N, ...)": each
  toolpath names run 1. Today toolpath k names run k. The cause: a carve
  does not store a simulation, so `simulation_runs` counts only the
  closing run.
- The time-weighted report numbers move (`average_engagement`, and,
  with no `machine.kinematics` block, the cutting, air and low-engagement
  seconds and `average_mrr_mm3_s`). The cause: the closing simulation now
  stamps the dressed paths of toolpaths 1 to 3, not the modulated paths.
  P_DESIGN 2.4 gives 0.1065 against 0.0991 for `average_engagement`
  (`HANDOVER.md` 7.6).
- `simulate_s` holds the closing run only. The new `carve_s` holds the
  plan steps. `simulations` drops to 1, and `carves` gives the plan
  steps. The timing line is now `plan carve finished`.
- Memory: a carve holds the running grid, the carry and one produced
  snapshot. It holds no trace, checkpoint or mesh. The peak RSS of the
  walk is that of the closing simulation, or lower.

## Stage 2: viz and MCP

Stage 2 is green.

### What was built

1. `rs_cam_viz/src/compute/`.
   - `PlanCarveRequest { core, upto }` and
     `PlanCarveResult { upto, result: Result<Option<PlanCarve>, ComputeError> }`.
   - `ComputeMessage::PlanCarve(Box<PlanCarveResult>)`.
   - `ComputeBackend::submit_plan_carve`, defaulted to a no-op as a silent
     backend's `submit_simulation` is.
   - The analysis lane has the arm `AnalysisRequest::PlanCarve`. It runs
     `carve_prior_stock` with a lane-held `PlanStockCache`, under the
     budget guard and `catch_unwind`, as the simulation arm does. The ledger
     books the simulation estimate of the same request (more than the carve
     holds, never less). A panic answers the plan step with a failure.
   - `clear_sim_prefix_cache` also clears the plan cache. `finish_plan`
     calls it.
   - Queue rule (new): a plan carve is never replaced. A simulation or a
     collision check submitted while a carve is queued or runs keeps the
     carve and waits behind it (`carve_running` flag). Without this rule,
     an operator's Run Simulation during a plan dropped or cancelled the
     carve, and the plan step waited for ever. A new carve replaces the
     queue, as a simulation does.
2. `controller/events/simulation.rs`.
   - `core_simulation_request(groups, stock_bbox)`: the ONE viz builder of
     the core request, factored out of `submit_simulation_for_groups`.
   - `submit_plan_carve(setup_idx, upto)`: the prefix filters (every
     enabled operation in setups `0..=setup_idx`), then the core request.
     It does not call `release_for_new_run`, does not raise
     `pending_upload` and stamps no epoch. The memory preflight is the
     simulation preflight of the same request; a refusal closes the step at
     once.
   - `run_simulation_prefix` is deleted: it had no caller (no legacy). Its
     filter rule is now in the doc of `submit_plan_carve`.
3. `controller/events/compute.rs`.
   - `PlanStep::SimulatePrefix` calls `submit_plan_carve` and counts
     `plan.carves`.
   - The drain arm `adopt_plan_carve_result` closes the step only when
     the cursor is the `SimulatePrefix` of the same `upto`. It applies
     `Command::AdoptPlanStock` through `AppController::apply` (F096).
     Stored: `Done`. No slot: `Skipped("there was nothing to carve")`. A
     refused store: `Failed` with the error text, and the plan goes on.
     Cancelled: the plan stops. Over the budget or failed:
     `plan_carve_failed` (a Warning toast, the plan stops, the step records
     the cause).
   - `plan_simulation_landed` closes only `SimulateAll`
     (`GenerationPlan::on_closing_simulation`). Before, it closed any
     simulation step in flight, so an operator's simulation would close a
     carve step.
4. `controller/generate_all.rs`, `mcp_bridge.rs`: `carves` on the plan and
   the summary. The MCP `generate_all` reply has `"carves"`, and
   `"simulations"` counts the closing run only. The GUI headline reads
   "(E enabled; S steps, N simulations, C carves)"; the carve part shows
   only when a step carved. No panel text is new. The plan progress line
   of a carve step still reads "simulating <setup>" (the `Activity` enum
   did not change).
5. The registry row: `gui: Reached` (the drain applies it),
   `mcp: Skip("the MCP generate_all tool runs the GUI plan, and the GUI
   drain applies the row; no wire tool names it")`, `cli: Reached`.
6. Folder files: `rs_cam_viz/src/compute/CLAUDE.md` and
   `rs_cam_viz/src/controller/CLAUDE.md` (40 lines each).

### New viz tests and injections

| Test | Injection | Result |
|---|---|---|
| `controller::tests::generate_all_plan_g_genplan::only_its_own_carve_closes_a_prefix_step_p2`: while the step carves, the epoch, the run counter and the view epoch stamp do not move; a simulation landing and a carve answer for another `upto` do not close it; its own answer stores the plan stock and the rest op generates | `plan_simulation_landed` closes any simulation step again (`on_simulation`) | RED: "a simulation must not close a carve"; restored, `cmp` clean |
| `compute::worker::tests::a_later_analysis_submit_waits_behind_a_plan_carve_p2`: a collision submit during a real carve on the threaded lane does not cancel it; the carve answers `Ok(Some)`, then the collision runs | the queue rule off (`waits_behind_carve = false`) | RED: "a collision submit must not cancel a running plan carve"; restored, `cmp` clean |

The real carve runs in the GUI plan of
`rest_cascade_parity_g_restres.rs` (the `InlineBackend` now overrides
`submit_plan_carve` with `carve_prior_stock`). That test compares the
`source_stock` record of the rest pocket with the one `expected.json`
that the CLI half also reads. It passes, so the GUI carve and the CLI
carve give the same record.

### Test results (stage 2)

- Viz lib, first run (`timeout 600 ... --lib -j 2 -- --test-threads 2`):
  exit 124. 719 of 720 tests passed; the run did not end because
  `compute::worker::tests::with_no_settings_the_budget_is_half_of_the_system_memory`
  did not end (one of the memory-budget tests that the brief names as
  unstable).
- Viz lib, the same command with `--skip` of that test:
  `test result: ok. 717 passed; 0 failed; 2 ignored; 0 measured; 1 filtered out; finished in 60.33s`.
- That test alone (`--test-threads 1`):
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 719 filtered out; finished in 0.00s`.
- Viz integration tests:
  `awaiting_prior_stock_has_one_shape_d4` `ok. 3 passed`,
  `command_registry_surfaces` `ok. 3 passed`,
  `command_surface_completeness` `ok. 17 passed`,
  `mcp_core_arm_describes_every_row` `ok. 5 passed`,
  `generate_all_fixpoint_parity` `ok. 5 passed`,
  `generate_all_skips_disabled_g_genalldisabled` `ok. 2 passed`,
  `folder_maps_name_real_files_f140` (viz) `ok. 4 passed`.
- Core after stage 2: `command_registry_completeness` `ok. 10 passed`,
  `a_plan_carve_is_the_simulated_prior_stock_p2` `ok. 12 passed`.
- Full clippy (`--workspace --all-targets` with the three features,
  `-D warnings`): `Finished`, exit 0. `rustfmt --check`: clean on every
  changed file.

### Changed test expectations (stage 2)

| Test | Old | New | Why |
|---|---|---|---|
| `controller/tests/generate_all_plan_g_genplan.rs` (`generate_all_walks_one_plan_over_the_rest_chain`) | `simulations == 3`; phantoms of `sim_requests` `[rest_a, rest_b, None]` | `carves == 2`, `simulations == 1`; phantoms of `carve_requests` `[rest_a, rest_b]`, of `sim_requests` `[None]`; the cell loop covers carves and simulations, with a non-vacuity count | a prefix step carves |
| the same file, the resolution-confirm test | the cell loop read simulations only | it reads carves and simulations, and asserts that the plan carved | the prefix cells moved to the carve log |
| `controller/tests/generate_all.rs` (`generate_all_drives_a_three_deep_rest_chain_in_one_call`) | reply `simulations == 4`, backend 4 | reply `simulations == 1`, `carves == 3`; backend 1 and 3 | a prefix step carves |
| the same file, `generate_all_reads_the_stored_resolution_when_none_arrives` | the cell loop read simulations | carves and simulations, with a non-vacuity check | as above |
| the same file, `fixpoint_false_keeps_the_old_single_pass_behaviour` | `simulations == 0` | also `carves == 0` | the new field |
| `controller/tests/mod.rs` (`RestChainBackend`) | a fake simulation per prefix step | a fake carve: a placeholder stock with the record `snapshot_sources` writes from the request, only for a slot of the request; a log of carves, requests and cells | the mock models the stock rule, as its fake simulation does. A real carve in this mock failed `prior_stock_blocker_crosses_setups_d11`: the fixture's stock change names an open mesh, and a real carve (or a real simulation) refuses it. The fake simulation never applied stock changes. |
| `controller/tests/rest_cascade_parity_g_restres.rs` (`InlineBackend`) | no carve | the real `carve_prior_stock` with a held cache | the GUI half of the parity now goes through the carve |
| `compute/worker/tests.rs` | three exhaustive `ComputeMessage` matches | they name `PlanCarve` | the new variant |
| `tests/awaiting_prior_stock_has_one_shape_d4.rs` | the summary literal | adds `carves: 0` | the new field |

### Expected observables (GUI and MCP)

- The GUI plan and MCP `generate_all` run one simulation (the closing
  one) and one carve per prefix step. The reply says so (`simulations`,
  `carves`).
- The view simulation stays on screen while a step carves. Before, each
  prefix simulation released the view.
- The feed run number of each toolpath after a GUI plan is the run of the
  closing simulation, as on the CLI.

## Open points

1. `P_DESIGN.md` 2.4 says that P2 ends as `P2.patch`. The brief says to
   leave the change in the tree. I followed the brief: the change is in
   the tree, and no patch file exists.
2. The benchmark is not run (the lead runs it). The expected observables
   are in the stage 1 part. The feed words must stay byte-equal (R5).
3. The CLI closing simulation still passes `SimMemo { store: true }`
   (P_DESIGN 3). Nothing reads that snapshot now. A change to
   `store: false` is a separate small item.
4. The viz S5 memo: no viz caller now asks for `memoize_prefix: true`
   (the prefix simulations are gone; `run_simulation_all` takes `false`).
   The store path and the field stay; a later clean-up can remove them.
5. The plan progress line of a carve step says "simulating". A label
   change ("carving") needs a new `Activity` arm and touches the button
   text; I did not make it.
6. The carve preflight is the simulation preflight (P_DESIGN 2.7 item 2).
   A carve estimate (three grids) is not written.
7. Pre-existing red, not mine: the core
   `folder_maps_name_real_files_f140::every_rs_file_is_on_a_map_f140`
   names `dexel_stock/swept_surface_skip_tests.rs`, which commits
   `7f4ac7572` and `bfb6cbba8` added with no folder-map line.
8. The viz memory-budget test
   `with_no_settings_the_budget_is_half_of_the_system_memory` did not end
   in the full lib run and passed alone in 0.00 s (the known unstable
   set).
9. `HANDOVER.md` 6.3 names the debug line `plan simulation finished`. The
   CLI line is now `plan carve finished`.

## Lead measurement and ruling (2026-12-10)

Benchmark job (6.2), two runs, against `base_e2089b491`:

| | P1 tree (W2.2) | with P2 |
|---|---|---|
| Wall | 1:18 to 1:22 | 1:12.8, 1:12.7 |
| `simulate_s` | 29.4 to 30.9 (4 simulations) | 14.9 (1 simulation) + `carve_s` 5.7 (3 carves) |
| Peak RSS | 1.34 GB | 1.30 GB |

- G-code: 3 lines differ of 163 114. Each is the header comment
  `(feeds: capped from simulation run N, no feed raised)`; N becomes 1.
  No motion line and no feed word differs.
- `summary.json`: 16 values move. 6 are `simulation_run` numbers. 4 are
  `limit_rows[..]/detail` texts and 2 are `emitted_feeds_warning` texts.
  4 are time-weighted numbers: `average_engagement` 0.10652 to 0.09907,
  `air_cut_pct_of_cutting_time` and `air_cut_pct_of_total_runtime` in the
  12th digit, `verdict/pct_of_total_runtime`. The list is in
  `~/.cache/rs_cam_simperf/p2/summary_moves.txt`.
- The cut trace (`simulation.json`) differs: the closing simulation stamps
  the dressed feeds of toolpaths 1 to 3, so the segment times differ.
- The two P2 runs give equal G-code bytes.

Ruling OR5 is "no", and report numbers move. So P2 is not committed. The
change is `P2.patch` in this folder (made against `53f3a573a`; apply with
`git apply planning/sim_perf_2026-12-09/P2.patch`). The lead did not run
the lead gates on P2; the implementer's runs above are the evidence.
The operator decides: accept the moved numbers (then apply and commit), or
keep the tree as it is.

## Commit (2026-12-10)

The operator ruled on 2026-12-10: commit P2 and accept the moved report
numbers. The lead applied `P2.patch` on top of item A. One hunk needed a
manual change (`group_start_stock` call), and the carve now calls the
two-argument `apply_group_stock_changes` of item A.

- Lead gates: the nets of 6.1 and FM1 green; G-OPGOLDEN equal to the log of
  HEAD; `rs_cam_core --lib` the same 8 red; `rs_cam_viz --lib` 718 passed;
  `rs_cam_mcp`, `rs_cam_cli`, format and the full lint green; the P2 sentry
  12 passed.
- Benchmark job with A and P2: wall 1:08.7 and 1:08.5; `simulate_s` 10.8;
  `carve_s` 5.8; peak RSS 1.21 GB. The output is identical to the P2 runs
  before item A (G-code, cut trace, reports).
- New baseline for later items: `~/.cache/rs_cam_simperf/p2b/run_01`.
