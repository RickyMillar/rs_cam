# Design 21: warnings that never reach the operator at export

Rows 21, 6c, 6d (with 6a-3), 6f, 16d, 5e of `QUEUE.md`. No code is changed.
Marks: [C] read in the code, [M] measured, [I] inferred.
The [M] runs are in `~/.cache/rs_cam_lead_scratch_2026-12/design21/`, made with `cli_10a`.

## 1. Recommendation

1. S1 (row 21): one new row, `export.not_simulated`, per program. It replaces the four "not measured" lines per op,
   and it says what no line says today: the collisions are not checked.
2. S2 (row 6c): the session holds the holder check. The callers stop passing a list of counts.
3. S3 (rows 6a-3, 6d): the session holds one triage memo. The export walk and the GUI read the same one.
4. S4 (rows 16d, 6f): two findings at generation, on ids that exist. No move changes.
5. S5 (row 5e): a sentry only. The code already gives a line per op, not per contact.
6. Order: S1, S2, S3. S3 needs S2. S4 and S5 are independent of the others.

**Premise.** Row 21 is partly disproved. A slot over the chip limit is NOT silent with no simulation: the stated rows
write `export.stated_cut_over_limit` [M `s3500`]. The real gap is the collisions [M `w2500`, `a2500off`].

## 2. Decided design
### S1 `export.not_simulated` (row 21)
- **The fact.** `ProjectSession::ops_not_simulated(&self, emitted: &[usize], trace: Option<&SimulationCutTrace>) ->
  Vec<usize>` in `session/compute/measured.rs`. It returns each emitted op for which `sim_trace_is_fresh_for` is false.
  No simulation and a stale one take the same path. A drill op counts too: its rapids are not checked either.
- **The gate.** `Gate::NotSimulated` in `diagnostics/consequence.rs`, before `LoadUnmodeled`. It judges the new id
  `EXPORT_NOT_SIMULATED = "export.not_simulated" => warn(Danger::Machine)` in `diagnostics/ids.rs`.
  Precedent for the class: `PROJECT_HOLDER_CHECK_FAILED` is `warn(Machine)` [C].
- **The face** (`diagnostics/presentation.rs`): `Not simulated: collisions and loads not checked`.
- **One row per program.** One op: the row of that op. More ops: a row of no op, with the label `<first> and N more`.
  `project_findings_of` builds that label today. Move the label rule into one helper, and let both callers use it.
- **The detail** (screen, stderr): `N of M toolpaths have no current simulation. Rapid moves, the holder and the cutting
  loads are not checked.` Add `The feed caps did not run.` when the switch is not `Off` and a listed op has the stage
  `Planned`.
- **No double message.** `LoadWarningRow` gets `awaits_simulation: bool`. `unmodeled_findings` sets it for
  `SimulationRequired` and `StaleSimulation`. The `LoadUnmodeled` arm skips such a row ONLY when its op is in
  `ops_not_simulated`. Each other reason (no vendor data, no force line) stays a row of its own.
- **`StatedCutOverLimit` stays.** It names a limit. The new row names a check that did not run.
- **Repeated lines.** The walk adds each row through one fold on `(id, toolpath_id)`. A second row of the same key adds
  its detail to the first row. Today only `CurrentFindings` folds, so `load.chipload.high` prints two times [M `a3500off`].
- **Browser.** `ExportDialog.tsx` `useReasons` shows `files[].warnings` (face, op) and `files[].cautions`. Delete the
  hand-made simulation sentence and the `toActOn` branch. The dialog then has one source, the export walk.
- **egui.** The chips read the walk, so the new row appears with no new code. The "Tool load model" card keeps its text.
### S2 The session holds the holder check (row 6c)
- **New file** `session/holder_checks.rs`: `HolderCheckRecord { stamp: HolderCheckStamp, outcome }`, one per op, and
  a store count. `outcome` holds the counts of workpiece hits and of obstacle hits, or `NotApplicable`, or `Failed`.
- **The stamp** names what the check read: the result (`ResultKey`), the model (`ModelKey`), and a hash of the tool, the
  machine, the setup and the stock. The implementer takes the final list from `collision_check_with_index`.
  A record whose stamp does not match reads as "not checked". No code clears a record by hand.
- **The one store** is `Command::AdoptHolderCheck { toolpath, stamp, outcome }`. The caller takes the stamp at submit.
  A stamp that no longer matches is refused, as `AdoptResult` refuses a stale revision.
- **The readers lose their parameter**: `holder_checks_with_stock()`, `evidence_with_holder_collisions` (rename it to
  `session_evidence()`), `diagnostics_with_holder_collisions`, `triage_with_holder_collisions`, `batch_verdict_report()`.
  A fresh stock answer still supersedes the mesh answer (ruling Q1).
- **The gate.** `GuiConfirm` accepts `Measured(n > 0)` as well as `MeasuredOnStock(n > 0)`. `Failed` gives
  `project.holder_check_failed` through `CurrentFindings`.
- **Obstacle hits.** `Measured(n)` counts workpiece hits only, because the simulation counts the obstacle hits [C].
  With no fresh simulation nobody counts them. The row then states them: `N holder contact(s), M on an obstacle`.
- **Deleted**: `checks.holder_collision_count`, `holder_collision_counts_by_tp`, the click rule in `preflight.rs`
  (`|| sim.checks.holder_collision_count > 0`), and the hand-carried list in the CLI (`project.rs`).
- `ExportKey` (`export_memo.rs`) gets the store count. The export itself starts no sweep.
### S3 One triage memo, and the header reads it (rows 6a-3, 6d)
- **New file** `session/triage_memo.rs`: `ProjectSession::triage_held(trace, report) -> Arc<SimulationTriage>`. The key
  is the one of `refresh_triage_cache`: the load report stamp, `TriageSessionKey`, the simulation key, and the S2 count.
- **The readers**: the GUI cache (its triage half goes away), `diagnose_toolpath_with_evidence`, and the export walk.
- **The gate** stays `CurrentFindings`. After the findings of an op it reads `triage_held(..).own_toolpath_findings(id)`,
  only when `sim_trace_is_fresh_for` is true for the op. `current_finding_row` and the class table decide the rest.
  `project.rest_slower_than_fresh` is `INFO`, so it writes no line. No list of ids is added.
- **6a-3 comes first in this stage**: profile `simulation_triage_with_report`, then make it cheaper, then share it.
### S4 Two findings at generation (rows 16d, 6f)
- **16d.** `CoreDescent::BoreHoles { count }` in `compute/tool_config.rs`. The Bore path records a
  `NonCentreCuttingRefusal` when the radius of the tool centre path is smaller than `CoreZone::radius_mm` and the hole
  goes deeper into stock than `CoreZone::protrusion_mm`. The deepest hole gives `at` and `depth_mm`. The id
  (`safety.non_centre_cutting_plunge`) and the gate (`CentreCutPlunge`) exist. The gate is silent when a fresh
  simulation measured the core, so the operator sees one message. No pitch clamp (lead ruling).
- **6f.** `compute/execute/boundary_loss.rs` compares the XY cut length of each Bore hole before and after the clip.
  Vertical moves do not count. A hole that keeps a part gets `NoteCause::CutInPart { at }`, through the id
  `geom.selection_note` that row 6e uses. One line per op. A Drill stroke cannot be cut in part, so a Drill is out.
### S5 Collet contacts (row 5e)
No product code. A fresh simulation puts rapid collet contacts in the count of `project.rapid_collision`, and fed ones
in `project.holder_collision`, one line per op [C]. S1 covers the case with no simulation.

## 3. Edit list

| Step | Files | Gate after the step |
|---|---|---|
| S1.1 | `diagnostics/{ids,consequence,presentation}.rs`, `session/compute/{measured,export}.rs`, `gcode/mod.rs` | the S1 sentry, `command_registry_completeness`, core `--lib` |
| S1.2 | the tests that pin the old rows (section 11) | viz `--lib`, mcp, cli tests |
| S1.3 | `web/src/ready/ExportDialog.tsx` | the web type check, one screenshot with no simulation |
| S2.1 | `session/{holder_checks,command,export_memo,verdict}.rs`, `session/compute/{measured,diagnostics,export}.rs` | the S2 sentry, core `g_colfail`, `p22_0c`, `s1c` |
| S2.2 | cli `project.rs` | cli `g_colfail`: rewrite its source-text check of `batch_verdict_report(..)` |
| S2.3 | viz `controller/events/compute.rs`, `app/mcp/simulation.rs`, `state/simulation*`, `ui/{preflight,readiness}.rs` | `g_holderscope`, `g_holderstale`, `g_rapidframe` |
| S3.1 | profile, then `session/compute/diagnostics.rs` | the time of one edit on rivmap100, before and after |
| S3.2 | `session/{triage_memo,export_memo}.rs`, `session/compute/{export,toolpath_diagnostics}.rs`, viz `issue_triage.rs` | the S3 sentry, `g_frametime` |
| S4 | `compute/tool_config.rs`, `session/compute.rs`, `compute/execute/{bore,boundary_loss}.rs`, `selection/refusal.rs` and its matchers | the S4 sentries, `g_boundaryhole`, G-code compare |
| S5 | one new test file | the S5 sentry |

## 4. Sentries, and the injections that must go red

**S1** `a_program_with_no_simulation_says_so_g_notsim`: no simulation, one stale op of three, a fresh run, a drill op.
1. Return an empty list from `ops_not_simulated`: the row is missing.
2. Skip each `awaits_simulation` row without the test of the op: a fresh op with a lost reason goes silent.
3. Remove the skip: the four old lines come back beside the new one.
4. Use `push` in place of the fold: `load.chipload.high` prints two times.

**S2** `a_mesh_holder_strike_is_in_the_header_g_holderheld`: a mesh strike and no simulation, on the GUI, MCP and CLI doors.
1. Accept only `MeasuredOnStock` in `GuiConfirm`: the header line is missing.
2. Let the stamp ignore the tool: a longer stick-out keeps the old strike.
3. Leave the store count out of `ExportKey`: the pre-flight shows the list from before the check.
4. Read `Failed` as 0 hits: `project.holder_check_failed` is missing.

**S3** `the_header_names_each_triage_warning_g_triageheader`: one case for each of the five ids of row 6d.
1. Remove the read in `CurrentFindings`: the five lines are missing.
2. Remove the freshness test: an op that is not fresh prints a finding of the old run.
3. Build the triage in the walk and not from the memo: the build count is 2 for one edit.
4. Class `project.rest_slower_than_fresh` as a warning: the header has a line for an INFO finding.

**S4** `a_bore_names_its_post_g_borepost` and `a_bore_cut_in_part_is_named_g_borepart`.
1. Compare the core with the hole radius, not the centre path radius: the 20 mm hole with the 18 mm bit is silent.
2. Ignore `protrusion_mm`: a shallow hole warns.
3. Keep the static row after a fresh simulation: two messages for one fact.
4. Count vertical moves in the kept length: `edge2` reads as whole.
5. Report only a hole that keeps no cut (the rule of today): `edge2` is silent.

**S5** `a_collet_contact_is_in_the_header_g_colletline`: a 3D Rough deeper than the stick-out, simulated.
1. Drop the holder zones from the rapid probe. 2. Drop the fed contacts. 3. Print one line per contact.

## 5. Stop rules

- S1: stop if an op with a fresh simulation gets the new row, or if a reason other than the two simulation reasons
  disappears from a header.
- S1 to S5: stop if a cutting move, a feed or a rapid of a program changes. Only comments may change.
- S2: stop if `collision_check_with_index` reads an input that no stamp part names.
- S3: stop if the evidence of the GUI holds a part that the session does not hold. Report it before you share the memo.
- S3: stop if one edit on rivmap100 costs more than before the stage. The header does not pay for itself with a frame.
- S4: stop if a Bore that the simulation measures as clean gets the static row.
- Any stage: stop if a door refuses to generate or export.

## 6. Questions for the lead

1. **Danger class of the new row.** I recommend Machine. Effect: the egui Export button takes the Danger style for each
   program with no current simulation. Today the four rows are class Tool, so the button does not.
2. **`cli job`.** It has no session and writes no warning line at all [C]. I recommend one fixed `export.not_simulated`
   line there, from the same constructor. The alternative is to leave it (F116 is open).
3. **Rapid line.** It does not say that the collet made the contact. Do you want `N rapid move(s) go through stock, K
   by the holder`? It is one more count in the detail, not a new line.
4. **Row 6f and A-7.** S4 only names the hole. The boundary as a clip or as an area stays your decision.
5. **A possible engine fault.** `a2500off` has 3 rapids through stock (Z 29.5 to -6.7) in a plain 3D Rough of `cli_10a`.
   I did not look for the cause. Is it a known row?

## Evidence (for the lead)

### 7. What each door says today
G-code header with no simulation, per op [M `n1500.nc`]. The GUI, the browser, MCP, `cli run` and `cli project` write
the header through the same core walk [C], so the lines are the same:
- `(WARNING Tool load.chipload.unmodeled <op>: Chipload not measured)`, and the same for `load.power.unmodeled`
  (`Power`), `load.deflection.unmodeled` (`Deflection`) and `load.depth.unmodeled` (`Depth of cut`)
- `(feeds: as planned, not modulated)`
- No line says that there was no simulation, that the collisions are not checked, or that the feed cap did not run

| Door | Screen, no simulation | Screen, stale |
|---|---|---|
| egui pre-flight [C] | Simulation card `Not run`; card `N of M toolpath(s) have unmodeled criteria`; chips count the four rows. Nothing on the feed cap | `Stale — previous result released, run again`, or the reason |
| Browser [C] | `The simulation is not current, so the engine did not check the collisions.` It then HIDES each finding to act on. It never shows the `warnings` and `cautions` that it receives | the same sentence |
| MCP `export_gcode` [C] | each row with its detail: `chipload: simulation has not been run` | the same text, or `simulation trace is stale` for a held run |
| `cli run` [M] | stderr: the same rows and details. `run` never simulates | no such state |
| `cli project` [C] | always simulates | no such state |
| `cli job` [C] | no warning at all, in the header or on the screen | no such state |

Most edits drop the simulation (`drop_simulation`, 7 causes) [C]. The header and MCP then read as with no simulation.
Only a held run that does not match an op reads "stale". I measured no stale export: the CLI has no such state.

### 8. Row 21: the feed question
| Run [M] | Simulation, switch | Chip line in the header | Feeds, mm/min |
|---|---|---|---|
| `n6000` | none | `export.stated_cut_over_limit` (planner cap, 136 % over) | 6000 |
| `s3500` | none | `export.stated_cut_over_limit` (first slot, 38 % over) | 500 to 3500 |
| `a3500off` | yes, `Off` | `load.chipload.high`, two times | 3500 |
| `s2500`, `w2500` | none | none | 500 to 2500 |
| `a2500off` | yes, `Off` | none | 2500 |
| `a2500cap-only` | yes, `CapOnly` | none | 1505 to 2500 |

The last three rows show the part that is still silent: the cap lowers some moves to 1505 mm/min, and no gate calls the
uncapped 2500 mm/min too high. So the cap works at a tighter bound than the warning [I]. This is not a proven limit
break. The sentence `The feed caps did not run.` is therefore enough.
`a2500off` and `a2500cap-only` also have `project.rapid_collision` (class Machine). `w2500` is the same kind of rough on
the same model with no simulation, and its output has no word on collisions. The two are not the same program (8531 and
5311 cutting moves), so `w2500` itself is not proven to collide.

### 9. The other rows
- **6c** [C]. `GuiConfirm` calls `holder_checks_with_stock(Vec::new())`, and `project_findings_of` calls
  `evidence_with_holder_collisions(Vec::new())`. A mesh result cannot arrive there. I did not measure a strike.
- **6d** [C]. `TRIAGE_OWN_TOOLPATH_RULES` has six ids. Five warn and one is `INFO`. No gate reads the triage.
  `project.sim_outside_envelope` is not one of them, and it does reach the header [M `h9.nc`].
- **6f** [M `b20/edge2off.nc`]. An 18 mm tool in a 20 mm hole at the boundary keeps 60 of 180 cutting moves. The header
  has no warning and the verdict is `Done`.
- **16d** [M `b20/b1.nc`, `b3.nc`]. With a simulation the header names the core: 119 moves at pitch 1, 78 at pitch 3.
  With no simulation nothing names it [C].
- **5e**. I could not repeat the contact. A 9 mm stick-out gives `tool.reach_to_holder` in the header, and no measured
  holder contact [M `h9.nc`]. S5 must build a case that has one, for example the clip of row 5e.

### 10. Cost of an edit in the GUI
- S1: one freshness test per op. The `StatedCutOverLimit` arm does the same test today [C].
- S2: one stamp compare per op. No sweep starts by itself. S4: generation only.
- S3: a triage build is 540 to 750 ms on rivmap100 (`QUEUE.md` 6a-3) [M]. The GUI pays it today on an edit that keeps
  the simulation. A shared memo adds no second build. A walk with its own build doubles it.
- An edit that drops the simulation gives an empty triage at once [C]. Reference (`fix_6a2_envelope_memo_report.md`,
  rivmap100 medians) [M]: `verdict_findings` 3.3 to 54.3 ms and the walk 0.3 to 3.9 ms after a feed edit of one op.

### 11. Tests that pin the old rows (S1.2)
viz `wizard_e2e`, `modulated_feeds_reach_gcode_g_modexport`, `export_refuses_ungenerated_op_g_exportskip`,
`controller/tests/smoke.rs`; core `diagnostics/tests.rs` (454 to 628), `gcode/mod.rs` (2816, 2974). Read each one: a test of
`unmodeled_findings` stays, and a test of the header lines changes.

### 12. Alternatives that I reject
- One new line per op, or a fifth line beside the four: equal lines, or two messages for one cause.
- The export starts the sweep or the simulation: the operator waits, and a simulation can need much memory.
- A new gate with the five triage ids: a second list that can differ from the class table.

## Lead rulings, 2026-12-26

1. Class Machine for `export.not_simulated`: yes. An unchecked collision can break the machine.
2. `cli job` gets the one fixed line, from the same constructor.
3. The rapid line names the holder count only when it is above 0.
4. Row 6f names the hole only. A-7 stays with the operator.
5. `a2500off` is not an engine fault. Four program versions (`cli_3g` to `cli_10a`) give the same program, and the exact
   replay of the lead (0.1 mm grid, `~/.cache/rs_cam_lead_scratch_2026-12/chkrap/r.c`) finds 0 rapids into wood. The
   simulation gives a FALSE warning at the rim of the tool. This is row 5d. It moves up: a false Machine warning in a
   plain job teaches the operator to ignore the true one.
6. Order: S1, then row 5d, S2, S4, S5, S3. S3 starts with the profile and keeps its stop rule on time.

