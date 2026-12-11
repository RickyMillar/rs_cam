# Stage 1 item 3: one verdict owner (design)

Date: 2026-12-12. Scope: `FIX_PLAN.md` Stage 1 item 3. Findings: F11, F04, F14, F12,
F13, F06, F07, M18. Marks: [C] read in the code, [M] measured in a campaign
file, [I] inferred. The code was read in the working tree on 2026-12-12.

## 1. Recommendation (five lines)

1. Add one core module `session/verdict.rs`. Its door `ProjectSession::verdict_report` gives, per op and for the project, an `OpVerdict`, the findings and the counts.
2. The verdict axis is the `diag_ids!` row column (`row_kind`), the same axis the export uses (K6). `Severity` only orders the findings inside one verdict.
3. Every GUI surface, MCP and the CLI read the report and its text functions. Delete the per-surface computations, `collect_diagnostics` and `ProjectVerdict`.
4. The GUI caches the costly half (`VerdictFindings`) in the existing triage cache. The cheap half (`RunState` and the export rows that Readiness already builds) is joined on each frame.
5. A viz sentry builds the two-setup dome job through the session and calls the reader of each surface. All verdicts and counts must be equal.

## 2. The decided design

### 2.1 Types (all in `crates/rs_cam_core/src/session/verdict.rs`, new)

```rust
/// Worst first. `Ord` is the declared order. The project verdict is the
/// worst op verdict of the enabled ops, joined with the project findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum OpVerdict { ActOn, Blocked, Stale, NotGenerated, Working, Notes, Clear, Off }

pub struct VerdictFinding {
    pub id: DiagnosticId,
    pub op: Option<ToolpathId>,      // None: project scope
    pub danger: Option<Danger>,      // Some for a warn row, None for a note
    pub severity: Severity,          // order inside one verdict only
    pub face: String,                // presentation::face(id), <= 60 chars
    pub detail: String,              // the one-line cause ("57 moves", "5 mm deep")
}

pub struct VerdictFindings {         // the costly half, cached by the caller
    pub to_act_on: Vec<VerdictFinding>,   // warn rows, state Current
    pub notes: Vec<VerdictFinding>,       // INFO rows and non-current warn rows
}

pub struct OpReport { pub id: ToolpathId, pub name: String, pub verdict: OpVerdict,
                      pub run: RunState, pub to_act_on: usize, pub notes: usize }

pub struct VerdictCounts {
    pub ops_enabled: usize,
    pub ops_current: usize,          // run == Done (verdict ActOn, Notes or Clear)
    pub ops_blocked: usize,          // NotReady or Failed
    pub ops_stale: usize,            // OutOfDate
    pub ops_not_generated: usize,    // Ready or Waiting
    pub to_act_on: usize,            // findings, one per (id, op), on Done ops and project scope only
    pub notes: usize,                // findings, one per (id, op)
    pub by_danger: [usize; 3],       // to_act_on per Danger, in Danger::ALL order
}

pub struct VerdictReport { pub project: OpVerdict, pub ops: Vec<OpReport>,
                           pub findings: VerdictFindings, pub counts: VerdictCounts }
```

### 2.2 Functions and owners

| Rule | One owner |
|---|---|
| Build the costly half | `ProjectSession::verdict_findings(&self, evidence: &ProjectEvidence, report: &ToolLoadReport, trace: Option<&Arc<SimulationCutTrace>>) -> VerdictFindings` |
| Join with the run states and the export rows (cheap) | `ProjectSession::verdict_report(&self, findings: &VerdictFindings, export: &[ExportWarning], in_flight: &HashSet<ToolpathId>) -> VerdictReport` |
| Op verdict from run state and findings | `fn op_verdict(run: &RunState, to_act_on: usize, notes: usize) -> OpVerdict` (private) |
| Finding class | `fn class_of(d: &Diagnostic) -> Option<Class>` reads `diagnostics::ids::row_kind(id)` only |
| Every text | `OpVerdict::word`, `OpReport::line`, `VerdictReport::headline`, `VerdictCounts::ops_line`, `VerdictCounts::act_line` |
| Role of a verdict | `OpVerdict::tone() -> VerdictTone` (core: `Danger`, `Caution`, `Neutral`, `Good`); the GUI maps it once in `ui/components/verdict.rs` |

The report is the union of three lists, deduped on `(id, op)`:

1. (costly, in `verdict_findings`) For EACH enabled op, with or without a result, `diagnose_toolpath_at_depth(index, trace, DiagnoseDepth::Full, Some(report))`. That is the body of `diagnose_toolpath_with_held_trace` (`session/compute/toolpath_diagnostics.rs:131`) with the caller's report, so no op builds its own report [C]. The list holds the static cautions before a generate (pinned by `depth_beyond_stock_cautions_g_depthstock`, `one_depth_caution_g_depthstockgui`), and `safety.cuts_into_model` from the core result stats (`diagnostics/adapters/from_generation.rs:183`) [C].
2. (cheap, in `verdict_report`) The export rows, passed in by the caller: `export_warnings(emitted, left_out, report, trace)` (`session/compute/export.rs:161`) [C]. `ExportWarning` gains `pub toolpath_id: Option<ToolpathId>` (`gcode/mod.rs:113`). `export_warnings` fills it at each `push`. The door groups the rows by that id, not by name. The GUI caller passes `io::export::preflight_warnings` (it uses the GUI emitted set); MCP and the CLI pass `export_warnings` over `export_scope`. Readiness already builds this list on each frame behind the `stated_cut_over_a_limit` memo (`session/limit_rows.rs` `UnmodulatedRowMemo`) [C].
3. (costly) The project findings that the simulation triage reads (`diagnostics_from_project`, reached from `triage_from_parts`, `session/compute/diagnostics.rs:505`) [C]. These hold the collision, holder-check and air-cut ids. These ids replace the `ProjectVerdict` arms (§2.4).

`class_of`:
- `RowKind::Finding(Consequence::Warn(d))` with `DiagnosticState::Current` gives a to-act-on finding with `danger: Some(d)`.
- `Warn` in any other state, and `Consequence::Info`, give a note.
- `RowKind::NotReady` gives nothing here. `RunState::NotReady { blocking }` already carries it.
- An id that has no row is a note. The sentry fails on it (§4).

`op_verdict` (strict, first match wins):

| `RunState` | Findings of the op | `OpVerdict` |
|---|---|---|
| `Disabled` | any | `Off` |
| `Done` | `to_act_on > 0` | `ActOn` |
| `NotReady`, `Failed` | any | `Blocked` |
| `OutOfDate` | any | `Stale` |
| `Ready`, `Waiting` | any | `NotGenerated` |
| `Generating` | any | `Working` |
| `Done` | `notes > 0` | `Notes` |
| `Done` | none | `Clear` |

Count rule (closes F04): `counts.to_act_on`, `by_danger` and `notes` count only the findings of `Done` ops and the project-scope findings. A finding of a `Stale`, `NotGenerated` or `Blocked` op (for example `export.op_left_out`, or a static caution) shows under that op's line and is not counted. So "Out of date" never sits beside "1 to act on" for the same cause.

`project` = `min` (worst) over the enabled `OpReport::verdict`. A project-scope to-act-on finding makes it `ActOn`. With no enabled op it is `Off`.

Definitions:
- **To act on**: a current finding whose row warns (`Danger` Machine, Tool or Part). The export names each of these findings. Generate and export still run.
- **Note** (the word "warning" is not used for a verdict): an INFO row, an advisory limit (`Tone::ExceedsAdvisory`), or a warn row whose evidence is not current.
- **Stale**: the op had a core result, and an edit dropped it (`RunState::OutOfDate`, `session/run_state.rs:66`) [C].
- **Not generated**: no result and no refusal (`Ready`, `Waiting`).
- **Blocked**: a current `NotReady` row refuses generation, or the last run failed. `OpReport::line` names the face of the first blocking id or the failure reason (F07).

A stale op shows `Stale` and no cut-into-model finding. The finding comes back after a regenerate. This is intended. Do NOT feed the GUI `toolpath_rt` copy into core [I: the F11 banner shows the finding today only because `collect_diagnostics` reads that copy, `ui/properties/operations/validate.rs:470-560` [C]].

### 2.3 The text of each verdict (core owns it; every surface prints it)

| `OpVerdict` | `word()` | `OpReport::line()` | Tone |
|---|---|---|---|
| `ActOn` | "To act on" | "{n} to act on: {face of first}" | Danger |
| `Blocked` | "Blocked" | "Blocked: {face of first blocking id}" or "Failed: {reason}" | Caution |
| `Stale` | "Out of date" | "Out of date: regenerate" | Caution |
| `NotGenerated` | "Not generated" | "Not generated" or "Waits on {name}" | Caution |
| `Working` | "Generating" | "Generating" | Neutral |
| `Notes` | "Done" | "Done · {n} notes" | Good |
| `Clear` | "Done" | "Done · nothing to act on" | Good |
| `Off` | "Off" | "Off" | Neutral |

- `VerdictCounts::ops_line` gives "Ops {ops_current}/{ops_enabled} current".
- `VerdictCounts::act_line` gives "{to_act_on} to act on · {notes} notes".
- `VerdictReport::headline` gives the project `word()`, then the worst `OpReport::line` (or the first project finding).
- The findings list order is: verdict, then `Danger::ALL` (Machine, Tool, Part), then `Severity` with the worst first.

Surfaces (each one prints only the report):

| Surface | It prints |
|---|---|
| Toolpaths row | `OpReport::word()` chip; tone from `tone()` |
| Toolpaths inspector banner | `OpReport::line()`, then the op's findings (to act on first, then notes) |
| Simulation op row | `OpReport::word()`. A blocked or unbuilt op also has a row (F13). |
| Simulation header and Warnings tab | `headline()`; the tab badge is `counts.to_act_on`; the tab lists `findings` |
| Readiness | Headline = `headline()`. Row 1 = "Ops" with `ops_line()`. Then one row for each to-act-on finding. Then "Notes ({n})", folded. |
| Status bar | `ops_line()` · `act_line()`. The "Collisions N" label goes; the move count is in the finding detail. |
| Workspace tab dots | The Toolpaths and Readiness dots take the `tone()` of the project verdict; the hover is `headline()`. The Simulation dot keeps `SimFreshness` only. |
| Export warnings, pre-flight, run book | Unchanged source: `export_warnings` (the door reads it, so they agree by construction) |
| MCP `get_diagnostics`, `list_toolpaths`, `project_summary` | New keys `verdict` (`OpVerdict` snake case), `verdict_line`, `counts`. `list_toolpaths` gives `verdict` per op. |
| MCP `get_toolpath_diagnostics` | Unchanged: the full `Vec<Diagnostic>` (the audit list) |
| CLI summary | `Verdict: {headline()}`, then `ops_line()` and `act_line()` |

### 2.4 Deleted (no legacy path)

- `ui/sim_op_list.rs`: `toolpath_status_flags` (:1137), the flag arm of `draw_toolpath_status_flags` (:1017), the "✓ all clear" text (:1028) [C].
- `ui/sim_diagnostics.rs`: the count arms of `verdict_line` (:213-290); `warnings_badge_for` (:123); the "within limits" summary header (:1385). The limit rows stay as a table (they are evidence, not a verdict) [C].
- `ui/readiness.rs`: `CheckStatus` (:48-64), `freshness_counts` (:75), `operations_check` (:96), `rapid_collision_rows` (:193), `rapid_collision_check` (:226), `holder_clearance_check` (:293), `tool_load_check` (:396). `ui/readiness_panel.rs`: the `worst` fold (:131-136) and `draw_verdict_banner` texts (:405-418) [C].
- `ui/status_bar.rs`: `tp_done` from `ToolpathRun::is_done` (:66-76), the collision label (:131-149) [C].
- `ui/workspace_bar.rs`: `toolpath_badge` (:185), `collision_badge` (:200), `readiness_badge` (:228). `simulation_badge` (:205) loses its collision arm [C].
- `ui/properties/operations/validate.rs`: `collect_diagnostics` (:470-560) and its `envelope_placement: None` (F14 cause) [C].
- `state/freshness.rs`: the `Ungenerated` text "regenerate {} first" (:231). It prints `OpReport::line()` of that op [C].
- Core: `ProjectVerdict` (`session/diagnostics_types.rs:503`), `ProjectDiagnostics::verdict`, the verdict half of `verdict_and_triage_with_report` (`session/compute/diagnostics.rs:1235`), `Severity::is_actionable` (`diagnostics/mod.rs:163`; only callers are tests [C]).
- `state/simulation/issue_triage.rs`: `cached_project_verdict` (:71). It becomes `cached_verdict_findings`.

### 2.5 Cost and the one cache

- `diagnose_toolpath_with_held_trace` builds the load report. Its doc says one build is about 12 s on a large job, and a per-toolpath call kept the GUI busy for about 4 minutes (`session/compute/toolpath_diagnostics.rs:125-127`) [C].
- One cache owner: `SimulationState::cached_verdict_findings(session)`. It takes the slot of the triage cache, `refresh_triage_cache` (`state/simulation/issue_triage.rs:84`). One build gives the triage and the `VerdictFindings`.
- Today the key is the load report stamp, the evidence fingerprint and `TriageSessionKey` (`session/compute/diagnostics.rs:449`). Its `rows` hold `(id, name, stock_source)`; the tool and the operation are in the load-report key (`TriageRow::key`, `diagnostics.rs:407-419`) [C]. The static diagnostics also read the heights, the `enabled` flag, the setups, the post and the machine [I].
- Add one field `inputs: u64` to the key: a hash of the `Debug` text of each `ToolpathConfig`, each setup, the post and the machine. This is the `Debug`-text idiom of `UnmodulatedRowMemo` (`session/limit_rows.rs`) [C]. The text can only over-key.
- `verdict_report` is cheap. It calls `toolpath_run_state` once per op, and the GUI header already does that on each repaint (`session/run_state.rs:228`, `diagnose_toolpath_gate`) [C]. `AppState::verdict_report()` calls it once per frame. Each surface reads that one value.
- MCP and the CLI call the two functions directly, with no cache.

## 3. Edit list (in order; a gate after each step)

Each gate: the named sentries, `cargo test -p rs_cam_viz -q --lib`, the clippy line from the root `CLAUDE.md`. Use `scripts/cargo_lane.sh` and `timeout`.

1. **S1 core door** (files: `session/verdict.rs` new, `session/mod.rs`, `gcode/mod.rs`, `session/compute/export.rs`, `session/compute/diagnostics.rs`). Add the types, the two doors, the text functions and `ExportWarning::toolpath_id`. Add `TriageSessionKey::inputs`. Add unit tests in `verdict.rs`: one per `op_verdict` row, and the order.
   - Gate: `cargo test -p rs_cam_core -q --lib session::verdict`; `--test a_job_with_each_finding_exports_and_names_it_k6`; `--test one_run_state_for_every_surface_w1`. Size: about 400 lines.
2. **S2 the sentry** (file: `crates/rs_cam_viz/tests/one_verdict_on_every_surface_s1c.rs` new, §4). Write it against the report and the S3 text functions. It stays red until S3 ends.
   - Gate: it compiles; the anchor assertions pass.
3. **S3 GUI readers** (files: `state/simulation.rs`, `state/simulation/issue_triage.rs`, `state/freshness.rs`, `ui/sim_op_list.rs`, `ui/sim_diagnostics.rs`, `ui/readiness.rs`, `ui/readiness_panel.rs`, `ui/status_bar.rs`, `ui/workspace_bar.rs`, `ui/properties/operations/validate.rs`, `ui/properties/toolpath_panel/issues.rs`, `ui/components/verdict.rs` new). Make the deletions of §2.4. Each surface gets one `pub fn` that returns its text from `&VerdictReport`:
   - `sim_op_list::op_row_word`, `sim_diagnostics::header_line`, `sim_diagnostics::warnings_badge`;
   - `readiness::rows`, `status_bar::toolpath_label`, `workspace_bar::tab_dot`;
   - `operations::validate::banner_line`.
   Each function takes the inputs its `draw` has (`&AppState`, or `&ProjectSession` + `&GuiState` + `&SimulationState`), not a `&VerdictReport`. `draw` calls the function, and so does the sentry. `FreshnessState` and `freshness_at` (`state/freshness.rs:26`, :102) stay only for the viewport colour of a stale path; no verdict or count reads them. MCP `list_toolpaths` drops its `stale` and `status` keys for `verdict` (a wire break; state it in the commit).
   - Gate: the S2 sentry turns green. Also `the_simulation_page_is_summary_first_dc6`, `the_sim_inspector_is_tabbed_ic3`, `no_surface_matches_a_limit_p29_10`, `cut_metric_cards_read_the_gate_g_cutcards`, `a_contact_finding_reaches_every_gui_surface_p22_0c`, `ribbon_and_mcp_diagnostic_ids_n4`, `depth_beyond_stock_cautions_g_depthstock`, `one_depth_caution_g_depthstockgui`, `the_warnings_tab_reads_every_triage_class_f189`, `freshness_surfaces_g_freshrender`, `rapid_collision_verdict_g_rapidframe` (controller test). Migrate their texts. Do not weaken an assertion on a finding id. Size: about 600 lines net removed.
4. **S4 MCP, CLI, core cleanup** (files: `app/mcp/project.rs`, `app/mcp/diagnostics.rs`, `mcp_bridge.rs`, `rs_cam_cli/src/project.rs`, `session/diagnostics_types.rs`, `diagnostics/mod.rs`, `diagnostics/tests.rs`). Delete `ProjectVerdict` and `Severity::is_actionable`. Migrate:
   - `rs_cam_core/tests/air_cut_denominators_lh1.rs`, `the_simulation_names_the_widths_its_cell_cannot_grade_p18.rs`, `session/compute/tests.rs`;
   - `rs_cam_cli/tests/a_failed_collision_check_is_not_a_clean_one_g_colfail.rs`.
   Each assertion on an arm becomes an assertion on the finding id (`project.holder_check_failed`, `project.holder_collision`, `project.rapid_collision`, `project.air_cut_high`) and on `report.project`.
   - Gate: `mcp_wire_surface_pin`, `export_parity_core_vs_gui_p0`, `cargo test -p rs_cam_cli -q`, `cargo test -p rs_cam_mcp -q`, the four migrated tests.
5. **Docs**: `ui/CLAUDE.md` (the verdict invariant and the new sentry), `session/CLAUDE.md`, `FEATURE_CATALOG.md` (the Readiness and status bar text).

Order: S1, then S2 and S4 in parallel (their files are disjoint), then S3. S3 is one agent; its files share the `VerdictReport` read.

Overlap with `FIX_PLAN.md`: this design closes F07 (Stage 5 item 4: the blocked reason is `OpReport::line`), F12, F13 and the verdict part of F06 (Stage 7). Stage 7 keeps the row layout, the 1-based index (F04 "TP0") and the chip affordance (M18). Remove those finding ids from the Stage 5 and Stage 7 scope.

## 4. The sentry and the injections

File: `crates/rs_cam_viz/tests/one_verdict_on_every_surface_s1c.rs`. Run:
`cargo test -p rs_cam_viz -q --test one_verdict_on_every_surface_s1c`.

Construction (session doors only, as `k6_project::generated_and_simulated` does, `rs_cam_core/tests/common/k6_project.rs:247`):

1. `ProjectSession::load(tests/fixtures/stale_cards/face_and_rest_rough.toml)` (`session/mod.rs:2110`). The fixture has the dome model `dome.stl`, a 40x40x20 stock with `padding = 5.0`, the end mill tool 3, and Setup 1 (Top) with "Face 5" and "3D Rough ladder 8 > 2" [C].
2. `apply(Command::AddSetup(AddSetupArgs { name: Some("Bottom side"), face_up: FaceUp::Bottom }))` (`session/command.rs:1668`).
3. `apply(Command::AddToolpath(AddToolpathArgs { setup_index: 1, .. }))` (`command.rs:1856`): "Bottom face", `OperationConfig::Face(FaceConfig { depth: 8.0, depth_per_pass: Some(1.0), feed_rate: Some(1000.0), ..Default })`, tool 3. The value 8.0 is a start value [I]. The anchor (step 7) decides it.
4. `AddToolpath` with `setup_index: 1`: "Scallop blocked", `OperationConfig::Scallop(ScallopConfig::default())`, tool 3 (an end mill). It must read `RunState::NotReady` with `compat.tool_kind_cannot_compute`.
5. Generate ops 0, 1 and 2 (`generate_toolpath`). Op 1 is a `from_remaining_stock` rest op; if it reads `Waiting`, simulate after op 0 and generate it again, or use the plan door in `session/generation_plan.rs` [I]. Then `run_simulation` with `SimulationResolution::Fixed(0.5)` and `skip_ids` = the Scallop id, as in k6.
6. Seed `GuiState.toolpath_rt` with a `Done` copy of each generated result, as the GUI does. Run the parity asserts (pass A). Then `apply` one edit of op 0's feed (`ReplaceToolpathConfig`). Op 0 is now `Stale`, and its GUI copy stays `Done` (the F12 trap). Run the parity asserts again (pass B). The F14 assert runs in pass A, where a trace exists.
7. Anchors (non-vacuity):
   - `findings.to_act_on` holds `safety.cuts_into_model` for "Bottom face";
   - `report.project == OpVerdict::ActOn`;
   - op 0 reads `Stale`, op 2 reads `ActOn`, op 3 reads `Blocked`;
   - op 1 (a rest op after op 0) reads the verdict of its own `RunState` [I: `Stale` or `Done`]; the test derives the expected `ops_current` from the run states, and asserts `counts.ops_enabled == 4`.
   If the finding is absent, raise the depth in step 3 and record the value in the test doc.

Asserts (each line calls the surface function, not a source scan):
- `op_row_word`, the banner word, and the `list_toolpaths` `verdict` give the same `OpVerdict` for each of the 4 ops.
- `header_line`, the Readiness headline, the status bar label and the MCP `get_diagnostics` `verdict_line` all contain `headline()`. `rs_cam_viz` has no `rs_cam_cli` dependency [C: `crates/rs_cam_viz/Cargo.toml`], so S4 adds the CLI line assert to a CLI test on the same fixture.
- `warnings_badge`, the Readiness to-act-on row count, the status bar `to_act_on`, and the MCP `counts.to_act_on` are equal.
- The Readiness first finding row is `safety.cuts_into_model` (ruling R-A).
- Every `ExportWarning` `(id, toolpath_id)` pair is a finding of the report. `counts.to_act_on` equals the count of to-act-on findings on `Done` ops plus the project-scope ones (the count rule), computed in the test from `report.ops`.
- Every limit row with `Tone::Exceeds` (`limits/row.rs:513`) has a to-act-on finding of the same op (F14).
- Every id in the report has a row: `row_kind(id).is_some()`.

Injections that must go red (the implementer runs each one, sees red, and reverts it):

| # | Injection | Assertion that goes red |
|---|---|---|
| I1 | `op_row_word` returns `Clear` when the run state is `Done` (the finding arm is dropped) | op word parity for "Bottom face" |
| I2 | `verdict_findings` skips the `Gate::GougeWarns` rows and the generation list | anchor 1 |
| I3 | `status_bar::toolpath_label` counts `gui.toolpath_rt` `ToolpathRun::is_done` again | pass B `ops_current` parity (the GUI copy of op 0 counts as done) |
| I4 | `op_verdict` maps `NotReady` to `NotGenerated` | Blocked op word, and F13 line |
| I5 | `class_of` puts every `Consequence::Info` finding in `to_act_on` | the export subset check: an INFO id is in `to_act_on` and in no export row |
| I6 | `export_warnings` drops `toolpath_id` (it sets `None`) | the pair assert: `export.op_left_out` of op 0 becomes a counted project finding (pass B) |
| I7 | the count rule is removed (findings of every op count) | pass B: `warnings_badge` and `counts.to_act_on` differ from the test's count |

## 5. Stop rules

- Stop and report if a surface needs a verdict that `VerdictReport` cannot give. Do not add a local computation.
- Stop if `draw` of any surface calls `verdict_findings` (uncached) or `diagnose_toolpath_with_held_trace`.
- Stop if a finding id disappears from any `export_warnings` list. The export stays the K6 owner.
- Stop if a change makes generate or export refuse. Findings warn; nothing refuses a job.
- Do not edit `crates/rs_cam_core/src/finish/` or `src/compute/`. Another session owns them.
- Do not widen `export_asks_a_click` (`ui/preflight.rs:30`); it is an operator ruling (R-B).
- Stop after S1 if the anchor in §4 step 7 cannot produce `safety.cuts_into_model` at any depth up to the stock height.

## 6. Rulings needed

- **R-A, Readiness and a cut into the model.** Recommend: Readiness lists each to-act-on finding as a row, in `Danger::ALL` order. On the F11 job the cut into the model is the top row. A Machine finding (collision) comes above it.
- **R-B, the export wizard.** Recommend: no change. The wizard keeps one chip row (`danger_counts`, `ui/preflight.rs:14`). The Export button takes the Danger style only for a Machine warning (`export_asks_a_click`, `ui/preflight.rs:30`, operator ruling 2026-11-03, pinned by K6) [C]. A Part finding is a chip, not a click. Only the operator can widen this rule; the lead cannot.
- **R-C, order of ActOn and Blocked.** Recommend: `ActOn` is worse than `Blocked`. A measured risk can damage a part. A blocked op is left out of the program and damages nothing.
- **R-D, the status bar collision count.** Recommend: delete "Collisions N". A collision is one finding per op; the move count goes in the detail.

## Evidence (for the lead)

### E1. Map of today

| Surface | Function (file:line) | Reads | `limit_rows`? |
|---|---|---|---|
| Toolpaths banner | `collect_diagnostics`, `ui/properties/operations/validate.rs:470-560` | core `diagnose_toolpath_inputs` (`diagnostics/diagnose.rs:128`) with the GUI `toolpath_rt` stats, `envelope_placement: None` | no |
| Toolpaths row state | `run_state_of`, `state/freshness.rs` ~115; `FreshnessState` | core `toolpath_run_state` plus GUI `toolpath_rt` | no |
| Sim op row | `toolpath_status_flags`, `ui/sim_op_list.rs:1137`; "✓ all clear" :1028 | `SimulationIssue` kinds and `default_view_rows` of `cached_limit_rows` (:343) | yes |
| Sim header | `verdict_line`, `ui/sim_diagnostics.rs:213` | `cached_simulation_triage` → `verdict_and_triage_with_report` (`issue_triage.rs:103`) | no |
| Sim Warnings badge | `warnings_badge_for`, `ui/sim_diagnostics.rs:123` | triage Safety + Action | no |
| Cut metrics header | "within limits", `ui/sim_diagnostics.rs:1385` | `cached_limit_rows` | yes |
| Readiness | `readiness_panel::draw` :101, fold :131-136 | `freshness_counts` :75, `operations_check` :96, `preflight_warnings` (rapid and feed rows only, :193, :205), `worst_limit_rows` :327 | yes |
| Status bar | `status_bar::draw` :39; "Toolpaths" :66-76; "Collisions" :131-149 | GUI `ToolpathRun::is_done` (`state/runtime.rs:92`); move counts | no |
| Tab dots | `workspace_bar.rs` :185, :200, :205, :228 | `freshness_counts`, collision moves, `SimFreshness` | no |
| Export, pre-flight | `export_warnings`, `session/compute/export.rs:161`; `danger_counts` `ui/preflight.rs:14` | `Gate::ALL` | via the load findings |
| Run book | `run_book_args`, `io/export.rs:838`; `session/run_book.rs:35` | the export warnings | no |
| MCP `get_diagnostics` | `app/mcp/diagnostics.rs:636`, :722 | `diagnose_project_with_evidence` and `ProjectVerdict` | no |
| MCP `get_toolpath_diagnostics` | `mcp_server.rs:1258` → `app/mcp/diagnostics.rs:705` | `diagnose_toolpath_with_evidence` | no |
| MCP limits | `app/mcp/generation.rs:1265`, :1285 | `limit_rows` | yes |
| MCP `list_toolpaths` | `mcp_bridge::build_list_toolpaths_response` :1808 | `run_state_of` plus GUI `stale_since` | no |
| MCP `project_summary` | `app/mcp/project.rs:20` | counts of setups and toolpaths, `validate_stale_defaults`; no verdict | no |
| CLI | `rs_cam_cli/src/project.rs:1920-1927` | `ProjectVerdict::headline` | no |

The door for findings today is `diagnose_toolpath_with_held_trace` per op and `diagnose_project_with_evidence` per project. The door for limits is `ProjectSession::limit_rows` (`session/limit_rows.rs:145`) [C].

### E2. Cause of each disagreement

- **F11** [M: `FINDINGS.md` F11, images j5_03 to j5_05; C: sites below].
  - The banner shows "Cuts into the model" because `collect_diagnostics` passes the result stats.
  - The sim row reads no `Diagnostic`, so it prints "✓ all clear".
  - The header and the Warnings tab read the triage. `triage_from_parts` (`session/compute/diagnostics.rs:505`) reads the project diagnostics and the trace rules, not the per-op generation findings.
  - Readiness reads only `project.rapid_collision` and the feed-above-stated rows of the export list.
  - The export (`Gate::GougeWarns`) and MCP name the finding.
- **F14** [M: F14; C].
  - The ribbon passes `envelope_placement: None` (validate.rs comment).
  - The export `Gate::SimOutsideEnvelope` (`export.rs:374`) reads `envelope_placement_measured` (`session/compute/measured.rs:176`).
  - Readiness and the cut metrics header read only the per-limit tones. Those tones were "within".
- **F04 and M18** [M: F04, M18, `m80_sim_base.png`; C]. The surfaces use five units:
  - the header counts triage Safety + Action findings;
  - the chips and Readiness count ops by limit tone;
  - the export counts Gate rows;
  - the status bar and Simulation count collision moves (57);
  - Readiness counts ops with a rapid row (1).
- **F12** [M: F12; C]. The status bar counts `ToolpathRun::Done`, and that state keeps a result after an edit (`state/runtime.rs:45`). Readiness counts `FreshnessState::Current` from the core result.
- **F13** [M: F13; C]. `SimFreshness::Ungenerated` prints "regenerate {} first" (`state/freshness.rs:231`) for any op with no core result. A `NotReady` op is one of these, and a regenerate cannot help it. `sim_op_list` draws no row for it.
- **F06 and F07** [M: F06, F07; C]. The Readiness `CheckStatus` fold (:131-136) keeps the colour and drops the cause. `RunState::NotReady { blocking }` (`run_state.rs:57`) holds the ids, and no Readiness or inspector text prints them. The F06 cases with the new order:
  - Nothing generated: the project is `NotGenerated` and the text is "Not generated" in Caution, not "REVIEW BEFORE CUTTING".
  - All ops done with a finding: the project is `ActOn` and the text names the finding.
  - All ops done with no finding: "Done · nothing to act on".

### E3. Row column versus severity

The `diag_ids!` table holds 141 rows: 35 `INFO`, 10 `NOT_READY`, 11 Machine, 38 Tool and 47 Part (count of `=> …;` in `diagnostics/ids.rs`) [C]. A severity is set per finding at run time. For example, `safety.cuts_into_model` is Severe, or Caution for a 3D Rough that cuts only into its stock to leave (`ids.rs:629-635`) [C]. So no static script can list the ids where the two axes disagree. The export, the chips and `danger_role` read the row column. That makes the row column the one axis that agrees with the export by construction [I]. Injection I5 tests the choice on the dome job.

### E4. Alternatives rejected

- **The verdict as a GUI function in `ui/components/`.** Rejected: MCP and the CLI must give the same verdict (surface number parity).
- **Use `simulation_triage` as the one list.** Rejected: it reads no generation finding (F11 cause), and with no trace it is empty.
- **Keep `ProjectVerdict` as hidden evidence.** Rejected: each arm already has a finding id (`ids.rs:158-171`) [C]. Two answers to "collisions?" would stay.
- **Feed the GUI result copy to core so that a stale op keeps its finding.** Rejected: core owns the results. A stale op asks for a regenerate.
- **A session memo of the report.** Rejected: the GUI already keys the same build in the triage cache. A second memo would make a second owner of the key.
