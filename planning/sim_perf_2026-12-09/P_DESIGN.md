# P: the plan simulations — the design (2026-12-09)

Read-only design for item P of `HANDOVER.md` 7.6. A design agent wrote it
from the code at HEAD 4401ef085. It ran no cargo command and no test.

Marks:

- [C]: read in the code, at the cited place.
- [I]: inferred. The implementer must confirm it.
- [M]: measured, in a file that the campaign holds.

Line numbers of `compute/simulate.rs` move when item A deletes the playback
twin. Each citation in that file names the function too. Find the function
by its name, not by its line.

---

## 0. Summary

1. **The memo miss has a proved cause [C].** The core request builder
   makes a NEW `Arc<TriangleMesh>` on every call
   (`session/compute/simulation.rs:270-277`, `translate_mesh`). The memo
   keys the model mesh by `Weak` identity (`sim_prefix.rs:902`). The
   benchmark has an STL model. So every lookup after the first misses at
   that check, with feed modulation on or off. The first lookup finds no
   snapshot (`sim_prefix.rs:896`).
2. **P2 cannot write the slot that holds the snapshot today.** That slot
   is `ProjectSession::simulation` (`SimulationResult::prior_stocks` and
   `prior_stock_sources`). Constraint 3 forbids it. P2 adds one new session
   slot. One lookup serves the three read sites.
3. **P2 keeps the G-code feed words on this job [M + C].** The
   closing simulation of P2 gives toolpath k the same input that plan
   simulation k gives it today. The header run numbers move. The
   time-weighted report numbers move. So under OR5 ("no"), P2 ends as a
   patch file.

---

## 1. Task 1: the memo miss, and P0

### 1.1 Every reason that `take_match` returns `None` [C]

`SimPrefixCache::take_match` (`compute/sim_prefix.rs:894-945`):

| # | Line | Condition | Log today | Counter today |
|---|---|---|---|---|
| T1 | 896 | No snapshot is held (`self.snapshot.take()?`) | none | `lookups` only |
| T2 | 899 | `hash_global_scalar(request)` differs: stock bbox, `stock_top_z`, `resolution`, `rapid_feed_mm_min`, `spindle_rpm`, `display_stride`, group count (`sim_prefix.rs:673-711`) | none | none |
| T3 | 902 | `model_mesh`: the stored `Weak` does not upgrade, or it upgrades to another `Arc`, or one side is `None` (`weak_matches`, `sim_prefix.rs:251-257`) | none | none |
| T4 | 905 | The request has fewer groups than the snapshot | none | none |
| T5 | 908-911 | `GroupKey::is_prefix_of` is false for a group (`sim_prefix.rs:356-376`). Sub-reasons: (a) the group scalar (`hash_group_scalar`: direction, stock changes, `local_stock_bbox`, `local_to_global`); (b) the entry count (`exact` group: equal; else request `>=`); (c) the stock-change source count or a source `Weak`; (d) an entry: `hash_entry_scalar` (id, name, tool summary, flute count, rpm, `metrics_not_applicable`, `operation_config_hash`, `hash_tool`, head bands), or the `Weak` of `annotated`, `semantic_trace` or `drill_op` | none | none |
| T6 | 917-924 | A group before the resume group has a tail phantom (`phantom_k >= toolpaths.len()`) | none | `phantom_refusals` |

The snapshot is taken out of the slot at line 896 before each check. So
each miss also empties the cache [C].

### 1.2 Every reason that a snapshot is not stored [C]

The store path is in `run_simulation_memoized` (`compute/simulate.rs:2472`):

| # | Place | Condition |
|---|---|---|
| S1 | `simulate.rs:2521-2527` | The caller passes `memo: None`, or `SimMemo { store: false }`. The viz closing simulation passes `false` (`rs_cam_viz/src/controller/events/compute.rs:2014`, `run_simulation_all(false)`). The CLI passes `true` for every run (`rs_cam_cli/src/project.rs:648-651`, `720-723`). |
| S2 | `snapshot_point`, `simulate.rs:1537-1545` | The request has no non-empty group. |
| S3 | carve loop, `simulate.rs:2752-2755` | The size check fails BEFORE the clone (`SimPrefixCache::admits`, `sim_prefix.rs:956-968`; it logs at debug and counts `size_refusals`). |
| S4 | carve loop, `simulate.rs:2656-2661` with 2752 | A hit resumes AT the snapshot point (the same request again). Every entry up to the point is skipped, so `snapshot_admitted` is never true. Nothing is stored, and the cache stays empty after the run. |
| S5 | `simulate.rs:2481-2485`, any `?` in the loop | The run fails or is cancelled before the tail. `pending_snapshot` drops. |
| S6 | `SimPrefixCache::store`, `sim_prefix.rs:979-988` | The second size check fails (logs at debug, counts `size_refusals`). |

### 1.3 The cause of "4 lookups, 0 hits, also with modulation off"

**Cause [C]: T3, the model mesh identity.**

- `ProjectSession::run_simulation_memoized` builds
  `model_mesh = ...map(|m| Arc::new(translate_mesh(&m, -origin..)))`
  on each call (`session/compute/simulation.rs:270-277`).
  `translate_mesh` returns a new `TriangleMesh` (`simulate.rs:3118-3126`).
- The request owns the only strong `Arc`. The request drops when
  `run_simulation_memoized` returns. The snapshot keeps a `Weak`
  (`sim_prefix.rs:1009`).
- At the next lookup the `Weak` does not upgrade, or (if it did) it is not
  `ptr_eq` with the new `Arc`. `weak_matches` returns false at line 902.
- The benchmark has a mesh model: `planning/fixtures/rivmap100/
  rivmap100_tiered_finish.toml:148-152` (`terrain.stl`, kind `stl`) [C].
  The builder takes the first model with a mesh.
- The feed modulation does not touch this check. So the miss is the same
  with `--feed-modulation off` [C], which agrees with `run_prof_02_modoff`
  [M].
- Every S5 sentry builds its request with `model_mesh: None`
  (`tests/sim_prefix_memo_s5.rs:125, 752, 795, 843`) [C]. So no sentry
  could see this defect.

The expected P0 log on the benchmark [I]: lookup 1 gives T1 (no snapshot
yet); lookups 2, 3 and 4 give T3. `snapshots_stored = 4`,
`size_refusals = 0`, `phantom_refusals = 0`.

T3 is sufficient to explain every miss. T2 runs before it, and T2 hashes
the group count; on a project with more than one setup a new group could
miss at T2 first. The CLI builder emits a group for each setup with a
result, a phantom or a stock change (`session/compute/simulation.rs:177`).
P0 names which check fires. T3 is checked before T5, so T3 hides every
later reason. Two later
reasons are probable when T3 is fixed:

- [C] With feed modulation on, the pass puts a new
  `Arc<AnnotatedToolpath>` in a result slot when a feed changes
  (`session/compute/simulation.rs:914-928`, `outcome.changed != 0`). T5(d)
  then misses at that entry. A slot with no changed feed keeps the dressed
  `Arc` (line 915), or the B5 rule keeps the slot (lines 881-908).
- [I] With a machine head shoe, `resolved_shoe_lookup`
  (`session/shoe.rs:213`) reads the shoe plan over the run order. A new
  result can move the head bands of an earlier entry. T5(d) then misses.
  The benchmark machine is not checked for a shoe.

The other candidates of the brief are false [C]:

- The key does not include `upto` or the entry count of the last group.
  The last group is keyed as a prefix (`exact = false`, `sim_prefix.rs:996`).
- The snapshot is stored at the last entry of every run (S1-S6), not only
  at some boundaries.
- No size refusal: the log shows none [M], and P0 counts it.
- The cache is not lost: the CLI holds one `SimPrefixCache` for the whole
  walk (`project.rs:609`).
- The key holds no simulation epoch or run counter.

### 1.4 P0: the edits (one commit, no result changes)

All lines are at HEAD 4401ef085.

1. `compute/sim_prefix.rs`, `EntryKey::matches` (line 269). Return
   `Result<(), EntryMiss>` (or an `Option<EntryMiss>`), where `EntryMiss`
   is `Scalar | Annotated | SemanticTrace | DrillOp`. The boolean callers
   change to `.is_ok()`.
2. `compute/sim_prefix.rs`, `GroupKey::is_prefix_of` (line 356). Return
   `Result<(), GroupMiss>`, where `GroupMiss` is
   `Scalar | Count { key, request, exact } | StockChangeSources |
   Entry { entry: usize, miss: EntryMiss }`. Check the fields in that
   order. Keep the boolean meaning. The unit test
   `a_stock_change_edit_moves_the_group_key` (line 1087) changes to
   `.is_ok()` / `.is_err()`.
3. `compute/sim_prefix.rs`, `take_match`. Add one
   `tracing::debug!(target: "rs_cam_core::sim_prefix", reason = .., ..,
   "sim prefix cache miss")` before each `return None`:
   - line 896: split the `?` into a `let Some(..) else { debug!(reason =
     "no snapshot held"); return None; }`;
   - line 899: `reason = "global key"`. To name the field, store the seven
     global inputs as a small struct `GlobalKey` (stock bbox bits, top,
     resolution, rpm, rapid, stride, group count) in place of the `u64`,
     and log the first field that differs. If that is too large for P0,
     log both hashes;
   - line 902: `reason = "model mesh identity"`, with
     `stored_alive = w.upgrade().is_some()`, `request_has_mesh`;
   - line 905: `reason = "fewer groups"`, both counts;
   - line 909: `reason = "group"`, `group = gi`, and the `GroupMiss`;
   - line 921: `reason = "tail phantom"`, `group`, `phantom_k`.
4. `compute/sim_prefix.rs`, `SimPrefixCache::store`, after line 1005. Add
   `debug!(resume_group, resume_entry, est_bytes, "sim prefix snapshot
   stored")`.
5. `rs_cam_cli/src/project.rs:746-751`. Add `snapshots_stored`,
   `size_refusals` and `phantom_refusals` to the `info!` line "S5 prefix
   memo over the generation plan". The fields already exist in
   `SimPrefixStats` (`sim_prefix.rs:223-239`) [C]. No other file changes.
   `PlanWalk::sim_memo` already carries the struct (`project.rs:517`).

Run as `HANDOVER.md` 7.6 says, with
`RUST_LOG=info,rs_cam_core::sim_prefix=debug`.

### 1.5 P1 (only if P0 shows T3, as 1.3 predicts)

The fix [I]: key the model mesh by content, not by `Weak`. In
`SimPrefixSnapshot` replace `model_mesh: Option<Weak<TriangleMesh>>` with
`model_mesh: Option<u64>`, a digest of the vertex bits and the triangle
indices (`digest::Fnv1a`, the hasher of `carve_digest`). The cost is one
pass over the mesh at store and at lookup. This is small against one
simulation. The alternative (keep the translated `Arc` in the session) adds
a cache to a `Clone` type. Do not choose it.

Add the sentry case that the S5 suite lacks: a request with a mesh, built
twice by the session door, hits. Inject the old `Weak` key once and see it
go red.

P1 hits only where no feed of an earlier entry changed (1.3). The baseline
header does not say whether the cap changed a feed of toolpath 1, 2 or 3
(`base_e2089b491/job.nc:12-13, 1427-1428`). The feed ranges start far below
the stated feeds (449 mm/min against 2400), so a changed feed is probable
[I]. So P1 gives a hit with `--feed-modulation off`, and probably not in
the default mode [I]. P1 does not replace P2.

---

## 2. Task 2: the P2 design

### 2.1 The data flow of today

#### The plan

- `session/generation_plan.rs:143-188` (`plan`). It emits
  `Step::Simulate { setup, upto }` before each enabled rest operation
  whose snapshot is not current (`has_snapshot`, line 202, reads
  `snapshot_is_current`), or when a row that gains a result comes after
  the last Simulate step [C].
- The module doc (lines 38-46) says: "A Simulate step is never narrowed to
  `upto`". The consumer must simulate EVERY enabled operation in setups
  `0..=position`. The reason: the phantom scan counts the operations that
  the include filter admitted [C]. **The P2 carve keeps this rule.** It
  carves every enabled result before `upto` in carve order, through the
  same group builders. It stops at `upto`. It never takes an id list.

#### The CLI walk (`rs_cam_cli/src/project.rs`)

- Line 609: one `SimPrefixCache` for the walk [C].
- Lines 627-660: `Step::Simulate` calls
  `session.run_simulation_memoized(&sim_opts, cancel, Some(SimMemo {
  store: true }))`. It skips a step whose `upto` is not generated
  (`skip_current`) or is blocked [C].
- Lines 713-732: the closing simulation, the same call [C].
- Lines 745-751: the S5 line [C].

#### The core simulation door (`session/compute/simulation.rs`)

`ProjectSession::run_simulation_memoized` (line 243):

1. `simulation_groups(opts)` (line 73): the core request builder. It runs
   `PhantomPriorStockScan` per setup (lines 90-112), admits each enabled
   result not in `skip_ids` (lines 113-160), adds the stock changes
   (`group_stock_changes`, line 165), the frame (`SetupEvalContext`,
   lines 207-209) and the obstacles (line 211) [C].
2. `resolution_mm(opts.resolution)` (line 257) [C].
3. The model mesh, translated, in a new `Arc` (lines 270-277) [C].
4. `release_simulation()` (line 296): `self.simulation = None`, no epoch
   bump (`result_provenance.rs:340-343`) [C].
5. `compute::simulate::run_simulation_memoized` (line 297) [C].
6. `modulate_simulation_trace` (line 346) [C].
7. `store_simulation` (line 348): `simulation_runs += 1`,
   `self.simulation = Some(result)` (`result_provenance.rs:349-357`) [C].

#### The simulation run (`compute/simulate.rs`, `run_simulation_memoized`)

- Per group: `group_start_stock` (S0 carry or a fresh block, line
  2430-2470) and `apply_group_stock_changes` (S3, lines 2608-2617) [C].
- Per entry: `record_pre_carve` (line 2373) inserts
  `prior_stocks[entry.id]` and, at the phantom slot,
  `prior_stocks[phantom_id]` (lines 2397-2404) [C]. Then `carve_entry`
  (line 2218), the playback stamp (removed by A), `push_checkpoint`
  (line 2151) [C].
- After the group: the tail phantom (lines 2783-2788), `finish_group`
  (meshes, deviations, line 2011), the S0 carry (lines 2806-2812) [C].
- After the loop: `snapshot_sources(request, &prior_stocks)`
  (`simulate.rs:2896-2897`) writes one `SourceStock` per snapshot, into
  `SimulationResult::prior_stock_sources` (field at `simulate.rs:815`) [C].

#### Where the prior stock of a rest operation is read

- `ProjectSession::snapshot_is_current` (`session/rest_stock.rs:243-254`):
  reads `self.simulation.prior_stocks` and `.prior_stock_sources`, then
  `source_is_current` (lines 260-331) [C].
- The generator: `session/compute.rs:2868-2872` reads the same two maps of
  `self.simulation`, gated by `snapshot_is_current` [C]. Generation reads
  nothing else of the simulation (search of `self.simulation` in
  `session/compute.rs` and `session/compute/*.rs`) [C].
- `refresh_source_pointers` (`rest_stock.rs:544-582`) updates the records
  of `self.simulation.prior_stock_sources` (line 577) [C].
- Other readers of `snapshot_is_current`: `generation_plan.rs:203`,
  `dependencies.rs:235` (edge state), `run_state.rs:270` (Waiting),
  `session/compute.rs:2773`, viz `controller/events/compute.rs:332`, viz
  `ui/toolpath_panel.rs:1428` [C].

#### Where feed modulation runs after a simulation

- Core: `run_simulation_memoized` line 346 →
  `apply_adaptive_feed_modulation` (`session/compute/simulation.rs:714`).
  It modulates each enabled result with samples in the trace (lines
  762-775), from the DRESSED path (lines 812-819) [C].
- Viz and MCP: `Command::AdoptSimulation` (`session/command.rs:2873-2925`)
  runs `modulate_simulation_trace` before `release_simulation` and
  `store_simulation` (lines 2917-2924) [C].

#### The viz plan (also the MCP `generate_all`)

- `plan_steps` (`rs_cam_viz/src/controller/events/compute.rs:1643-1660`)
  maps `Step::Simulate` to `PlanStep::SimulatePrefix { setup, upto }` [C].
  `GenerateAll` and MCP `mcp_start_generate_all` (line 1671; called by
  `app/mcp/generation.rs:1203`) append `PlanStep::SimulateAll` (line 1768)
  [C]. So MCP `generate_all` IS the viz plan.
- `PlanStep::SimulatePrefix` (compute.rs:1969-2001):
  `run_simulation_prefix(position, true)` (viz `events/simulation.rs:531`)
  → `build_simulation_groups` (the viz builder, filters
  `i <= setup_idx && tc.enabled`) → `submit_simulation_for_groups`
  (line 378): preflight, `release_for_new_run`, epoch stamp, submit to the
  analysis lane [C].
- The lane: `compute/worker.rs:1617-1645` runs
  `execute::run_simulation_with_phase` (`compute/worker/execute/mod.rs:114`)
  with the lane's `SimPrefixCache` [C].
- The drain adopts through `Command::AdoptSimulation`
  (`controller/events/compute.rs:937-951`) and fills the view (checkpoints,
  mesh, triage) [C].
- `PlanStep::SimulateAll` (compute.rs:2003-2026): `run_simulation_all(false)`.
  `finish_plan` (line 2048) clears the lane memo [C].

#### Every reader of `ProjectSession::simulation` that a plan simulation moves today [C]

A plan simulation releases and stores the simulation. So during the plan
each reader below reads the last plan simulation:

- `rest_stock.rs:244` (`snapshot_is_current`), `rest_stock.rs:577`
  (`refresh_source_pointers`), `session/compute.rs:2870` (the generator).
- `session/compute/measured.rs:59, 88, 160` (`sim_trace_is_fresh(_for)`,
  the measured reads).
- `session/compute/diagnostics.rs:770, 852, 875, 1502` (triage,
  diagnostics, `column_grid_cell_mm`).
- `session/compute/export.rs:227, 262` (the export warnings).
- `session/compute/simulation.rs:441, 505` (rough coverage).
- `result_provenance.rs:318` (`simulation_run`), and `simulation_runs`
  (+1 per plan simulation), so the modulated tags and the G-code header.
- `session/command.rs:3434-3445` (`Effects::simulation_cleared`).
- `session/mod.rs:2236` (`simulation_result`, the public read for CLI, MCP
  and viz).
- The epoch does NOT move: `release_simulation` does not bump it
  (`result_provenance.rs:333-343`) [C].
- Viz only: the view state (`release_for_new_run`, the adopt fills
  `state.simulation.results`, checkpoints, mesh, the deviations, the
  checks; `controller/events/compute.rs:790-880`) [C].

### 2.2 The one core door

#### Why one `&mut self` method is not enough [C]

The viz simulation runs on a worker lane. The lane holds a
`SimulationRequest` and no session (`compute/worker.rs:1617-1645`). The
result enters the session through a `Command` (`AdoptSimulation`). So the
door has three parts. The middle part is the one place with logic.

1. **Build**: the existing request builders. Core:
   `ProjectSession::simulation_groups` + `build_sim_request`. Viz:
   `build_simulation_groups` + the request in
   `submit_simulation_for_groups`. This is the accepted "one request, two
   builders" rule (`compute/CLAUDE.md`). No new builder.
2. **Run**: one free function in core.
3. **Store**: one new command row. Every surface stores through it.

#### The run part

New file `crates/rs_cam_core/src/compute/plan_carve.rs`:

```rust
/// The stock before `upto` carves, and its record. Only that.
pub fn carve_prior_stock(
    request: &SimulationRequest,
    upto: ToolpathId,
    cache: &mut PlanStockCache,
    cancel: &AtomicBool,
) -> Result<Option<PlanCarve>, SimulationError>;

pub struct PlanCarve {
    pub upto: ToolpathId,
    pub stock: Arc<TriDexelStock>,
    pub source: SourceStock,
    pub entries_carved: usize,
    pub entries_reused: usize,
}
```

- `Ok(None)`: the request holds no slot for `upto` (no entry with id
  `upto` and no phantom with id `upto`). The phantom scan latched on an
  earlier operation with no result. The caller records "nothing to carve",
  as the viz does today for an empty request.
- `stock`: the group stock at the slot of `upto`. The slot is the entry
  with `entry.id == upto` (a stale result that regenerates), or the
  phantom `(k, upto)` of `SimGroupEntry::phantom_prior_stock`, with
  `k == toolpaths.len()` the tail.
- `source`: `snapshot_sources(request, &HashMap::from([(upto,
  Arc::clone(&stock))]))` (`compute/source_stock.rs:204`). The function
  writes a record only for a key in the map [C, lines 218-247]. So the
  record is the one that a full simulation of the same request writes.
  Reuse it. Do not write a second walk.
- The model mesh, the kinematics, the rpm, the rapid feed and the display
  stride of the request are not read.

#### The caller-owned running-stock cache

`SourceStock` holds the cell, each carved toolpath by `carve_digest`
(geometry only) and each stock change by its effect digest
(`source_stock.rs:176-191`, `52-61`, `79-85`) [C]. It does NOT hold the
tool, the group frame or the stock-change model identity. **The lead must
know this gap.** The cache key adds them. It reuses the existing helpers
of `sim_prefix.rs`:

```rust
pub struct PlanStockCache {            // in compute/plan_carve.rs
    state: Option<PlanCarveState>,     // one slot, as SimPrefixCache
    stats: PlanCarveStats,             // lookups, hits, entries_reused, misses by reason
}

struct PlanCarveState {
    cell_bits: u64,                    // request.resolution
    stock_bbox_bits: [u64; 6],
    steps: Vec<CarveStepKey>,          // the walk so far, in request order
    resume_group: usize,
    resume_entry: usize,               // entries of resume_group already carved
    group_stock: TriDexelStock,        // the running stock of resume_group
    carry: Option<CarrySource>,        // S0 (compute/stock_carry.rs:90)
}

enum CarveStepKey {
    Group { scalar: u64, lateral: bool },          // hash_group_scalar (sim_prefix.rs:584)
    StockChange { entry: StockChangeEntry,         // source_stock.rs:79
                  sources: Vec<StockChangeSourceKey> }, // sim_prefix.rs:281
    Carve { id: ToolpathId, output: u64,           // carve_digest
            tool: u64,                             // hash_tool (sim_prefix.rs:460)
            drill: Option<Weak<DrillOp>> },        // identity, as EntryKey
}
```

- `hash_group_scalar`, `hash_tool` and `StockChangeSourceKey` are private
  to `sim_prefix.rs` today. Make them `pub(crate)`. Do not copy them.
- `hash_group_scalar` hashes the stock changes too. That is redundant with
  the `StockChange` steps and is harmless.
- The drill op is keyed by `Weak` identity [I]. The modulation pass keeps
  the drill `Arc` (`session/compute/simulation.rs:936-937`) [C]. A content
  digest of `DrillOp` would be better. No such digest exists today.
- A lookup is a hit when `cell_bits`, `stock_bbox_bits` and every item of
  `state.steps` equal the request's walk, in order, as a prefix. The
  request walk is built by the same function that the carve uses.
- `take` on lookup, as `SimPrefixCache::take_match`. The carve puts the new
  state back at the slot of `upto`.
- The cache belongs to the caller: the CLI walk holds one, the viz
  analysis lane holds one beside `sim_prefix_cache`
  (`compute/worker.rs:1053`). `finish_plan` clears both.

#### The store part: a new session slot

- **Today the snapshot lives only in `ProjectSession::simulation`**
  (`SimulationResult::prior_stocks` and `prior_stock_sources`) [C].
- **The plan carve cannot write that slot.** Writing it means storing a
  `SimulationResult`, which `snapshot_is_current` and every reader of
  2.1 then see. Constraint 3 forbids it.
- New field on `ProjectSession` (`session/mod.rs`, beside `simulation`):

  ```rust
  /// P2: the prior stocks that plan steps carved. Not a simulation.
  pub(crate) plan_stocks: HashMap<ToolpathId, PlanSnapshot>,
  pub struct PlanSnapshot { pub stock: Arc<TriDexelStock>, pub source: SourceStock }
  ```

  Add it to the two literals (`session/mod.rs:2042`,
  `session/project_file.rs:2033`). Do not save it. `Clone` copies an `Arc`.
- New command row `Command::AdoptPlanStock(AdoptPlanStockArgs { upto,
  stock, source })` in `session/command.rs` (the registry macro near line
  900, and the arm). The arm:
  1. refuses when `source_is_current(upto, &source)` fails (a carve that
     lands after an edit);
  2. inserts into `plan_stocks`;
  3. returns `Effects` with an empty stale set. It does not touch
     `simulation`, `simulation_epoch` or `simulation_runs`.
  `command_registry_completeness` needs the row.
- Clear `plan_stocks` in `release_simulation` and in `drop_simulation`
  (`result_provenance.rs:340`, `mutation/toolpath.rs:1350`). Neither
  bumps anything new. `drop_simulation` has 21 callers, all edit doors
  (`result_provenance.rs`, `rest_stock.rs:628`, `mutation.rs`,
  `mutation/config.rs`, `mutation/entities.rs`, `mutation/toolpath.rs`).
  The adopt of a generation result does not call it: the doc of
  `invalidate_output_dependents_of_set` says "it clears the simulation,
  which an edit owes and a completion does not"
  (`mutation/toolpath.rs:496-498`) [C]. An edit cancels a plan in the
  viz (`controller/CLAUDE.md`), and the CLI walk makes no edit. So no
  clear runs between `AdoptPlanStock` and the generator's read of `upto`
  [C + I]. Today the same clear drops the simulation snapshot, so the
  behaviour is the same. So the closing simulation frees the plan grids before
  its heavy run. A plan that stops halfway leaves `simulation` as it found
  it (constraint 3). It can leave plan stocks, which the read rule judges.
- `refresh_source_pointers` (`rest_stock.rs:577-581`) also refreshes the
  records of `plan_stocks`.

#### The one read rule (constraint 4)

One private lookup serves the three read sites:

```rust
/// The snapshot of `id` whose record is current: the simulation's, else
/// the plan's. The rule is `source_is_current`; no second rule.
fn current_prior_snapshot(&self, id) -> Result<(&Arc<TriDexelStock>, &SourceStock), SnapshotMiss>
```

- It tries `self.simulation` (`prior_stocks[id]`, `prior_stock_sources[id]`)
  with `source_is_current`. If that is not `Ok`, it tries `plan_stocks[id]`
  with `source_is_current`. Else it returns the miss of the simulation
  pair if it exists, else of the plan pair, else `Missing`.
- `snapshot_is_current` (`rest_stock.rs:243`) becomes
  `self.current_prior_snapshot(id).map(|_| ())`.
- The generator (`session/compute.rs:2868-2872`) takes `prior_stock` and
  `source_stock` from the lookup, only when
  `tc.stock_source.reads_machined_stock()`.
- When both pairs are current, the sentry of 2.5 proves them equal.

#### The core convenience for the CLI

```rust
impl ProjectSession {
    pub fn carve_plan_stock(
        &mut self,
        upto: ToolpathId,
        opts: &SimulationOptions,
        cancel: &AtomicBool,
        cache: &mut PlanStockCache,
    ) -> Result<Option<PlanCarveReport>, SessionError>;
}
```

In `session/compute/simulation.rs`, beside `run_simulation_memoized`:
`simulation_groups(opts)`, `resolution_mm(opts.resolution)`,
`build_sim_request(.., model_mesh: None, ..)`, `carve_prior_stock`, then
`self.apply(Command::AdoptPlanStock(..))`. It must not call
`release_simulation`, `store_simulation` or `modulate_simulation_trace`.
It must poll `cancel`.

### 2.3 The carve route

The carve uses `TriDexelStock::simulate_toolpath_with_lut_cancel`
(`dexel_stock/simulation.rs:67`, a wrapper of `replay_moves`, line 135).
The LUT is the one `carve_entry`'s caller builds:
`tool::body::cut_table(entry.tool, LUT_SAMPLES)` (`run_simulation_memoized`
loop, `simulate.rs:2674-2677`) [C]. The direction is
`StockCutDirection::FromTop` for every per-setup stock, lateral included
(`simulate.rs:2626`) [C].

What the full simulation does to the stock, and what the carve must do:

| Step | Where [C] | Changes prior-stock bits? | The carve |
|---|---|---|---|
| Group start: fresh block, S0 carry, fresh lateral | `group_start_stock`, `simulate.rs:2430` | yes | MUST. Reuse it: change its `run: &PrefixState` parameter to `carry: Option<&CarrySource>` (it reads only `run.carry`, line 2447). |
| S3 stock changes | `apply_group_stock_changes`, `simulate.rs:2608-2617` | yes | MUST, with no global stock (after A). Reuse the function. |
| S0 carry update after a Z-axis group | `simulate.rs:2806-2812` | yes, for later groups | MUST. A lateral group is not a source (`group_is_lateral`, `stock_carry.rs:102`). |
| Stamp of a milled entry | `carve_entry` → `simulate_toolpath_with_lut_metrics_rapid_checked` | yes | MUST, by the non-metric route. |
| End of the replay record | metric route calls `end_toolpath` (`dexel_stock/simulation.rs:485`); `replay_moves` does not (lines 145-283) | not the rays [I]; the record (`toolpath_cells`, `toolpath_pools`) stays in the grid | MUST end the record after each entry. Two reasons: (a) a clone of the stock copies the record (memory); (b) a range replay keeps a record that it finds when the record has the ray count (`dexel_stock/simulation.rs:166`), so a stock with a left record behaves differently from the metric stock under a later range replay (the viewer scrub). Single stamps end the record first (`dexel_stock/mod.rs:232, 251`), so they are not the reason. Needs a `pub(crate)` door on `TriDexelStock` that calls `ensure_grid(dir).end_toolpath()`. That file is in `dexel_stock/`: coordinate with its owner. |
| `Retract` linear feed | non-metric stamps it; metric skips it (`dexel_stock/simulation.rs:213-218`) | yes, if one exists | Nothing. `retract_intent_move_type_census_w6` holds that no generator emits one (`HANDOVER.md` 7.4). The P2 sentry depends on it: name it in the sentry doc. |
| Drill entry (analytic) | `carve_entry` drill arm: `apply_drill_op(drill, env.direction)` (`simulate.rs:2226-2251`) | yes | MUST. Call the same `apply_drill_op`. Factor the drill arm out of `carve_entry` into one function that both call. Skip the flute overreach and the drill samples. |
| Empty or one-move entry | both routes return at `moves.len() < 2` (`simulation.rs:145`, `464`) | no | Same result. |
| Prior-stock insert, phantom insert, tail phantom | `record_pre_carve` (`simulate.rs:2397-2404`), `simulate.rs:2783-2788` | this IS the output | The carve takes the stock at the slot of `upto` only (2.2). |
| Rapid collision pre-pass (drill) | `record_pre_carve`, `simulate.rs:2413-2421` | no | skip |
| Contact checks and their flushes (`WalkChecks`) | `carve_entry`, `simulate.rs:2291-2340` | no: banded and serial give equal grids (`dexel_stock/simulation.rs:121-123`) | skip |
| Obstacles | `group_obstacle_views(request)?`, `simulate.rs:2485`, `2929` | no | Call it once at the start [I], so the carve refuses an obstacle that does not resolve, as the plan simulation of today does. |
| Checkpoints, meshes, deviations, playback twin, samples, drill metrics, triage | `push_checkpoint`, `finish_group`, `stamp_playback_stock` | no | skip (constraint 2) |
| Cut direction of the group | `group.direction`, `local_to_global.cut_direction()` | no: the per-setup stock is `FromTop` | skip |
| Stamp dispatch | metric: `stamp_dispatch` (`Auto` → swept); non-metric: `playback_dispatch` | Playback equals `MetricAuto` bit for bit (`a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan.rs:306`) [C]. `PerStamp` and `WholeToolpath` differ by up to 0.31 mm (lines 265-271) | Risk R3. |

The carve loop is new code in `compute/plan_carve.rs`. Each decision in
it calls a function of `simulate.rs` (`group_start_stock`,
`apply_group_stock_changes`, the drill arm, `group_is_lateral`,
`group_obstacle_views`). The carve copies no decision.

### 2.4 Feed modulation

#### What changes

Today each plan simulation modulates the toolpaths that it simulated, and
stores the run. With P2 only the closing simulation modulates. The
observables:

| Observable | Code [C] | Moves? |
|---|---|---|
| The G-code header "(feeds: capped from simulation run N, no feed raised)" | `EmittedFeeds::stage_statement`, `session/emitted_feeds.rs:384-407`; run from `ResultProvenance::Modulated::simulation_run` | YES. Today toolpath k names run k (`base_e2089b491/job.nc:12, 1427, 21939, 71997`) [M]. With P2 the closing simulation is the only stored run: run 1 (`simulation_runs` starts at 0, `session/mod.rs:2042`). So toolpaths 2, 3 and 4 name run 1. OR5 allows a header comment that names the run. |
| The feed words of the G-code | `apply_adaptive_feed_modulation` | NO on this job [M + C]; see below. |
| Time-weighted report numbers of the earlier toolpaths | each sample has `segment_time_s = len / feed × 60` with the feed of the stamped path (`dexel_stock/simulation.rs:1182, 1644`; `stamping.rs:2556`) [C] | YES for `average_engagement`: today the closing simulation stamps the modulated paths of toolpaths 1-3; with P2 it stamps the dressed paths. The shift of that number with and without modulation is 0.1065 against 0.0991 (`HANDOVER.md` 7.6) [M]. The cutting, air and low-engagement seconds and `average_mrr_mm3_s` [I]: with a `machine.kinematics` block the re-time rebases them from the modulated feeds (`session/compute/simulation.rs:995-1112`), so they can stay; without the block they move. `compare_runs.py --allow-reports` decides. |
| `ResultProvenance` tags (run, source) | lines 881-955 | The run number, as above. |

#### Can the feed words of an EARLIER toolpath differ?

No, on this job. The proof:

1. Generation reads no feed of another toolpath. It reads only
   `prior_stocks` and `prior_stock_sources` of the simulation
   (`session/compute.rs:2868-2872`) [C]. The carve reads no feed
   (`source_stock.rs:28-31`) [C], and `carve_digest` excludes the feed
   (`source_stock.rs:146-172`) [C]. So the toolpath of each operation is
   the same with or without the plan modulation.
2. Each modulation starts from the DRESSED path, never from the slot
   (`session/compute/simulation.rs:807-819`, P32) [C]. So "idempotent"
   is not the question. The output is a function of the dressed path and
   the trace samples of THAT toolpath (`modulate_annotated_against_trace`,
   `session/compute.rs:2191-2194` filters by `toolpath_id`) and the band
   (max `axial_engagement_mm`, `tool_load/mod.rs:308-320`).
3. The per-sample caps read geometry only: `arc_engagement_radians` and
   `axial_engagement_mm` (`Engagement::from_sample`,
   `feeds/engagement.rs:236-266`; `deflection::sample_engagement`,
   `tool_load/deflection.rs:176-196`) [C]. The per-move means are
   weighted by `segment_time_s` (`session/compute.rs:2201`), which reads
   the stamped feed. One move has one feed. So the weights of one move
   scale by one constant, and the mean is equal in real arithmetic. In
   `f64` it can differ in the last bits [I]. The means feed only the zero
   test, the ContourSpiral planner floor and the fallback of a move with no
   sample (`sample_coalesce.rs:30-37`) [C].
4. **The measured check [M + C].** Rule B5 keeps a modulated slot and its
   run number only when the new run gives the same feed bits
   (`same_feeds`, `session/compute/simulation.rs:881-893`, `1192-1197`).
   The header shows that toolpath k keeps run k after the closing run 4.
   So the closing run of today (toolpaths 1-3 stamped at modulated feeds)
   gave the same feed bits as run k. Run k stamped toolpath k at its
   DRESSED feed, on the same prior stock: toolpath k was the last entry,
   and it was not yet modulated. The closing run of P2 stamps every
   toolpath at its dressed feed on the same prior stock. So P2 gives
   toolpath k the input of run k, and run k gave the feeds that the G-code
   holds today. Toolpath 4 is the last entry in both designs: its input
   does not change.
5. A different job could expose the last-bit case of point 3. The G-code
   check of `compare_runs.py` catches it (any cutting line).

**Answer: P2 can keep the G-code feed words byte-equal.** The header run
numbers move (allowed). The time-weighted report numbers move. OR5 is "no"
for that case. **So P2 ends as `planning/sim_perf_2026-12-09/P2.patch` and
a report, as `HANDOVER.md` 7.6 says.** A later operator ruling decides
whether to commit it.

### 2.5 The sentry

New file `crates/rs_cam_core/tests/a_plan_carve_is_the_simulated_prior_stock_p2.rs`.

Claim: for each fixture and each rest operation `upto`, the prior stock
of `carve_prior_stock` equals `SimulationResult::prior_stocks[upto]` of
`run_simulation_memoized` (memo `None`) on the same request, ray for ray,
by bits. The records are equal too (`SourceStock: PartialEq`).

Helpers to reuse:

- `ray_bits` and `compare` of
  `tests/a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan.rs:110-139`.
  They are local to that file. Move them to `tests/common/` (for example
  `common/stock_bits.rs`) and extend `ray_bits` to the x and y grids when
  they exist (a lateral group).
- The chain builder of `tests/rest_stock_identity_g_restres.rs`
  (`chain`, line 89; `generate`, line 139; `simulate_at`, line 124). It is
  local to that file. Move `chain` to `tests/common/session.rs` or copy
  the five lines that call the shared `common::session` builders.
- The request builders of `tests/stock_carries_across_setups_s0.rs`
  (`request`, line 171), `tests/stock_changes_apply_to_the_stock_s3.rs`
  and `tests/lateral_scrub_playback_stock_g_lateralscrub.rs`.
- `common::op_fixtures::generated_op` for a drill and a sloped finish.

The restres fixtures are flat 2D pockets with a D6 end mill at a 1 mm cell
[C, lines 25-28, 60-62]. The F5 test has one flat tool and no arcs
[C, lines 275-292]. Neither covers the risk. The sentry needs these
fixtures:

1. the restres chain (pockets, 1 mm cell), with 1, 2 and 3 rest operations;
2. a ball and a bull nose on a sloped finish, at a fine cell (0.25 mm);
3. a path with G2/G3 arcs;
4. a drill entry (analytic removal) before a rest operation;
5. a Top and Bottom pair (S0 carry), with a whole and a fractional extent;
6. a setup with a stock change (S3: one add, one remove);
7. a lateral group;
8. a rest operation that has a stale result (the slot is its entry, not a
   phantom);
9. a resume: carve 1 then 2 with one `PlanStockCache`, and assert
   `entries_reused > 0` and the same bits as a cold carve (the non-vacuity
   anchor of the cache);
10. a cache miss: change one carved toolpath's moves, the tool, the frame or
    a stock change, and assert a miss.

Injections (red once, then restore): leave out `end_toolpath` (assert the
record is empty on the produced stock); leave out the S3 apply; leave out
the S0 carry; drop the tool from the cache key.

A second test: the plan walk with the carve gives the same results
(`carve_digest` of each result) as the walk with full simulations, on the
restres chain.

### 2.6 The edit list, in order

Do P0 first, as its own commit. Then:

1. `compute/sim_prefix.rs`: `hash_tool`, `hash_group_scalar`,
   `StockChangeSourceKey` to `pub(crate)`. No logic change.
2. `compute/simulate.rs`:
   - `group_start_stock`: take `carry: Option<&CarrySource>`; the one
     caller passes `run.carry.as_ref()`.
   - Factor the drill arm of `carve_entry` into
     `pub(crate) fn carve_drill_entry(group_stock, drill, direction)`;
     `carve_entry` calls it, then records its metrics.
   - `group_obstacle_views` (`simulate.rs:2929`, private) to `pub(crate)`.
   Gate: `sim_prefix_memo_s5`, the 6.1 nets; `compare_runs.py` IDENTICAL.
3. `dexel_stock/` (coordinate with its owner): a `pub(crate)` door that
   ends the replay record of the grid of a direction.
4. New `compute/plan_carve.rs`: `PlanStockCache`, `PlanCarve`,
   `carve_prior_stock`, the walk key. Register it in `compute/mod.rs` and
   in `compute/CLAUDE.md` (file map, sentry).
5. The sentry of 2.5. It must be green before step 6.
6. `session/mod.rs` and `session/project_file.rs`: the `plan_stocks` field.
   `session/command.rs`: `Command::AdoptPlanStock` and its arm.
   `session/result_provenance.rs` (`release_simulation`) and
   `session/mutation/toolpath.rs` (`drop_simulation`): clear
   `plan_stocks`. `session/rest_stock.rs`: `current_prior_snapshot`,
   `snapshot_is_current` through it, `refresh_source_pointers`.
   `session/compute.rs:2868-2872`: the generator reads the lookup.
   `session/compute/simulation.rs`: `carve_plan_stock`.
   `session/CLAUDE.md`: the new slot and the read rule.
7. `rs_cam_cli/src/project.rs:627-660`: `Step::Simulate` calls
   `session.carve_plan_stock(upto, &sim_opts, cancel, &mut plan_cache)`.
   Keep the blocked and `skip_current` skips. Keep the error map of lines
   653-656 (`crate::memory_budget::over_budget(guard)`) on the carve call.
   Count carves apart from simulations (a new `PlanWalk` field and log
   field). The closing simulation (lines 713-732) does not change
   (constraint 7).
   The other CLI simulation calls are not plan steps and do not change
   [C]: `smoke.rs:835, 877` (`run_simulation`, a priming pass before an
   added op), `rough_score.rs:710` (`run_simulation`). `variants.rs` uses
   the `project` walk (`PlanWalk`, lines 1091-1092), so it gets the carve
   through step 7. The only `Step::Simulate` consumer in the CLI is
   `project.rs:575, 627` [C].
8. Viz (2.7).
9. Tests that must change:
   - `rs_cam_viz/src/controller/tests/generate_all_plan_g_genplan.rs:178`
     asserts `controller.compute.simulations == 3`. It becomes 1
     simulation and 2 carves. The mock compute
     (`controller/tests/mod.rs:642-712`) needs a carve counter and a
     carve submit.
   - `rs_cam_viz/src/controller/tests/setup_only_plan_g_setuponly.rs` and
     `rest_sim_reads_core_results_g_reststale.rs`: read them; a step that
     waits for a simulation result now waits for a carve result.
   - `rs_cam_cli/tests/variants_share_one_prefix.rs` and
     `rs_cam_cli/src/variants.rs:179-180, 1091-1092`: `sim_memo_*` fields.
     Check whether a test asserts a simulation count.
   - `the_adopt_modulates_as_run_simulation_does_f115`,
     `feed_modulation_has_three_modes_p32`: no change expected [I]; they
     run full simulations.
   - `a_plan_resimulates_after_an_upstream_change_w1_5b` has its own walk
     with `run_simulation` (lines 176-194). It stays valid. Add one arm
     that walks with the carve.
   - `generation_plan_is_the_edge_walk_w0b` and
     `fresh_generation_ignores_simulation_b19`: they plant a
     `SimulationResult` with `prior_stocks`. They stay valid; the lookup
     reads the simulation first.

#### Risks and stop rules

| Id | Risk | Stop rule |
|---|---|---|
| R1 | The carve and the metric route differ on a fixture of 2.5 (arcs, slope, ball, drill). | Constraint 6: keep the metric route for the carve (`simulate_toolpath_with_lut_metrics_rapid_checked`, samples dropped, `checks: None`) and report the smaller gain. Do not change a kernel to make the bits agree. |
| R2 | A `Retract` linear feed reaches the carve. | The census sentry holds it. If it goes red, stop P2 and report. |
| R3 | `RS_CAM_STAMP_DISPATCH` names `per_stamp` or `whole_toolpath`. The metric stock then differs from the non-metric one. | The carve refuses (or falls back to the metric route) when the resolved dispatch is not `Auto`/swept. State it in the doc of `carve_prior_stock`. |
| R4 | The plan slot and the simulation slot both hold a current snapshot that differ. | The sentry forbids it. If a reader shows two answers, stop and report. |
| R5 | `compare_runs.py` shows one cutting G-code line that differs. | P2 is wrong: find the toolpath, compare its feeds against run k of the baseline, fix or stop (`HANDOVER.md` 7.6). |
| R6 | A report number moves (expected, 2.4). | OR5 "no": save `P2.patch`, restore the paths, list every moved number in `P_REPORT.md` with its reason. |
| R7 | The carve key misses a stock input (a new field of `SimGroupEntry` or `SimToolpathEntry`). | Build the key by destructuring, `..`-free, as `hash_entry_scalar` does (CMP-22). A new field then does not compile. |
| R8 | Memory: `plan_stocks` holds k grids until the closing simulation releases it. | Today a plan simulation holds a prior stock per entry plus checkpoints. k grids is less. If the 8G scope stops a run, prune at `AdoptPlanStock` the entries whose consumer holds a result, and report. |
| R9 | `dexel_stock/` is dirty from another session at step 3. | Do steps 1, 2 and 4-6 with a local end of the record through an existing public door if one exists; else wait, as `HANDOVER.md` 4 says. |

### 2.7 The viz and MCP twins

They hold no carve logic. The MCP `generate_all` runs the viz plan
(2.1), so one change covers both [C].

The viz generation reads its prior stock through core [C]:
`submit_toolpath_compute` (`controller/events/compute.rs:238`) checks
`snapshot_is_current` (line 332), then asks core for
`Job::GenerateToolpath` (line ~365). `Job::GenerateToolpath` calls
`start_generate_toolpath` (`session/command.rs:3381-3383`), which calls
`capture_generate_handle` (`session/compute.rs:2827`), which holds the read
at lines 2868-2872. The view's `prior_stocks` (`compute.rs:832`) feeds the
viewer only. So the viz needs no extra read edit.

1. `rs_cam_viz/src/compute/worker.rs`: a new `AnalysisRequest::PlanCarve
   { core: SimulationRequest, upto: ToolpathId }`, a lane-held
   `Arc<Mutex<PlanStockCache>>` beside `sim_prefix_cache` (line 1053),
   and the lane arm: `rs_cam_core::compute::plan_carve::carve_prior_stock(
   &core, upto, &mut cache, guard.flag())`, then
   `ComputeMessage::PlanCarve(..)`. Keep the budget guard and the
   catch_unwind of the simulation arm. `clear_sim_prefix_cache` also
   clears the plan cache (or add `clear_plan_carve_cache` to the trait in
   `compute/mod.rs:500-522`).
2. `rs_cam_viz/src/controller/events/simulation.rs`: a new
   `submit_plan_carve(setup_idx, upto) -> bool`. It calls
   `build_simulation_groups` with the SAME filters as
   `run_simulation_prefix` (line 531; the module doc rule of 2.1) and
   builds the core request as `submit_simulation_for_groups` does
   (lines 393-429; factor that part out). It does NOT call
   `release_for_new_run`, does not raise `pending_upload` and does not
   stamp the epoch: the view simulation stays (constraint 3).
   Memory: the machine has no swap. The simulation preflight
   (`SimulationNeed::of_request`, lines 438-446) estimates checkpoints and
   meshes that the carve does not build, so it over-counts the carve. Run
   the carve under the lane's budget guard (as the simulation arm does,
   `compute/worker.rs:1620`), and add a carve preflight of
   `PlanCarve` grids: the running grid, the carry and one produced
   snapshot, three grids of `SimulationLoad` dexel bytes per cell [I].
   Until that estimate exists, call the simulation preflight: it refuses
   more than it must, never less.
3. `rs_cam_viz/src/controller/events/compute.rs:1969-2001`:
   `PlanStep::SimulatePrefix` calls `submit_plan_carve`. The drain of
   `ComputeMessage::PlanCarve` applies `Command::AdoptPlanStock` through
   `AppController::apply` (F096), then `record_step_outcome`. `Ok(None)`
   records `Skipped("there was nothing to carve")`. A refusal of the adopt
   (a stale record) records the refusal; the next Generate step then
   finds no current snapshot and counts `not_ready`, as today.
4. `PlanStep::SimulateAll` does not change. `run_simulation_all(false)`.
5. The plan summary: `plan.simulations` counts only the closing run; add
   `plan.carves`. The MCP reply and the GUI line read it; add no new panel
   text.

---

## 3. Facts the lead should know

- [C] The viz builder passes the session's mesh `Arc` with no
  translation (`rs_cam_viz/src/controller/events/simulation.rs:395-400`).
  The core builder translates it by the stock origin
  (`session/compute/simulation.rs:270-277`). So the viz memo key can hit
  with modulation off. The two deviation frames can differ too. P2 does
  not read the mesh. This design did not check the deviation frame
  further.
- [C] The CLI closing simulation passes `SimMemo { store: true }`
  (`project.rs:720-723`). With P2 nothing reads that snapshot, but the run
  still clones the running state at its last entry (`simulate.rs:2756-
  2771`). `memo: None` is byte-identical (`session/compute/simulation.rs:
  241`). A change to `store: false` is a separate, small item. It is
  outside constraint 7 only by name.
- [C] The core builder walks every setup; the viz prefix builder stops
  after `setup_idx` (`stop_after_setup`). The carve stops at `upto` in
  both, so the produced stock is the same [I: the sentry checks it on the
  Top and Bottom fixture].
