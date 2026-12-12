# Stage 1C follow-up (Agent F): the inspector banner, the Readiness order, the "not checked" line, `ui/CLAUDE.md`

Date: 2026-12-12. Agent F. No commit. The lead reviews by path.

## Item 1. The inspector banner (F11)

Screen, the status line of the Toolpaths inspector:

- Old: a word from a private match on `RunState` (`WORD_DISABLED` .. `WORD_WAITING`: "Done", "Ready", "Not ready", "Out of date", "Failed", "Waiting", "Generating", "Disabled") with a long fixed hover sentence per word. A done op with a stored-result warning read "Done · <danger>" (`ui::toolpath_panel::done_header`) with the hover "The export names this warning. <face>\n<detail>".
- New: the word of the core verdict (`OpVerdict::word`: "To act on", "Blocked", "Out of date", "Not generated", "Generating", "Done", "Off", and the notes word), in the colour of `ui::verdict::tone_color(verdict.tone())`. The hover is `OpReport::line()`, then the waiting sentence of the GUI (if any), then the figures. "To act on" keeps its full width (K6). An op that the report does not hold draws no word; no fall-back rule exists.
- The button stays on `next_action(run_state)`. The move count stays ("old: N moves" on an out-of-date result).

Code:

- `crates/rs_cam_viz/src/ui/properties/mod.rs`:
  - `ToolpathPanelInputs::banner` (about line 585-589). The builder sets `None` (about line 1013). The builder signature does not change, so the MCP callers do not change.
  - `pub fn inspector_banner(id, &AppState)` (about line 1097-1111): the one door, a call of `ui::verdict::banner_line`.
  - `pub fn inspector_status_word(id, &AppState)` (about line 1113-1126): the word and the hover that the status line paints. The sentry reads it.
  - The draw site fills `inputs.banner` from `inspector_banner` (about line 1989-2002).
- `crates/rs_cam_viz/src/ui/properties/toolpath_panel/header.rs`: `HeaderRow` loses `warning` and `manual_generation` and gains `banner`. New `status_word(banner)` (line 34). `keeps_whole()` (line 52) replaces `has_warning()`.
- `crates/rs_cam_viz/src/ui/properties/toolpath_panel.rs` (lines 127-150): the header construction reads `inputs.banner`; the `warning_finding` call and the `warning_hover` fold are gone.

Deleted:

- `header.rs`: the eight `WORD_*` constants, `HeaderRow::word()` (the `RunState` match and its eight hover sentences), `has_warning()`, the `warning` and `manual_generation` fields.
- `placement.rs`: `warning_hover` (the header hover fold). This file is not in the owned list. The deletion follows from the header change: with no reader, the function is dead code and clippy refuses it. The lead decides.

Kept, and why (STOP for this part):

- `operations/validate.rs::collect_diagnostics` (line 500) stays. It is not a verdict fold and not a count. It builds the per-op `Diagnostic` list that `placement::place` needs (field keys for the tab dots, `fix()` for the stale-default Fix row). `VerdictFinding` has no field key and no fix. Its readers: `toolpath_panel/issues.rs:29` (`panel_diagnostics`) and `mod.rs::placed_findings`, plus five test files. validate.rs has no other count or verdict fold.
- The lead change that deletes it: give core `VerdictFinding` (or a per-op cached `Diagnostic` list in `state/simulation/issue_triage.rs`, which is not my file) the field key and the fix, then make `placement::place` read it. That change is outside my files.
- A second count stays in the header: the notes counter (`placement.note_notices()`) counts the placement notes of the op, not `OpReport::notes`. The two can differ on an op with no result. This is open.
- The rail of the Setup page (`ui/toolpath_panel.rs`, not my file) still uses `warning_finding` and `done_header`. It is open for the owner of that file.

## Item 2. The Readiness order

Screen: the first Readiness row of the S2 job is now "Bottom face: Cuts into the model". Before, five Tool rows (2 x "Runs above the stated feed", 3 x `load.*.unmodeled`) came first.

- Old order: `Danger::ALL` (Machine, Tool, Part).
- New order: core `list_rank` (Machine 0, Part 1, Tool 2). Machine stays first: a machine strike can hurt the operator and the machine, and the brief names Part above Tool only. The lead confirms or changes this reading.

Code: `crates/rs_cam_core/src/session/verdict.rs` (add only):

- `const fn list_rank(danger)` (line 388), private, with its doc (lines 380-387).
- The `FindingSet::split` key reads `list_rank` (about line 449). `danger_index` stays for `VerdictCounts::by_danger` (the count slots keep the `Danger::ALL` order).
- The doc of `VerdictReport::findings` names the new order (line 264-265).
- New unit test `a_cut_into_the_model_lists_above_a_tool_finding` (line 930).
- The headline and `OpReport::cause` read the first to-act-on finding, so their text can change on a job with a Part and a Tool finding. Pins: `rg` found no pin of `to_act_on[0]` or of the old order outside `verdict.rs` and the S1C sentry. `only_done_ops_and_the_project_count` (Machine first, `by_danger == [1,0,1]`) holds unchanged.
- Every surface that lists findings reads the report lists: Readiness (`readiness::rows`), the Warnings tab (`sim_diagnostics`), the headline. None of them sorts again.
- `ui/readiness.rs` doc of `ReadinessPage::to_act_on` names the new order.

Note: `verdict.rs` also holds a hunk at about line 710-741 (`batch_verdict_report`). That hunk is not mine; another session added it.

## Item 3. A check that did not run

Screen, the Readiness page, under the finding rows: the line "Rapid collisions: not checked" (warning colour, no other text) while the simulation of the job on screen has not run. The line goes after the run. It comes back after an edit drops the simulation.

- The owner of "did the rapid check run" is `SimFreshness` (`state::freshness::simulation_freshness`), because the rapid check runs inside the simulation.
  - Checked: `Current`, `Ungenerated(_)` (an op with no result has no rapid to check; an edit that drops a result also drops the simulation, so that arm is `EditedSince`), `Released { .. }` (the core keeps the run).
  - Not checked: `NoRun`, `Running`, `EditedSince(_)`.
  - The S2 job reads `Ungenerated(scallop)` after the run, because the blocked Scallop has no result.
- Code: `crates/rs_cam_viz/src/ui/readiness.rs`: `RAPID_NOT_CHECKED` (line 146), `pub fn not_checked(state)` (line 157), `ReadinessPage::not_checked` (line 103-105), filled in `rows`. `readiness_panel.rs` (lines 123-127) draws one line per entry.

STOP for "Holder clearance: not checked". No single owner of "did the holder check run" exists:

1. GUI `SimulationChecks::checked_at_epoch` and `checked_scope`, read by `ui/readiness.rs::holder_clearance_state` (about line 405-430, `HolderClearance::NotChecked`). The controller writes them in `controller/events/compute.rs` (about line 1293) only after the dedicated `AppEvent::RunCollisionCheck` (`controller/events/simulation.rs` about line 677), and that check examines one toolpath.
2. Core `ProjectSession::holder_checks_with_stock` (`session/compute/measured.rs` lines 78-112): `MeasuredOnStock` for each non-drill op with a fresh trace.
3. `SimulationState::project_evidence_for` (`state/simulation/issue_triage.rs` lines 175-183) joins 1 and 2. It is not a per-frame read.
4. Core `session/compute/diagnostics.rs` lines 1390-1404: an op that is absent from the evidence is "not measured" (`holder_collision_count` `None`).

The lead must choose one owner (for example a core per-op "holder measured" fact in the verdict report) before the holder line can be built.

## Item 4. `ui/CLAUDE.md`

- Added: "- Every verdict word, count and headline comes from `state::freshness::verdict_report` (`one_verdict_on_every_surface_s1c`)." and the sentry name in the Sentries list.
- Moved to `planning/folder_notes/rs_cam_viz__ui.md` (a dated entry): the line "egui 0.36 and `egui_plot` 0.37 differ on purpose ..." (the folder notes already hold a longer form of this fact).
- Size: 3,997 characters (`wc -m`). Before: 3,998.

## `FEATURE_CATALOG.md`

The S1C entry (line 207): the Readiness order text (Machine, Part, Tool), the "Rapid collisions: not checked" line, and the inspector status line text.

## Moved pins and texts (old, new, why)

| File | Old | New | Why |
|---|---|---|---|
| `tests/one_verdict_on_every_surface_s1c.rs` | banner from `verdict::banner_line`; R-A assert "first Part row" and `Danger::ALL` order | the banner from `properties::inspector_banner`, plus the painted word and hover from `properties::inspector_status_word`; "first row is `safety.cuts_into_model`", a non-vacuity Tool row, the Machine, Part, Tool order; the rapid line gone in pass A and back in pass B; new test `a_check_that_did_not_run_says_not_checked_s1c` | items 1-3 |
| `tests/freshness_surfaces_g_freshrender.rs` `the_inspector_header_reads_the_run_state` | `fn word(&self)` holds `match self.run_state {`, `RunState::OutOfDate` arm, `WORD_OUT_OF_DATE` and "inputs changed" | `fn status_word(` holds `verdict.word()` and `tone_color(verdict.tone())`, no `match self.run_state`; `OpVerdict::Stale.word() == "Out of date"` | the word moved to the verdict door |
| `tests/inspector_header_wraps_g_reachwrap.rs` | `row.word()`; `WORD_WAITING`, `WORD_FAILED`, `WORD_NOT_READY` in `word` | `status_word(row.banner)`; `verdict.word()` in `status_word` | same |
| `src/ui/properties/tests.rs` `the_blocked_state_word_fits_its_slot_f22` | `HeaderRow { warning: Some(..) }`, word `done_header(Part)` | `HeaderRow { banner: Some((ActOn, ..)) }`, word "To act on" | same; the K6 keep-whole rule now keys on `ActOn` |
| `tests/the_inspector_draws_only_kit_rows_w6.rs` `DIAGNOSTIC_ALLOWED` | `placement.rs` 14 | 13 | `warning_hover` is deleted; the list only shrinks |

Note: another session edits `one_verdict_on_every_surface_s1c.rs` at the same time (the `// S4:` part and a change of `&state` to `state`). That change also hit my new test (`readiness::rows(state)` with an owned `AppState`); I set it back to `readiness::rows(&state)` in my test only.

## Injections (each restored with `command cp -f` from the scratchpad copy)

| Id | Injection | Red line |
|---|---|---|
| I1 | `inspector_banner` gives `OpVerdict::Clear` for every op | `one_verdict_on_every_surface_s1c.rs:257`: "pass A: the inspector status line of Face 5 paints another word" |
| I2 | the `split` key reads `danger_index` again | viz: `one_verdict_on_every_surface_s1c.rs:509`: "the cut into the model is the first Readiness row: [("export.feed_above_stated", Some(Tool)), ..., ("safety.cuts_into_model", Some(Part)), ...]"; core: `a_cut_into_the_model_lists_above_a_tool_finding` panicked at `verdict.rs:945` |
| I3 | `not_checked` reads `state.simulation.has_results()` (no freshness) | `one_verdict_on_every_surface_s1c.rs:616`: "pass B: the edit dropped the simulation, the rapid line must show" |

## Proof commands and results

- `cargo_lane.sh test -p rs_cam_viz -q --test one_verdict_on_every_surface_s1c --test the_inspector_draws_only_kit_rows_w6 --test the_simulation_page_is_summary_first_dc6 --test freshness_surfaces_g_freshrender --test ui_string_hygiene --test inspector_header_wraps_g_reachwrap -j 2 -- --test-threads 2`:
  - `test result: ok. 6 passed` (freshness_surfaces_g_freshrender)
  - `test result: ok. 5 passed` (inspector_header_wraps_g_reachwrap)
  - `test result: ok. 2 passed` (one_verdict_on_every_surface_s1c)
  - `test result: ok. 3 passed` (the_inspector_draws_only_kit_rows_w6)
  - `test result: ok. 8 passed` (the_simulation_page_is_summary_first_dc6)
  - `test result: ok. 2 passed` (ui_string_hygiene)
- `cargo_lane.sh test -p rs_cam_viz -q --lib -j 4 -- --test-threads 2 ui::`: `test result: ok. 165 passed; 0 failed; ... 576 filtered out`
- `cargo_lane.sh test -p rs_cam_core -q --lib -j 4 session::verdict`: `test result: ok. 11 passed; 0 failed`
- `cargo_lane.sh clippy -p rs_cam_core --all-targets --features heavy-tests,research,test-support -j 4 -- -D warnings`: exit 0.
- `cargo_lane.sh clippy -p rs_cam_viz --all-targets -j 4 -- -D warnings`: see "Clippy, viz" below.
- `rustfmt --edition 2024 --check` on each changed Rust file: clean.

## Clippy, viz

Three runs (the last after a 5-minute wait) each stop with exit 101 on lib errors in files of other sessions, all dirty in the work tree:

- `app/mcp/project.rs:58-60` (`indexing_slicing`)
- `ui/properties/stock.rs:297,309,324`
- `ui/properties/tool.rs:96-97`
- `ui/sim_op_list.rs:582`

Clippy lints the whole lib crate in one pass, and it names no line in my files. The test targets (`tests.rs` is in the lib test target; the `tests/*.rs` files) are not linted, because the lib does not compile under clippy. The lead runs the viz clippy again when the other sessions are clean.

## Breaks

- `HeaderRow` has no `warning` and no `manual_generation` field; the `WORD_*` constants are gone.
- `placement::warning_hover` is gone.
- The inspector status line says "To act on" where it said "Done · <danger>", and "Not generated" where it said "Ready".
- The order of the to-act-on lists of `VerdictReport` changes (Part above Tool), so a headline can change its cause text.

## Open points

1. `collect_diagnostics` stays (item 1, "Kept"). The lead change is named there.
2. The header notes counter counts placement notes, not `OpReport::notes`.
3. The holder "not checked" line: STOP, no single owner (item 3).
4. The Setup rail still uses `warning_finding` and `done_header` (not my file).
5. Machine before Part is my reading of R-A; the lead confirms it.
