# One statement of what a simulation surface reads (mesh family, then kept grids)

Design, 2026-12-11, HEAD `4c9c8413d`. Read-only study; no code changed.
Operator rulings that this design applies: "removing stuff from the cli is
obvious" (2026-12-11), and for the CLI screenshot question "just default to
off" (2026-12-11).

## 1. Recommendation (five lines)

1. Add one required field `SimulationRequest::reads: SimReads` (`Viewer { deviation_model }` or `Batch`). It replaces `model_mesh`. No `Default` exists.
2. `SimulationResult` holds `display: Option<SimDisplay>` (mesh + deviations) in place of `mesh` and `deviations`. A `Batch` run builds no composite mesh and no deviations.
3. The session door (`ProjectSession::run_simulation*`, the door of the CLI, of the tests and of the MCP command tests) always builds `Batch`. Only the GUI lane builder builds `Viewer`. `SimulationOptions` gets no field.
4. An image of simulated stock on a batch surface is built on demand by the one existing door `SimCheckpointMesh::build_mesh_at_stride`, from a kept checkpoint stock. No CLI command sets `Viewer`.
5. Stage 1 (the mesh family) saves about 0.42 GiB of the wanaka peak and no time. Stage 2 (the RETENTION edits 2 to 7, amended here) reads the same `SimReads` and saves 2.0 to 2.6 GiB more.

## 2. The decided design

### 2.1 Types (all in `crates/rs_cam_core/src/compute/simulate.rs`, beside `SimulationRequest`)

```rust
/// What the surface that asked for the run reads. One owner per builder:
/// the GUI lane builder writes `Viewer`, the session door writes `Batch`.
#[derive(Debug, Clone)]
pub enum SimReads {
    /// The GUI viewer (MCP screenshot, inspect and scrub read the GUI lane).
    /// The run builds the composite display mesh. It builds the per-vertex
    /// deviations when `deviation_model` is `Some`.
    Viewer { deviation_model: Option<Arc<TriangleMesh>> },
    /// A batch surface (CLI, tests, instruments). No display mesh, no
    /// deviations. An image reads a kept checkpoint stock on demand.
    Batch,
}

/// The payload-free form: the memo key and the memory estimate read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimReadsKind { Viewer, Batch }

impl SimReads {
    #[must_use]
    pub const fn kind(&self) -> SimReadsKind { /* match, every variant named */ }
}

/// The display products of a `Viewer` run.
#[derive(Debug, Clone)]
pub struct SimDisplay {
    pub mesh: Arc<StockMesh>,
    pub deviations: Option<Vec<f32>>,
}
```

- `SimulationRequest`: delete `model_mesh: Option<Arc<TriangleMesh>>`. Add `reads: SimReads`. A deviation without a display mesh cannot be written. [C: `simulate.rs:414`, `SimulationRequest`]
- `SimulationResult`: delete `mesh: Arc<StockMesh>` and `deviations: Option<Vec<f32>>`. Add `display: Option<SimDisplay>`. `None` means "the request was `Batch`" or "a session copy" (`core_simulation_from_lane`). [C: `simulate.rs:762`, `:764`]
- `SimReadsKind` has no `Default`. `SimulationLoad` loses its `#[derive(Default)]`, because it gains a `SimReadsKind` field. The compiler then holds the choice at every load literal (18 sites [C: rg `SimulationLoad::default()|SimulationLoad {`]).

### 2.2 One owner for each rule

| Rule | Owner (one function) | Where |
|---|---|---|
| The GUI statement | `core_simulation_request` writes `SimReads::Viewer { deviation_model: <first model mesh> }` | `rs_cam_viz/src/controller/events/simulation.rs:376` |
| The batch statement | `build_sim_request` writes `SimReads::Batch` and takes no model mesh argument | `rs_cam_core/src/session/compute.rs:2599` |
| Build the composite mesh | `finish_group`, called only when `request.reads.kind() == Viewer` | `simulate.rs:2010`, call at `:2928` |
| Build the deviations | `compute_deviations`, called only for `Viewer { deviation_model: Some(_) }` | `simulate.rs:3016-3030`, `:3396` |
| Build `SimDisplay` | `run_simulation_memoized` at the result literal | `simulate.rs:3012-3062` |
| The memo key | `GlobalKey::of` gets field `reads: SimReadsKind`; the mismatch reason is `"reads"` | `sim_prefix.rs:920-991` |
| The model mesh key of the memo | `MeshKey` reads `deviation_model` of `Viewer`; `Batch` keys as "no model" | `sim_prefix.rs:1279`, `:1387` |
| The estimate | `SimulationLoad::estimate_cells` reads `load.display` | `budget/estimate.rs:312` |
| The image of simulated stock on a batch surface | `SimCheckpointMesh::build_mesh_at_stride` (exists) | `simulate.rs:672` |

### 2.3 The run (`run_simulation_memoized`)

- `Batch`: do not call `finish_group`. `PrefixState::composite_mesh` stays `StockMesh::empty()` [C: cold value `sim_prefix.rs:1652`]. `composite_from_z` stays `false`. Do not call `compute_deviations`. The result has `display: None`.
- `Viewer`: the code path of today, bit for bit. `display: Some(SimDisplay { mesh, deviations })`.
- The census (`simulate.rs:2199-2200`) reads `display` and counts 0 bytes for `None`.
- `plan_carve.rs:170-182` destructures `reads: _` in place of `model_mesh: _`. The plan carve builds no mesh now. [C]

### 2.4 The preflight (`budget/estimate.rs`)

- `SimulationLoad` gets `pub display: SimReadsKind`.
- `SimulationNeed::of_request` writes `load.display = request.reads.kind()`.
- `estimate_cells` under `Batch`: `composite_mesh = 0` and `scrub = 0`. The scrub term (`mesh + full_mesh + 2 x dexel + top`) is a cost of the GUI viewer only [C: `estimate.rs:316-330`, doc of `SimulationEstimate::scrub`].
- `display_stride_cap` and `index_stride_floor` return 1 under `Batch`. So `admit` gives stride 1, and `DisplayMeshDegrade::for_stride(1)` gives `None` [C: `stock_mesh.rs:213`].
- `plan_simulation_need(last_setup, reads: SimReadsKind)`: a required argument. The GUI caller (`rs_cam_viz/src/controller/events/compute.rs:1222`) passes `Viewer`. The CLI caller (`rs_cam_cli/src/project.rs:618`) passes `Batch`.
- `estimate_simulation_bytes` gets a `display: SimReadsKind` argument (one test caller, `memory_budget_core_b1_b2_b3.rs:82`).
- What the operator sees: the GUI and MCP preflight numbers do not change. The CLI preflight number and the CLI plan-start number fall by the composite and scrub terms. The rule "same request, same number" holds, because the statement is part of the request: GUI and MCP send `Viewer`; the CLI sends `Batch`. One job gives two numbers on two surfaces (operator question Q2).

### 2.5 The memo (S5) and the snapshot (R1-lite)

- `GlobalKey` holds `reads: SimReadsKind`. A `Batch` snapshot never serves a `Viewer` request; the miss reason is `"reads"`. The GUI cache (`rs_cam_viz/src/compute/worker.rs`) and the session cache are two objects, but the key holds the rule, not the object split.
- The snapshot is `..run.clone()` [C: `simulate.rs:2893`]. Under `Batch` its `composite_mesh` is empty, so `PrefixState::estimated_snapshot_bytes` (`sim_prefix.rs:1228-1229`) counts 0 mesh bytes with no edit. `SimPrefixCache::admits` then admits a smaller snapshot.

### 2.6 Images of simulated stock (operator addition)

| Path | Surface | What it reads | Needs the display mesh? |
|---|---|---|---|
| Run book (`write_run_book`, `project.rs:1947`, `export/runbook/scene.rs:579` `sim_figure`) | CLI `project --emit-gcode`, GUI, MCP export | `checkpoint.mesh_stock` of the checkpoint of the LAST op of each segment (`scene.rs:80-86`), mesh built on demand by `build_mesh_at_stride` | No. It needs that checkpoint stock. |
| `sweep` PNG (`rs_cam_cli/src/sweep.rs:350-387`, `render_stock_composite`) | CLI `sweep` | its own `TriDexelStock`; it makes no `SimulationRequest` | No |
| `--sim-artifact` (`project.rs:1524-1550`) | CLI | the cut trace only | No |
| `variants` setup report (`variants.rs:775-786`) | CLI | the checkpoint at the final boundary of the setup | No. It needs that checkpoint stock. |
| `screenshot_simulation`, `inspect_stock`, `sim_scrub_*` (`rs_cam_viz/src/app/mcp/simulation.rs:249-339`) | MCP | the viz `SimulationResults.mesh` and `SimCheckpoint::mesh()` of the GUI lane | Yes. The GUI lane is `Viewer`. |
| GUI render, scrub, deviation colours (`controller/events/compute.rs:832`, `:912`, `:928`; `app/simulation.rs:189`; `render/sim_render.rs:120`) | GUI | the composite mesh, the deviations, the checkpoint stocks | Yes. `Viewer`. |

Decision (one owner): a batch command that makes an image builds the mesh on demand from a kept checkpoint stock through `SimCheckpointMesh::build_mesh_at_stride`. No command sets `Viewer` for its run. A future CLI screenshot of the final stock builds, for each group, the mesh of the last checkpoint of that group through the same door. For a Z group that mesh uses the same stock, the same drill walls and the same frame as `finish_group` [C: `simulate.rs:672-688` against `:2010-2055`; I: bit-equal at the same stride; the sentry check 1 proves it].

The stocks that the on-demand door needs, so that stage 2 never drops them:

- every checkpoint whose boundary is the last op of a run-book segment (`export/runbook/scene.rs:80-86`);
- for `variants`, the checkpoint at the final boundary of each setup (`variants.rs:775-786`);
- for a final-stock image, the last checkpoint of every group, the final group included. A later group reads the tail stock of an earlier group as its carry stock, so stage 2 keeps those already [I]. No later group reads the tail stock of the final group. Check `kept_grids()` of RETENTION against it before stage 2. If `kept_grids()` does not hold it, add it, and count one grid more (0.288 GiB on wanaka [M: RETENTION E2]) in the stage-2 numbers.

Stage 2 keeps these stocks under `Batch` always (operator question Q1 offers the alternative).

## 3. The edit list (in order, a gate after each step)

Wrap every cargo command in `timeout` and run it through `scripts/cargo_lane.sh`.

### Stage 1: the mesh family

0. Pin today's bits. Add the new sentry file with check 1 only, written against the fields of today (`result.mesh`). Record the `hash_mesh` value of the `Viewer` fixture as a constant in the test.
   Gate: the test is green on HEAD. The lead commits it as an instrument.
1. Core (one step; the types do not compile in parts):
   - the types of 2.1, the run of 2.3, the key of 2.5, the estimate of 2.4;
   - `build_sim_request` (`session/compute.rs:2599-2625`) writes `Batch` and loses its model mesh argument; delete the model mesh build in `session/compute/simulation.rs:305-312` and the `None` argument in `simulation_preflight.rs`;
   - `simulate_candidate_isolated` (`session/compute.rs:2685-2705`) writes `Batch`;
   - the core tests and benches: each `SimulationRequest { .. }` literal states `reads` (82 literals in all crates [C: rg]); each result literal writes `display: None` (23 `deviations: None` sites in 21 files [C: rg]); each reader of `.mesh` or `.deviations` reads `display`;
   - `wanaka_step5_mc_revalidation.rs:109-113` (`#[ignore]`, session door) checks the last checkpoint mesh of each group through `build_mesh()` in place of `result.mesh`;
   - port the sentry check 1 of step 0 to `display`; keep its pinned constant.
   Gate: `--test a_batch_run_builds_no_display_mesh_mor` (the pin), `--test sim_prefix_memo_s5`, `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`, `--test memory_budget_core_b1_b2_b3`, `--test one_memory_preflight_for_every_surface_c`, `--test a_display_stride_degrades_before_a_refusal_d`, `--test a_plan_carve_is_the_simulated_prior_stock_p2`, `--test stock_carries_across_setups_s0`, `cargo test -p rs_cam_core -q --lib`.
2. Viz:
   - `core_simulation_request` writes `Viewer { deviation_model }`;
   - `controller/events/compute.rs:832`, `:912`, `:928` read `simulation.core.display`; `None` gives an empty mesh and the empty-mesh notice of `:832`;
   - `core_simulation_from_lane` (`compute.rs:2889-2925`) writes `display: None`;
   - `compute.rs:1222` passes `SimReadsKind::Viewer`;
   - `compute/worker/tests.rs:3922` is red by design: it compares the GUI need (`Viewer`) with `session.simulation_need` (`Batch`). Change it: assert that the session need has `load.display == Batch`, set it to `Viewer`, then assert equality with the GUI need;
   - the 20 request literals of `compute/worker/tests.rs` and the others of 3.1 write `Viewer`.
   Gate: `--test a_batch_run_builds_no_display_mesh_mor` (the pin), `cargo test -p rs_cam_viz -q --lib` (alone, `-j 4`, `--test-threads 2`), `cargo test -p rs_cam_mcp -q`.
3. CLI: `project.rs:618` passes `SimReadsKind::Batch`. Nothing else in the CLI reads a field that changes [C: rg `\.mesh\b|\.deviations|checkpoints` in `rs_cam_cli/src`].
   Gate: `cargo test -p rs_cam_cli -q`; clippy (the full lint of root `CLAUDE.md`).
4. The sentry of section 4, complete.
   Gate: the sentry green, then each injection red, then green again.
5. Measure (lead only, the machine quiet):
   - `bench.sh` on `rivmap100_tiered_finish` against `band/wlwin`: `IDENTICAL`. `compare_runs.py` compares the G-code, `summary.json`, each `tp_*.json` and `simulation.json`; it does not compare the run book [C: `tools/compare_runs.py`, docstring and `main`]. So also run `cmp` on `job.runbook.html` of the two folders. No CLI output derives from the composite mesh, the deviations or the memory estimate (Evidence E2, "Benchmark outputs").
   - The wanaka 0.1 mm run (`wanaka_rss.sh`): the `Mesh` column of `mem.txt` is 0 at every line; the peak is about 12.7 GiB.

### Stage 2: the kept grids (RETENTION edits 2 to 7, amended)

RETENTION stop rule S1 is met: the `wanaka_d` memory log explains the RSS at each line, and the missing owner (`column_deviations`) is deleted [M: `STATUS.md`, "Wanaka 0.1 mm with the memory log", and `wanaka_e`]. Edits 2 to 7 stand with these changes:

- Delete `StockKeep` and its `#[default] Scrub` from that design. The keep rule reads `SimReads`: `Viewer` keeps every stock (the scrub of today); `Batch` keeps the grids of `kept_grids()`.
- Do not add `SimulationOptions::keep` or `PlanWalkOptions::keep`. The session door is `Batch` already.
- `GlobalKey` gets no second field: `reads` holds the rule.
- `kept_grids()` under `Batch` always holds the stocks of the list in 2.6.
- The `held_grids x dexel` term of `SimulationLoad` applies under `Batch` only.
- Recompute the expected peaks from 13.12 GiB (Evidence E5), not from 17.47 GiB.

Gate of stage 2: the RETENTION sentry `a_run_keeps_only_the_stocks_its_readers_need_ret` with its injections I1 to I7; `band/wlwin` `IDENTICAL` (the run book of that run reads a kept stock); a wanaka run with and without `--emit-gcode`.

## 4. The sentry and the injections

File: `crates/rs_cam_core/tests/a_batch_run_builds_no_display_mesh_mor.rs`. Two fixtures, on the request helper of `sim_prefix_memo_s5.rs`: fixture A has two groups (one Z group, then one lateral group) and one drill op; fixture B has one Z group only. Each run uses `Admission::unbudgeted()` unless a check says otherwise.

1. `Viewer` with a deviation model on fixture A: `display` is `Some`; `hash_mesh(&display.mesh)` equals the step-0 constant; `deviations` is `Some` and not all zero. On fixture B, `display.mesh` equals `checkpoints.last().build_mesh()`, bit for bit (the on-demand door gives the composite).
2. `Batch` on the same fixture: `display` is `None`. Every other field equals the `Viewer` result: `boundaries`, `total_moves`, `group_starts`, the checkpoint count, each checkpoint stock (`rays_eq`), each prior stock, the cut trace, the collision lists, `display_degrade`.
3. The estimate: `of_request(Batch).load.estimate(c)` has `composite_mesh == 0` and `scrub == 0`, and its other terms equal the `Viewer` terms. Under a room where `Viewer` gets stride above 1, `admit` gives `Batch` stride 1.
4. The memo: a run stored under `Batch` and a `Viewer` request on the same chain give a miss with reason `"reads"`, and the reverse. The same kind hits.
5. The session door: `ProjectSession::run_simulation` on a small project gives `display: None`, and `simulation_need(..).load.display == Batch`.

Injections that must go red (each one alone):

- I1: `run_simulation_memoized` calls `finish_group` and builds `display: Some` under `Batch`. Check 2 goes red.
- I2: `compute_deviations` runs under `Viewer { deviation_model: None }` with the stock as model (or deviations under `Batch`). Check 1 or 2 goes red.
- I3: `GlobalKey::of` does not hold `reads`. Check 4 goes red.
- I4: `estimate_cells` ignores `load.display`. Check 3 goes red.
- I5: `build_sim_request` writes `Viewer`. Check 5 goes red.
- I6: `finish_group` skips the lateral append under `Viewer`. Check 1 (hash) goes red.
- I7: `index_stride_floor` or `display_stride_cap` ignores `Batch`, so `Batch` takes stride 2. Check 3 goes red.

## 5. Stop rules

- S1: `band/wlwin` is not `IDENTICAL` after step 5. Stop and report the first byte that differs. No CLI output may move.
- S2: the `Viewer` hash differs from the step-0 constant. Stop. The GUI picture must not change.
- S3: the search finds a production reader of `display` outside the viz lane (`rs_cam_viz/src/controller/events/compute.rs`, `app/simulation.rs`, `app/mcp/simulation.rs`, `render/`). Stop and report it with file:line.
- S4: an edit needs a field on `SimulationOptions` or a `Default` for `SimReads`, `SimReadsKind` or `SimulationLoad`. Stop. That is the hidden default the brief forbids.
- S5: the wanaka peak falls by less than 0.3 GiB after stage 1. Keep the change; report it before stage 2 (the mesh was then not alive at the peak).
- S6: do not start stage 2 before the stage-1 numbers are in `STATUS.md`.
- S7: `simulate_s` on the benchmark grows by more than the run noise (9.92 to 9.94 s [M: `STATUS.md`, `band/wlwin`]). Stop and report.

## 6. Operator questions (real choices only)

- Q1: under `Batch`, stage 2 always keeps the run-book stocks. A wanaka CLI run without `--emit-gcode` then holds 2 grids more (0.58 GiB [M: RETENTION E2, 16 against 18 grids, 0.288 GiB each]). The alternative is a required run-book argument on the session door (195 callers [C: rg]). Recommendation: keep them always.
- Q2: one job gives two preflight numbers: the GUI and MCP number (`Viewer`) and a lower CLI number (`Batch`). The output numbers stay equal. Accept? (RETENTION Q2 has no recorded ruling.)
- Q3: no CLI command ever sets `Viewer`. A future CLI screenshot builds through `build_mesh_at_stride` from kept stocks. Accept?

## Evidence (for the lead)

### E1. Premise check: does the item still pay?

- Memory, wanaka 0.1 mm: the composite mesh is 424,029,522 B (0.395 GiB) and the deviations 34,614,600 B (0.032 GiB) [M: `UNREAD_FIELDS_SWEEP.md` rows 1 and 6, from `~/.cache/rs_cam_simperf/wanaka_d/mem.txt`]. The mesh is alive at the peak line: 0.41 GiB after group 0, 0.39 GiB after group 3 [M: `STATUS.md`, wanaka_d owners table]. The present peak is 13.12 GiB [M: `STATUS.md`, `wanaka_e`, 13,756,244 KiB]. Stage 1 gives about 12.7 GiB (3.3 %) [I]. `finish_group` also holds a local and a global group mesh for a short time [C: `simulate.rs:2025-2041`]. If that falls on the peak, the gain is larger [I].
- Memory, `rivmap100_tiered_finish`: mesh 116,582,736 B and deviations 9,715,232 B [M: sweep rows 1 and 6]. The benchmark RSS is 1.13 to 1.16 GB [M: `STATUS.md`, `band/wlwin`]. The RSS is 254.9 MB at 44.9 s, after generation and before the closing simulation [M: `band/wlwin/stderr.log`, "plan carve cache cleared", `rss_after_bytes=254881792`]. So the peak is in the simulation or later, and the gain can reach about 0.13 GB [I].
- Time: `run_prof_01/script.txt` has one leaf sample per line, 182,095 lines [M]. The mesh and deviation symbols hold about 121 lines: `compute_deviations` 26, `marching_cubes` 12, `transform_stock_mesh` 8, `SpatialIndex>::build` 9, `ModelZQuery` 58, `append_transformed` 8 [M: grep counts]. That is at most 0.07 % of the CPU samples; `SpatialIndex::build` and `ModelZQuery` can also be generation [I]. This design claims no time gain. The benchmark `simulate_s` before and after is the measurement (step 5).
- Verdict: the memory pays on wanaka and on the benchmark. The time does not.

### E2. Reader search (all crates; production apart from tests)

`SimulationResult::mesh`:

- Production: `rs_cam_viz/src/controller/events/compute.rs:832` (empty-mesh notice), `:928` (into `SimulationResults.mesh`); `rs_cam_viz/src/app/simulation.rs:189` reads the viz `SimulationResults`, not core; census `simulate.rs:2199` [C].
- Tests: `simulate.rs:3615`, `:4143`; `rs_cam_viz/src/compute/worker/tests.rs:1863`; `app/simulation/scrub_tests.rs:164`; `app/simulation.rs:1111`; `a_plan_carve_is_the_simulated_prior_stock_p2.rs:1127`; `wanaka_step5_mc_revalidation.rs:109-113` (session door, `#[ignore]`); `sim_prefix_memo_s5.rs:193`; `sim_identity_setup_playback_frame.rs:314`; `stock_carries_across_setups_s0.rs:569` [C]. `a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth.rs:821` `&r.mesh` is a model mesh, not this field [C].

`SimulationResult::deviations`:

- Production: `controller/events/compute.rs:912` into `playback.display_deviations`, drawn by `render/sim_render.rs:120`, `:138`; census `simulate.rs:2200` [C].
- Tests: `a_resume_at_the_first_changed_entry_is_the_cold_run_r1.rs:215`; `sim_prefix_memo_s5.rs:195`, `:1244`, `:1368` [C]. Each of them uses a core request literal, so each writes `Viewer`.
- `variants.rs:1144` (`args.deviations`) reads `collect_checkpoint_column_deviations`, not this field [M: sweep].

Checkpoint mesh (`build_mesh`, `build_mesh_at_stride`, `scrub_stock`):

- Production: `export/runbook/scene.rs:579`; `rs_cam_viz/src/state/simulation.rs:1069`, `:1087`; `rs_cam_viz/src/compute/worker.rs:304`; `rs_cam_viz/src/app/mcp/simulation.rs:286` [C]. These read checkpoint stocks, not the composite. Stage 1 does not touch them.

`PrefixState::composite_mesh`: `sim_prefix.rs:1022`, snapshot bytes `:1228-1229`, cold value `:1652`; destructure `simulate.rs:2975-2997` [C].

Session store and save: `store_simulation` (`session/result_provenance.rs:355-362`) keeps the result as given [C]. `project_file.rs` saves no simulation [M: sweep]. The GUI session copy already holds an empty mesh and `deviations: None` (`core_simulation_from_lane`, `controller/events/compute.rs:2889-2925`) [C].

Surfaces:

- CLI `project` (summary, `--sim-artifact`, run book, diagnostics, `--emit-gcode`), `variants`, `rough_score`, `smoke`: no reader of `mesh` or `deviations` [C: rg in `rs_cam_cli/src`]. `project.rs:1792-1843` prints `display_degrade`; it is `None` at stride 1 [C: `stock_mesh.rs:213`].
- MCP production tools read the GUI lane [C: `app/mcp/simulation.rs:249-339`]. `app/mcp/commands/dressups.rs:243` and `app/mcp/commands/stock_changes.rs:666` call the session door inside test code only [C].
- Missed readers found by this search: none outside the lists above.

Benchmark outputs (`~/.cache/rs_cam_simperf/band/wlwin`) [M: rg]:

- `summary.json` has no key with `estimat`, `budget`, `preflight`, `bytes`, `stride` or `admit` in its name. The `"estimated"` values at lines 104, 109 and 114 are `tool_facts` states, and `force_budget` is a feeds limit. No mesh, vertex, deviation or degrade key exists.
- `job.runbook.html`: the one `estimat` match is the tool stickout state "estimated (bare number before K3 (2026-11))".
- So the `Batch` change of the CLI preflight number (Q2) moves no compared output, and S1 cannot fire on a correct change.

### E3. Blast radius [C: rg at HEAD]

- `SimulationRequest { .. }` literals: 82 in 33 files (20 in `rs_cam_viz/src/compute/worker/tests.rs`).
- Result literals with `deviations: None`: 23 in 21 files.
- `SimulationLoad` literals or defaults: 18 in 6 files.
- Session door callers (`.run_simulation(`, `.run_simulation_memoized(`): 195. They do not change.
- `SimulationOptions { .. }` and `SimulationOptions::default()` sites: 282. They do not change.

### E4. Alternatives rejected

- A field on `SimulationOptions` (RETENTION `StockKeep`, `#[default] Scrub`): `SimulationOptions` has `impl Default` [C: `session/mod.rs:1791`], and 282 sites spread it. The field would hide the choice. Rejected; this design replaces `StockKeep`.
- `Option<Arc<StockMesh>>` beside `Option<Vec<f32>>` on the result: it can state deviations without a mesh. Rejected for `Option<SimDisplay>`.
- Keep `model_mesh` beside a display flag: the pair can state a model mesh under `Batch`. Rejected; `deviation_model` lives in `Viewer`.
- A required argument on the session door: 195 callers change for one value that is always `Batch` in production. Rejected (Q1 is the stage-2 case of the same choice).
- A command that sets `Viewer` to make an image: it builds a full-resolution composite where the run book builds a small mesh at the image stride [C: `scene.rs:567-579`]. Rejected.

### E5. Expected peaks [I, from the measured owners]

| Job | Now [M] | After stage 1 | After stage 2 (run book stocks kept) |
|---|---|---|---|
| wanaka 0.1 mm, CLI | 13.12 GiB (`wanaka_e`) | about 12.7 GiB (- 0.395 - 0.032) | about 10.7 GiB (- 7 grids x 0.288 = - 2.01 GiB [M: RETENTION E2]) |
| wanaka 0.1 mm, CLI, Q1 alternative and no run book | 13.12 GiB | about 12.7 GiB | about 10.1 GiB (- 9 grids, - 2.59 GiB) |
| `rivmap100_tiered_finish` | 1.13 to 1.16 GB | about 1.00 to 1.04 GB if the mesh is alive at the peak | about 20 MB less (one grid [M: RETENTION 2.7]) |
| wanaka, GUI | not measured | no change (`Viewer`) | no change (`Viewer` keeps every stock) |

The stage-2 gain at the peak depends on when a stock is dropped. The wanaka run with the memory log decides it.

### E6. Notes for the lead (not in scope)

- The session door translates the model mesh by the negative stock origin before the deviations (`session/compute/simulation.rs:299-312`). The GUI builder passes the first model mesh as it is (`controller/events/simulation.rs:388-393`). After stage 1 only the GUI computes deviations. Check that its frame is correct before anyone trusts the deviation colours [I].
