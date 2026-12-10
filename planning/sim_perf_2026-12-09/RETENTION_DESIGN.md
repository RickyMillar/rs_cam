# Retention design: a run that does not scrub keeps only the stocks a reader needs

Date 2026-12-10. Replaces item R2 (operator ruling 2026-12-10). Read-only design; no code changed.
Units: GiB. STATUS.md "GB" values are VmRSS kB x 1e-6 (M KiB); 18.3 "GB" = 17.47 GiB.

## 1. Recommendation (five lines)

1. Premise check: retention frees 9 of 25 held grids on wanaka (2.59 GiB of 17.47, 15 %) without a run book, 7 grids (2.01 GiB) with one. That pays, but it does not explain the peak.
2. The account explains only 70 to 79 % of the peak and does not explain the first 31 s (+9.51 GiB). Do edit 0 (a per-group live-memory log) first; stop rule S1 reads it.
3. Edit 1 (free, separate): clear the CLI `PlanStockCache` before the closing simulation. It holds 1 to 2 grids (0.29 to 0.58 GiB on wanaka).
4. Then add `StockRetention` (`KeepAll` for the GUI, `Readers(KeptGrids)` for the CLI `project`). One function computes the kept grid slots; the run and both preflights read it.
5. Every checkpoint record stays; only its stock is absent (`CheckpointStock::Dropped`). No output bit changes. Expected wanaka peak 14.3 to 14.6 GiB (no run book), 14.9 to 15.2 GiB (run book).

## 2. The decided design

### 2.1 The unit is the grid slot, not the checkpoint

A group with n entries holds n + 1 grids [C: `compute/simulate.rs` `record_pre_carve`, `push_checkpoint`]:
`GridSlot::Start` (before entry 0) and `GridSlot::After(k)` for each entry k.
The prior stock of entry k + 1 and the checkpoint of entry k share the grid `After(k)` (M3, one `Arc`).
The phantom prior stock shares the slot before its position (`record_pre_carve`, `Arc::clone`).
R2 lesson [C: `R1_R2_DESIGN.md` 248-433]: a dropped checkpoint frees nothing while the prior of k + 1 holds the same `Arc`.
So the kept set names grid slots. It never names a checkpoint or a prior stock alone.

### 2.2 Types (new file `crates/rs_cam_core/src/compute/stock_retention.rs`)

```rust
/// What a surface keeps after the run. The surface chooses; the run obeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StockKeep {
    /// The GUI: the scrub reads every checkpoint. The current behaviour.
    #[default]
    Scrub,
    /// A surface that does not scrub. `run_book`: the surface writes a run book.
    Readers { run_book: bool },
}

pub enum GridSlot { Start, After(usize) }

/// The resolved retention of one request.
pub enum StockRetention {
    KeepAll,
    Readers(KeptGrids),
}

/// Per group: one `bool` per slot; index 0 = `Start`, index k + 1 = `After(k)`.
pub struct KeptGrids { groups: Vec<Vec<bool>> }

/// The facts of one carved entry that decide retention.
pub struct RetentionRow {
    pub id: ToolpathId,
    pub tool_id: Option<ToolId>,
    /// `StockSource::reads_machined_stock` (compute/config.rs 24-29).
    pub reads_prior: bool,
    /// The coverage reading reads its checkpoint (`is_coverage_rough`).
    pub reads_checkpoint: bool,
}

/// The rows of one group in carve order, and the phantom slot
/// (`SimGroupEntry::phantom_prior_stock`).
pub struct RetentionGroup { pub rows: Vec<RetentionRow>, pub phantom_at: Option<usize> }

/// THE rule. The only place that decides which slot is kept.
pub fn kept_grids(groups: &[RetentionGroup], keep: StockKeep) -> StockRetention;

impl StockRetention {
    pub fn holds(&self, group: usize, slot: GridSlot) -> bool;  // KeepAll -> true
    pub fn held_grids(&self) -> u64;                            // KeepAll -> sum of n + 1
}
```

`StockRetention::KeepAll` stores the slot counts, so `held_grids` needs no argument.

The rule of `kept_grids` for `Readers { run_book }`, per group of n rows:

| Slot | Kept when (any one) |
|---|---|
| `Start` | row 0 `reads_prior`; `phantom_at == Some(0)` |
| `After(k)` | row k `reads_checkpoint`; row k + 1 `reads_prior`; `phantom_at == Some(k + 1)`; k = n - 1 (group tail: the carry and `variants.rs:783`); `run_book` and `tool_id` of row k + 1 differs from row k |

The run-book term copies the segment rule of `export/runbook/mod.rs` 403-427 (a new segment when the tool id changes) and `export/runbook/scene.rs` 80-86 (the checkpoint of the last op of each segment). The last segment ends at the tail, which the tail term keeps.

### 2.3 One owner for each rule

| Rule | Owner | Readers |
|---|---|---|
| Which slot is kept | `stock_retention::kept_grids` | the run, both preflights |
| The facts of one entry | `ProjectSession::retention_row(&ToolpathConfig) -> RetentionRow` (new, `session/compute/simulation_preflight.rs`). `is_coverage_rough` moves here from `session/compute/simulation.rs:618`; `rough_coverage_for_run` calls it | `build_sim_request`, `plan_simulation_need` |
| The policy of a surface | `SimulationOptions::keep: StockKeep` (`session/mod.rs:1685`); `Default` = `Scrub` | CLI `project` sets `Readers` through `PlanWalkOptions::keep` |
| The resolved set of a run | `SimulationRequest::retention: StockRetention` (`compute/simulate.rs:414`) | `record_pre_carve`, `push_checkpoint`, `SimulationNeed::of_request`, `SimPrefix` snapshot bytes |
| The recorded prior ids | `SimulationResult::prior_stock_ids: BTreeSet<ToolpathId>` (new) | `snapshot_sources` |
| The bytes of the held grids | `SimulationLoad::held_grids` x `held_grid_bytes` (`budget/estimate.rs` 71) | formula R |

### 2.4 The run (`compute/simulate.rs`)

- `record_pre_carve`: insert the id (and the phantom id) into `run.prior_stock_ids` always. Make and insert the `Arc` only if `request.retention.holds(g, slot)`.
- `push_checkpoint`: always push the `SimCheckpointMesh` record with the same `boundary_index`. Clone `group_stock` only if the slot is kept. Return `carried = None` when it is not kept.
- `SimCheckpointMesh::mesh_stock: Arc<TriDexelStock>` becomes `stock: CheckpointStock`:
  `enum CheckpointStock { Held(Arc<TriDexelStock>), Dropped }` with `fn held(&self) -> Option<&Arc<TriDexelStock>>`.
  The compiler lists every reader. The indices, `run.checkpoints.len()` (`sim_prefix.rs` marks) and `checkpoints.first()` (`ui/sim_timeline.rs:45`) stay valid.
- `snapshot_sources(request, &prior_stock_ids)` (`compute/source_stock.rs:204`) reads the id set, not the map (today it tests `prior_stocks.contains_key`, lines 222 and 232). The `prior_stock_sources` bits stay the same.
- The tail is always kept, so the carry (`stock_carry.rs:87`) always holds an `Arc`.

### 2.5 The memo and the preflight

- `GlobalKey` (`sim_prefix.rs:922`) adds `keep: StockKeep` (the policy, not the resolved set). The destructure in `GlobalKey::of` makes this compiler-held. A resumed prefix can hold a superset (its old tail). That changes no output bit. The CLI `project` uses the memo only in the closing simulation (`sim_cache`, `project.rs` 630, 750, 784), so the CLI never mixes policies in one cache.
- `SimulationLoad` replaces the two terms "E x dexel + G x dexel" with `held_grids x dexel`. Under `KeepAll`, `held_grids` = E + G, so the GUI number does not change.
- `SimulationNeed::of_request` reads `request.retention.held_grids()`.
- `plan_simulation_need(last_setup, keep: StockKeep)` (`simulation_preflight.rs:49`, new parameter) builds rows with `retention_row` over the enabled configs and calls `kept_grids`. It counts every enabled rest op, so its count is >= the run count (a safe upper bound).
- The stored S5 snapshot: `SimPrefixSnapshot::estimated_bytes_with` (`sim_prefix.rs:1225`, read by `SimPrefixCache::admits` 1547) and `SimulationLoad::prefix_snapshot` count `Held` stocks only.
- `PlanStockCache` (P2 carve, `plan_carve.rs` 118-158) does not read the retention. A plan carve keeps its prior stock as now.

### 2.6 The surfaces

- GUI and MCP (`rs_cam_viz`): every request builder sets `StockRetention::KeepAll` through `StockKeep::Scrub`. The scrub is unchanged.
- CLI `project`: `PlanWalkOptions::keep` (new field, `project.rs:458`) = `StockKeep::Readers { run_book: emit_gcode.is_some() }` at `project.rs:1285`. `run_generation_plan_under` copies it into `sim_opts` (`project.rs:601`).
- CLI `rough_score.rs:235`, `variants.rs:1080`, `variants.rs:1318`, `smoke`: `StockKeep::Scrub` in this item (Q4).
- No legacy path: no `Option<StockRetention>`, no fallback clone when a reader finds `Dropped`.

### 2.7 Expected peaks

| Job | Held now | Kept (no run book) | Kept (run book) | Peak now [M] | Expected |
|---|---|---|---|---|---|
| wanaka 0.1 mm | 25 grids | 16 | 18 | 17.47 GiB | 14.3-14.6 (no run book), 14.9-15.2 (run book) |
| `rivmap100_tiered_finish` | 5 grids | 4 | 4 | 1.18-1.22 "GB" | about 20 MB less (one grid of about 1.21 M cells x 17 B) |

The wanaka range subtracts the freed grids (9 or 7 x 0.288 GiB) and the plan cache (1 or 2 grids). The rivmap gain is inside the run noise; its gate is `IDENTICAL`, not the peak.

## 3. The edit list (in order; a gate after each step)

0. **Instrument (premise).** In the `simulate.rs` loop, after each group (and after each entry at `trace` level), log one `tracing::debug!` line: the held grids (distinct `Arc`s in `prior_stocks` and `checkpoints`), their `held_stock_bytes` sum, the overflow-pool bytes, the live `group_stock` bytes, the composite mesh bytes, `column_deviations.len()`, `cut_samples.len()` and `.capacity()`, and the process RSS (`memory-stats`). No output change.
   Gate: `cargo test -p rs_cam_core -q --test sim_prefix_memo_s5`; clippy. The lead runs wanaka once (the STATUS.md command) and reads the log. Apply S1.
1. **Free the plan cache.** In `project.rs`, read `plan_cache.stats()` into a local before the closing simulation (line 736). Then call `plan_cache.clear()` (`plan_carve.rs:137`). Line 775 prints the local.
   Gate: `rivmap100_tiered_finish` output `IDENTICAL` to `p2b/run_01`; the P2 stats line is equal; `summary.json` is equal (it holds no timing key [M: key list of `wanaka_c/summary.json`]); `cargo test -p rs_cam_cli -q`.
2. **The rule.** Add `compute/stock_retention.rs` with the types and `kept_grids`. Add one unit test for each condition of the table in 2.2, each on a slot that only that condition keeps.
   Gate: `cargo test -p rs_cam_core -q --lib compute::stock_retention`.
3. **The request field.** Add `SimulationRequest::retention`, `SimulationOptions::keep`, `PlanWalkOptions::keep`. Set the field in `session/compute/simulation.rs:46` `build_sim_request`, `session/compute.rs:2599` `build_sim_request` and every viz builder. Add `keep` to `GlobalKey`.
   Gate: the full lint line; `--test sim_prefix_memo_s5`; `cargo test -p rs_cam_viz -q --lib`.
4. **The run.** Edit `record_pre_carve`, `push_checkpoint`, `CheckpointStock`, `prior_stock_ids`, `snapshot_sources`. Fix every reader that the compiler names (list in E5).
   Gate: `--test every_op_keeps_its_toolpath_g_opgolden` (diff against the 46 known rows), `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`, `--test a_plan_carve_is_the_simulated_prior_stock_p2`, `--test sim_prefix_memo_s5`, viz `--lib`, mcp.
5. **The preflight.** `SimulationLoad::held_grids`, `of_request`, `plan_simulation_need(last_setup, keep)` (callers: `project.rs:617` and the GUI plan-start door), `retention_row`, the snapshot bytes of 2.5.
   Gate: `--test memory_budget_core_b1_b2_b3`, `--test one_memory_preflight_for_every_surface_c`, `--test a_simulation_grid_takes_the_cell_it_asks_for_a16m`, `--lib budget::`.
6. **The CLI policy and the sentry.** Set `PlanWalkOptions::keep` at the four call sites. Add the sentry of section 4.
   Gate: the sentry; `cargo test -p rs_cam_cli -q`; `rivmap100_tiered_finish` `IDENTICAL`; P2 `entries_reused` unchanged. The lead runs wanaka with and without `--emit-gcode` and compares the peak with 2.7.
7. **Docs.** `budget/CLAUDE.md` (the formula term), `compute/CLAUDE.md` (the retention is the request's), the doc of `budget/estimate.rs` lines 12-38.
   Gate: each folder file stays at 4,000 characters or fewer.

## 4. The sentry and the injections

New sentry `crates/rs_cam_core/tests/a_run_keeps_only_the_stocks_its_readers_need_ret.rs` (`--test a_run_keeps_only_the_stocks_its_readers_need_ret`).

The fixture gives each tested slot exactly one reason to be kept. Check each slot by hand against the 2.2 table before the test is written.

Setup 1 (carve order; one pending rest op makes the phantom):

| k | Entry | Tool | Source | Slot `After(k)`: the only rule that keeps it |
|---|---|---|---|---|
| - | (`Start`) | - | - | none (entry 0 is fresh): dropped |
| 0 | face | A | fresh | none: dropped |
| 1 | `Adaptive3d` | A | fresh | coverage (`reads_checkpoint`) |
| 2 | profile | A | fresh | run book only (A -> B) |
| 3 | pocket | B | fresh | prior only (row 4 is rest, same tool) |
| 4 | scallop | B | rest | none: dropped |
| 5 | drill | B | fresh | phantom only (the pending rest op of tool B sits before row 6) |
| 6 | profile | B | fresh | tail |

Setup 2: row 0 is a rest op (a cross-setup rest read, `dependencies.rs` 230-235), row 1 a fresh op on the same tool. `Start` is kept by the prior only.

Run four times: `Scrub`, `Readers{run_book:false}`, `Readers{run_book:true}`, and a memo resume under `Readers{run_book:false}` after one edit of row 6.

It asserts:
1. The trace, `prior_stock_sources` and the coverage readings (`rough_coverage_for_run`) are equal over the three cold runs.
2. The run-book figures are equal between `Scrub` and `Readers{run_book:true}` (not `run_book:false`: there the slot `After(2)` is correctly `Dropped`).
3. The held grids of each result == `StockRetention::held_grids` == `SimulationNeed::of_request(..)` `held_grids`; `plan_simulation_need` >= that count.
4. `current_prior_snapshot` is `Ok` for each rest reader (rows 4, setup 2 row 0) and for the phantom.
5. The held slots equal the table: `Readers{run_book:false}` holds `After(1)`, `After(3)`, `After(5)`, `After(6)` of setup 1 and `Start` and the tail of setup 2; `run_book:true` adds `After(2)`.
6. The resume output equals its cold run; its held slots are a superset of the cold kept set.

Injections (each must go red):

| # | Injection | The only rule that keeps the slot | Red assertion |
|---|---|---|---|
| I1 | `kept_grids` ignores `reads_prior` of row k + 1 | `After(3)`, setup 2 `Start` | 4, 5 |
| I2 | `kept_grids` ignores `reads_checkpoint` | `After(1)` | 1 (the coverage reading abstains), 5 |
| I3 | `of_request` counts `KeepAll` while the run uses `Readers` | - | 3 |
| I4 | `kept_grids` ignores the tool-change term | `After(2)` | 2, 5 |
| I5 | `snapshot_sources` reads the `prior_stocks` map again | - | the `source_stock.rs` unit test (note below) |
| I6 | `GlobalKey` drops `keep` | - | `sim_prefix_memo_s5` (a resume across policies) |
| I7 | `kept_grids` ignores `phantom_at` | `After(5)` | 4, 5 |

I5 note: in a correct fixture every rest reader's slot is kept, so I5 changes no source bit there. The red for I5 is a unit test in `source_stock.rs`: a request whose `prior_stock_ids` holds an id with no held stock must still give its `SourceStock`.

## 5. Stop rules

- S1: after edit 0, compute RSS minus the logged owners at 457 s and at 585-595 s. If the rest is above 20 % of the RSS, stop after edit 1 and report the owner the log names. Do not do edits 2-7 without a new ruling.
- S2: any output bit change (opgolden beyond the 46 known rows, `IDENTICAL` fails, summary diff): stop and report.
- S3: a reader finds `CheckpointStock::Dropped` or a missing prior on a `Readers` surface: stop. Do not add a fallback clone. Report the reader.
- S4: the P2 `entries_reused` on rivmap or wanaka falls: stop.
- S5: a reader outside the files in E5: stop and report the file.
- S6: the GUI preflight number for any fixture changes: stop (the `KeepAll` count is wrong).

## Evidence (for the lead)

### E1. The run (wanaka_c)

- Command [M: `~/.cache/rs_cam_simperf/wanaka_c/stderr.log:169`]: `rs_cam_cli project planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml --resolution 0.1 --memory-limit 20GiB --summary`. No `--emit-gcode`: no run book.
- `/usr/bin/time` max RSS 18,318,704 kB = 17.47 GiB [M: stderr.log].
- Closing simulation 420.42-595.49 s (175.1 s) [M: stdout.log]. Plan carves 12; P2 lookups 12, hits 11, entries reused 97 [M].
- RSS curve [M: `rss.tsv`, kB]: 416 s 6.12 M; 421 s 4.93 M; 426 s 3.58 M; 436 s 5.96 M; 442 s 10.14 M; 452 s 12.88 M; 457 s 13.55 M; 472 s 14.68 M; 513 s 15.53 M; 555 s 16.26 M; 585 s 17.12 M; 595 s 17.13 M; 601-621 s 16.48-16.51 M.
- The drop 421-426 s is `release_simulation` (`result_provenance.rs` 344-348: `simulation = None`, `plan_stocks.clear()`) [I].

### E2. Byte sizes

- dexel 17 B/cell, mesh 98 B/cell, top 4 B/cell [M: `A_REPORT.md` 497-512, test `the_bytes_per_cell_come_from_the_estimate_functions_a`]. Functions [C: `budget/estimate.rs`]: `dexel_cell_bytes` 62, `held_grid_bytes` 71, `held_stock_bytes` 81, `mesh_cell_bytes` 122, `scrub_top_list_bytes` 137, `trace_sample_bytes` 150.
- Wanaka stock 395 x 460 mm [C: job TOML] -> 3950 x 4600 = 18.17 M cells at 0.1 mm [I: `grid_cells` rounding not applied] -> one grid 308.9 MB = 0.288 GiB.
- `rivmap100_tiered_finish` stock 110 x 110 mm [C: `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`] -> about 1.21 M cells -> about 20.6 MB per grid [I].

### E3. The account at the wanaka peak

| Owner | Creator [C] | Count | GiB | Booked by R? |
|---|---|---|---|---|
| Baseline at 426 s (session, models, results, `PlanStockCache`) | various | - | 3.41 [M] | partly |
| `PlanStockCache` (inside the baseline) | `project.rs:633`, `PlanCarveState` (`plan_carve.rs` 118-158); alive; only `stats()` read at 775 | 1-2 grids | 0.29-0.58 | no |
| Result grids (prior stocks + checkpoints, M3-shared) | `record_pre_carve`, `push_checkpoint` | 25 (Back 16, Clamp 2, Front 7) | 7.19 | yes (E + G) |
| Live `group_stock` | the loop | 1 | 0.29 | no |
| Composite mesh (one group: a Z-only `finish_group` replaces it, line 2082) | `finish_group` | 1 + 1 transient | 0.41-0.83 | yes (G x mesh) |
| Trace samples + `span_path` heap + Vec slack | the loop | not measured | about 1-2 [I] | samples only |
| `column_deviations` (the session builds a model mesh, `session/compute/simulation.rs` 305-312) | `collect_column_deviations` simulate.rs:3079; about 48 B each [I] | up to 1 per column per group | up to 0.81 per group, up to 3.25 [I] | no |
| Overflow pools (2-segment rays after the epoxy add) | the dexel stamps | not measured | ? | no |

- Sum without `column_deviations`: 3.41 + 7.19 + 0.29 + 0.41-0.83 + 1-2 = 12.3-13.7 GiB, 70-79 % of 17.47. Gap 3.8-5.2 GiB (> 20 %).
- With `column_deviations` at the bound: up to 15.5-17.0 GiB (89-97 %) [I].
- The early curve does not fit: 426 -> 457 s adds 9.51 GiB in 31 s. All 16 Back grids are 4.6 GiB. The grids are not the only owner of that rise [I].
- The Epoxy group holds a carry grid during the run. It is not a held result grid at the end [I].
- The instrument is edit 0. It names the missing owner with numbers; no heaptrack is needed.

### E4. The kept grids per group (script over the job TOML; enabled entries only)

Rule of 2.2. Rest readers: 2, 40, 4, 11, 28, 43, 12, 13, 14, 15, 44, 45 (12, equal to the 12 plan carves [M]). Coverage roughs (`Adaptive3d`): 1, 2, 20.

| Group | Entries (carve order) | Grids | Kept (no run book): After | Run book adds |
|---|---|---|---|---|
| Back | 0,1,2,40,3,4,11,28,42,43,12,13,14,15,16 | 16 | 1, 2, 3, 4, 11, 42, 43, 12, 13, 14, 16 (11) | After 15 (T1 -> T2) |
| Clamp pads | 17 | 2 | 17 (1) | - |
| Epoxy pour | none | carry only | - | - |
| Front | 18,20,19,44,45,24 | 7 | 20, 19, 44, 24 (4) | After 45 (T4 -> T0) |
| Total | | 25 | 16 | 18 |

`rivmap100_tiered_finish` (enabled: 7 face T3 fresh, 1 adaptive3d T3 rest, 8 unified_finish T12 rest, 9 unified_finish T6 rest): 5 grids; kept After 7, 1, 8, 9 = 4. The run-book ends (After 1, 8, 9) are already kept. `Start` is freed (entry 7 is fresh).

### E5. Readers of the held stocks

Prior stocks (read only through `current_prior_snapshot` / `snapshot_is_current`, `rest_stock.rs` 243-290). Each call takes a rest-op id [C]:
- `dependencies.rs:235` (`EdgeKind::Stock`, built only for `FromRemainingStock`, line 16).
- `generation_plan.rs:172` through `has_snapshot` 202, guarded by `is_rest`.
- `run_state.rs:270`, guarded by `FromRemainingStock`.
- `session/compute.rs:2787` (`FromRemainingStock`), `:2885` (`reads_machined_stock()`).
- CLI `smoke.rs` 817-877: simulate, then generate the rest op through the phantom. It stays on `Scrub`.
- Viz (keeps all): `app/simulation.rs:884`, `playback_state.rs:178`, `controller/events/compute.rs` 884, 2910, `state/simulation.rs:1147`, `ui/toolpath_panel.rs`, `controller/events/simulation.rs`.

Checkpoints [C]:
- `session/compute/simulation.rs` 568-571, `rough_coverage_for_run` 598-615: the checkpoint of each `is_coverage_rough` entry, found by `boundary_index`; missing -> abstention.
- `export/runbook/scene.rs` 80-86: the checkpoint of the last op of each tool segment (`runbook/mod.rs` 403-427); CLI `project.rs` 1930-1970; session `run_book.rs`.
- `variants.rs:783`: the setup's last simulated boundary (the group tail).
- `sim_prefix.rs` 1098, 1168, 1240, 1253: counts and truncates `run.checkpoints.len()`.
- `stock_carry.rs:87`: the carry shares the tail checkpoint's `Arc`.
- Viz: `app/mcp/simulation.rs` 249-292, `app/simulation.rs`, `controller/events/compute.rs` 871, 2590, `playback_state.rs` 164, 427, `state/simulation.rs` 1580, 1597, `io/export.rs` 865, 910, `ui/sim_timeline.rs:45`, `compute/worker/tests.rs`.

### E6. Alternatives

- R2 thinning (`CheckpointStock::{Kept, Thinned{from}}`, `R1_R2_DESIGN.md`): it thins checkpoints only. A thinned checkpoint frees 0 bytes while the prior of k + 1 shares its `Arc`. Rejected: this design keys on the grid slot.
- Drop the checkpoint records: breaks the `boundary_index` look-ups, the S5 marks and `checkpoints.first()`. Rejected.
- Key the memo on the resolved set: a prefix run and the full run resolve different tails, so a resume never hits. Rejected; the key holds the policy.
- Drop `column_deviations` on the CLI: possibly the largest unbooked owner, but the session and the CLI read them. Out of scope; Q1.

### E7. Risks

- The run-book segment rule exists twice (the runbook builder and `kept_grids`). I4 and assertion 2 guard it. A shared segment function is the better owner if `compute/` can call it without a session dependency [I].
- `plan_simulation_need` counts all enabled rest ops; a job with many pending rest ops over-books (the safe side).
- The preflight number of one job differs between the GUI (`Scrub`) and the CLI (`Readers`). The output numbers stay equal.

### E8. Operator rulings needed

- Q1: `column_deviations` are not booked by formula R and can reach 3.25 GiB on wanaka [I]. A separate item?
- Q2: the GUI and CLI preflight numbers differ for one job by design. Accept?
- Q3: S1 makes edits 2-7 depend on the edit-0 log. Accept that order?
- Q4: `rough_score`, `variants`, `smoke` stay on `Scrub` in this item. Accept?
