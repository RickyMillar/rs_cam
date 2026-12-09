# R1 and R2: the design (sim perf 2026-12-09)

Status: design only. No code changed. Base: HEAD 4e6704f52, with the P2 work tree
(the plan carve, `plan_carve.rs`, `Command::AdoptPlanStock`) applied but not committed.

Marks: [C] = read in code (file and function). [M] = measured in a campaign report
(the report is named). [I] = inferred; no measurement holds it.

Every time "after P2 + A" in this file is [I]. The campaign has no measured pair of
P2 and A together.

---

## R1: a memo key with no feeds

### R1.1 Facts

The memo:

- [C] `compute/sim_prefix.rs`, `SimPrefixCache`: the memo holds ONE snapshot
  (`PrefixState`), at the LAST entry of the stored request (`compute/simulate.rs`,
  `run_simulation_memoized`, the `cache.store` call near the end).
- [C] `sim_prefix.rs`, `take_match`: the lookup removes the snapshot. It hits only
  when the stored key is a prefix of the new request.
- [C] `sim_prefix.rs`, `GroupKey::is_prefix_of`: every stored entry must match
  (`EntryKey::matches`, in order). A complete group must match on the exact count
  (`exact`). So an edit of ANY stored toolpath misses, and the run replays from
  the start. The memo has no "resume at the first entry that differs".
- [C] `rs_cam_cli/src/project.rs`, the walk: `sim_cache` is local to one walk, and
  the walk makes ONE closing simulation (`SimMemo { store: true }`). No later
  lookup reads that snapshot (P_REPORT).
- [C] `rs_cam_viz/src/compute/worker.rs`, `SimMemo { store: request.memoize_prefix }`;
  every caller passes `memoize_prefix: false` (`controller/events/simulation.rs`,
  `run_simulation_all(false)`; `controller/events/compute.rs`, the same).
  `finish_plan` calls `clear_sim_prefix_cache`.
- Conclusion [C]: after P2, the S5 memo has NO hit path on any surface. The P1
  numbers (default mode 1 hit of 4, modulation off 3 hits of 4) are pre-P2 [M:
  STATUS.md]. P2 moved the plan steps to `carve_prior_stock` with its own cache
  (`PlanStockCache`, keyed by `source_stock::carve_digest`).

Where a feed enters the key or the snapshot [C]:

1. `EntryKey.annotated: Weak<AnnotatedToolpath>`. Feed modulation
   (`session/compute/simulation.rs`, `apply_adaptive_feed_modulation`) makes a new
   slot `Arc` when `outcome.changed != 0`. B5 keeps the slot `Arc` when the feeds
   do not change. A regeneration after a feed edit makes a new `Arc` with equal
   geometry.
2. `hash_entry_scalar`: `operation_config_hash` (the whole op config, feeds
   included) and `spindle_rpm`.
3. `GlobalKey`: `spindle_rpm` and `rapid_feed_bits`.
4. `EntryKey.drill_op: Weak<DrillOp>`. `emit_drill_samples` reads
   `DrillOp::feed_rate_mm_min`. Modulation keeps the drill `Arc` [C].
5. The stored state `PrefixState.cut_samples` (and `drill_samples_all`).

`operation_config_hash` has one reader, `build_simulation_provenance`, after the
loop [C: `compute/simulate.rs`]. The key does not need it for the stock.

`SimBoundary` holds `name` and `tool_name` [C]. So the key keeps `name` and
`tool_summary`.

`carve_digest` holds the move count, the targets, the move-type tag and arc i/j.
It holds no feed, no intent and no span [C: `source_stock.rs`]. The samples carry
`span_path`, `source_intent` and `in_transit_span` [C: `stock/simulation_cut.rs`].
So the memo key is NOT the carve key: a feed-free memo key is `carve_digest` plus
every intent, the spans and `spans_valid`.

The feed parts of a sample [C]:

- The stock and the coalesce schedule (`sample_coalesce.rs`, `is_due`,
  `staging_budget`) do not read the feed.
- `dexel_stock/simulation.rs`, `capture_cutting_segment` (and the swept twin):
  `segment_time_s = (segment_len / feed.max(1.0)) * 60.0`; `cumulative_time_s`
  is the running sum; `chipload = chipload_mm_per_tooth(feed, rpm, flutes)`
  (`stamping.rs`).
- `apply_subsegment_metrics`: `chip_thickness_stats(cutter, axial, arc, chipload,
  flutes)` gives the mean and the peak chip; `mrr = removed / segment_time`.
- `tool/mod.rs`, `flat_chip_geometry_for_radius`: `h_max = fz * sin(arc)` (or
  `fz` at `arc >= PI`), `mean = (2 h_max / arc)(1 - cos(arc/2))`. This is linear
  in `fz` for the flat body. The ball, bull nose, tapered ball and V-bit impls
  (`tool/*.rs`, `chip_geometry`) are not checked here [I].
- Rapids and retracts (`sample_segment_runtime`) use `rapid_feed_mm_min.max(1.0)`
  or `feed.max(1.0)` with chipload 0.

The fold blocks a bit-equal re-time [C: `sample_coalesce.rs`, `merge_into_first`]:

- The fold takes TIME-weighted means of `position`, `radial_woc_fraction`,
  `axial_doc_mm` and `axial_doc_fraction`, with weights = raw `segment_time_s`.
- It takes the MAXIMUM of `effective_chip`, `mean_chip`, `peak_chip` over the raw
  samples, and `mrr = removed / t_sum`.
- It then drops the raw samples (G-SIMMEM keeps memory low by this).
- So a re-time of a folded sample from a new feed cannot give the same bits as a
  cold run at that feed. `max_i(fz sin(arc_i))` is `fz sin(max arc)` only on
  `[0, PI/2]`, and the float chain differs. Weighted means of time and of
  length are equal in exact math only where the feed is constant over the fold,
  and the float sums differ.

Readers of `segment_time_s` after the run [C]: `tool_load/distribution.rs`,
`tool_load/cut_force.rs` (weights), `tool_load/rubbing.rs`,
`session/compute.rs` (two weighted sums). The time-weighted report numbers depend
on the stamped feed (`average_engagement` 0.1065 against 0.0991) [M: P_DESIGN 2.4].

### R1.2 The decision: a digest key with a re-time pass, or a structural split

Option K (a digest key, re-time on a hit): change the key to geometry only, and on
a hit re-compute the feed fields of the stored samples. It is NOT bit-equal with
today's fold (R1.1). It needs a second path (cold run versus re-time), which the
"one door" rule forbids. Rejected.

Option S (a structural split):

- The kernel emits `CutGeometry` (every field of `SimulationCutSample` that does
  not read the feed, plus a new `length_mm`). It takes a feed-free view of the
  move list (`MoveShape`), so the compiler stops a feed read in the kernel.
- `PrefixState` holds `cut_geometry: Vec<CutGeometry>`, not `cut_samples`.
- ONE function `time_trace(&[CutGeometry], &SimulationRequest) ->
  Vec<SimulationCutSample>` runs in `assemble_cut_trace`, on the cold path and on
  the resume path. Bits are equal by construction: the same function reads the
  same inputs.
- The fold becomes feed-free: length weights for the means; the folded time is
  `(sum of L_i in order / F.max(1)) * 60`; the chip is `chip(max axial, max arc,
  fz)`, which over-states and never under-states (the fold doc rule).
- This moves the trace bits ONCE. It needs an operator ruling like OR5 ("the fold
  weights by length"), and the nets and goldens of the trace move (R1.5).

Option S is the right shape. It is large (L) and its gain is small after P2
(R1.4). See the recommendation.

### R1.3 The resume at the first entry that differs (needed by both options)

Without this part, R1 gives no gain: an edit of an earlier toolpath misses.

- After each entry of the resume group, record an `EntryMark` in `PrefixState`:
  the length of each append-only vec (`boundaries`, `checkpoints`, `cut_samples`
  or `cut_geometry`, `drill_samples_all`, `drill_summaries_all`,
  `rapid_collisions`, `rapid_collision_move_indices`,
  `non_centre_cutting_descents`, `flute_overreach`, `body_contacts`) and
  `total_moves`, `boundary_index`.
- `take_match` returns the longest matched prefix `j` (not all-or-nothing). It
  truncates every vec to `marks[j]` with a destructure of `PrefixState` with no
  `..`, so a new field stops the build.
- Per-entry state that the truncation restores: `group_stock` = a clone of
  `prior_stocks[entry_j.id]` (the stock before entry j; for j > 0 it is the `Arc`
  of `checkpoints[j-1].mesh_stock`, M3); `group_drill_ops` =
  `checkpoints[j-1].mesh_drill_ops`; `prior_stocks` keeps the ids of entries
  `< j` only.
- Per-group state (`composite_mesh`, `column_deviations`, `carry`, `group_starts`,
  `composite_from_z`, `stock_change_volumes`) is written by `finish_group`. So the
  resume stays INSIDE the last group of the snapshot. An edit in an earlier group
  replays from the start (a multi-setup edit in setup 1 of 2 takes a full run).
- The snapshot needs a caller that stores between user runs: the GUI passes
  `memoize_prefix: true`, and `finish_plan` stops clearing the S5 memo (it clears
  only the plan cache, or neither; the plan cache has its own key).
- Memory: the snapshot holds the stocks of the run a second time only where it
  holds its own `Arc` (the shared `Arc`s cost nothing while the result lives). The
  trace is a copy: about 280 B per sample [C: the doc of `SimulationCutSample`].
  `budget/estimate.rs` has no term for the snapshot. Add a term
  `prefix_snapshot` (trace bytes + one grid) to `SimulationEstimate`, so the
  preflight books it. `DEFAULT_MAX_BYTES` (1.5e9) stays the cap of `admits`.

### R1.4 The honest gain after P2

- CLI: 0 s. One closing simulation per walk; the cache is local; the plan steps
  key by `carve_digest` already [C].
- GUI today: 0 s. Nothing stores [C].
- GUI with R1.3 (store across runs + longest-prefix resume), identity keys [I]:
  scale the old per-entry times by 14.9 / 32.2 (P2 simulate 14.9 s [M: STATUS];
  old closing 32.2 s [M: REVIEW]). Face about 0.5 s, Rough about 5.5 s, tier 0
  about 2.3 s, tier 1 about 6.7 s. An edit of tier 1 saves about 8 s of 14.9 s; an
  edit of tier 0 about 6 s; an edit of Rough about 0.5 s.
- What the feed-free key (option S) adds on top of R1.3: hits where geometry is
  equal and the `Arc` is new. With modulation on, B5 keeps the slot `Arc`s in a
  steady state [M: P_DESIGN 2.4 point 4]. So the extra hits are: the first
  re-simulation after an entry is first modulated, a regeneration after a feed
  edit, and a `SetFeedModulation` change. That is a small set; measure it with
  the P0 miss log (`GroupMiss::Entry { miss: Annotated }`) before you build S.

### R1.5 Types, owners, the door

- `compute/sim_prefix.rs` owns `EntryMark`, the longest-prefix `take_match`, the
  truncation. `compute/simulate.rs` owns the marks (pushed in the entry loop).
- `budget/estimate.rs` owns `prefix_snapshot`.
- The viz worker owns the `memoize_prefix` flag; the memo stays a cache of the
  lane, not project state. No `Command` changes: the memo is not project state.
  The session door (`ProjectSession::run_simulation`) passes its own cache, as now.
- Option S (later): `stock/simulation_cut.rs` owns `CutGeometry` and
  `time_trace`; `dexel_stock/simulation.rs` takes `MoveShape`. No legacy path:
  `SimulationCutSample` is built only by `time_trace`.

### R1.6 Proof obligations and sentries

Sentry `a_resume_at_the_first_changed_entry_is_the_cold_run_r1` (core `--test`):

- Build a one-group request of 4 entries. Run cold with store. Replace entry 2
  (a new `Arc`, other geometry). Run with the memo.
- Assert: the result is bit-equal to a cold run of the new request (stocks by
  `TriDexelStock` bits, trace by `to_bits` of each f64 field, findings, boundaries).
- Assert: the run carved only entries 2 and 3 (a carve counter in
  `SimulationRunReport`, or the P0 hit log `resumed_at = 2`).

Injections that must go red:

1. Truncate `cut_samples` to `marks[j+1]` in place of `marks[j]` (one entry too
   many): the trace equality fails.
2. Restore `group_stock` from `prior_stocks[entry_{j-1}]`: the stock bits fail.
3. Leave `rapid_collisions` untruncated: the findings equality fails.
4. Let the resume cross a group border (drop the "last group only" test): a
   two-group case with an edit in group 1 fails on `composite_mesh`.

Sentry `the_snapshot_is_booked_r1` (`--lib budget::`): the estimate with a stored
snapshot exceeds the one without by the trace bytes plus one grid.

Nets that move with R1.3: none (bits equal). With option S: every trace golden
(`every_op_keeps_its_toolpath_g_opgolden` does not read the trace; the P_DESIGN
report nets, the tool-load sentries that read `segment_time_s` and the coalesce
sentries do). List them with `rg segment_time_s crates/*/tests` before the ruling.

### R1.7 Ordered edits (R1.3, "R1-lite")

1. `EntryMark` + push in the entry loop; no reader. Gate: core `--lib
   compute::`, `--test sim_prefix_memo_s5`.
2. Longest-prefix `take_match` + truncation (destructure with no `..`). Gate: the
   new sentry and its 4 injections, `sim_prefix_memo_s5`,
   `a_rerun_releases_the_old_simulation_g_simmem`.
3. `prefix_snapshot` term in `estimate.rs`. Gate: `--lib budget::`,
   `memory_budget_core_b1_b2_b3`.
4. GUI `memoize_prefix: true`; `finish_plan` keeps the S5 memo. Gate: viz `--lib`,
   `sim_peak_memory_g_simmem`, the GUI pair test for numbers.
5. Measure on `planning/fixtures/` (rivmap100 and the 4-step plan): the run time
   after an edit of each entry, and the RSS.

Stop rules: stop at step 2 if a field of `PrefixState` cannot be truncated per
entry (it then is per group: move it to `finish_group` or end the design). Stop
at step 5 if the RSS rise exceeds the gain the operator accepts.

Risks: the snapshot holds a grid while the next run builds its own (peak memory);
`release_simulation` must not release the memo's `Arc`s. The miss log must name
the resume entry, or a regression is silent.

### R1.8 Recommendation

Do R1-lite (R1.3) first: identity keys, equal bits, no ruling, M size. Its gain
lives only in the GUI. Do option S later, only if the P0 miss log shows many
`Annotated` misses with equal geometry, and only after an operator ruling on the
length-weighted fold. On the CLI, R1 gives 0 s after P2.

---

## R2: thin the checkpoints when memory is short

### R2.1 Facts

- [C] After item A, a checkpoint holds only `mesh_stock: Arc<TriDexelStock>`
  (`SimCheckpointMesh`, `compute/simulate.rs`). `scrub_stock` maps it on demand.
- [C] `record_pre_carve`: `pre_carve_stock = carried.unwrap_or_else(|| Arc::new(
  group_stock.clone()))`; `prior_stocks.insert(entry.id, pre_carve_stock)`.
  `carried` is the `mesh_stock` `Arc` of the previous checkpoint (M3). So
  `prior_stocks[k+1]` and `checkpoints[k].mesh_stock` are ONE grid.
- [C] `budget/estimate.rs`, `estimate_cells`: `prior_stock = E x dexel`,
  `group_tail_stock = G x dexel`. There is no checkpoint term. So a thinned
  checkpoint list ALONE frees 0 bytes. A grid frees only when the checkpoint AND
  the prior stock of the next entry both drop.
- 502 B per cell at E = 9, G = 1, stride 1; a grid is 17 B per cell [M: A_REPORT].
  So E x dexel = 153 B of 502 B per cell (about 30 %). Dropping half the prior
  grids frees about 15 % at E = 9 [I, from the formula].

Readers of checkpoints [C]:

- `rs_cam_viz/src/app/simulation.rs`: the scrub reset (`best_cp` over boundaries,
  `cp.scrub_stock`), `load_checkpoint_for_move` (`mesh()`), the S0 carried start
  `carried_group_start_stock` (`checkpoints.get(first)` for its `mesh_frame`, and
  `prior_stocks[boundary.id]`).
- `rs_cam_viz/src/app/mcp/simulation.rs`: the composite export (`cp_idx` default =
  the last checkpoint, `scrub_stock`).
- `ui/sim_timeline.rs`, `app/simulation.rs`, `controller/events/compute.rs`:
  `checkpoints.first()` for the display stride.
- `rs_cam_viz/src/io/export.rs` and `session/run_book.rs` +
  `export/runbook/scene.rs`: `build_mesh_at_stride` per boundary.
- `session/compute/simulation.rs`, `rough_coverage_for_run`: the checkpoint of
  each 3D Rough, at adopt.
- `sim_prefix.rs`: `PrefixState.checkpoints`; the S0 carry shares the last
  checkpoint `Arc` of each group.
- Readers index by boundary index (`checkpoints[i]` = boundary `i`).

Readers of `prior_stocks` [C]: `session/rest_stock.rs` (`snapshot_is_current`,
`current_prior_snapshot`), `source_stock.rs`, `snapshot_sources` (keys on
`prior_stocks.contains_key`), viz `playback_state.rs`, `prior_stock_for`, the S0
carried start above, the session copy (`core_simulation_from_lane` keeps
`prior_stocks` and no checkpoints).

The degrade today [C]: `preflight_display_stride` runs in the GUI only. The session
door and the CLI have no preflight (`rs_cam_cli/src/memory_budget.rs` has only the
guard and the messages) [C; D_REPORT open point 1].

The routes [M: A_REPORT]: `build_mesh`, the run book and the coverage read the
LOCAL `mesh_stock` of the metric route. The viewer's forward replay
(`simulate_toolpath_range`) is the playback route; on a ramp it differs (18 cells
up to 0.011 mm). Level, plunge and drill steps give equal bits.

### R2.2 What to thin

Thin the PAIR: `checkpoints[k].mesh_stock` and `prior_stocks[entry k+1]` (one grid).
The set that always stays:

- the prior stock of each rest consumer and of each phantom (rest generation,
  the air-cut filter, `snapshot_sources`);
- the first entry of each group (a fresh clone, the S0 start);
- the last checkpoint of each group (the tail, the carry, the composite);
- the checkpoint of each 3D Rough (coverage at adopt);
- the checkpoint before each kept prior stock that the next run reads.

The rule then keeps each n-th of the rest. Keep EVERY slot and every boundary;
make the absence a type:

```rust
pub enum CheckpointStock {
    Kept(Arc<TriDexelStock>),
    Thinned { from: usize }, // the kept checkpoint index to replay from
}
```

`SimCheckpointMesh.mesh_stock` becomes `CheckpointStock`, so each reader stops the
build and must choose: rebuild, or the nearest kept. `prior_stock_sources` keeps a
record for every entry (the source record, no grid), so `snapshot_sources` does not
read `contains_key` of a thinned stock.

### R2.3 The rule that picks n (one estimator)

- `budget/estimate.rs` gets one decision function, in place of
  `preflight_display_stride`:

```rust
pub struct SimulationDegrade { pub display_stride: u32, pub keep_every: u32 }
pub fn preflight_degrade(budget, baseline, need: &SimulationNeed)
    -> Result<SimulationDegrade, PreflightRefusal>
```

- Order: stride 1 and keep 1; then the display stride (as now); then, at the
  stride cap, `keep_every` 2, 3, ... up to the count that keeps only the fixed
  set; then the refusal, unchanged.
- `SimulationLoad` gets `thinnable_prior_stocks` (from the request: entries not in
  the fixed set). `estimate_cells` books
  `prior_stock = (E - thinnable + ceil(thinnable / keep_every)) x dexel`. Every
  byte number comes from `estimate_cells`; no typed count.
- A rebuild adds one grid while it runs (the replay stock). The `scrub` term
  already books two grids; the design keeps the rebuild inside that term (the
  rebuild replaces the live stock).
- `GlobalKey` holds `keep_every`, so a memo snapshot of one thinning does not
  resume a run of another.

### R2.4 Surfaces

- GUI: the worker calls `preflight_degrade`; the result states `keep_every`; the
  status line shows "kept each n-th stock" beside the stride.
- Session door (`ProjectSession::run_simulation`, MCP): the same call before the
  run. MCP `run_simulation` replies with `display_stride` and `keep_every`.
- CLI: the same call before the closing simulation; the summary prints both.
- The thinning is not project state; it is a property of one result. No
  `Command`. The result records it (`SimulationResult.degrade`).

### R2.5 The rebuild

- Route: the METRIC route, `carve_entry` with samples dropped, as the P2 carve
  (`compute/plan_carve.rs`, `carve_prior_stock`). It starts from the nearest kept
  LOCAL stock and replays the run's own entries. This gives the bits of an
  unthinned run (same function, same inputs). The playback route does not (ramps).
- Inputs: the view keeps its checkpoints after an edit, so the rebuild must read
  the RUN's entries, not the live session. The result keeps the request entries
  that the rebuild needs (`Arc<AnnotatedToolpath>`, tool, drill op, the group
  frame). `build_playback_data` holds the global-frame copies only; add a
  `RebuildInputs` record with the local entries, kept by `Arc` (no copy).
- Owner: `compute/plan_carve.rs` gets `rebuild_checkpoint(inputs, from, to)`.
- Thread: a viz worker job (the analysis lane), never the UI thread. The scrub
  shows the nearest kept checkpoint until the job lands.
- Cost [I]: `carve_s` 5.7 s for 3 prefixes at 1.21 M cells [M: STATUS, P2]; per
  entry, the scaled times of R1.4 (0.5 s to 6.7 s). A scrub across a thinned span
  waits seconds.
- The coverage reads keep the 3D Rough checkpoints (fixed set), so adopt never
  waits. The run book rebuilds each thinned checkpoint in its worker job
  (`write_run_book`), in order, from the nearest kept stock.

### R2.6 Proof obligations and sentries

Sentry `a_thinned_checkpoint_rebuilds_to_the_same_bits_r2` (core `--test`):

- Run a 5-entry request with `keep_every = 2`, and the same request with 1.
- Assert: each rebuilt checkpoint stock is bit-equal to the unthinned one.
- Assert: every fixed-set slot is `Kept`; each rest consumer has its prior stock.

Injections that must go red:

1. Rebuild by the playback route (`simulate_toolpath_range`): a ramp entry fails.
2. Rebuild from `from - 1` (one checkpoint early): the stock bits fail.
3. Thin a rest consumer's prior stock: the fixed-set assertion fails.
4. Drop `keep_every` from `GlobalKey`: a memo case (store at 1, resume at 2) fails.

Sentry `the_degrade_is_one_estimator_r2` (`--lib budget::`): `preflight_degrade`
gives keep 1 when the stride alone fits; keeps > 1 only at the stride cap; refuses
with the unchanged refusal when the fixed set does not fit.

Nets and pins that move: `memory_budget_core_b1_b2_b3` (a new term),
the D sentries of `preflight_display_stride` (renamed door), every viz test that
builds a `SimCheckpointMesh`.

### R2.7 Ordered edits

1. `CheckpointStock` type, always `Kept`; every reader matches it. Gate: core
   `--lib`, viz `--lib`, clippy.
2. `prior_stock_sources` record for every entry. Gate: rest sentries
   (`rest_stock_identity_g_restres`, `a_plan_carve_is_the_simulated_prior_stock_p2`).
3. `rebuild_checkpoint` in `plan_carve.rs` + the sentry (keep 1 versus forced
   2). Gate: the sentry and its injections.
4. `preflight_degrade` + `thinnable_prior_stocks`. Gate: `--lib budget::`.
5. The loop thins (both sides of the pair); `GlobalKey.keep_every`. Gate:
   `sim_prefix_memo_s5`, `sim_peak_memory_g_simmem`.
6. The surfaces: worker job for the rebuild, session-door preflight, MCP reply,
   CLI summary. Gate: viz `--lib`, cli tests, rs_cam_mcp tests.

Stop rules: stop at step 4 if the fixed set holds most entries on the benchmark
projects (the free bytes are then near 0). Stop at step 6 if a scrub across a
thinned span takes more than the operator accepts.

Risks: the rebuild needs the run's inputs kept alive (memory moves from grids to
`Arc`s of toolpaths, small); the gain is at most the thinnable share of
`E x dexel` (about 15 % at E = 9, keep 2) [I]; a scrub wait of seconds.

### R2.8 Recommendation

R2 as written in REVIEW.md ("thin checkpoints") frees 0 bytes after item A. Do it
only as the pair variant (R2.2), with the metric-route rebuild on a worker
(R2.5) and the one estimator (R2.3). Its gain is a degrade of about 15 % of the
grid bytes at E = 9 before a refusal [I]. Do it after the session-door preflight
(D open point 1), which it needs on every surface. If refusals are rare on the
operator's projects, defer R2.
