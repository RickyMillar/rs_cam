# R1-lite report: resume at the first changed entry (edits 1 to 4)

Date: 2026-12-10. Base: HEAD 31a7ffa3d. Design: `R1_R2_DESIGN.md`, R1.3 to R1.7.
No commit. No timing and no memory-peak measurement (operator, 2026-12-10):
step 5 is not part of this stage.

## What each step changed

### Step 1: `EntryMark`, pushed in the entry loop

- `crates/rs_cam_core/src/compute/sim_prefix.rs`
  - `PrefixState::marks: Vec<EntryMark>` (the last field).
  - `struct EntryMark` and `EntryMark::of(run, id, group_drill_ops)`: the
    length of each per-entry field, `total_moves`, `boundary_index`, the
    entry id and the drill-op count of the group.
  - `estimated_bytes_with` counts `marks.len() x size_of::<EntryMark>()`.
- `crates/rs_cam_core/src/compute/simulate.rs`
  - `cold_prefix_state`: `marks: Vec::new()`.
  - The group start (the arm that does not restore) clears `run.marks`.
  - The entry loop pushes `EntryMark::of(&run, entry.id, group_drill_ops.len())`
    before `record_pre_carve`.
  - The tail destructure names `marks: _`. The snapshot is `..run.clone()`,
    so it copies the marks.

### Step 2: the longest-prefix `take_match` and the truncation

- `sim_prefix.rs`
  - `GroupKey::sources_match` (the old inline check, now shared).
  - `GroupKey::matched_prefix(group) -> Result<(usize, Option<GroupMiss>), GroupMiss>`:
    the scalar, the count (`request >= key`) and the sources must match;
    then the count of leading entries that match, and the first entry miss.
  - `PrefixState::truncated_to_entry(self, entry, request, resume_group)`:
    a destructure of `PrefixState` with NO `..`. Each per-entry vector is
    truncated to `marks[entry]`; `total_moves` and `boundary_index` come
    from the mark; `group_stock` is a clone of `prior_stocks[marks[entry].id]`,
    read before the filter; `prior_stocks` is filtered by
    `simulate::replayed_prior_stocks(.., resume_group, entry)`;
    `group_drill_ops` and `marks` are truncated. The per-group fields
    (`composite_mesh`, `column_deviations`, `carry`, `group_starts`,
    `composite_from_z`, `stock_change_volumes`) do not change.
  - `take_match`: the groups before `resume_group` use `is_prefix_of`
    (exact). The last key group uses `matched_prefix`. A match of zero
    entries in total is a miss with the reason "first entry differs". When
    the match is shorter than the snapshot, the state is truncated. A
    missing mark or prior stock is a miss with the reason "no mark for the
    resume entry". `entries_reused` = the entries of the exact groups + the
    matched entries.
- `simulate.rs`: `replayed_prior_stocks` is `pub(crate)` (it was private).

### Step 3: the `prefix_snapshot` term

- `crates/rs_cam_core/src/budget/estimate.rs`
  - `SimulationLoad::prefix_snapshot: bool`, `SimulationLoad::with_prefix_snapshot`.
  - `SimulationEstimate::prefix_snapshot: u64` = the trace bytes + one grid
    (`dexel_cells x dexel_cell_bytes()`) when the flag is set, else 0. It is
    in `at_rest` (so in `total`). `fixed_bytes` counts the trace twice when
    the flag is set, so `bytes_per_cell` grows by one `dexel_cell_bytes()`.
  - `SimulationNeed::with_prefix_snapshot`.
  - The module doc no longer says that the snapshot is not counted.
  - Lib test `budget::estimate::wave3_tests::the_snapshot_is_booked_r1`.
- The callers that store set the flag:
  - `session/compute/simulation.rs` (session door): `memo.store`.
  - `session/compute/simulation_preflight.rs`, `plan_simulation_need`:
    `true` (the closing simulation of a plan stores on the GUI and the CLI).
  - viz `controller/events/simulation.rs`, `submit_simulation_for_groups`:
    `memoize_prefix`.
  - viz `compute/worker.rs`, `submit_simulation` (the ledger):
    `request.memoize_prefix`.
  - `SimulationNeed::of_request` stays `false`. The plan carve, the policy
    cap and `simulation_need` do not store.

### Step 4: the GUI stores between runs

- viz `controller/events/simulation.rs`: `run_simulation_all(bool)` is
  deleted. `run_simulation_with_all()` passes `memoize_prefix: true`.
- viz `controller/events/compute.rs`: the plan `SimulateAll` step calls
  `run_simulation_with_all()`. `finish_plan` calls `clear_plan_carve_cache`.
- viz `compute/mod.rs`: the trait method `clear_sim_prefix_cache` is
  renamed `clear_plan_carve_cache`. It clears only the plan carve cache.
- viz `compute/worker.rs`: the impl clears only `plan_carve_cache`. The
  field `ComputeBackend::sim_prefix_cache` is deleted (no reader is left);
  the lane owns the only `Arc` (`AnalysisCaches::sim_prefix`). The docs of
  `memoize_prefix` and of the caches are new.

## Differences from the design

- R1.3 says `finish_plan` "clears only the plan cache, or neither". It clears
  only the plan cache. With no caller left, the S5 clear door is deleted, not
  kept (no legacy door). The trait method keeps one job under a new name.
- The design names the entry-key test only. The count check of the last
  group stays (`request >= stored`): a request with fewer entries in the
  last group is still a miss (`a_shorter_request_misses_cleanly` holds).
- A targeted simulation (`memoize_prefix: false`) still takes and frees a
  held snapshot. The design does not name it; nothing changed there.

## Injections (each on `a_resume_at_the_first_changed_entry_is_the_cold_run_r1`)

Each was applied alone by a script, then the file was set back from my own
copy of my edit (outside the repo; `cmp` confirmed it).

1. `cut_samples` truncated to `marks[j + 1]`: RED.
   `an_edit_of_entry_2_resumes_at_entry_2`: "a resume at entry 2 must be the
   cold run" (left 3659494389378025251, right 15289715710748029665).
2. `group_stock` from the prior stock of entry `j - 1`: RED.
   `an_edit_in_the_last_group_resumes_inside_it` (fingerprint) and
   `an_edit_of_entry_2_resumes_at_entry_2`: "a resume at entry 2 must be the
   cold run".
3. `rapid_collisions` and `rapid_collision_move_indices` not truncated: RED.
   The same two tests, the same fingerprint asserts. The sentry first asserts
   that round 1 has a rapid collision at or after entry 2 (non-vacuity).
4. No exact-group test (an edit in an earlier group resumes): RED.
   `an_edit_in_an_earlier_group_replays_from_the_start`: "an earlier group
   must miss" (left 1, right 0).

Before step 2 the sentry was red on the two resume tests ("the edit must
resume, not miss", left 0, right 1), and green on the two miss tests.

## Memory account (obligation 4)

- The snapshot SHARES with the result: each `checkpoints` `Arc`
  (`SimCheckpointMesh`, with its `mesh_stock` grid) and each `prior_stocks`
  `Arc`.
- The snapshot OWNS: the `cut_samples` copy, the `group_stock` clone (one
  grid), the `composite_mesh` copy, `column_deviations`, the small vectors
  (boundaries, drill samples and summaries, collisions, descents,
  overreaches, contacts), `group_drill_ops` (`Arc`s) and the marks. The new
  term books the trace copy and the one grid.
- `release_simulation` (session) drops the result only; it does not touch
  the memo. The memo `Arc`s keep the old checkpoints and prior stocks alive
  until `take_match`. `take_match` runs at the start of the next run, before
  any carve, and the truncation drops every checkpoint and prior stock at and
  after the resume entry at once. The checkpoints before the resume entry go
  into the new result (`Arc::ptr_eq`, asserted by the sentry).
- `SimPrefixCache::admits` and `store` count the shared `Arc`s at pointer
  cost. That holds while the result lives. Open point 1 states the case
  where it does not.

## Moved pins and texts

- `crates/rs_cam_core/tests/sim_prefix_memo_s5.rs`:
  `a_regenerated_prefix_toolpath_misses_and_the_result_still_matches` is
  now `a_regenerated_prefix_toolpath_resumes_at_it_and_the_result_still_matches`.
  Old: `hits == 0` ("a changed toolpath inside the prefix must miss").
  New: `hits == 1` and `entries_reused == 1`. Why: R1 resumes at the changed
  entry 1, after the unchanged entry 0. The fingerprint assert is unchanged.
  This file is not in my list; the edit is mechanical.
- `prefix_snapshot: false` in the `SimulationLoad` literals of
  `tests/memory_budget_core_b1_b2_b3.rs` (4), `tests/a_display_stride_degrades_before_a_refusal_d.rs`
  (1), `tests/a_simulation_grid_takes_the_cell_it_asks_for_a16m.rs` (1). Not
  in my list; the new field forces it. No asserted number moved.
- viz `controller/tests/rest_cascade_parity_g_restres.rs`: the test backend
  overrides `clear_plan_carve_cache` (the renamed method). Not in my list.
- viz `controller/tests/mcp_cancel.rs`: a doc comment named the deleted
  `run_simulation_all`; it now names `run_simulation_with_all`. Not in my list.
- viz `compute/worker/tests.rs`, `a_larger_display_stride_runs_what_stride_one_refuses_d`:
  the test builds the plan need by hand. Old: `SimulationLoad::default()`.
  New: `SimulationLoad::default().with_prefix_snapshot(true)`. Why:
  `plan_simulation_need` books the snapshot now (R1), so the expected refusal
  text grows by one grid and one trace (9.02 MiB to 9.67 MiB in the test).
  Not in my list; a mirror of the new term.
- `session/compute/simulation.rs`: the session door books the snapshot. Not
  in my list; one call.

## Folder files

- `crates/rs_cam_core/src/compute/CLAUDE.md`: an R1 invariant line and the
  new sentry. To stay at 4,000 characters or fewer, two sentries
  (`every_op_declares_its_cuts_p29_3`, `layered_framework_owns_the_ladder_w3`)
  left the short list; the history file lists both already. 3,994 bytes.
- `planning/folder_notes/rs_cam_core__compute.md`: an R1-lite section.
- `crates/rs_cam_core/src/budget/CLAUDE.md`: the `prefix_snapshot` term.
- `crates/rs_cam_viz/src/compute/CLAUDE.md`: the clear door name and the R1
  rule.

## Breaks

- viz trait `ComputeBackend::clear_sim_prefix_cache` is gone;
  `clear_plan_carve_cache` replaces it and does not clear the S5 memo.
- viz `AppController::run_simulation_all(bool)` is gone.
- core `SimulationLoad` and `SimulationEstimate` each have a new public
  field: a struct literal without `..` must name it.
- The GUI holds an S5 snapshot between runs (it held none outside a plan).

## Gates

Each command ran through `CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh .. -j 4`.

- `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`: `test result: ok. 4 passed; 0 failed`
- `--test sim_prefix_memo_s5`: `test result: ok. 21 passed; 0 failed`
- `--test a_rerun_releases_the_old_simulation_g_simmem`: `test result: ok. 1 passed; 0 failed`
- `--test memory_budget_core_b1_b2_b3`: `test result: ok. 13 passed; 0 failed`
- `--test one_memory_preflight_for_every_surface_c`: `test result: ok. 5 passed; 0 failed`
- `--test a_plan_carve_is_the_simulated_prior_stock_p2`: `test result: ok. 12 passed; 0 failed`
- `--test folder_maps_name_real_files_f140`: `test result: ok. 4 passed; 0 failed`
- `--test a_display_stride_degrades_before_a_refusal_d`: `test result: ok. 3 passed; 0 failed`
- `--test a_simulation_grid_takes_the_cell_it_asks_for_a16m`: `test result: ok. 6 passed; 0 failed; 1 ignored`
- `--lib -- budget:: compute::`: `test result: FAILED. 382 passed; 1 failed; 2 ignored`. The one
  failure is `compute::simulate::tests::column_deviations_pointwise_against_flat_model`, a known red at HEAD.
- viz `--lib -j 2 -- --test-threads 2` (timeout 600): `test result: ok. 719 passed; 0 failed; 2 ignored`.
  The first run stopped at the 600 s timeout (compile included) with one failure,
  `compute::worker::tests::a_larger_display_stride_runs_what_stride_one_refuses_d`
  ("the refusal of today": 9.67 MiB against 9.02 MiB). The fix is below (moved pins). The second run is the line above.
- `rs_cam_mcp -q`: `test result: ok. 40 passed; 0 failed`
- clippy (full command): rc 0, no warning from the workspace. The first run found an unfulfilled
  `clippy::unwrap_used` expectation in the new sentry; I removed it.
- `cargo fmt --all -- --check`: rc 0. I formatted only my own files; `git status` showed no cascade.

## Open points

1. After the view and the session drop a simulation (an edit clears the
   viewport simulation), the memo can be the only owner of the old
   checkpoint grids and prior stocks until the next simulation. Then it
   holds up to E + G grids that `admits` counted at pointer cost. The next
   `take_match` frees the ones at and after the resume entry. A fix (drop the
   memo when the last result goes, or count the grids that only the memo
   holds) is a design decision.
2. Project open and new project do not clear the S5 memo (`controller/io.rs`
   is not mine). A new project misses on its keys (the toolpath `Arc`s), so
   the result stays correct; the memory stays until the next simulation.
3. The brief names `sim_peak_memory_g_simmem` as a viz gate. No test of that
   name exists in the tree (`rg` over `crates/`). The viz `--lib` run covers
   the G-SIMMEM tests that exist.
4. `SimulationNeed::of_request` and `ProjectSession::simulation_need` stay
   without the snapshot. The GUI builder adds it with `memoize_prefix`, so a
   GUI need and the session need differ by the snapshot term when the GUI
   stores. The viz worker parity test compares `of_request` on both sides and
   stays green.
5. A resume at entry 0 of the last group (exact groups before it) restores
   the group stock from the prior stock of entry 0, which holds the stock
   changes of the group. The two-group sentry covers a resume at entry 1 of
   group 1, not at entry 0.

## Stage 2

The lead decisions on open points 1, 2, 4 and 5.

### What changed

- `budget/estimate.rs`: the new `held_grid_bytes(&DexelGrid)` and
  `held_stock_bytes(&TriDexelStock)` own the grid byte count, which is
  `cell_count × dexel_cell_bytes() + overflow_bytes()` summed over the z, x
  and y grids. The `prefix_snapshot` doc states the full-cost rule.
- `compute/sim_prefix.rs` (open point 1): the estimate is now
  `SnapshotBytes { owned, shared }`.
  - `owned` is the samples, the drills, the composite mesh, the
    `group_stock` grid, the pointer slots, the marks and the column
    deviations.
  - `shared` sums each distinct grid behind an `Arc` once: the checkpoint
    `mesh_stock`, the `prior_stocks` values and `carry.stock`. A
    `HashSet` of `Arc::as_ptr` removes the duplicates.
  - `admits` and `store` compare `total()` with `max_bytes`. A refusal
    logs the reason, `owned_bytes`, `shared_bytes` and `max_bytes`. The memo
    stays when the result goes.
- `rs_cam_viz/src/compute/mod.rs` and `worker.rs` (open point 2): the
  `ComputeBackend` trait has the new method `drop_prefix_snapshot` (a
  no-op default). `ThreadedComputeBackend` holds the field
  `sim_prefix_cache` again and clears the cache in that method.
- `rs_cam_viz/src/controller/io.rs`: `open_job_from_path` calls
  `self.compute.drop_prefix_snapshot()` after `replace_session`. `rg` finds
  no "new project" door in the GUI. Every open path (GUI, input, app, MCP
  `load_project`) goes through `open_job_from_path`, so this is the one
  door.
- `budget/CLAUDE.md` (open point 4): one invariant line. The file now has
  3,237 characters. `rs_cam_viz/src/compute/CLAUDE.md`: the R1 line names
  `drop_prefix_snapshot`.

### New sentries

- `tests/a_resume_at_the_first_changed_entry_is_the_cold_run_r1.rs`:
  - `the_size_ceiling_counts_the_shared_grids_r1`: `held_bytes` is at
    least the sum of the 4 distinct checkpoint grids plus the samples. A cap
    of that sum minus 1 refuses the store (`size_refusals == 1`, and the next
    run hits 0). A cap of 2 × held keeps it.
  - `an_edit_of_entry_0_of_the_last_group_applies_its_stock_change_once`
    (open point 5): layout [[0,1],[2,3]], an `OutlineFill` Add on group 1,
    and an edit of entry 2. The run gets 1 hit and 2 reused entries, and
    carves Pass2 and Pass3. It has one volume record, equal to the cold
    run, and the fingerprint is equal to the cold run.
- `rs_cam_viz/src/compute/worker/tests.rs`:
  `a_project_open_drops_the_prefix_snapshot_r1`. A threaded simulation
  stores a snapshot. A save keeps it, and `open_job_from_path` drops it.

### The first red of the open-point-5 case (a fixture defect)

The first run gave `hits == 0` ("the edit must resume, not miss"). The
cause is in the test: each request built a new outline `Arc`.
`StockChangeSourceKey` is an identity key (`Weak`; `sim_prefix.rs`
"a model refresh swaps it and the key misses"). The session holds one
source `Arc` between runs. The fixture now builds the change once and
clones it, so the clone shares the `Arc`. I made no product change. After
this one fix the case is green.

### Injections

- (a) Pointer cost (`shared` = count × `size_of::<usize>()`):
  - sentry red: "the held count 392049 must cover the shared grids 270788
    and the samples 306720"
  - lib red: "a checkpoint grid counts at full cost, left: 8, right: 2121"
- (b) No dedup (the `seen.insert` filter always passes): lib red, "two
  `Arc`s of one allocation count once, left: 4242, right: 2121".
- I restored my copy each time with `command cp -f`. A `cmp` confirms it.

### Moved pins

- `compute/sim_prefix.rs` lib test
  `snapshot_bytes_estimate_ignores_arc_shared_checkpoints` is replaced by
  `the_snapshot_counts_each_kept_grid_once_r1`. Old: the shared checkpoint
  counts at pointer cost (< 64 bytes). New: each kept grid counts once at
  full cost. Two `Arc`s of one allocation count once, and a distinct `Arc`
  counts again. Why: lead decision 1.
- `tests/sim_prefix_memo_s5.rs`
  `the_snapshot_shares_checkpoints_rather_than_copying_them`.
  - Old: `held < owned + checkpoint_bytes`.
  - New: `held >= owned + checkpoint_bytes` and
    `held < owned + 2 * checkpoint_bytes`.
  - Why: lead decision 1. The old pin was the pointer-cost claim (measured:
    held 559893, owned 288705, checkpoints 203091).
  - The extra grid between the bounds is `prior_stocks[0]`, its own
    clone. The `strong_count` asserts are unchanged, because the memory is
    still shared.

### Gates

- `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`:
  `test result: ok. 6 passed; 0 failed`
- `--test sim_prefix_memo_s5`: `test result: ok. 21 passed; 0 failed`
- `--test memory_budget_core_b1_b2_b3`: `test result: ok. 13 passed; 0 failed`
- `--test folder_maps_name_real_files_f140`: `test result: ok. 4 passed; 0 failed`
- core `--lib -- budget:: compute::`: `test result: FAILED. 382 passed; 1
  failed; 2 ignored`. The failure is the known red
  `column_deviations_pointwise_against_flat_model`, the same as stage 1.
- viz `--lib -j 2 -- --test-threads 2`: `test result: ok. 720 passed; 0
  failed; 2 ignored`
- full clippy (heavy-tests, research, test-support, `-D warnings`): rc 0
- `cargo fmt --all -- --check`: rc 0. `rustfmt --edition 2024 --check` is
  clean on each changed file.

### Breaks

- `SimPrefixCache::admits` takes `SnapshotBytes` (it was `usize`).
  `PrefixState::estimated_*` returns `SnapshotBytes`. Both are `pub(crate)`.
- `ComputeBackend` has a new method with a default body. An external
  implementation still compiles.

### Open points (stage 2)

1. Full cost can refuse a large project under `DEFAULT_MAX_BYTES`
   (1.5 GB), for example wanaka at a fine cell. Then the memo misses on each
   run. I did not measure this (no measurement run today).
2. The preflight term `SimulationEstimate::prefix_snapshot` still counts
   the shared grids only through the result terms. When the memo is the
   only owner, the preflight does not book those grids.
3. Project open is the one door. If a "new project" door comes, it must
   call `drop_prefix_snapshot` too.

## Lead gates (2026-12-10)

- Job identity: `IDENTICAL` against `p2b/run_01`, two runs. No timing taken.
- Nets and FM1: green. G-OPGOLDEN: equal to the log of HEAD. Core `--lib`:
  2953 passed, the same 8 red. Viz `--lib`: 720 passed. mcp, format and the
  full lint: green. The R1 sentry (6), `sim_prefix_memo_s5` (21) and the
  preflight sentries: green.
- Open for the timing pass: the gain for each edited entry, and whether the
  rivmap100 snapshot at 0.1 mm fits under the 1.5 GB cap of the memo.
- Open: the preflight does not book the grids that the memo alone holds
  between two runs.
