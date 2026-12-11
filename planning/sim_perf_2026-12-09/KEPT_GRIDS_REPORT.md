# Kept grids: MESH_ON_REQUEST_DESIGN stage 2 report

Date: 2026-12-11. Base: HEAD `230d298aa`. HEAD moved during the work to
`25554763d`, which is a planning-only commit. No commit was made.

## Result

PASS on the stop rules that were measured. Bench `band/wlwin` is
`IDENTICAL`, `job.nc` is byte-equal, and `job.runbook.html` is equal
except for the build stamp. Wanaka 0.1 mm peak RSS goes from 12,358,232 KiB
to 9,822,284 KiB (-2,535,948 KiB, -2.42 GiB). The design expected a drop of
2.0 to 2.6 GiB.

## What was built

The rule hangs on `SimReadsKind` through ONE owner function. No `StockKeep`
type exists, and no bool parameter repeats the choice.

- `SimReads::Batch` is now a struct variant: `Batch { readers: BatchReaders }`.
  `BatchReaders { prior, checkpoint: BTreeSet<ToolpathId> }` lists the
  entries that read their prior stock or their checkpoint stock after the
  run. `BatchReaders::none()` is the empty set. No `Default` exists for
  `SimReads`, `SimReadsKind` or `SimulationLoad` (S4).
- The owner is `SimReadsKind::kept_grids(groups, snapshot_group) -> KeptGrids`
  (`compute/stock_retention.rs`). `Viewer` keeps every slot. `Batch`
  keeps slot s of a group with n rows when:
  - row s reads its prior stock,
  - the phantom sits at s,
  - row s-1 reads its checkpoint,
  - s = n (the group tail; the one slot of an empty group is its tail),
  - the tool of row s-1 differs from the tool of row s (the end of a
    run-book segment), or row s-1 has no tool.
  The group of the stored R1 snapshot keeps every slot.
- The reader facts have one source: `ProjectSession::retention_reads(tc)`.
  The prior fact is `tc.stock_source.reads_machined_stock()`. The checkpoint
  fact is `is_coverage_rough(tc)` (the rough coverage reading). The session
  door, the GUI request builder and the preflight read this function.
- The run (`run_simulation_memoized`) asks the owner for `kept` once. When
  the snapshot group starts and the cache refuses the snapshot by size, the
  run asks again with no snapshot group (rule A'). Then `push_checkpoint`
  and `record_pre_carve` keep or drop each slot by `kept.holds(..)`.
- `SimCheckpointMesh.mesh_stock` is now `stock: CheckpointStock`, with
  `Held(Arc<TriDexelStock>)` and `Dropped`. `held_stock`, `scrub_stock`,
  `build_mesh`, `build_mesh_at_stride` and
  `collect_checkpoint_column_deviations` return
  `Result<_, CheckpointStockDropped>`. The error text is: "The run did not
  keep the stock after toolpath {N}: a batch run keeps only the stocks that
  its readers read. Simulate in the viewer to see this stock."
- The memo: `PrefixState::holds_needed_slots` makes a hit miss when a slot
  that the new request keeps is not held. The debug line is "a kept slot is
  not held". `SimPrefixCache::refuses(est)` is the pure size test that rule
  A' uses. It counts nothing.
- The estimate: `SimulationLoad` gains `held_grids` and `snapshot_grids`.
  `SimulationEstimate.held_stock = (held + snapshot when stored) x dexel`
  replaces `prior_stock` and `group_tail_stock`. A viewer load books
  E + G, so every GUI number stays. `SimulationNeed::of_request` and
  `plan_simulation_need` take `held_grids` from the owner.

## Files and line ranges (after the change)

| File | Lines | What |
|---|---|---|
| `crates/rs_cam_core/src/compute/stock_retention.rs` (new) | 1-301 | `GridSlot`, `BatchReaders`, `RetentionRow`, `RetentionGroup`, `KeptGrids`, `SimReadsKind::kept_grids` (140-175), `batch_slots` (177-196), 2 unit tests |
| `crates/rs_cam_core/src/compute/mod.rs` | 1 line | `pub mod stock_retention;` |
| `crates/rs_cam_core/src/compute/simulate.rs` | 437-505, 556-580, 706-905, 2489-2520, 2717-2760, 2889-2895, 3005-3012, 3055-3110, 4223 and the unit tests | `SimReads::Batch { readers }`, `retention_groups`, `SimulationRequest::kept_grids` / `snapshot_group`, `CheckpointStock`, `CheckpointStockDropped`, the `Result` doors, `push_checkpoint(.., kept)`, `record_pre_carve(.., kept)`, rule A', census `filter_map(held)` |
| `crates/rs_cam_core/src/compute/sim_prefix.rs` | 1216-1290, 1569-1590, 1635-1645 | `estimated_held_bytes`, `holds_needed_slots`, `refuses`, the take-match miss |
| `crates/rs_cam_core/src/compute/source_stock.rs` | 203-240, 400-410 | `snapshot_sources(request)` lists every entry and phantom id |
| `crates/rs_cam_core/src/compute/plan_carve.rs` | 548 | the new `snapshot_sources` call |
| `crates/rs_cam_core/src/compute/stock_carry.rs` | doc | `mesh_stock` to `stock` |
| `crates/rs_cam_core/src/export/runbook/scene.rs` | 87-94, 574-625 | a dropped stock skips the image with a warn (no panic, no refusal) |
| `crates/rs_cam_core/src/session/compute/simulation.rs` | 600-635, 673-705 | `batch_readers`, `retention_reads`, the rough coverage reads `stock.held()` |
| `crates/rs_cam_core/src/session/compute.rs` | 2599-2625, 2706 | `build_sim_request(.., readers)`; the advisor candidate run passes `BatchReaders::none()` |
| `crates/rs_cam_core/src/session/compute/simulation_preflight.rs` | 16, 58-120 | `plan_simulation_need` books the owner's grids |
| `crates/rs_cam_core/src/budget/estimate.rs` | 12-20, 169-210, 336-360, 389-405, 556-580 | `held_grids`, `snapshot_grids`, `held_stock` |
| `crates/rs_cam_core/src/compute/CLAUDE.md` | file map | `stock_retention.rs`; two phrases shortened to stay at 4,000 characters |
| `crates/rs_cam_core/benches/hot_paths.rs` | 1 site | `Batch { readers: BatchReaders::none() }` |
| `crates/rs_cam_cli/src/variants.rs` | `--deviations` | a dropped tail reads as `none(sentence)` |
| `crates/rs_cam_viz/src/state/simulation.rs`, `compute/worker.rs`, `app/mcp/simulation.rs` | the scrub and screenshot doors | `Result` handling: the screenshot gives the sentence as text |
| viz tests: `app/simulation.rs`, `app/simulation/scrub_tests.rs`, `compute/worker/tests.rs`, `controller/tests/mod.rs`, `controller/tests/session_keeps_only_what_it_reads_w2e.rs`, `controller/tests/the_gui_adopt_reads_the_rough_coverage_g_roughcov.rs` | | the new shapes |
| 45 core test files (list in the final message) | | see "Tests changed" |

## Owner map

| Question | Owner |
|---|---|
| Which slots does a run keep? | `SimReadsKind::kept_grids` (`compute/stock_retention.rs`) |
| Which entries read a stock? | `ProjectSession::retention_reads` (`session/compute/simulation.rs`) |
| The groups and rows of one request | `SimReads::retention_groups` (`compute/simulate.rs`) |
| The slots of a request | `SimulationRequest::kept_grids` (calls the owner) |
| What the preflight books | `SimulationNeed::of_request` and `ProjectSession::plan_simulation_need` (both call the owner) |

## Each checkpoint-stock reader and what serves it

| Reader | What serves it under `Batch` |
|---|---|
| CLI `summary.json`, `tp_*.json`, G-code | the trace and the metrics: no stock read. Wanaka `summary.json` is equal; `tp_*.json` differ only in `debug_trace` timing fields |
| Run book images (`export/runbook/scene.rs`) | the run-book segment ends and the group tails are kept slots; a dropped slot skips the image with a warn (open point 1) |
| Sim artifact | the trace and the tails |
| Prior stock of a rest op (plan carve, P2) | the prior reader slot (`reads_machined_stock`); the phantom slot |
| S5 prefix memo and R1-lite snapshot | the snapshot group keeps every slot (rule A'); `holds_needed_slots` misses a hit that lacks a kept slot |
| Rough coverage (adopt) | the checkpoint reader slot (`is_coverage_rough`) |
| `variants --deviations` | the group tail |
| Carry to the next setup | the group tail |
| Image on demand of the last stock (design 2.6) | the group tail |
| Image of an earlier checkpoint on a batch surface | refuses with `CheckpointStockDropped` (the sentence above) |
| Viewer: scrub, playback, jump, `screenshot_simulation` with `checkpoint` | `Viewer` keeps every slot |

No reader needed a second switch.

## Tests changed and why

A test that reads an earlier checkpoint now asks for what it reads, or it
reads a viewer run. No assertion was removed without a line here.

- Direct requests that read every stock now name every entry as a reader of
  both kinds (`every_stock(groups)` helper in each file):
  `a_plan_carve_is_the_simulated_prior_stock_p2`,
  `stock_changes_apply_to_the_stock_s3`,
  `the_scrub_stock_is_the_mapped_local_stock_a`,
  `lateral_scrub_playback_stock_g_lateralscrub`,
  `checkpoint_mesh_ab_m2`, `checkpoint_mesh_on_demand_m2`. Every assertion
  stays.
- Direct requests that read no stock pass `BatchReaders::none()`:
  `a_trace_lists_each_capped_move_s7_4c`,
  `drill_cycle_time_integration_g_drilltime`, `sim_peak_memory_g_simmem`,
  `one_body_for_every_reader_p22_0c`.
- Reads of the last checkpoint (the group tail, always kept) take
  `.stock.held()` or `.expect("a batch run keeps the group tail")`: 16
  session-door files (`a_bore..p6_6`, `a_pocket..opensides`,
  `a_profile..p35`, `a_rest_pocket..restlevels`, `a_scallop..d1`,
  `a_step_chamfer..chamferclear`, `adaptive_plans..adaptpieces`,
  `adaptive3d_plans..adapt3dpieces`, `chamfer_bevel..chamferside`,
  `chamfer_inside..chamferinside`, `drill_metrics_pr2`,
  `every_op_conforms_w4`, `inlay..inlaysplit`, `layered_framework..w3`,
  `steep_shallow..w6_4_6`, `vcarve..vcarvelead`), `union_coverage_m1`,
  `ramp_contained_in_region_g_rampcontain` (one op: checkpoint 0 is the
  tail), `common/column_deviations.rs` (reads tails only).
- Viewer runs take `.expect("a viewer run keeps every stock")`:
  `a_display_stride_degrades_before_a_refusal_d`,
  `a_resume_at_the_first_changed_entry_is_the_cold_run_r1`,
  `a_run_holds_no_stored_column_deviations_cdev`,
  `checkpoint_deviations_use_the_stated_model_g_devmodel`,
  `sim_identity_setup_playback_frame`, `sim_prefix_memo_s5`,
  `stock_carries_across_setups_s0`, `tier_trial_350`.
- Session-door tests that read every checkpoint (weaker by design; each
  states the reason in a comment):
  - `every_reader_takes_the_cell_the_grid_uses_w3`: reads the held
    stocks only. A new assertion pins that each group holds its tail stock.
  - `wanaka_step5_mc_revalidation`: checks each held checkpoint mesh and
    skips a dropped one. A new assertion pins at least one held stock.
  - `one_memory_preflight_for_every_surface_c`: the stock record is now
    `Vec<Option<u64>>`, so a dropped slot compares as `None` on both runs.
    Both runs must still drop the same slots.
- `session::compute::tests::a_fresh_op_captures_no_prior_stock_b19` (lib):
  the core `--lib` run found it red (a ninth red). The session run is a
  batch run, and TP1 was `Fresh`, so the run kept no prior slot for TP1
  and `snapshot_is_current` refused. Port: the run sees TP1 as
  `FromRemainingStock` (a prior reader), then the test sets TP1 back to
  `Fresh`. Every assertion stays; both sides of B19 still run.
- viz `compute::worker::tests::the_gui_and_the_session_build_one_need`:
  the viz `--lib` run found it red. The old text was "the two needs differ
  only in that kind". Now they also differ in the kept grids: the GUI
  (viewer) books `held_grids 4, snapshot_grids 0` (E + G = 2 + 2); the
  session door (batch) books `held_grids 2` (the two group tails) and
  `snapshot_grids 1`. New pins: `(4, 0)` for the viewer and `2` for the
  session. The test then copies the two grid fields and keeps the full
  equality on every other field.
- Moved pins and texts:
  - `memory_budget_core_b1_b2_b3`: `prior_stock == cells x E x d` and
    `group_tail_stock == cells x G x d` become one pin,
    `held_stock == cells x (E + G) x d`. The sum is the same number.
  - `SimulationLoad` literals (`memory_budget_core_b1_b2_b3`,
    `a_simulation_grid_takes_the_cell_it_asks_for_a16m`,
    `a_display_stride_degrades_before_a_refusal_d`, viz
    `compute/worker/tests.rs`) gain `held_grids: E + G`, `snapshot_grids: 0`.
    Every total stays.
  - `a_batch_run_builds_no_display_mesh_mor` check 2: the batch run now
    names every entry as a reader, so every field still equals the viewer
    field (the old batch run with no reader drops grids by design; check 6
    proves the drop). Check 3: the batch estimate is now lower by the
    display terms plus 3 dropped grids (`b.held_stock + 3 x cells x d ==
    v.held_stock`). The checkpoint hash takes `Option<u64>`.

## The sentry

`crates/rs_cam_core/tests/a_batch_run_builds_no_display_mesh_mor.rs`:

- check 5 (extended): the session door holds 1 grid (the tail), its need
  books 1, `plan_simulation_need(0, Batch)` books 1, the viewer plan books
  E + G = 2.
- check 6 (new, `a_batch_run_holds_only_the_grids_its_readers_read`):
  fixture R, one group of 5 grooves, tool 0 then tool 1 x 4, prior reader
  entry 5, checkpoint reader entry 2. Viewer: 5 of 5 checkpoints held,
  priors 1-5, 6 distinct grids. Batch: checkpoints
  `[held, held, dropped, held, held]`, priors {2, 3, 5}, 4 distinct grids.
  Each kept stock is the viewer stock, bit for bit; the trace is equal; the
  dropped checkpoint refuses with the sentence; `of_request` books 6 and 4,
  and the `held_stock` difference is `2 x cells x dexel_cell_bytes()`.

### Injections

Each injection ran on a copy, then the file came back by `cp -f` from the
scratchpad and `cmp` confirmed it equal to the backup and to the original.

| Injection | Site | Result |
|---|---|---|
| 1 owner keeps all under Batch | `stock_retention.rs` `Self::Batch` arm | RED: 3 failed (checks 3, 5, 6) |
| 2 owner drops the run-book segment end | `batch_slots` | RED: 1 failed (check 6) |
| 3 run ignores the owner, holds all | `simulate.rs` both `kept.holds` calls to `true` | RED: 2 failed (checks 5, 6) |
| 4a preflight books E+G under Batch | `plan_simulation_need` | first run GREEN (the gap: no check read `plan_simulation_need`); after the check 5 extension RED: 1 failed (check 5) |
| 4b preflight books E+G under Batch | `SimulationNeed::of_request` | RED: 3 failed (checks 3, 5, 6) |
| 5 Viewer drops one slot | `Self::Viewer` arm (slot 3) | RED: 1 failed (check 6) |

Green after restore: `test result: ok. 6 passed; 0 failed`.

## Census (target `rs_cam_core::compute::simulate=debug`)

Bench `band/wlwin` (one group, the snapshot group, so rule A' keeps every
slot): `after group 0 held_grids=5 held_grid_bytes=103081245`, the same at
HEAD and after the change. No saving is expected on this fixture.

Wanaka 0.1 mm (groups Back 15 entries, Clamp 1, Epoxy 0, Front 6; S5
`size_refusals=1`, so no snapshot group):

| Stage | Before (`wanaka_f`) | After (`wanaka_g`) |
|---|---|---|
| after group 0 | held_grids=16, 4,945,155,184 B | held_grids=12, 3,708,866,388 B |
| after group 1 | 18, 5,563,299,582 B | 13, 4,017,938,587 B |
| after group 2 | 18, 5,563,299,582 B | 13, 4,017,938,587 B |
| after group 3 | 26, 9,965,750,486 B (+1,930,830,944 overflow) | 19, 7,338,718,189 B (+1,467,046,216 overflow) |
| after run | 25, 9,348,882,319 B (+1,622,998,144 overflow) | 18, 6,721,850,022 B (+1,159,213,416 overflow) |

After the run the batch run holds 7 fewer grids: 2,627,032,297 B of grid
bytes plus 463,784,728 B of overflow.

## RSS and load

| Run | `uptime` load before | Result | Elapsed | Max RSS KiB | `simulate_s` |
|---|---|---|---|---|---|
| HEAD census (`head_census`) | 6.13 | IDENTICAL | 0:57.19 | 949,176 | 10.797 |
| `census_01` (after, debug census) | 4.14, 3.18, 3.34 | IDENTICAL | 0:57.21 | 955,560 | 10.314 |
| `run_01` | 2.88, 3.37, 3.42 | IDENTICAL | 0:57.03 | 948,764 | 10.215 |
| `run_02` | 7.69, 4.75, 3.89 | IDENTICAL | 0:57.75 | 929,008 | 10.321 |
| reference `mesh/lead_01` | | | | 955,868 | |

The bench RSS does not move beyond noise, as expected (rule A'). `simulate_s`
does not grow (S7). `job.nc` is byte-equal to the base in each run.
`job.runbook.html` differs from the base only at line 73, the build stamp
(`<span class="mono">rs_cam_core...</span>`, HEAD hash and time); with
that span removed the file is equal.

Wanaka: one run, alone, no cargo job. Before: `free -g` available 32 GiB;
the two GUI processes held 1,687,520 and 1,049,180 KiB (under 6 GiB); the
lane was free; load 8.26, 5.72, 4.30. Result: exit 0, elapsed 7:22.59,
Max RSS 9,822,284 KiB (before 12,358,232 KiB). `summary.json` is equal to
`wanaka_f`. The one `cavalier_contours` panic warn is in both runs.

## Gates

All cargo jobs ran through `scripts/cargo_lane.sh` with `-j 4` (viz `-j 2
-- --test-threads 2`). Logs are in the agent scratchpad.

- The sentry `a_batch_run_builds_no_display_mesh_mor` (last run, after
  the clippy fixes): `test result: ok. 6 passed; 0 failed; 0 ignored; 0
  measured; 0 filtered out; finished in 0.13s`.
- The named `--test` set (one job, `--features
  heavy-tests,research,test-support`): `a_batch_run_builds_no_display_mesh_mor`,
  `one_memory_preflight_for_every_surface_c`, `memory_budget_core_b1_b2_b3`,
  `sim_prefix_memo_s5`, `a_plan_carve_is_the_simulated_prior_stock_p2`,
  `a_resume_at_the_first_changed_entry_is_the_cold_run_r1`,
  `adopt_simulation_stores_prior_stocks`, `checkpoint_mesh_on_demand_m2`,
  `save_keeps_the_simulation_wp17`, `stock_carries_across_setups_s0`,
  `folder_maps_name_real_files_f140`. The result lines were 6, 12, 6, 2,
  4, 13, 5, 2, 2, 2, 21, 9 passed, each with 0 failed. F140 was red first
  (the compute map did not name `stock_retention.rs`); after the map edit:
  `test result: ok. 4 passed; 0 failed`.
- Rerun after the last test edits: `one_memory_preflight_for_every_surface_c`
  `test result: ok. 5 passed; 0 failed`;
  `the_scrub_stock_is_the_mapped_local_stock_a` `test result: ok. 3 passed;
  0 failed; 1 ignored`.
- The setter scans: `setters_are_crate_private_wp15b` and
  `setters_have_rows_wp15a` ran in the named set, 0 failed.
- `check -p rs_cam_core --tests --features heavy-tests,research,test-support`:
  exit 0.
- core `--lib`: `test result: FAILED. 2973 passed; 9 failed; 15 ignored`.
  The 8 expected names failed, plus
  `session::compute::tests::a_fresh_op_captures_no_prior_stock_b19`. I
  ported that test (see "Tests changed"). Then `--lib
  a_fresh_op_captures_no_prior_stock_b19`: `test result: ok. 1 passed; 0
  failed`. `--lib compute::simulate` after the clippy fix: `13 passed; 1
  failed`; the red one is `column_deviations_pointwise_against_flat_model`,
  on the expected list. I did not run the full `--lib` again.
- `cargo test -p rs_cam_viz -q --lib`: first run `734 passed; 1 failed`
  (`the_gui_and_the_session_build_one_need`, ported). Second run: `test
  result: ok. 735 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out;
  finished in 61.87s`. That run includes `scrub_tests`,
  `inspect_simulation` and `session_keeps_only_what_it_reads_w2e`, the
  proof that a viewer keeps every checkpoint.
- `cargo test -p rs_cam_mcp -q`: `test result: ok. 41 passed; 0 failed`
  (and one binary with 0 tests).
- `cargo test -p rs_cam_cli -q`: 22 binaries, each `test result: ok`
  (the largest: `88 passed; 0 failed`).
- The full clippy: exit 0 on the fourth run. Runs 2 and 3 found lints in
  my test edits only: `type_complexity` (2 sites, now type aliases),
  `expect_used` (the scrub test file: `clippy::expect_used` added to its
  file `#![expect]`), `needless_borrow`, `indexing_slicing` (2 sites, now
  `.get(..).expect(..)`), and `clippy::panic` in a lib test of
  `simulate.rs` (now `unwrap()`).
- rustfmt `--check`: every file that I changed passes.
  `crates/rs_cam_mcp/src/server.rs` fails, but another session owns it.
- Folder files: `compute/CLAUDE.md` 4,000 characters, `budget/CLAUDE.md`
  3,473, `session/CLAUDE.md` 3,988.
- Not run: the core full gate (it needs the operator's go-ahead), and the
  benchmark after the last test-only edits (no production line changed
  after the bench runs except one lib-test line in `simulate.rs`).

## Breaks

- `SimReads::Batch` is a struct variant: `Batch { readers: BatchReaders }`.
- `SimCheckpointMesh.mesh_stock: Arc<TriDexelStock>` is gone; the field is
  `stock: CheckpointStock`.
- `scrub_stock`, `build_mesh`, `build_mesh_at_stride`,
  `collect_checkpoint_column_deviations` return
  `Result<_, CheckpointStockDropped>`.
- `snapshot_sources(request)` takes one argument (the prior stock map is
  gone).
- `SimulationEstimate.prior_stock` and `.group_tail_stock` are gone;
  `held_stock` replaces them. `SimulationLoad` has two new fields.
- `build_sim_request` takes `readers: BatchReaders`.
- A batch surface (CLI, session door, MCP read through the session door)
  no longer holds an earlier checkpoint stock unless a reader reads it.
  `result.prior_stocks` under `Batch` holds only the kept slots.
- After a session-door run, an op that the operator sets from `Fresh` to
  `FromRemainingStock` has no stored prior stock. `snapshot_is_current`
  refuses for that op until the next simulation (no wrong stock is used).
  The GUI is a `Viewer` surface and keeps every prior stock, so the GUI
  does not change.

## Differences from the design

- The design names a `StockKeep` type; the lead ruling removed it. The rule
  is `SimReadsKind::kept_grids`.
- Rule A': the snapshot group keeps every slot only while the cache admits
  the snapshot; the run reads `refuses(estimated_held_bytes)` at the start
  of that group and drops back to the plain rule.
- The preflight always books `snapshot_grids` as a separate field; it adds
  them only when `prefix_snapshot` is true.

## Open points

1. Run-book segment end: the rule reads the tool change between two
   adjacent simulated entries. If an op between two same-tool ops is left
   out of the export but simulated, the run book may need a slot that the
   rule does not keep. The image is then skipped with a warn; the run book
   still writes. Not seen on wanaka or the bench (`job.runbook.html` equal).
2. Rule A' can admit a snapshot that HEAD refused (the held bytes are now
   lower). On a fixture near the cache limit, the S5 counters can move.
   The bench counters are the same (`lookups=1 hits=0 snapshots_stored=1
   size_refusals=0`); wanaka still refuses (`size_refusals=1`).
3. `prior_stock_sources` now lists every entry and phantom id, also when
   its stock is dropped. `current_prior_snapshot` iterates `prior_stocks`,
   so the extra ids do no harm there; other readers were not audited.
4. A memo hit of a later group keeps the tail phantom of an earlier group
   as HEAD did (no change).
5. An image of an earlier checkpoint on a batch surface refuses with the
   sentence; it does not rebuild. The design leaves the rebuild open.
