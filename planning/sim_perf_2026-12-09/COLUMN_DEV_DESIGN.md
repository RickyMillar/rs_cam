# Column deviations: delete the stored field (design, 2026-12-10)

Author: rs-cam-designer (read-only). HEAD 1a3dba68d. Marks: [C] read in the
code, [M] measured in a campaign file, [I] inferred.

## 1. Recommendation

1. Delete `SimulationResult::column_deviations` and `PrefixState::column_deviations`. No production code reads the stored field [C].
2. Keep `collect_checkpoint_column_deviations` as the one door. It already serves the only production reader, `variants.rs:837` (`--deviations`) [C].
3. Premise correction: the field holds 2.73 GiB RESIDENT on wanaka, not the 5.25 GiB of STATUS.md. The 5.25 GiB is Vec capacity, and the capacity tail is not resident [M+I].
4. Do not shrink or reserve the cut samples. Their 0.61 GiB of slack is not resident, so a shrink saves about 0 RSS [I]. Leave the overflow pools to RETENTION_DESIGN.
5. Expected wanaka peak: 16.43 GiB now [M]; about 13.7 GiB after the deletion, 13.1 GiB best case [I]. The preflight number does not change on any surface, because formula R never booked the field [C].

## 2. The decided design

### 2.1 What goes away (one owner remains: the checkpoint door)

| Item | Location [C] | Action |
|---|---|---|
| `SimulationResult::column_deviations` | `compute/simulate.rs:768`, docs :791, :821 | delete the field and its doc lines |
| `cold_prefix_state` initialiser | `simulate.rs:1864` | delete the line |
| `finish_group` block "Compute column deviations" | `simulate.rs:2030-2047` | delete the block and the phase text |
| `finish_group` parameter `model_index: Option<&SpatialIndex>` | `simulate.rs:2024`, :2034 | delete the parameter |
| `model_index` build | `simulate.rs:2756` (`SpatialIndex::build_auto`), passed at :2988 | delete. `rg model_index` gives only these four sites, so `finish_group` is its only consumer [C] |
| tail destructure and result literal | `simulate.rs` about :3030-3055 and :3099-3105 | delete the field. The compiler finds each site |
| census `column_deviations_len`, `column_deviations_bytes`, `snapshot_column_deviations_bytes` | `SimMemoryCensus` `simulate.rs:2095`, `add_column_deviations` :2166, callers :2221, :2245, log fields :2281-2282, :2294 | delete the method, the fields and the three log keys |
| `PrefixState::column_deviations` | `compute/sim_prefix.rs:1025`, `truncated_to_entry` :1144 and :1188, literal :1662, import :208 | delete |
| term in `estimated_bytes_with` | `sim_prefix.rs:1245-1248` | delete the term |
| GUI adopt drop | `rs_cam_viz/src/controller/events/compute.rs:2897` (the `= None` line and its comment) and the literal line :2903; the doc lines above `core_simulation_from_lane` | delete |

`ColumnDeviation` (`simulate.rs:707-734`) stays. `collect_column_deviations`
(`simulate.rs:3353-3430`) stays as the private kernel of the door.
`collect_checkpoint_column_deviations` (`simulate.rs:3300-3322`) stays
unchanged. Its doc changes: "equals the group's `column_deviations`" becomes
"is the column deviation set of the group tail".

No new lib function. A lib helper with only test callers is a second door.

### 2.2 The test helper (tests only)

New file `crates/rs_cam_core/tests/common/column_deviations.rs`, declared in
`tests/common/mod.rs`:

```rust
/// The column deviations of every group, in group order, each from the
/// tail checkpoint of its group (the last checkpoint with that ordinal).
/// `world_model` is the model in world coordinates.
pub fn tail_column_deviations(
    result: &SimulationResult,
    world_model: &TriangleMesh,
) -> Vec<ColumnDeviation>
```

- It walks `result.checkpoints`. For each `group_ordinal`, it takes the LAST checkpoint. It calls `collect_checkpoint_column_deviations(checkpoint, world_model)` and appends.
- A group with no entries has no checkpoint. The helper gives no column for that group. This is a decided break (2.4).
- A test that needs one group calls the door directly on that group's tail checkpoint.
- World model, request fixtures: the request model is stock-relative. Move it by `+stock_bbox.min` (`translate_mesh` is `pub(crate)`; a test uses its own translate or keeps the world mesh it built, as devmodel does with `request_with_model`).
- World model, session fixtures (`strategy_comparison_h4`, `bandmap`): the untranslated mesh of the first model, `session.models().iter().find_map(|m| m.mesh.clone())`. It is the same `find_map` that `session/compute/simulation.rs:305` uses before it moves the mesh by `-stock.origin`. The implementer checks the exact accessor name for the models list; do not move the mesh by hand.

### 2.3 Surfaces after the change

| Surface | Before [C] | After |
|---|---|---|
| CLI `project`, `rough_score`, `smoke` | the session builds and stores the field (`store_simulation`, `session/result_provenance.rs:355`); no reader | no field, no `model_index`, no per-row transient |
| CLI `variants --deviations` | reads the tail checkpoint through the door (`variants.rs:837`) | unchanged |
| GUI run | the lane builds the field; the adopt drops it (`compute.rs:2897`) | the lane never builds it |
| MCP | runs through the GUI session; no reference in `rs_cam_mcp` | as GUI |
| per-vertex `deviations` | read only by the GUI view (`compute.rs:912` into `display_deviations`, colored in `render/sim_render.rs:120`, :138). No CLI or MCP reader. 34.6 MB on wanaka [M] | unchanged, out of scope |

### 2.4 Decided break

The columns of a group with no entries (the wanaka "Epoxy pour" group,
carry only) are no longer computable from the result. No code reads them
[C]. Rule "no legacy, breaking OK" applies. The lead states the break in the
commit text. None of the bridge fixtures has an entry-less group (2.5), so
the bridge stays green.

### 2.5 Bridge fixtures [C]

| Sentry | Model in the request | Groups | Entry-less group |
|---|---|---|---|
| `column_deviation_is_the_same_and_fast_perf4` | yes | 1 (`request()` :123) | no |
| `checkpoint_deviations_use_the_stated_model_g_devmodel` | yes | 2 (:162-184) | no |
| `sim_prefix_memo_s5` | only in the test near :1136-1230 (`round1.model_mesh` :1177) | 1 | no |
| `a_resume_at_the_first_changed_entry_is_the_cold_run_r1` | no (`model_mesh: None` :147) | 1 or 2 | no |

r1 has no model, so its field is always `None` and its fingerprint loses
nothing. r1 needs no bridge assert.

### 2.6 S5 memo, R1-lite and fingerprint coverage (point 3)

- `SnapshotBytes::owned` loses the term. `SimPrefixCache::admits` refuses fewer snapshots. No rule changes [C].
- A snapshot at the last entry of the last group today clones the columns of every earlier group (`PrefixState` derives `Clone`). On wanaka that is 47,439,981 × 48 B = 2.12 GiB [M len, I clone]. The CLI wanaka run took no snapshot (`snapshot_*_bytes=0` on every line of `wanaka_d/mem.txt` [M]), so this gain shows on the GUI memo only.
- Coverage: the r1 fingerprint hashes each checkpoint `mesh_stock` (`hash_stock`, r1 about :223) and the s5 fingerprint does the same (s5 about :236) [C]. The columns are a function of the tail stock and the model. So "resumed == cold" still covers the tail stock.
- To keep the model side covered, the s5 fingerprint hashes `tail_column_deviations(&result, &world)` in the place of the field, where the test has a model. The s5 non-vacuity check (:1222-1229) stays and reads the helper output. Do not delete it.

### 2.7 Preflight (point 4)

- Formula R (`budget/estimate.rs`, `SimulationLoad`, `of_request` :526) never booked the field [C]. GUI, MCP and CLI give the same number before and after [C].
- The run now has one unbooked owner less. Only the doc at `estimate.rs:28-36` changes: delete the `column_deviations` half of the first bullet and the adopt sentence.

### 2.8 Cut samples (point 5): no change

- The push site is `simulate.rs:2497` `append_samples(&mut run.cut_samples, samples)`. `append_samples` (:2546-2556) splices into the larger vector, so the capacity is that of the larger Vec [C].
- The count is not known before the carve, so an exact reserve is not possible [I].
- The slack after group 3 is (6,016,544 − 3,744,756) × 288 B = 0.61 GiB [M]. RSS tracks length, not capacity (Evidence E2), so the slack is not resident [I].
- `shrink_to_fit` on a large glibc mmap chunk is an `mremap` with no copy [I]. Gain about 0, cost about 0. The census already logs `cut_samples_len` and `cut_samples_capacity`. Keep it. Do not edit.

### 2.9 Overflow pools (point 6): no change here

- Held overflow: 589,312 B after group 0, 1,930,830,944 B after group 3, 1,622,998,144 B after the run [M]. Only the last (Front) group has many two-segment rays [I].
- RETENTION_DESIGN's kept-grid cut reduces the held pools in proportion [I]. This item adds no pool change.

## 3. Edit list (in order, with gates)

Run every cargo command through `scripts/cargo_lane.sh` and in `timeout`.

**Step 1. Bridge (no production change).**
- Add `tests/common/column_deviations.rs` (2.2).
- In perf4, devmodel and the s5 model test, assert `tail_column_deviations(&result, &world)` equals `result.column_deviations` by bits.
- Add the new sentry (section 4) with the field comparison as an extra assert. Pin its digest and its estimate from this run.
- Gate: `--test column_deviation_is_the_same_and_fast_perf4`, `--test checkpoint_deviations_use_the_stated_model_g_devmodel`, `--test sim_prefix_memo_s5`, `--test a_run_holds_no_stored_column_deviations_cdev`. All green. Red here = stop rule S1.

**Step 2. Core deletion.**
- Apply the 2.1 rows in `simulate.rs`, `sim_prefix.rs`, the census, and the `estimate.rs` doc.
- Fix each `column_deviations: None` literal: `session/mod.rs:3566`, `session/compute/tests.rs:1520`, :1596, and the core tests in Evidence E4.
- r1 fingerprint: delete the `column_deviations` name from the destructure and the `format!` line. s5 fingerprint: hash the helper output (2.6).
- Lib test `simulate.rs:3672`: delete the `is_none` assert. Lib test `column_deviations_pointwise_against_flat_model` (:3781-3803): read the checkpoint door. It is a known red (FULL_GATE_TRIAGE.md); keep its assert and its number.
- Gate: the four step-1 sentries (field asserts removed, pinned digests kept); `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`; `--test memory_budget_core_b1_b2_b3`; `cargo test -p rs_cam_core -q --lib` (one known red, same message).

**Step 3. Test readers.**
- Move every reader in E4 (`strategy_comparison_h4`, `tests/common/bandmap.rs:298`, the ignored and heavy files) to `tail_column_deviations` or the door. A session reader takes the world model as 2.2 says.
- Gate: full clippy (root `CLAUDE.md`), which compiles the heavy, research and test-support targets.

**Step 4. Viz and CLI.**
- Apply the `compute.rs` rows. In `session_keeps_only_what_it_reads_w2e.rs` delete the `ColumnDeviation` import, the field at :88 and the assert at :212-215. The assert loses its subject; do not rewrite it.
- Fix the viz literals (E4).
- Gate: `cargo test -p rs_cam_viz -q --lib`, `cargo test -p rs_cam_mcp -q`, `cargo test -p rs_cam_cli -q`, `--test variants_share_one_prefix`, clippy.

**Step 5. Benchmark.**
- Gate: the rivmap100_tiered_finish IDENTICAL check (stock bits and metrics). Then the lead runs wanaka 0.1 mm once with the census.

## 4. Sentry and injections

New file `crates/rs_cam_core/tests/a_run_holds_no_stored_column_deviations_cdev.rs`. Fixture: two groups, each with two or more entries, a non-identity frame on group 1, nonzero stock min.

- C1: `tail_column_deviations` equals a digest pinned in step 1 from the field (count and FNV, as perf4 `column_digest`). The pin comes from a run at step 1, not from memory.
- C2: every group of the fixture gives a non-empty set (non-vacuity), and the groups come in order 0, 1.
- C3: the estimate of the request (`SimulationLoad::of_request`) equals the value pinned at step 1. It must not move.

Injections (each must go red once; the implementer reports each):

| # | Injection | Red sentry |
|---|---|---|
| I1 | the helper takes the FIRST checkpoint of a group | cdev C1 (devmodel calls the door directly, so it stays green) |
| I2 | the door skips the `-mesh_stock_min` move | cdev C1; devmodel nonzero-origin test; perf4 (stock min [10,20,-8]) |
| I3 | the helper skips group 1 | cdev C2 |
| I4 | `collect_column_deviations` threshold `(model_thickness*0.5).max(2.0)` changes to `.max(1.0)` | perf4 `COLUMN_COUNT`; cdev C1 |
| I5 | `truncated_to_entry` keeps the group stock of the untruncated state (a resume restores the wrong tail stock) | r1 and s5 (checkpoint `hash_stock`; s5 also the helper hash) |

The coldev term in `estimated_bytes_with` cannot come back: the field does
not exist, so the compiler holds that rule.

## 5. Stop rules

- S1: a step-1 bridge assert is red. Stop. Report the fixture and the first differing column. Do not delete the field.
- S2: a pinned digest (perf4 `COLUMN_DIGEST`, `VERTEX_DIGEST`, the cdev pin) moves after step 2. Stop.
- S3: the rivmap100 IDENTICAL check differs in any stock bit or metric. Stop.
- S4: a production reader of the field appears in a rebase. Stop and report it.
- S5: a reader needs the columns of an entry-less group. Stop; ask the lead.
- S6: the lib run gives a red other than `column_deviations_pointwise_against_flat_model`. Stop; report before any edit.
- S7: I5 does not go red on r1 or s5. Stop; the resume coverage is weaker than 2.6 claims.

## 6. Questions for the operator

- Q1: STATUS.md gives the wanaka peak as "17.23 GB (16.05 GiB)". `/usr/bin/time` prints KiB, so 17,231,620 kB is 16.43 GiB [M]. Correct STATUS.md? (A record fix, not a design choice.)

No other choice remains. The entry-less group break follows the operator
rule "no legacy, breaking OK".

## Evidence (for the lead)

### E1. Measurements (`~/.cache/rs_cam_simperf/wanaka_d/mem.txt`, `stderr.log`, `rss.tsv`) [M]

| Line (time) | coldev len | coldev bytes (cap) | cut len / cap | held grid bytes | held overflow | RSS bytes |
|---|---|---|---|---|---|---|
| before first group (296.24 s) | 0 | 0 | 0 | 0 | 0 | 2,180,218,880 |
| after group 0 (310.42 s) | 15,812,507 | 1,408,106,496 | 1,337,482 / 1,504,136 | 4,945,155,184 | 589,312 | 8,582,098,944 |
| after group 1 (312.15 s) | 31,625,014 | 2,816,212,992 | 1,344,555 / 1,504,136 | 5,563,299,582 | — | 9,957,986,304 |
| after group 2 (315.28 s) | 47,439,981 | 2,816,212,992 | — | — | — | 10,956,075,008 |
| after group 3 (400.53 s) | 61,133,715 | 5,632,425,984 | 3,744,756 / 6,016,544 | 9,965,750,486 | 1,930,830,944 | 16,905,744,384 |
| after run (401.41 s) | — | — | — | 9,348,882,319 | 1,622,998,144 | 16,637,816,832 |

- 1,408,106,496 / 29,335,552 (capacity) = 48 B per `ColumnDeviation`, which matches the field layout (2 × f64, 3 × usize, 2 × f32) [M+C].
- `/usr/bin/time` max RSS 17,231,620 kB (`stderr.log:178`) = 16.43 GiB.
- `rss.tsv` (KiB): 395 s 15,403,388; 400 s 15,330,116 (14.62 GiB); 405 s 16,249,468; 410-425 s 16,249,864 (15.50 GiB).

### E2. RSS tracks length, not capacity [I from M]

| Interval | RSS delta | Sum by length | Sum by capacity |
|---|---|---|---|
| group 0 → 1 | +1.376e9 | held +0.618e9, coldev +0.759e9 = 1.377e9 | 2.026e9 |
| group 1 → 2 | +0.998e9 | group stock +0.308e9, mesh +0.009e9, coldev +0.759e9 = 1.076e9 | 0.317e9 |
| group 2 → 3 | +5.95e9 | held +4.402, coldev +0.657, cut +0.691, span +0.023, mesh −0.021 = 5.75e9 | 8.52e9 |

glibc grows a large mmapped chunk by `mremap`. The new tail pages stay
untouched until a write [I]. Falsifier: on the next wanaka run, the census
length sums do not track the RSS deltas within about 10 %.

### E3. Peak timing and arithmetic [I]

- The peak (16.43 GiB) falls between the 400 s sample (14.62 GiB) and the 405 s sample (15.50 GiB). The carve of group 3 ended before 400 s, so the peak is not in the carve.
- Two candidate phases remain: (a) `finish_group` of group 3 (the collect, before the 400.53 s line); (b) the tail and the result build (400.53-401.41 s) or the first CLI step after it. The samples cannot separate them.
- Resident field: 61,133,715 × 48 = 2,934,418,320 B = 2.73 GiB. In phase (b) the whole 2.73 GiB is resident. In phase (a) the earlier groups (2.12 GiB) plus the row vectors of group 3 (13,693,734 × 48 = 657,299,232 B = 0.61 GiB) are resident, also about 2.73 GiB.
- Central estimate: 16.43 − 2.73 = 13.70 GiB.
- Best case: if the freed row chunks of phase (a) stay in the glibc heap, the deletion also removes that 0.61 GiB: 13.09 GiB.
- The 0.69 GiB between the peak and the after-group-3 line (15.74 GiB) is a candidate for the row transient, not a proof.
- The CLI post-simulation phase: 15.50 − 2.73 = 12.76 GiB.
- After RETENTION_DESIGN as well: lower again by that design's held-grid cut. Its 2.7 GiB figure came from the old peak; the lead re-measures.

| Step | Expected wanaka peak (GiB, KiB-correct) |
|---|---|
| now | 16.43 [M] |
| step 1 (bridge) | 16.43 (no production change) |
| steps 2-4 (deletion) | about 13.7; best case 13.1 [I] |
| step 5 + RETENTION_DESIGN | below 13.7, re-measure [I] |

### E4. Readers and literals of the field [C]

Production readers: none. Doc mentions: `metrology/union_coverage.rs:47-48`,
`session/compute/simulation.rs:302`.

Core test readers: perf4 :183, :224; devmodel :201, :227, :262 (compares at
:244, :290); r1 :188, :217 (fingerprint, always `None`); s5 :204, :1224
(non-vacuity: keep it, from the helper); `strategy_comparison_h4` :250, :617,
:686, :740, :895, :1633, :1673 (needs all groups, via the session result);
`tests/common/bandmap.rs:298`; ignored: `unified_tier_coverage_probe` :252,
`tier_trial_350` :85, :1350, :1396, :1707, `tier_fine_burial_sources_g_tierburial`
:478, `tier_arcfit_burial_f4` :420; heavy: `classification_columns_ab_m3`
:106, :303, :314, :370.

Literals with `None` (core tests): `the_planner_is_one_command_f040:100`,
`generation_plan_is_the_edge_walk_w0b:252`, `save_keeps_the_simulation_wp17:168`,
`feed_optimization_refusals_wp18:173`, `a_late_simulation_does_not_refill_the_core_d7:171`,
`dependency_edges_are_the_walker_dep1:213`, `adopt_simulation_stores_prior_stocks:148`.

Viz literals: `controller/tests/mod.rs:445`, :780; `inspect_simulation.rs:112`;
`crud.rs:293`; `rapid_collision_verdict_g_rapidframe.rs:69`;
`machine_import_during_a_run_g_machinestale.rs:76`;
`the_gui_adopt_reads_the_rough_coverage_g_roughcov.rs:119`; `smoke.rs:353`;
`simulation_state.rs:672`; `events/simulation.rs:897`. `app/simulation.rs:1085`
sets `model_mesh: None` and does not change. The compiler lists any site this
list misses.

Planning scripts: `rg 'column_deviations|snapshot_column' planning/sim_perf_2026-12-09`
finds only prose (RETENTION_DESIGN, RETENTION_E01_REPORT, R1 reports,
triage). No script parses the deleted log keys [C].

### E5. Alternatives

- (a) A request flag that turns the field off. The field and its owner stay; two paths. Rejected.
- (c) A compact element (48 B to about 16-20 B: row u32, col u32, dev f32, top_z f32, group u16). Saves about 1.7-1.9 GiB, but keeps an owner that no code reads. Rejected.
- (d) Shrink the cut samples in `assemble_cut_trace`. Saves about 0 RSS (E2). Rejected.
- RETENTION_DESIGN keeps the group tail `After(n-1)` in both `StockRetention` modes, so the door works under it. This item answers its Q1.
