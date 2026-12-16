# Stage 7 design: Simulation and Readiness

Date 2026-12-17. HEAD `a02c1666e`. Author: rs-cam-designer (design only, no code).
Scope: FIX_PLAN.md "Stage 7" (F02, F03, F05, F06, F10, F15, F17, F26, M18,
F12, F13) and F29/F30 from Stage 4. Marks: [C] read in the code, [M]
measured, [I] inferred.

## 1. Recommendation (five lines)

1. Core needs no change. The stock holder answer and the verdict order exist in core now [C measured.rs:78, verdict.rs:413].
2. Split the controller door: an edit marks the result "out of date" and keeps it on screen; only Reset clears it (F02). After an edit, the verdict and the findings read exactly what they read today.
3. A run ends with the playhead at the end and the final stock (F03). Play at the end restarts at move 0.
4. One owner answers "did the holder check run" for every toolpath; the simulation answers it for each non-drill toolpath at no extra cost (F10).
5. Six parts, one agent each: P1 F03, P2 the F02 door, P3 the F02 band, P4 F10, P5 F05/F06, P6 F26, P7 M18 + F15 + F17. F12 is closed. F13 closes in P3.

## 2. State at HEAD

| Finding | State | Evidence |
|---|---|---|
| F03 playhead at 0 after a run | stands | [C] `adopt_simulation_result`, controller/events/compute.rs:1058 sets `current_move = 0` |
| F02 an edit wipes the result | stands | [C] controller.rs:571 calls `invalidate_simulation`; controller/events/simulation.rs:26-36 sets `results = None` |
| F13 "stale" with no cause | partly closed by S1C (`Ungenerated` gives the op line, state/freshness.rs:248 `stale_reason`) | [C] "· stale" at sim_op_list.rs:66, "Results are stale" at :274, "Results stale" at components/freshness.rs:71 |
| F12 status bar count | closed by S1C | [C] ui/status_bar.rs reads `verdict_report` `ops_line()`/`act_line()` |
| F06 Readiness row links | order closed by S1C; the link stands | [C] readiness_panel.rs:417 `finding_row` is a label with hover, no click |
| F05 Warnings rows | partly closed (DataTable rows, core order) | [C] sim_diagnostics.rs:518 "inspector_to_act_on" rows not clickable; triage hover at :895 omits the message; "Nothing to act on" at :920 draws when `counted_to_act_on` has rows |
| F10 holder clearance with the run | stands for Readiness and pre-flight | [C] readiness.rs:437 `holder_clearance_state` reads only the manual one-toolpath check |
| F26 run settings in a closed drawer | stands | [C] sim_op_list.rs:102 `id_salt("sim_setup_run")`, `default_open(!sim.has_results())` |
| M18 chips that look like buttons | stands | [C] components/pill.rs:160-176 read-only pills have fill + stroke; "ceiling" at components/sparkline.rs:552, :905; sim_diagnostics.rs:2050; "✕ exceeding" at sim_diagnostics.rs:558 |
| F15 three air-cut values | not verified at HEAD | [C] `air_cut_value` sim_diagnostics.rs:318, `air_skin_note` :331; sentry `air_cut_labels_name_their_denominator_lh1` exists. P7 step 1 captures first |
| F17 kinematics caution repeated | stands | [C] readiness_panel.rs:207-210: one caveat line plus one line for each remedy |
| F29 rail width | stands; LEAD question Q5 | [C] app.rs:228 `RAIL_DEFAULT_WIDTH = 240.0` |
| F30 right width per workspace | stands; LEAD question Q5 | [C] app.rs:223 `INSPECTOR_DEFAULT_WIDTH = 340.0`, app.rs:244 `SIM_DIAGNOSTICS_DEFAULT_WIDTH = 304.0` |

## 3. Decided design

### 3.1 F03: the playhead after a run (owner: `adopt_simulation_result`)

- In `adopt_simulation_result` (controller/events/compute.rs, the `else`
  branch at ~1058), set `playback.current_move = playback.total_moves()` and
  `playing = false`. Keep the `pending_inspect_toolpath` branch first.
- The stock shows the result: `active_playback_group` returns the last
  group when `move_idx >= total` [C app/simulation.rs:894-923]. No new code.
- New `SimulationPlayback::toggle_playback(&mut self)` in
  state/simulation/playback_state.rs. It is the one owner of Play. If
  `current_move >= total_moves()`, it sets `current_move = 0` before
  `playing = true`. The `UiCommand::ToggleSimPlayback` arm
  (controller/events/mod.rs:907) calls it and nothing else.
- MCP: no reply shape changes. `mcp_sim_playback_state` already reports the
  move index; after a run it reads `total` [I].

### 3.2 F02: out of date keeps the result (owner: the controller door)

- New `AppController::mark_simulation_out_of_date(&mut self)` in
  controller/events/simulation.rs. It:
  1. cancels the Analysis lane (as `invalidate_simulation` does now);
  2. sets `submitted_simulation_epoch = None`, `submitted_edit_counter = None`
     and the collision in-flight stamp to `None`;
  3. sets `playback.playing = false`;
  4. keeps `results`, `last_run`, the playhead, the live stock and `checks`.
- Rename `invalidate_simulation` to `reset_simulation`. Only
  `handle_reset_simulation` (simulation.rs:22) calls it. No alias.
- Route every edit caller to `mark_simulation_out_of_date`:
  controller.rs:547 (owed flag), controller.rs:571 (`apply`),
  undo.rs:50, :129, :240, :268, model.rs:390. Rename the owed flag
  `panel_side_effects.invalidate_simulation` to `simulation_out_of_date`.
- `simulation_freshness` (state/freshness.rs:300) then derives
  `EditedSince(causes)` (view has results, core has none). Rewrite the doc at
  freshness.rs:169-175: `EditedSince` is the normal state after an edit.
- Safety gate (one owner): in `SimulationState::refresh_triage_cache`
  (state/simulation/issue_triage.rs:85), the build reads
  `self.project_evidence()` only when `simulation_freshness(session, self)`
  is `SimFreshness::Current`. Otherwise it reads the evidence of a
  `SimulationState::default()` (the value that `invalidate_simulation`
  leaves today). The cache key must include the freshness arm.
  Result: the verdict, the Readiness rows, the status bar, the MCP
  diagnostics and the Warnings tab after an edit equal today's values
  after an edit. Old rapid, holder and body findings never count as
  current.
- Memory: the old result stays until `release_for_new_run`
  (state/simulation.rs:1891) frees it at Re-run. The peak is the same as a
  re-run today [I].
- Break: controller/CLAUDE.md:17 says "A toolpath edit clears the viewport
  simulation". Replace it with: "An edit marks the viewport simulation out
  of date and keeps it. Only Reset clears it. Findings read empty evidence
  while the result is out of date." Operator question Q1.

### 3.3 F02/F13: one band (owner: `SimFreshness::band`)

- New in state/freshness.rs:
  `pub enum StaleWord { OutOfDate, NotComplete }`,
  `pub struct StaleBand { pub word: StaleWord, pub reason: String }`,
  `impl SimFreshness { pub fn band(self, session) -> Option<StaleBand> }`.
  Map: `EditedSince` → `OutOfDate`; `Released` and `Ungenerated` →
  `NotComplete`; `NoRun`, `Running`, `Current` → `None`. `reason` is
  `stale_reason` (keep it; the g_machinestale tests assert its text).
- `StaleBand::text()` gives "Out of date · {reason}" or
  "Not complete · {reason}". `StaleWord::label()` gives "Out of date" or
  "Not complete".
- `FreshnessGate::banner_text` (components/freshness.rs:70) takes a
  `&StaleBand` and returns `"\u{26A0} " + band.text()`. Delete the old text.
- Placement:
  - Rail run row (`draw_run_controls`): the full band line, then the one
    primary "Re-run Simulation". Delete the "· stale" label (sim_op_list.rs:66),
    the stale card (:265-283) and `stale_detail` (:325).
  - Timeline (sim_timeline.rs:57-61) and the inspector header
    (sim_diagnostics.rs:292-302): a short chip with `word.label()`, the
    reason on hover. Keep "✓ live" for `Current`.
  - Readiness (readiness_panel.rs:116) keeps `FreshnessGate::show` with the
    band text.

### 3.4 F10: holder clearance (owner: `SimulationState::cached_holder_outcomes`)

- New `pub fn cached_holder_outcomes(&self, session) ->
  Arc<Vec<(ToolpathId, HolderCollisionCheck)>>` in issue_triage.rs. The
  triage cache entry stores the `holder_collisions` that
  `project_evidence_for` builds (it calls the core door
  `holder_checks_with_stock`). No second hash walk per frame.
- New `pub struct HolderCoverage { checked: usize, not_checked: Vec<ToolpathId>,
  collisions: usize }` and `pub fn holder_coverage(state: &AppState) ->
  HolderCoverage` in ui/readiness.rs. It reads every enabled toolpath with a
  result. `Measured(n)` and `MeasuredOnStock(n)` count as checked, with `n`
  collisions. `Failed`, `NotApplicable` and absent count as not checked.
- `holder_clearance_state` and `holder_clearance_detail` read only
  `holder_coverage`. The texts: "{n} collision(s)" (danger), "Clear" only
  when `not_checked` is empty and `collisions == 0`, else
  "Not checked: {k} of {m} toolpaths" with the names on hover.
- `not_checked` (readiness.rs:157) adds `HOLDER_NOT_CHECKED`
  "Holder clearance: not checked" when `not_checked` is not empty. Delete
  the doc sentence that says the holder has no owner.
- preflight.rs:262 reads `holder_coverage(state).collisions > 0`, not
  `sim.checks.holder_collision_count`.
- The operator clicks Run Simulation; nothing more for a non-drill toolpath.
  A drill toolpath keeps the manual "Check holder clearance"
  (`AppEvent::RunCollisionCheck`). Q2 asks whether to chain it.
- Cost: zero extra compute for non-drill toolpaths [C measured.rs:96-108
  reads `body_contacts` that the walk already fills, simulate.rs:2673].

### 3.5 F05/F06: links and order (owner of order: core `list_rank`)

- Order: core `verdict_report` order (verdict.rs:413 `list_rank`) for the
  to-act-on rows; the triage order for triage rows. No GUI sort.
- New `pub fn finding_target(finding: &VerdictFinding) -> Option<UiCommand>`
  in ui/readiness.rs: `finding.op.map(UiCommand::InspectToolpathInSimulation)`.
- Readiness `finding_row` and the inspector "inspector_to_act_on" table
  make a row clickable when `finding_target` is `Some`, and push
  `AppEvent::Ui(cmd)`. The existing handler
  `handle_inspect_toolpath_in_simulation` (controller/events/toolpath.rs:752)
  switches the workspace and jumps.
- Full text on demand: each triage row hover is
  "{message}\nMove {n} of its operation{times}. Click to jump to it.".
  A to-act-on row hover stays `finding.detail`.
- `draw_triage_rows` draws "Nothing to act on" only when
  `report.counted_to_act_on()` is also empty. Pass the count in.

### 3.6 F26: run settings on the run row

- Delete the CollapsingHeader "Run order" (sim_op_list.rs:~90-190) and its
  automation record `rail.sim.setup_run` (:184). Break: the automation id
  disappears (no test reads it [C rg]).
- New `fn draw_run_settings(ui, sim, events)` in sim_op_list.rs, drawn
  directly under the primary button, always visible:
  the Resolution row (Auto label or the Fixed slider, same events), the
  "Auto from tool size" check box, and `feed_modulation_control`.
- "Record generator trace": delete the check box from Simulation. Its one
  home is the existing overlay action `OverlayAction::RecordGeneratorTrace`
  (ui/overlays/panel.rs:303). Q3 asks the lead.

### 3.7 M18, F15, F17: words and look

- `CountPill` (components/pill.rs) `PillRole::ReadOnly`: no fill and no
  stroke for both families; the role colour stays on the text. Only
  `Actionable` looks like a button. One renderer change covers every pill.
- Words: "ceiling" → "limit" at sparkline.rs:552 and :905, sim_diagnostics.rs:2050;
  "✕ exceeding"/"✕ exceeds" → "✕ over limit" at sim_diagnostics.rs:558 and
  sim_timeline.rs:197, hovers at :200 and :561 → "over a modeled load limit".
- Toasts: delete the three MCP pre-toasts (app/mcp.rs:479, :495, :505). The
  run row and the job strip show the running state.
- F17: keep the caveat line inline (readiness_panel.rs:207). Put the
  remedies on the hover of that line. Delete the remedy lines (:208-210).
- F15: one air-cut value per surface, from one owner. Step 1 of P7 captures
  the Warnings and Metrics tabs and decides if F15 still stands.

## 4. Edit list (parts, in order; one agent per part)

Gate after each step: `scripts/cargo_lane.sh test -p rs_cam_viz -q --test
<sentry>` for the named sentries, then `--lib` for the touched module. At the
end of each part: `cargo test -p rs_cam_viz -q` (`-j 4`, `--test-threads 2`,
alone) and the full clippy line. Wrap every test in `timeout`.

### P1 F03 (≈40 calls). Owns compute.rs, playback_state.rs, events/mod.rs:907

1. Add `toggle_playback`; route the arm. Gate: controller/tests/view_simulation.rs.
2. Set the end playhead in `adopt_simulation_result`. Gate: controller tests
   `simulation_state`, events/simulation.rs tests.
3. New test `a_run_ends_at_the_last_move_s7` (controller test): adopt → the
   playhead equals `total_moves()`; toggle → move 0, playing.
Capture: `load_project`, `generate_all`, `run_simulation`,
`set_ui_view workspace=simulation`; the stock shows the result.

### P2 F02 door (≈80 calls). Owns controller.rs, events/simulation.rs, undo.rs, model.rs, state/mod.rs (flag), issue_triage.rs, state/freshness.rs doc, controller/CLAUDE.md:17

1. Add `mark_simulation_out_of_date`; rename `invalidate_simulation` to
   `reset_simulation`; rename the owed flag. Gate: lib build through tests
   `effects_are_stamped_wp19`, `apply_contract_a3`.
2. Route the seven edit callers. Gate: `freshness_surfaces_g_freshrender`,
   `machine_import_during_a_run_g_machinestale` (controller tests).
3. Gate the evidence in `refresh_triage_cache`; key on the freshness arm.
   Gate: `one_verdict_on_every_surface_s1c`,
   `a_collision_is_the_same_warning_on_every_surface_q6`.
4. New test `an_edit_keeps_the_result_out_of_date_s7`: run, then an edit →
   `has_results()`, `SimFreshness::EditedSince`, and `verdict_report`
   equals the report of the same project after `reset_simulation`.
5. Update the docs (controller/CLAUDE.md:17, freshness.rs:169-175).

### P3 F02/F13 band (≈60 calls). Owns state/freshness.rs, components/freshness.rs, sim_op_list.rs (run row only), sim_timeline.rs:57-61, sim_diagnostics.rs:292-302, readiness_panel.rs:116

1. Add `StaleWord`, `StaleBand`, `band`. Unit tests for each arm.
2. Rewrite `banner_text`; move each reader. Gate: `freshness_surfaces_g_freshrender`,
   `component_contracts_up2`.
3. Delete "· stale", the stale card and `stale_detail`.
4. Extend `freshness_surfaces_g_freshrender`: no drawn text holds "stale"
   after an edit; the rail shows "Out of date ·".
Capture: an edit after a run; Simulation shows the old stock, one band, one Re-run.

### P4 F10 (≈70 calls). Owns issue_triage.rs (cache entry), ui/readiness.rs, ui/preflight.rs:162-172 and :262

1. Store the holder outcomes in the triage cache; add `cached_holder_outcomes`.
2. Add `HolderCoverage`, `holder_coverage`; rewrite the state and detail.
   Gate: `readiness_shows_the_limits_g_readylimits`, `one_verdict_on_every_surface_s1c`.
3. Add `HOLDER_NOT_CHECKED`; switch preflight.rs:262.
4. New test `the_run_checks_the_holder_s7`: a non-drill project after a run
   reads checked; before a run and for a drill it reads "Not checked".
Capture: `run_simulation`, then Readiness.

### P5 F05/F06 (≈50 calls). Owns ui/readiness.rs (`finding_target`), readiness_panel.rs:417, sim_diagnostics.rs:518-530 and 875-930

1. Add `finding_target`; click in `finding_row`. Gate: `one_verdict_on_every_surface_s1c`.
2. Click in "inspector_to_act_on"; triage hover text; the clear row rule.
   Gate: `one_place_per_diagnostic_w2b`, `the_inspector_bad_states_w0`.
3. New test `a_finding_row_opens_its_toolpath_s7`.
Capture: `sim_inspector_tab` Warnings; Readiness row click.

### P6 F26 (≈40 calls). Owns sim_op_list.rs (drawer only)

Start after P3 (same file). 1. Add `draw_run_settings`; delete the drawer.
Gate: `rail_row_menus_stage2`, `every_side_panel_fits_its_width_g_panelfit`,
`p17_visual_snapshots`. 2. Delete the generator trace check box after Q3.
3. New test `the_run_settings_are_on_the_run_row_s7`.

### P7 M18, F15, F17 (≈60 calls). Owns pill.rs, sparkline.rs, sim_timeline.rs pills, sim_diagnostics.rs words, app/mcp.rs toasts, readiness_panel.rs:207-210

Start after P3 and P5, and after the other agent commits
`component_contracts_up2.rs`. 1. Capture F15; record the three values.
2. Pill renderer. Gate: `component_contracts_up2`, `p17_visual_snapshots`.
3. Words, toasts, F17. Gate: `no_surface_matches_a_limit_p29_10`,
`cycle_time_basis_g_timeest`, `cycle_time_names_its_causes_u3`.

## 5. Sentry and injections

New sentries (named in section 4) carry the `_s7` suffix. Each must go red
for its injection:

| Injection | Sentry that goes red |
|---|---|
| Put `current_move = 0` back in `adopt_simulation_result` | `a_run_ends_at_the_last_move_s7` |
| `toggle_playback` does not reset at the end | `a_run_ends_at_the_last_move_s7` |
| `controller.rs:571` calls `reset_simulation` | `an_edit_keeps_the_result_out_of_date_s7` |
| `refresh_triage_cache` reads the evidence when out of date | `an_edit_keeps_the_result_out_of_date_s7` |
| `band` maps `EditedSince` to `None` | `freshness_surfaces_g_freshrender` |
| `holder_coverage` counts `NotApplicable` as checked | `the_run_checks_the_holder_s7` |
| `finding_row` drops the click | `a_finding_row_opens_its_toolpath_s7` |
| The drawer comes back with `default_open(false)` | `the_run_settings_are_on_the_run_row_s7` |

## 6. Stop rules

- Stop and report if the P2 test shows any to-act-on finding from the
  old evidence after an edit. Do not patch a surface; the gate in
  `refresh_triage_cache` is the one owner.
- Stop if a fix needs a core change. Name the door; the lead opens a core part.
- Stop if `simulation_freshness` cannot reach `EditedSince` with the kept
  view (a core field that clears with the edit). Report the field.
- Stop if a sentry asserts the old text "Results stale" or the zero playhead
  for a reason that is not cosmetic. Quote it to the lead.
- Stop if P7 meets an uncommitted diff in `component_contracts_up2.rs`.
- Stop at 110 tool calls in a part.
- Never hide a warning, a limit row or a refusal. Never write "Clear" for a
  check that did not run.

## 7. Open questions

1. OPERATOR (safety): after an edit, the viewport keeps the old stock under
   "Out of date", and the findings count as not checked until Re-run. This
   reverses controller/CLAUDE.md:17. Recommend yes.
2. OPERATOR (scope): a drill toolpath has no stock holder answer. Recommend
   "Not checked" with the manual button; do not chain a mesh job.
3. LEAD: "Record generator trace" home. Preferences > Diagnostics holds app
   settings, but the trace switch is project data
   (`SetToolpathDebugOptions`). Recommend the overlay action as the one home.
4. LEAD: band placement. Recommend the full band in the rail run row, a
   word chip with hover elsewhere.
5. LEAD: F29/F30. Recommend one right width for all workspaces
   (`INSPECTOR_DEFAULT_WIDTH`, 340) and a rail width measured by
   `every_side_panel_fits_its_width_g_panelfit`, in a later part.
6. LEAD: the inspector "inspector_to_act_on" rows jump to the toolpath
   start, the triage rows to the worst move. Recommend both, as designed.

## Evidence (for the lead)

### E1. Door callers of `invalidate_simulation` (non-test) [C]

controller.rs:547 (owed flag), :571 (`apply` when `effects.simulation_cleared`),
undo.rs:50 and :129 (machine undo/redo), :240 (pin and other undo), :268
(`apply_tool_snapshot`), model.rs:390 (RemoveSetup for a run in flight),
simulation.rs:22 (Reset). `apply_quietly` (events/mod.rs:97), io.rs
`adopt_model_geometry` and planner.rs `apply_multitool_plan` pass through
`apply`.

### E2. Why the evidence gate is needed [C]

`refresh_triage_cache` (issue_triage.rs:85-) keys on the load report, the
session and `evidence_fingerprint(&self.project_evidence())`. The view
evidence (rapid collisions, boundaries, holder mesh counts) lives in
`SimulationState`. Today `invalidate_simulation` empties it, so an edit
empties the findings. With kept results and no gate, old rapid collisions
reach `verdict_report` (state/freshness.rs:138) as current. The core part
is safe by itself: `drop_simulation` clears the core simulation, so
`holder_checks_with_stock` returns the mesh answer (measured.rs:87-89).

### E3. F10 today [C]

- Manual check: `request_collision_check` (events/simulation.rs ~676-790)
  checks one toolpath on the Analysis lane with `submitted_collision_epoch`.
- The stock answer: `SimulationResult::body_contacts` (simulate.rs:1043,
  filled at :2673); `holder_checks_with_stock` (measured.rs:78-112) turns it
  into `MeasuredOnStock(n)` for each fresh non-drill toolpath.
- The GUI verdict already reads it through `project_evidence_for`
  (issue_triage.rs:175-183). Only the Readiness row and pre-flight read the
  manual check.
- The CLI sweep `holder_collision_sweep` (diagnostics.rs:980) checks every
  toolpath with the mesh. Its cost on the rivmap100 benchmark is not
  measured in any campaign file found. It is not needed for non-drill
  toolpaths.

### E4. F03 detail [C]

`advance` (playback_state.rs:232-250) returns at the end, so Play at the end
does nothing today. `wants_final_mesh` (playback_state.rs:138-145) holds only
in Deviation mode. Tests that pin move 0: events/simulation.rs:985 (release)
and controller/tests/simulation_state.rs:360 (reset). Neither covers adopt.

### E5. F26 detail [C]

`draw_run_controls` (sim_op_list.rs:37-283) holds the heading, the run label
(:55-69), the primary, the drawer (:102-190: "Record generator trace",
Resolution, "Auto from tool size", `feed_modulation_control` :296), the
running card, the empty card and the stale card. `rail.sim.setup_run`
occurs only at :184. The generator trace switch
`set_generator_trace_capture_all` (events/mod.rs:359-375) sends one
`SetToolpathDebugOptions` per toolpath. Preferences > Diagnostics
(preferences.rs:84-117) holds app settings drafts only.

### E6. Alternatives rejected

- F02 with a stored "out of date" flag: rejected; freshness is derived
  (state/CLAUDE.md invariant).
- F02 that keeps the old findings as current with a warning mark: rejected;
  the operator rule forbids a result shown as current after an edit.
- F10 by a chained mesh sweep after each run: rejected for non-drill
  toolpaths; the stock answer supersedes the mesh check in core already.
- M18 by `.actionable()` on each pill: rejected; most pills have no target.
  The renderer change gives one rule for every read-only pill.

### E7. Existing sentries that name the touched files [C `rg -l`]

`freshness_surfaces_g_freshrender`, `one_verdict_on_every_surface_s1c`,
`readiness_shows_the_limits_g_readylimits`, `a_collision_is_the_same_warning_on_every_surface_q6`,
`one_place_per_diagnostic_w2b`, `the_inspector_bad_states_w0`,
`component_contracts_up2`, `p17_visual_snapshots`, `rail_row_menus_stage2`,
`air_cut_labels_name_their_denominator_lh1`, `cycle_time_basis_g_timeest`,
`cycle_time_names_its_causes_u3`, `no_surface_matches_a_limit_p29_10`,
`effects_are_stamped_wp19`, `apply_contract_a3`,
`every_side_panel_fits_its_width_g_panelfit`, `the_simulation_page_is_summary_first_dc6`.

## Rulings (lead, 2026-12-17)

- **S7-L1 (Q3).** Yes. "Record generator trace" has ONE home, the overlay
  action `OverlayAction::RecordGeneratorTrace`; the Simulation check box
  goes. The trace switch is project data, so it is not a Preferences row.
- **S7-L2 (Q4).** Yes. The full band is in the rail run row; another
  surface shows a word chip with the reason on hover.
- **S7-L3 (Q5).** F29 and F30 (the panel widths) are a later part, after
  P7. One right width for all workspaces (`INSPECTOR_DEFAULT_WIDTH`).
- **S7-L4 (Q6).** Yes. A to-act-on row jumps to the toolpath start; a
  triage row jumps to the worst move.
- **S7-L5 (Q2, built as recommended; the operator can overrule).** A drill
  toolpath has no holder answer from the run. It reads "Not checked" and
  keeps the manual "Check holder clearance" button. No chained job. This
  is the honest state: no verdict is shown that was not measured.
- **S7-L6 (F10, on top of the design).** The Readiness row and its hover
  name the evidence: "measured on the simulated stock" (`MeasuredOnStock`)
  or "measured on the model" (`Measured`). "Clear" shows only when every
  enabled toolpath with a result is checked and the count is 0.
- **S7-L7 (Q1 WAITS FOR THE OPERATOR).** P2 and P3 change the invariant
  "a toolpath edit clears the viewport simulation" (controller/CLAUDE.md).
  The plan item (Stage 7 item 2) asks for it, and the design keeps the
  findings and the verdict empty while the result is out of date. The
  lead does not start P2 or P3 before the operator says yes.
- **S7-L8 (order).** P1 (F03), then P4 (F10), P5 (F05/F06), P7 (M18, F15,
  F17). P2, P3 and P6 (P6 needs the P3 band row) follow the Q1 answer.
- **S7-L9 (found at the P6c captures).** `draw_simulation_panel`
  (`properties/model_sim_panels.rs`) and `ui/toolpath_row_controls.rs`
  are dead in the app: the Simulation layout never calls
  `properties::draw`. Part P0 deletes both, the branch in
  `properties::draw`, and the test
  `the_sim_boundary_row_is_an_item_row_p6c`. The sentries that read the
  dead source (`viewport_draws_selected_only_wp27`, `overlays_registry`)
  move their claim to the live rail (`sim_op_list.rs`) or lose the claim
  with a stated reason. P0 runs before P1.
- **S7-L10 (the P0 stop, `stage7_p0_report.md`).** The dead panel held
  two readouts with no live home. The move counter ("Move within /
  total" from `current_toolpath_progress`) moves to the "Now playing"
  table in `sim_diagnostics.rs` as one row: it is the index the jump
  buttons and `sim_jump_to_move` use. The tool position table (X, Y, Z
  from `playback.tool_position`) goes with the panel: the app never drew
  it, and the viewport shows the tool. The operator can ask for it back
  as rows of the same table.
- **S7-L11 (the P2 stop, `stage7_p2_report.md`).** The gate moves down
  to ONE predicate and ONE evidence door. `SimulationState::is_current(
  &self, session) -> bool` (`simulation_freshness == Current`) is the only
  test of "the kept result counts". `project_evidence_for(session)` is
  the gated public door: out of date, it returns empty evidence (no
  rapid, obstacle, contact or holder rows; no trace; no rough coverage).
  The raw builder becomes private to the module (the cache fingerprint
  and tests read it). Rule: the kept result is for LOOKING (viewport
  stock, playhead, timeline, the Simulation rail and its issue list,
  under the P3 band). Every reader that answers "is it checked" or "what
  did the run measure" reads through the gate and sees what it saw after
  Reset: the triage and verdict, MCP `get_diagnostics`,
  `get_project_diagnostics`, `get_toolpath_diagnostics`, the diagnostic
  snapshot, the narration coverage line, `inspect_collisions`, the
  pre-flight and export warnings (trace and load report), the Readiness
  rapid row ("Run simulation first" until a current run), the cycle-time
  estimate, `toolpath_lineage` `lineage_measured`. The three tests that
  pin the cleared result restate O5; the three fixtures with a view
  result and no core run take a core adopt.
- **S7-L12 (the P2 stop 3).** `is_current` means "the core holds the run
  on screen": the view holds a result and `session.simulation_result()`
  is `Some` (freshness `Current`, `Ungenerated` or `Running` with a
  result). An edit that changes the run's inputs drops the core run, so
  the freshness is `EditedSince` before `Ungenerated` can be read
  (freshness.rs `simulation_freshness`). `Ungenerated` keeps the evidence
  of the core's run, as before P2; the band (P3) says "Not complete". The
  q6 pins stay. Also gated by S7-L11: every "what did the run measure"
  reader of the load report and the trace (Readiness `load_report`,
  generation, the run book trace, the diagnostic snapshot); the
  Simulation rail and the GPU colours are looking and stay raw.
  AMENDED (same day, before commit): presence is not enough, because
  the view now keeps its result across edits. `is_current` compares
  identity: the view records `ProjectSession::simulation_run()` at adopt,
  and the run counts only while the core holds that same run number.
  `simulation_freshness` uses the same test. A gate on the generation
  reader that would change a feed or a move is a stop (CAM output).

## Operator rulings (2026-12-17)

- **O5 (Q1): yes.** After a toolpath edit the viewport keeps the old
  simulated stock under "Out of date"; the findings and the verdict count
  as not checked until Re-run. This reverses the invariant at
  `controller/CLAUDE.md:17`; part P2 rewrites that line. S7-L7 is
  released: P2, P3 and P6 are in the order after P1 (S7-L8).
- **O6 (Q2): yes, as built in S7-L5.** A drill toolpath reads "Not
  checked" for the holder and keeps the manual "Check holder clearance"
  button. No chained mesh job.
