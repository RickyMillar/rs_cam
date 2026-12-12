# Stage 1C, step S4: MCP, CLI and the core deletions

Design: `STAGE1C_DESIGN.md` §2.3, §2.4, §3 item 4, §4. Agent: S4
implementer, 2026-12-12. Nothing is committed.

## What S4 built

MCP and the CLI print the one report of `session/verdict.rs`.

- MCP reads the GUI door `state::freshness::verdict_report` through the new
  `mcp_bridge::verdict_report_of(state)`. Thus the MCP verdict, words and
  counts are the GUI values (the same cached findings, the same export rows,
  the same in-flight set).
- The CLI has no GUI state. It reads the new core door
  `ProjectSession::batch_verdict_report(holder_collisions)`
  (`session/verdict.rs:722`, add-only). That door gives the findings of
  `verdict_findings` plus the export rows of the batch scope
  (`ProjectSession::batch_export_scope`, now one function that
  `export_gcode_with` also reads), and an empty in-flight set.

## Per surface: old and new output

| Surface | Old | New |
|---|---|---|
| MCP `get_diagnostics` | `verdict: {kind, <arm fields>, headline}` (`kind` one of `unknown`, `collisions`, `rapid_collisions`, `high_air_cut`, `ok`; headline like `WARNING: 45.0% air cutting of total runtime`) | `verdict: "act_on"` (the `OpVerdict` in snake case), `verdict_line: "To act on · …"` (`VerdictReport::headline`), `counts: {ops_enabled, ops_current, ops_blocked, ops_stale, ops_not_generated, to_act_on, notes, by_danger}` |
| MCP `project_summary` | no verdict | the same three keys `verdict`, `verdict_line`, `counts` |
| MCP `list_toolpaths` row | `stale: bool`, `status: "<ComputeStatus label>"` | `verdict` (op `OpVerdict`, snake case, `null` if the op has no report row), `verdict_line` (`OpReport::line`); `stale` and `status` are gone. `error`, `awaiting_prior_stock`, `run_state`, `next_action` stay. |
| CLI `summary.json` | `verdict: {kind, …, headline}` | `verdict` (snake case), `verdict_line`, `counts` |
| CLI stderr (`--summary`) | `Verdict: [!] WARNING: …` (a mark, then `ProjectVerdict::headline`) | three lines: `Verdict: <headline>`, `Ops c/e current`, `n to act on · m notes` |

Example of the new CLI lines, from the sentry on
`face_and_rest_rough.toml`: `Verdict: To act on · 3D Rough ladder 8 > 2: 1
to act on: Stock found and no cut planned: check the stock`, `Ops 2/2
current`, `6 to act on · 9 notes`.

The MCP tool descriptions (`mcp_server.rs`) of `project_summary`,
`list_toolpaths` and `get_diagnostics` name the new keys. The wire snapshot
did not move: the bless run (`RS_CAM_UPDATE_WIRE_SNAPSHOT=1`) wrote a file
identical to the old one (no `git diff`), because the snapshot holds no
reply keys and no description text.

## Wire breaks

1. MCP `get_diagnostics.verdict`: an object becomes a string. The keys
   `verdict.kind`, `verdict.headline`, `verdict.count`,
   `verdict.checks_failed`, `verdict.toolpaths`,
   `verdict.pct_of_total_runtime` are gone. New: `verdict_line`, `counts`.
2. MCP `list_toolpaths`: the row keys `stale` and `status` are gone. New:
   `verdict`, `verdict_line`. (`get_diagnostics.per_toolpath` keeps its
   `status` and `stale` columns; the design does not name them.)
3. MCP `project_summary`: new keys `verdict`, `verdict_line`, `counts`.
4. CLI `summary.json.verdict`: an object becomes a string. New:
   `verdict_line`, `counts`.
5. CLI stderr: the `Verdict: [!] …` line becomes the three lines above.
6. Core API removed: `ProjectVerdict`, `ProjectDiagnostics::verdict`,
   `PROJECT_AIR_CUT_BAR_PCT`, `Severity::is_actionable`,
   `ProjectSession::verdict_and_triage_with_report`,
   `MeasuredAirCut::pct_of_total_runtime` (its only reader was the old
   verdict). `air_cut_over_measured` is now
   `pub(crate) fn air_cut_over_measured(&[AirCutAbstention]) -> Option<MeasuredAirCut>`.
7. Core API added: `ProjectSession::batch_verdict_report`,
   `ProjectSession::batch_export_scope`,
   `ProjectSession::evidence_with_holder_collisions` (`pub(crate)`).
   Viz API added: `mcp_bridge::verdict_report_of`, `mcp_bridge::verdict_json`.

## What is deleted

- `session/diagnostics_types.rs`: `PROJECT_AIR_CUT_BAR_PCT`, enum
  `ProjectVerdict` with `kind`, `headline` and its `Serialize`,
  `ProjectDiagnostics::verdict`, the field
  `MeasuredAirCut::pct_of_total_runtime`, the tests `clean`,
  `the_project_verdict_ladder_order_f113`,
  `the_project_verdict_wire_form_f113`.
- `diagnostics/mod.rs`: `Severity::is_actionable`; `diagnostics/tests.rs`:
  the test `severity_is_actionable` (one other assert now compares
  `rank()` with `Severity::Caution.rank()`).
- `session/compute/diagnostics.rs`: `verdict_and_triage_with_report`
  (no reader after the CLI moved). Its evidence part is now
  `evidence_with_holder_collisions`, which
  `diagnostics_with_holder_collisions` and `batch_verdict_report` read.
- `session/mod.rs`: `ProjectVerdict` leaves the re-export line (line 120).
  The other diff hunks of that file are Agent L's.

## Files and line ranges (diff hunks, new side)

In the brief:
- `crates/rs_cam_core/src/session/diagnostics_types.rs`: 428, 461-475, 479, 512.
- `crates/rs_cam_core/src/diagnostics/mod.rs`: 158.
- `crates/rs_cam_core/src/diagnostics/tests.rs`: 386, 591-592.
- `crates/rs_cam_core/src/session/verdict.rs`: `batch_verdict_report` at 722 (add only).
- `crates/rs_cam_cli/src/project.rs`: 887-894, 1690-1692, 1732, 1792-1794, 1923-1926.
- `crates/rs_cam_viz/src/mcp_bridge.rs`: 1804-1834, 1843, 1883-1887.
- `crates/rs_cam_viz/src/app/mcp/project.rs`: 30-34, 59-65.
- `crates/rs_cam_viz/tests/one_verdict_on_every_surface_s1c.rs`: doc 13-17, imports, `SilentBackend` (58), `assert_mcp` (365), calls in pass A and pass B; the `// S4:` comment list is gone.
- `FEATURE_CATALOG.md`: new row "one verdict on MCP and the CLI" after the S1C GUI row.

Forced by a deletion (not named in the brief):
- `crates/rs_cam_core/src/session/mod.rs`: line 120 (re-export).
- `crates/rs_cam_core/src/session/compute/diagnostics.rs`: 126-131, 907-928, 1270, 1562-1564.
- `crates/rs_cam_core/src/session/compute/export.rs`: 542-563 (`batch_export_scope`), 628.
- `crates/rs_cam_core/src/session/compute/tests.rs`: 3761-3782. The test `the_air_cut_warning_reads_the_measurable_toolpaths_and_names_the_withheld_p18` is RENAMED `the_air_cut_warning_names_the_withheld_toolpaths_p18`; the percent part had no field left to read.
- `crates/rs_cam_core/tests/the_simulation_names_the_widths_its_cell_cannot_grade_p18.rs`: 34-35, 147-156 (part (c) reads the `VerdictKind::AirCut` rows of `diag.verdicts`).
- `crates/rs_cam_core/tests/air_cut_denominators_lh1.rs`: 278-297. The needle "air cutting of total runtime" left with `ProjectVerdict`; a new row holds "air-cut of total runtime" in `session/compute/diagnostics.rs`.
- `crates/rs_cam_core/tests/diagnostics_json_keys_ses01.rs`: 104 (the deleted field).
- `crates/rs_cam_cli/tests/a_failed_collision_check_is_not_a_clean_one_g_colfail.rs`: 37-41, 97-168. The arm assert becomes: `report.project == ActOn` and a to-act-on finding `project.holder_check_failed`; non-vacuity with `Measured(0)`.
- `crates/rs_cam_viz/src/controller/events/compute.rs`: 2789-2796 (`build_mcp_diagnostics`).
- `crates/rs_cam_viz/src/controller/tests/rapid_collision_verdict_g_rapidframe.rs`: 442-488.
- `crates/rs_cam_viz/src/mcp_server.rs`: 538, 547, 657 (tool descriptions).

New files:
- `crates/rs_cam_core/tests/the_batch_verdict_holds_each_export_row_s1c.rs`: each `export_gcode_checked` warning `(id, toolpath_id)` is a to-act-on finding of `batch_verdict_report` with the same danger; `by_danger` sums to `to_act_on`.
- `crates/rs_cam_cli/tests/the_cli_prints_the_one_verdict_s1c.rs`: runs `rs_cam_cli project <face_and_rest_rough.toml> --summary`; `summary.json` `counts` has the `VerdictCounts` keys and `ops_enabled == 2`; `verdict_line` starts with the word of `verdict`; the three stderr lines are `Verdict: {verdict_line}`, `ops_line()`, `act_line()`.

## Injections (each red, then restored with `command cp -f` from a green copy)

| # | Injection | Sentry | Red line |
|---|---|---|---|
| I0 | `batch_verdict_report` passes `&[]` export rows | core `the_batch_verdict_holds_each_export_row_s1c` | `the verdict does not hold the export row export.op_left_out on Some(ToolpathId(3)) ('Left out')` |
| I1 | `list_toolpaths` `verdict` is always `OpVerdict::Clear` | viz `one_verdict_on_every_surface_s1c` | `pass A: the `list_toolpaths` verdict of Face 5`, `left: String("clear")` |
| I2 | `verdict_json` `verdict_line` is `counts.ops_line()` | viz s1c | `pass A: the `get_diagnostics` verdict line`, `left: Some("Ops 2/4 current")` |
| I3 | `verdict_json` `counts.to_act_on` plus one | viz s1c | `pass A: the `get_diagnostics` counts` (`to_act_on: 8` against 7) |
| I4 | CLI prints `Verdict: {counts.act_line()}` | cli `the_cli_prints_the_one_verdict_s1c` | `the stderr lines are the lines of the one report`, `left: ["Verdict: 6 to act on · 9 notes", …]` |
| I5 | CLI `verdict_line` is `counts.act_line()` | cli s1c | `the line starts with the verdict word "To act on": 6 to act on · 9 notes` |

Each file was compared with its green copy after the restore (`diff -q`:
same).

The s1c sentry calls `assert_mcp` before `assert_surfaces` in each pass.
Reason: during the first injection runs, Agent F had GUI files in an
intermediate state, and the GUI assert at line 257 failed first and hid
the MCP injection. The MCP asserts read the same report, so the order does
not change what the test proves.

## Proof commands and results

All through `CARGO_LANE_SLOTS=1 timeout … scripts/cargo_lane.sh`.

- `test -p rs_cam_core -q --lib -j 4 -- session`: `test result: ok. 216 passed; 0 failed; 1 ignored; 0 measured; 2801 filtered out; finished in 114.50s`
- `test -p rs_cam_core -q --lib -j 4 -- diagnostics::tests`: `test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 2990 filtered out; finished in 0.12s`
- core `--test a_job_with_each_finding_exports_and_names_it_k6`: `test result: ok. 3 passed; 0 failed`
- core `--test one_run_state_for_every_surface_w1`: `test result: ok. 6 passed; 0 failed`
- core `--test air_cut_denominators_lh1`: `test result: ok. 4 passed; 0 failed`
- core `--test the_simulation_names_the_widths_its_cell_cannot_grade_p18`: `test result: ok. 2 passed; 0 failed`
- core `--test diagnostics_json_keys_ses01`: `test result: ok. 3 passed; 0 failed`
- core `--test the_batch_verdict_holds_each_export_row_s1c`: `test result: ok. 1 passed; 0 failed`
- cli `--test the_cli_prints_the_one_verdict_s1c`: `test result: ok. 1 passed; 0 failed; … finished in 5.33s`
- viz `--test one_verdict_on_every_surface_s1c`: `test result: ok. 2 passed; 0 failed; … finished in 21.29s`
- viz `--test mcp_wire_surface_pin`: `test result: ok. 2 passed; 0 failed`
- viz `--test mcp_authoring_surface`: `test result: ok. 9 passed; 0 failed`
- viz `--test mcp_core_arm_describes_every_row`: `test result: ok. 5 passed; 0 failed`
- viz `--test mcp_escape_hatches`: `test result: ok. 16 passed; 0 failed`
- viz `--test command_surface_completeness`: `test result: ok. 17 passed; 0 failed`
- viz `--test export_parity_core_vs_gui_p0`: `test result: ok. 3 passed; 0 failed`
- viz `--test awaiting_prior_stock_has_one_shape_d4`: `test result: ok. 3 passed; 0 failed`
- viz `--test one_place_per_diagnostic_w2b`: `test result: FAILED. 3 passed; 1 failed`. The failure is `the_header_word_is_the_mcp_run_state_w2b`, line 341: `Pocket / clean: the header word and MCP `ready` disagree`, `left: []`, `right: ["Ready"]`. The MCP half passes (line 323: `run_state` is `ready`). The Toolpaths inspector header paints no run-state word. The header is Agent F's work (`ui/properties/toolpath_panel/header.rs`, `toolpath_panel.rs`; FEATURE_CATALOG: "the status line … prints the op verdict word"). S4 did not touch the header or `run_state`. The lead decides with Agent F.
- `test -p rs_cam_mcp -q`: `test result: ok. 42 passed; 0 failed` (and the doc-test binary, 0 tests).
- `test -p rs_cam_cli -q`: 23 binaries, each `test result: ok.` (the first: `ok. 88 passed; 0 failed`).
- viz `--lib -- app::mcp`: `test result: ok. 61 passed; 0 failed; 0 ignored; 0 measured; 680 filtered out`
- viz `--lib -- g_rapidframe generate_all`: `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 701 filtered out`
- Workspace clippy line (`clippy --workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -- -D warnings`), four runs:
  1. `rs_cam_core` lib: `function list_rank is never used` (`session/verdict.rs:388`). Agent F had removed its reader at line 449 for a short time; the next run had it back.
  2. `controller/events/mod.rs:379`: `non-exhaustive patterns: ui::AppEvent::SetToolpathMoveVisibility …` (another session, in progress).
  3. My errors: `indexing may panic` in `rs_cam_cli/tests/the_cli_prints_the_one_verdict_s1c.rs` (75, 104-106) and `app/mcp/project.rs` (58-60). Fix: the CLI test expects `clippy::indexing_slicing`; `mcp_project_summary` now builds the reply, then `extend`s it with the `verdict_json` object (no index).
  4. After the fix: no error in a file of S4. Six errors stay, all in files of other sessions: `ui/properties/stock.rs:297,309,324`, `ui/properties/tool.rs:96,97`, `ui/sim_op_list.rs:582`. `rs_cam_viz` lib fails, so clippy did not reach the viz test targets (`one_verdict_on_every_surface_s1c.rs`, the rapidframe test). The lead runs the clippy line again when those sessions finish.
- After fix 3: viz `--lib -- app::mcp`: `test result: ok. 61 passed; 0 failed`; cli `--test the_cli_prints_the_one_verdict_s1c`: `test result: ok. 1 passed; 0 failed`.
- After fix 3: viz `--test mcp_escape_hatches`: `test result: ok. 16 passed; 0 failed` (the first retry stopped on a build error in `ui/import_modal.rs:86`, another session; the second built).

`rustfmt --edition 2024 --check` is clean on each changed file;
`git status --short` shows no new dirty file after the format.

## Not done and open points

- `crates/rs_cam_viz/tests/freshness_surfaces_g_freshrender.rs:16` (not my
  file, dirty for another session) names "a `list_toolpaths.stale`
  cross-check" in a historical doc line. The key is gone.
- `crates/rs_cam_core/src/stock/simulation_cut.rs:671` doc names "the
  `>40%` verdict rule". The project rule is now the finding
  `project.air_cut_high`; the doc is outside the brief.
- The CLI sentry checks the print against `summary.json` and the verdict
  word against the line. It does not compare the CLI report with the GUI
  report on the same job: the CLI walk (plan, carve, simulate) is not the
  test fixture walk of the viz sentry. The core sentry
  `the_batch_verdict_holds_each_export_row_s1c` holds the batch report.
- The design table (§2.3) names `app/mcp/diagnostics.rs`; that file needed
  no edit, because `get_diagnostics` is `controller.build_mcp_diagnostics`.
- The s1c sentry reads the `project_summary` keys through
  `mcp_bridge::verdict_json(&verdict_report_of(state))`, the function that
  `mcp_project_summary` merges into its reply. It does not call
  `mcp_project_summary` itself: that is a method of `RsCamApp`, which a
  test cannot build without a window.
- The workspace clippy line is not clean (six errors in files of other
  sessions, see above). The lead runs it again.
- `one_place_per_diagnostic_w2b` is red on the GUI header word (see above).
