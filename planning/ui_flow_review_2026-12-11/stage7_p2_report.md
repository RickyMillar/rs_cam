# Stage 7 P2 report: F02 door (out of date keeps the result)

Status: S7-L12 and its amendment (identity) are carried out (section
"S7-L12" at the end). NEW STOP 4: the identity test makes two sentries red
that build a view result by hand with no adopt marker:
`a_collision_is_the_same_warning_on_every_surface_q6` (2 tests) and
`one_verdict_on_every_surface_s1c` (1 test). I did not change them. The
lead decides. The full viz crate run and clippy did not run. Nothing is
committed. The sections before "S7-L12" record the earlier passes.

## What I built

- `AppController::mark_simulation_out_of_date` (controller/events/simulation.rs).
  It cancels the Analysis lane, sets `submitted_simulation_epoch`,
  `submitted_edit_counter`, `submitted_collision_epoch` and
  `submitted_collision_scope` to `None`, and sets `playback.playing = false`.
  It keeps `results`, `last_run`, the playhead, the live stock, `checks`
  and the collision markers.
- `invalidate_simulation` is renamed `reset_simulation` (no alias). Only
  `handle_reset_simulation` calls it in production.
- `PanelSideEffects::invalidate_simulation` is renamed
  `simulation_out_of_date` (state/mod.rs).
- The gate in `SimulationState::refresh_triage_cache`
  (state/simulation/issue_triage.rs): when `simulation_freshness` is not
  `SimFreshness::Current`, the build reads a `SimulationState::default()`
  view for the evidence, the cut trace and the load report.
- New test `an_edit_keeps_the_result_out_of_date_s7`
  (controller/tests/an_edit_keeps_the_result_out_of_date_s7.rs, registered
  in controller/tests/mod.rs).
- Docs: controller/CLAUDE.md:17 has the design's text (3714 chars);
  freshness.rs `SimFreshness` doc (old 169-175) and the arm-order doc
  (old ~292).

## Where the code differs from the design

1. The gate also replaces the cut trace and the load report, not only
   `project_evidence()`. `verdict_findings` takes `cut_trace_arc()` and
   `cached_load_report` reads the trace; both would carry the old run.
2. The cache key: `TriageEntry` is in state/simulation.rs (not mine). The
   freshness arm (`current: bool`) is hashed into `evidence_fp` together
   with the fingerprint of the evidence that the build reads. `matches`
   does not change.
3. `mark_simulation_out_of_date` does not call `clear_collision_markers`:
   the markers draw `checks`, and the design keeps `checks`.
4. `reset_simulation` keeps its old body. It does not clear
   `submitted_collision_epoch` (as before).

## Edit callers (old line → new call)

| Old site | New call |
|---|---|
| controller.rs:547 `discharge_panel_side_effects` (owed flag) | `mark_simulation_out_of_date` |
| controller.rs:571 `apply` (`effects.simulation_cleared`) | `mark_simulation_out_of_date` |
| undo.rs:50 machine undo | `mark_simulation_out_of_date` |
| undo.rs:129 machine redo | `mark_simulation_out_of_date` |
| undo.rs:240 pin / other snapshot undo | `mark_simulation_out_of_date` |
| undo.rs:268 `apply_tool_snapshot` | `mark_simulation_out_of_date` |
| model.rs:390 RemoveSetup, run in flight only | `mark_simulation_out_of_date` |
| simulation.rs:22 `handle_reset_simulation` | `reset_simulation` |

Test call: app/simulation/scrub_tests.rs:575 (fn pointer) → `reset_simulation`.

## Undo

The test edits the stock, then undoes it (`UndoAction::StockChange`,
`AppEvent::Undo`). The undo applies a command that drops the core
simulation again, so the freshness stays `EditedSince` and the verdict
equals the verdict after `reset_simulation`. The design does not say what
undo should do; this is what happens, and it is safe. The test pins it.

## Injections (§5)

- `controller.rs` apply calls `reset_simulation` → red:
  `an_edit_keeps_the_result_out_of_date_s7.rs:121:5: the edit must keep the view result`.
- `refresh_triage_cache` reads the evidence when out of date
  (`let current = true;`) → red:
  `an_edit_keeps_the_result_out_of_date_s7.rs:166:5: after the edit and its undo, the verdict must equal the verdict after Reset`
  (left: notes "Chipload: simulation out of date" etc. from the old trace).
- Both restored with `command cp -f` and `cmp` (no output). Note: with the
  injection the old rapid collision was not in `to_act_on` (the op reads
  Stale), so the first assertion on the rapid did not catch it; the full
  report equality did.

## STOP 1 (§6 rule 1): direct readers of the old evidence

Through the gated cache (safe): `verdict_report` (state/freshness.rs:138)
and so the status bar (ui/status_bar.rs:194), Readiness (ui/readiness.rs:119),
sim_op_list.rs:350/:665, sim_diagnostics.rs:130/148/271/278/519/597/883/1800
(verdict and triage, the Warnings tab), workspace_bar.rs:192, verdict.rs:61,
MCP `mcp_bridge.rs:1808`.

Direct readers (not gated):

1. **MCP `viz_project_evidence`** (app/mcp/diagnostics.rs:734 →
   `SimulationState::project_evidence_for`, which reads `checks` and
   `results` raw). Callers: `get_project_diagnostics` (:721),
   `get_toolpath_diagnostics` (:702), `mcp_diagnostic_snapshot` (:632), the
   narration coverage sentence (:212), and `build_mcp_diagnostics`
   (controller/events/compute.rs:2679, MCP `get_diagnostics`). Core
   `diagnostics_with_evidence` (core session/compute/diagnostics.rs:1325-1350)
   counts the attributed rapids with no freshness check, and
   `from_project_diagnostics.rs` `state_for(RapidCollision)` gives
   `DiagnosticState::Current`. So after an edit the MCP reply lists the
   old rapid (and obstacle, contact, holder) collisions as current. Before
   P2 the evidence was empty after an edit. **This is a safety regression.**
2. **MCP `inspect_collisions_json`** (app/mcp/simulation.rs:1199-1229):
   gates on `has_results()` only, reads `project_evidence()` and
   `located_holder_collisions()`. After an edit it lists the old
   collisions with no out-of-date mark.
3. **Readiness rapid row** `rapid_collision_check` /
   `rapid_collision_detail` (ui/readiness.rs:332-352): `has_results()`
   is now true after an edit, so the row reads `Pass` / "None detected"
   from the export rows instead of "Run simulation first". That is a
   "Clear" for a check that did not run (§6 last rule).
4. `preflight_warnings` (io/export.rs:354-366) passes `sim.cut_trace_arc()`
   and `cached_load_report` raw to core `export_warnings`. The verdict
   joins these rows. In the new test the report after the edit equals the
   reset report, but the fixture trace is empty, so this is not proven for
   a real trace. Open point.
5. `estimate_total_time` (ui/readiness.rs:748-757) reads the old trace for
   the cycle time; `simulation_freshness`-independent. Not a finding, but
   a number from the old run. Open point.
6. `toolpath_lineage_reply` (state/freshness.rs:373) reads the old trace
   for `lineage_measured`. Open point.
7. Readiness holder row (`holder_clearance_state`, readiness.rs:437) reads
   `checks` with its own epoch staleness test: safe.
8. The sorted issue list (`ensure_issue_cache`, issue_triage.rs:330) reads
   the boundaries and the debug traces of the kept run (simulation panel
   list). Not a verdict, but it lists the old run's issues. Open point.

One door would cover items 1 and 2 and the triage build:
`SimulationState::project_evidence_for` (and `project_evidence`) in
issue_triage.rs could apply the same freshness gate. I did not patch it:
the brief says do not patch a surface. Lead decides. Item 3 needs a
freshness test in readiness.rs (P4/P5 file).

## STOP 2: tests that pin the cleared result (files I do not own)

`cargo test -p rs_cam_viz --lib`: `test result: FAILED. 765 passed; 6 failed; 2 ignored`.

Pin the reversed invariant (old controller/CLAUDE.md:17):
- `controller/tests/sim_stale_is_the_core_answer_g_freshnessdisagree.rs:261`
  `a_mirrored_edit_leaves_no_run_g_freshnessdisagree`: "the door mirrors
  the drop into the view, so there is no trace left to qualify" (left
  `EditedSince(..)`, right `NoRun`).
- `controller/tests/view_simulation.rs:38`
  `a_panel_stock_edit_clears_the_view_simulation_wp19`: "the session
  dropped its simulation and the viewport still draws one."
- `controller/tests/view_simulation.rs:159`
  `a_toolpath_edit_clears_the_view_simulation_wp19`: "the viewport must not
  go on drawing the run of a job that no longer exists".

These three assert the behaviour that O5 reverses; the new expectation is
`results.is_some()` and `EditedSince`. They need the lead's word.

Fixtures with a view result and no core simulation
(`ProjectSession::new_empty()`, so the freshness is `EditedSince` and the
gate builds empty evidence) in `state/simulation/tests.rs`:
- :803 `a_result_adoption_rebuilds_the_triage_once_g_cachekeys` ("the
  cache differs from a fresh triage": the test builds the fresh triage
  from the raw evidence).
- :561 `evidence_movement_invalidates_the_cached_triage` ("the holder
  report must force a rebuild": the gated evidence does not move).
- :503 `invalidate_then_resimulate_misses_the_triage_cache` ("the cache's
  Weak reserves the freed address").
These need a core `AdoptSimulation` in the fixture (as
`controller_holding_a_run` does), or a new statement of what they pin.
No production path holds a view result with no core simulation and reads
it as current.

## S7-L11 (lead ruling): one predicate, one gated door

### What I built

- `SimulationState::is_current(&self, session) -> bool`
  (state/simulation/issue_triage.rs): `simulation_freshness == Current`.
- `SimulationState::current_cut_trace_arc(session)` and
  `current_load_report(session)`: the trace and the load report of the run
  when it is current, else the values with no trace (the Reset values).
- `project_evidence_for(session)` is THE gated door. Not current →
  `ProjectEvidence::default()` (no temporary `SimulationState`), then the
  holder outcomes pass `session.holder_checks_with_stock` as after Reset.
- The raw `project_evidence()` is `pub(crate)` with the doc "Raw: only the
  cache key and tests read it". `pub(super)` is not possible: the
  controller tests `rapid_collision_verdict_g_rapidframe.rs` (:133, :252)
  and `the_gui_adopt_reads_the_rough_coverage_g_roughcov.rs` (:172, :211)
  read it raw. I did not change them.
- `refresh_triage_cache`: no `Self::default()` view. It reads
  `is_current`, the door, and the trace and the load report gated on
  `is_current`. The fingerprint reads the raw evidence when current, else
  `ProjectEvidence::default()`, and hashes the `current` bool.

### Readers

| Reader | Change |
|---|---|
| app/mcp/diagnostics.rs `viz_project_evidence` | Confirmed: it calls the door. No edit. |
| app/mcp/simulation.rs `inspect_collisions_json` | Not current → the same reply as no results (`"No simulation results. Call run_simulation first."`). The rapid rows read the door. |
| io/export.rs `preflight_warnings` | Trace: `current_cut_trace_arc`. Load report: `viz_load_report` → `current_load_report`. |
| io/export.rs `export_through_core` | Reads the same `viz_load_report` (now gated) and its `sim_trace` is `current_cut_trace_arc`. This is one site more than the brief named: the report and the trace must come from one place (K5). |
| ui/readiness.rs `rapid_collision_check` / `_detail` | `has_results` → `is_current`. "Run simulation first" stays. |
| ui/readiness.rs `estimate_total_time` | Trace: `current_cut_trace_arc` (the Reset estimate when not current). |
| state/freshness.rs `toolpath_lineage_reply` | Reads the door. |
| `ensure_issue_cache` | Not changed. |

### Tests

- New: `every_evidence_reader_reads_the_reset_answer_after_an_edit_s7`
  (same file as `an_edit_keeps_the_result_out_of_date_s7`). The fixture
  run now holds one rapid collision (move 40) and a non-empty cut trace
  (two cutting samples of the toolpath). Before the edit: the core
  diagnostics of `viz_project_evidence` count 1 rapid, `inspect_collisions`
  lists move 40, the pre-flight has 1 rapid row, the readiness row is
  `Fail`. After a stock edit: none lists the rapid, and the diagnostics,
  the `inspect_collisions` reply, the pre-flight, the readiness rapid row
  (status and detail) and the cycle time equal their values after Reset.
- O5 updates (each also asserts the verdict after the edit equals the
  verdict after Reset):
  - `a_mirrored_edit_leaves_no_run_g_freshnessdisagree` →
    `a_mirrored_edit_marks_the_run_out_of_date_g_freshnessdisagree`
    (old `NoRun`; new `EditedSince(_)` and `results.is_some()`).
  - `a_panel_stock_edit_clears_the_view_simulation_wp19` →
    `a_panel_stock_edit_marks_the_view_simulation_out_of_date_wp19`.
  - `a_toolpath_edit_clears_the_view_simulation_wp19` →
    `a_toolpath_edit_marks_the_view_simulation_out_of_date_wp19`
    (old `last_run.is_none()`; new `last_run.is_some()`).
- state/simulation/tests.rs: new helper `adopt_core_simulation`. The two
  `new_empty` tests adopt a core run first. The cachekeys test also adopts
  a result for row 0 ("Unused", else `Ungenerated`) and adopts the core run
  again after the row 1 adoption (that adoption drops it). Its fresh
  triage reads the door. Each test pins what it pinned before.
- Three more fixtures wrote a view result with no core run and went red on
  the gate. I fixed them the same way, with a new shared helper
  `controller::tests::adopt_a_core_run` (controller/tests/mod.rs):
  - controller/results_parity_tests.rs
    `mcp_get_diagnostics_collision_count_comes_from_evidence`.
  - controller/tests/diagnostics_null_without_trace_u2.rs (also
    `generate_all_for_test`, else `Ungenerated`).
  - controller/tests/machine_import_during_a_run_g_machinestale.rs: a
    MOVED PIN, see below.
- tests/a_contact_finding_reaches_every_gui_surface_p22_0c.rs (external
  crate, cannot see `pub(crate)`): :80 builds `ProjectEvidence` from
  `sim.checks.core_contacts` / `flute_contacts` and the session trace;
  :119 asserts `sim.checks.collision_report.is_none()` (the raw holder map
  is empty exactly when no report exists).
- Comments: `invalidate_simulation` is gone from every comment
  (controller/events/mod.rs, compute.rs, ui/properties/panel_apply.rs,
  state/simulation/tests.rs, the two controller tests).

### Injection 3 (S7-L11)

`project_evidence_for`: `if self.is_current(session)` → `if true`. Red:
`every_evidence_reader_reads_the_reset_answer_after_an_edit_s7` panicked at
s7.rs:303 ("after the edit no reader may list the old rapid").
`an_edit_keeps_the_result_out_of_date_s7` stayed green under this
injection: the core verdict already reads the edited op as stale, and the
trace gate (still in place) carries the notes. Restored with
`command cp -f`; `cmp` shows no difference.

### `render_pipelines_headless_g_pipesmoke` alone

Run 1: `test result: ok. 8 passed`. Run 2: `signal: 11, SIGSEGV`. The
binary crashes on some runs with no other job. Record: flaky on the P2
tree (1 of 2 alone crashed). Cause not known.

### STOP 3: `Ungenerated` hides a run that the core holds

`tests/a_collision_is_the_same_warning_on_every_surface_q6.rs` is red:
`a_collision_is_the_same_warning_on_every_surface_q6` (:197, the card is
`Warning`, the pin is `Fail`) and `no_collision_row_passes_the_card_q6`
(:226, `Warning`, the pin is `Pass`). A probe assertion in the fixture
(removed again, `cmp` clean) shows the freshness is
`Ungenerated(ToolpathId(3))`: the core fixture
`k6_project::generated_and_simulated` leaves the `LEFT_OUT` op enabled
and not generated, on purpose. The core still holds the run, so the
export pre-flight (core rows) lists the rapid rows, but the readiness card
now reads "Run simulation first". Q6 parity (the same warning on every
surface) breaks. The card reads `Warning`, not `Pass`, so it does not
hide a collision as clean.

The same rule applies to every gated reader: with one enabled op not
generated, the verdict, `inspect_collisions`, the MCP diagnostics, the
cycle time and the lineage read the Reset values, although the core run
of the other ops is current. (The first-pass gate in
`refresh_triage_cache` already did this for the verdict.)

Options for the lead: (a) `is_current` = the core holds the run
(`EditedSince` and `NoRun` / `Released` / `Running` are out,
`Ungenerated` is in); (b) keep `Current` only and move the q6 pins (the
card reads `Warning` while an op is left out); (c) another rule. I did
not change the predicate or the q6 file.

### S7-L11 test results

- Focused lib filter (s7, freshnessdisagree, view_simulation, the state
  cache tests): `test result: ok` (23 tests, 0 failed) after the fixes.
- `--lib`: `test result: ok. 772 passed; 0 failed; 2 ignored`.
- `a_contact_finding_reaches_every_gui_surface_p22_0c`: `test result: ok. 2 passed`.
- `effects_are_stamped_wp19`: `test result: ok. 4 passed`.
- `rs_cam_mcp`: `test result: ok. 43 passed`.
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: clean.
- rustfmt `--check` on each changed `.rs` file: clean (only the new test
  file needed a format; no cascade, 25 dirty paths under `crates/`).
- Whole viz crate alone (`--no-fail-fast -j 2 -- --test-threads 2`):
  exit 101. 218 `test result: ok` lines. One target failed:
  `a_collision_is_the_same_warning_on_every_surface_q6`
  (`FAILED. 0 passed; 2 failed`, STOP 3). `render_pipelines_headless_g_pipesmoke`
  passed in this run (`ok. 8 passed`).

## Moved pins and texts

- controller/events/simulation.rs `the_state_door_raises_the_simulation_flag_f096`:
  old `results.is_none()` after the discharge; new `results.is_some()` and
  `EditedSince`. Why: O5.
- controller/events/simulation.rs `the_controller_door_clears_the_view_at_once_f096`
  → renamed `the_controller_door_marks_the_view_out_of_date_at_once_f096`;
  old `results.is_none()` and `NoRun`; new `results.is_some()` and
  `EditedSince`. Why: O5.
- machine_import_during_a_run_g_machinestale.rs: old: the cycle time of
  the refused run reads its trace (`MachineModel`, 123 s, not "not
  simulated"). New: basis is not `MachineModel`, and the estimate equals
  `project_cycle_time(session, gui, None)`. Why: S7-L11, a trace that is
  not current does not count.
- The three O5 test pins and names listed under S7-L11.
- tests/effects_are_stamped_wp19.rs `MAX_EXCLUDED_FILES` 47 → 48: the new
  test file is one more `#[cfg(test)]` module file. Assertion text names
  `mark_simulation_out_of_date`.

## Test results

- `an_edit_keeps` + f096 + scrub (lib filter): `test result: ok. 4 passed; 0 failed`.
- `effects_are_stamped_wp19`: `test result: ok. 4 passed` (after the pin move).
- `apply_contract_a3`: `test result: ok. 16 passed`.
- `freshness_surfaces_g_freshrender`: `test result: ok. 6 passed`.
- `one_verdict_on_every_surface_s1c`: `test result: ok. 2 passed`.
- `a_collision_is_the_same_warning_on_every_surface_q6`: `test result: ok. 2 passed`.
- `machine_import_during_a_run_g_machinestale` (lib): passed inside the lib run.
- `--lib`: `FAILED. 765 passed; 6 failed; 2 ignored` (STOP 2).
- `rs_cam_mcp`: `test result: ok. 43 passed`.
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: clean.
- rustfmt `--check` on each changed file: clean.
- Whole viz crate (`--no-fail-fast -j 4 -- --test-threads 2`, alone):
  2 targets failed. `--lib`: the same 6 failures as above
  (`FAILED. 765 passed; 6 failed; 2 ignored`). Every integration test
  binary is ok, except `render_pipelines_headless_g_pipesmoke`, which
  stopped with `signal: 11, SIGSEGV` after 2 of 8 tests. P2 changes no
  render code; I think this is the headless GPU driver, but I did not
  check it against the baseline (the lead holds the baseline logs).

## Breaks

- `AppController::invalidate_simulation` is gone; `reset_simulation` and
  `mark_simulation_out_of_date` replace it.
- `PanelSideEffects::invalidate_simulation` is renamed `simulation_out_of_date`.
- An edit no longer clears the viewport result; it reads `EditedSince`.
- `SimulationState::project_evidence` is `pub(crate)` (was `pub`).
- Out-of-date result: `inspect_collisions` answers "No simulation
  results"; the readiness rapid row reads "Run simulation first"; the
  cycle time, the pre-flight and the export load gate read no trace.
- Test renames: the three `_clears_` / `_leaves_no_run_` names above.

## Open points

- Other `cached_load_report` readers are not gated (not in the S7-L11
  list): ui/readiness.rs `load_report` (:518), ui/sim_op_list.rs:348,
  ui/sim_diagnostics.rs:42, ui/sim_timeline.rs:74,
  app/gpu_upload/toolpaths.rs:156, app/mcp/generation.rs:371,
  state/simulation.rs:318, :378. They show the kept run (the Simulation
  workspace look). The lead decides which of them is an "is it checked"
  reader.
- io/export.rs:875 run book `sim_trace` reads the raw trace.
- app/mcp/diagnostics.rs:632 reads `sim_trace` from `results` raw for
  `diagnose_toolpath_with_held_trace`.
- The two controller tests that read the raw `project_evidence()`.
- The "Results stale" texts are P3.
- The pipesmoke SIGSEGV (flaky, cause not known).

## S7-L12 and the amendment (identity, not presence)

### What I built

- `SimulationRunMeta.core_run: Option<u64>` (state/simulation.rs). The GUI
  adopt (controller/events/compute.rs, the `Ok` arm of
  `Command::AdoptSimulation`) records `session.simulation_run()`. A core
  refusal leaves `None`.
- `crate::state::freshness::core_holds_the_view_run(session, sim)`: THE one
  identity test. True when `last_run.core_run` is `Some(n)` and
  `session.simulation_run() == Some(n)`.
- `simulation_freshness` reads `!core_holds_the_view_run` where it read
  `session.simulation_result().is_none()`. A core run that is not the
  view's run reads `EditedSince`.
- `SimulationState::is_current` = `has_results() && core_holds_the_view_run`.
- Other constructors of `SimulationRunMeta`: `controller_holding_a_run`
  (events/simulation.rs) records the run of its own core adopt;
  `controller_ready_for_undo` (tests/mod.rs) sets `None`.
- Fixture helpers record the run: `adopt_a_core_run` (controller/tests/mod.rs)
  and `adopt_core_simulation(session, sim)` (state/simulation/tests.rs; it
  now takes `sim`).

### Readers gated (S7-L12)

- Readiness `load_report` → `current_load_report`.
- MCP `tool_load_report` (`mcp_get_tool_load_report`, app/mcp/generation.rs):
  trace, report and `limit_rows` read the current run only. This is a
  read-only MCP reply. It does not feed generation, so it changes no
  generated feed and no move.
- Run book `sim_trace` (io/export.rs) → `current_cut_trace_arc(..).cloned()`.
- `mcp_diagnostic_snapshot` trace (app/mcp/diagnostics.rs) →
  `current_cut_trace_arc`.

### Readers left raw (deliberate; they show what is on screen, P3 adds the band)

`sim_op_list` (app/mcp/simulation.rs), `sim_timeline`, `sim_diagnostics`,
the GPU upload (`gpu_upload/toolpaths.rs`), and `cached_load_report`
(state/simulation.rs).

### Callers that store a core simulation in the live GUI session

| Caller | Also replaces the view result |
|---|---|
| `drain` of a simulation result, `apply(Command::AdoptSimulation)` (controller/events/compute.rs) | yes; it records `core_run` |
| the `SimulateAll` plan step (generate_all closing run) via `run_simulation_with_all` | yes; it lands in the same drain |
| the `SimulatePrefix` plan step (rest ops) | no core simulation: it stores a plan stock (`Command::AdoptPlanStock`), not `simulation` |
| MCP `run_simulation` (`mcp_run_simulation`) | yes; it submits the same run and lands in the same drain |

The worker calls the free function `run_simulation_memoized`
(compute/worker/execute/mod.rs); it stores nothing in the session. The
`session.run_simulation` callers in app/mcp/commands/{dressups,stock_changes}.rs
and the `run_simulation` call in app/simulation.rs are in `#[cfg(test)]`
code. So today no live path stores run B without the view adopt; the
identity test guards the case for a future path.

### New test

`a_core_run_the_view_did_not_adopt_does_not_count_s7`: the view holds run
A from the real drain; `adopt_a_core_run` stores run B and the test puts
run A back on the view marker. It asserts `is_current` false,
`EditedSince`, and the empty evidence. The `Ungenerated` case
(`an_ungenerated_op_keeps_the_evidence_and_an_edit_empties_it_s7`) stays.

### Injections

- A (presence version, `is_current` = `matches!(.., Current)`): q6 red at
  :197 and :226 (0 passed, 2 failed). Restored, cmp clean.
- B (`is_current` = `has_results()` only): `test result: FAILED. 1 passed;
  4 failed` on the `_s7` filter (s7.rs:189, :308, :370, :417). Restored,
  cmp clean.

### STOP 4: two sentries build a view result with no adopt marker

q6 (`app_state`, tests/a_collision_is_the_same_warning_on_every_surface_q6.rs:110)
and s1c set `simulation.results` by hand after a core
`AdoptSimulation`, and never set `last_run`. The identity test reads "the
view did not adopt this run", so freshness is `EditedSince(bits: 0)` and
the evidence is empty.

- q6: `:197` `left: Warning, right: Fail`; `:226` `left: Warning, right: Pass`.
- s1c: `:543` "the rapid check ran, the line must go: [\"Rapid collisions:
  not checked\"] (EditedSince(SimulationDropCauses { bits: 0 }))".

The reason is the fixture shape, not a product defect: the GUI never shows
a result without the drain adopt. A one-line fix per fixture is
`simulation.last_run = Some(SimulationRunMeta { epoch: None, core_run:
session.simulation_run() })` (both types are `pub`). The ruling S7-L12
says "do not change the q6 file", so I stop.

Other hand-built fixtures stay green: p22_0c (2), e6 legend (6),
now_playing s7 (1), g_vpstate (23), runbook (2), e6 framed (3).

### Test results (amendment)

- Focused `--lib` (`_s7 freshness wp19 triage cache machinestale u2
  collision_count`): `test result: ok. 63 passed; 0 failed` (5 `_s7` ok).
- q6: `test result: FAILED. 0 passed; 2 failed` (STOP 4).
- s1c: `test result: FAILED. 1 passed; 1 failed` (STOP 4).
- Not run (stop rule): the full `--lib`, `rs_cam_mcp`, the whole viz
  crate, clippy.
- rustfmt `--check`: clean on every changed `.rs` file.

### Break

`SimulationRunMeta` has a new public field `core_run`; every struct
literal must set it. `adopt_core_simulation` (test helper) takes `sim`.

### STOP 4 ruling: the fixtures are fixed

q6 and s1c are now owned for the fixture. The real adopt (the controller
drain, `adopt_a_core_run`) is crate-private, so an integration test
cannot call it. Both fixtures already run the core `AdoptSimulation` /
`run_simulation`. After it, each sets the view record of the GUI adopt:
`simulation.last_run = Some(SimulationRunMeta { epoch: None, core_run:
session.simulation_run() })`, with the comment "The view record of the GUI
adopt: the view shows the core run (S7-L12 amended: identity)." No
assertion in q6 or s1c changed; they go green on the fixture change
alone.

- q6: `test result: ok. 2 passed; 0 failed`.
- s1c: `test result: ok. 2 passed; 0 failed`.

Other integration fixtures that build a view result by hand (rg
`results = Some(SimulationResults` under tests/):

| Test | Result |
|---|---|
| p22_0c | ok. 2 passed |
| a_legend_chip e6 | ok. 6 passed |
| now_playing s7 | ok. 1 passed |
| g_vpstate | ok. 23 passed |
| runbook | ok. 2 passed |
| framed e6 | ok. 3 passed |
| rail_row_menus_stage2 (limits_fixture) | ok. 7 passed |
| g_readylimits (limits_fixture) | ok. 5 passed |
| g_ownbound (limits_fixture) | FAILED. 7 passed; 3 failed |
| ic3 (limits_fixture) | FAILED. 4 passed; 2 failed |

### STOP 5: `limits_fixture/mod.rs` has the same fixture shape

`tests/limits_fixture/mod.rs:275` builds `SimulationState::new()` and sets
`results` by hand with no `last_run`. Under identity the run is not
current, so the load report is the empty report and the Chipload card
does not paint:

- g_ownbound `:239` and `:262`: "no card titled \"Chipload\"";
  `:405`: "the fixture carries no `Within` + `Approximate` criterion".
- ic3 `:83`: "the default tab did not paint the \"Chipload\" card";
  `:339`: "the Metrics tab drew no card at the default width".

The cause is the same as STOP 4. The fix is the same view record after
the core run at :264. The file is not owned, so I did not edit it.

## Lead closure (2026-12-17)

- The agent session ended in a machine-wide crash (tmux server down at
  11:14) during STOP 5. The lead applied the STOP 5 fix: the view record
  in `tests/limits_fixture/mod.rs`, the same shape as q6 and s1c. No
  assertion moved in q6, s1c or the limits files.
- Reviewed by path: `core_holds_the_view_run` (one identity test),
  `is_current`, the gated `project_evidence_for`, `current_cut_trace_arc`,
  `current_load_report`, the triage cache key, the readers in
  readiness.rs, export.rs, app/mcp/simulation.rs, app/mcp/generation.rs.
- Lead gates: g_ownbound 10, ic3 6, g_readylimits 5, q6 2, s1c 2 passed;
  the whole viz crate alone 219 targets ok (1784 passed, pipesmoke green
  this time); rs_cam_mcp 43; clippy clean; rustfmt clean; release build.
- Live check (release build, dome_job_obstacle): generate_all, then
  `get_project_diagnostics` lists the simulation air-cut finding
  (current). Edit `scallop_height` 0.1 -> 0.12 on toolpath 1:
  `get_project_diagnostics` is `[]`, `inspect_collisions` answers "No
  simulation results" (the no-run answer), the tool-load rows read
  "needs simulation". The viewport keeps the old stock under the stale
  banners (`s7_p2_after_edit_kept.png`). Re-run (generate_all): the
  air-cut finding is back, current, with the new run's numbers.
- For P3: the Warnings tab sections that read the kept run raw ("Must
  address", "Informational", "Top hotspots") show old numbers with only
  the stale banner above them. P3's band must sit with them (or they go
  quiet while out of date): the lead rules at the P3 brief.
