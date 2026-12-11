# Stage 1C, step S1 (the core door): the implementer report

Date: 2026-12-12. Design: `STAGE1C_DESIGN.md` (sections 2.1 to 2.5, 4).
Rulings R-A, R-B, R-C, R-D as recommended. No commit.

## 1. Files

| File | State | What |
|---|---|---|
| `crates/rs_cam_core/src/session/verdict.rs` | new, about 1055 lines | The types (43-292), `class_of` (305), `op_verdict` (321), `FindingSet` (352-404), `assemble` (422-567), the two doors (569-668), 10 unit tests (672-end) |
| `crates/rs_cam_core/src/session/mod.rs` | +4 (63-66) | `mod verdict;` and `pub use verdict::{OpReport, OpVerdict, VerdictCounts, VerdictFinding, VerdictFindings, VerdictReport, VerdictTone}` |
| `crates/rs_cam_core/src/gcode/mod.rs` | +17 (118-155) | `ExportWarning::toolpath_id` and the builder `of_toolpath` |
| `crates/rs_cam_core/src/session/compute/export.rs` | +64 (180-510) | `export_warnings` sets `toolpath_id` on each of the 17 push sites |
| `crates/rs_cam_core/src/session/compute/diagnostics.rs` | +51 (318-540) | `TriageView` holds `post` and `machine`; `inputs_hash`; `TriageSessionKey::inputs` |
| `crates/rs_cam_viz/tests/a_bottom_face_into_the_dome_is_to_act_on_s1c.rs` | new, 192 lines | The anchor proof of section 4 step 7 |

Nothing is deleted. `ProjectVerdict`, `Severity::is_actionable` and the
other old readers stay for S3 and S4.

## 2. Public API

```rust
// rs_cam_core::session
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpVerdict { ActOn, Blocked, Stale, NotGenerated, Working, Notes, Clear, Off }
impl OpVerdict { pub const fn word(self) -> &'static str; pub const fn tone(self) -> VerdictTone; }
pub enum VerdictTone { Danger, Caution, Neutral, Good }            // Serialize, snake_case
pub struct VerdictFinding { pub id: DiagnosticId, pub op: Option<ToolpathId>,
    pub danger: Option<Danger>, pub severity: Severity, pub face: String, pub detail: String }
pub struct VerdictFindings { pub to_act_on: Vec<VerdictFinding>, pub notes: Vec<VerdictFinding> } // Default
pub struct OpReport { pub id: ToolpathId, pub name: String, pub verdict: OpVerdict,
    pub run: RunState, pub to_act_on: usize, pub notes: usize, pub cause: Option<String> }
impl OpReport { pub const fn word(&self) -> &'static str; pub fn line(&self) -> String; }
pub struct VerdictCounts { pub ops_enabled, pub ops_current, pub ops_blocked, pub ops_stale,
    pub ops_not_generated, pub to_act_on, pub notes: usize, pub by_danger: [usize; 3] } // Serialize, Default
impl VerdictCounts { pub fn ops_line(&self) -> String; pub fn act_line(&self) -> String; }
pub struct VerdictReport { pub project: OpVerdict, pub ops: Vec<OpReport>,
    pub findings: VerdictFindings, pub counts: VerdictCounts }
impl VerdictReport { pub fn headline(&self) -> String; pub fn op(&self, id: ToolpathId) -> Option<&OpReport>; }

impl ProjectSession {
    pub fn verdict_findings(&self, evidence: &ProjectEvidence<'_>,
        trace: Option<&Arc<SimulationCutTrace>>) -> VerdictFindings;
    pub fn verdict_report(&self, findings: &VerdictFindings, export: &[ExportWarning],
        in_flight: &HashSet<ToolpathId>) -> VerdictReport;
}

// rs_cam_core::gcode
pub struct ExportWarning { .., pub toolpath_id: Option<ToolpathId>, .. }
impl ExportWarning { pub fn of_toolpath(self, id: Option<ToolpathId>) -> Self; }
```

## 3. Deviations from the design

1. `verdict_findings` takes no `report: &ToolLoadReport` parameter. The
   per-op diagnose door with a depth (`diagnose_toolpath_at_depth`) is
   private to `session/compute/toolpath_diagnostics.rs` (not my file). The
   door calls the public `diagnose_toolpath_with_held_trace(index, trace)`
   for each enabled op, as `session/CLAUDE.md` requires for a walk. That
   door reads the session memo `tool_load_report_for(trace)`. The GUI load
   report (`SimulationState::cached_load_report`, `issue_triage.rs:33`)
   reads the same memo, so the GUI and the door share one report. The
   caller passes the trace in its `Arc` (the memo key). An op whose list
   cannot be built (`Err`) adds no finding; its run state carries it.
2. `OpReport::cause: Option<String>` is new. `line()` needs the face of the
   first to-act-on finding, the face of the first blocking id, or the name
   of the op that a waiting op waits on. `RunState` alone does not hold the
   face or the name.
3. `ExportWarning::new` keeps its three arguments and sets
   `toolpath_id: None`. The builder `of_toolpath` sets the id. Reason: a
   core test that is not mine
   (`tests/a_non_centre_cutting_tool_never_plunges_into_stock_g_centrecut.rs:274`)
   calls `new` with three arguments. S4 can fold the id into `new` if the
   lead wants one shape.
4. An export row with no diagnostic of the same `(id, op)` takes
   `Severity::Critical` (`EXPORT_ROW_SEVERITY`). The value orders the list
   only. The `Critical` definition is "action required before run", and
   the export names the row.
5. `VerdictReport::op(id)` is an added lookup helper.
6. The notes text is literal: `Done · 1 notes` (no singular form). S2 can
   ask for a plural rule; I did not add one.
7. The anchor proof is a viz integration test with its own name, not the
   S2 file `one_verdict_on_every_surface_s1c.rs`. Reason: the dome fixture
   is under `crates/rs_cam_viz/tests/fixtures/stale_cards/`. A core test
   that reads a viz fixture gives the fixture a second owner, and a
   synthetic dome in core does not pin the depth that S2 uses. The test
   calls only the `rs_cam_core` API.

## 4. The rules as built

- Class (`class_of`, from `ids::row_kind` only): a warn row with state
  `Current` is to act on with its danger; a warn row in any other state, an
  `INFO` row and an id with no row are a note; a `NOT_READY` row is no
  finding (the run state carries it).
- Dedup on `(id, op)`. A to-act-on finding replaces a note of the same key.
  An export row is to act on with the danger of its row.
- `op_verdict` (strict, the first row wins): Disabled → Off; Done with a
  to-act-on finding → ActOn; NotReady or Failed → Blocked; OutOfDate →
  Stale; Ready or Waiting → NotGenerated; Generating → Working; Done with
  notes → Notes; Done → Clear.
- The count rule: a finding counts only when its op is `None` (project) or
  its op run state is `Done`. A finding of another op shows under that op
  and does not count.
- Project verdict: `ActOn` when a project-scope finding is to act on; else
  the minimum verdict of the enabled ops; else `Off`.
- Order of the lists: the verdict of the op (project to act on reads
  `ActOn`, a project note reads `Notes`), then `Danger::ALL`, then the
  worst severity first.

## 5. The anchor (section 4 step 7)

- Face depth: **8.0 mm** (the design start value) gives
  `safety.cuts_into_model` (danger Part) as to act on for "Bottom face",
  and `report.project == OpVerdict::ActOn`. The bottom face reads `ActOn`,
  the scallop op reads `Blocked`, and every export row `(id, toolpath_id)`
  is a to-act-on finding of the report.
- Non-vacuity: at depth 2.0 the anchor goes red (no
  `safety.cuts_into_model` for the bottom face). The file is restored.
- The design construction differs at two points; the test follows the
  data:
  1. `FaceConfig { depth, depth_per_pass, feed_rate, ..FaceConfig::default() }`
     leaves P10 values unset, and the op reads `precondition.not_set`. The
     test uses the Face 5 config (`..face_5.clone()`) with the design depth,
     depth per pass 1.0 and feed 1000.
  2. `ScallopConfig::default()` with tool 3 reads `NotReady` with
     `precondition.not_set`, not `compat.tool_kind_cannot_compute`. The
     test asserts only `NotReady`. The scallop op also carries a to-act-on
     finding `compat.tool_kind_refused` (warn Part). It shows under the
     blocked op and does not count.
- Op 1 (the rest rough): the test ignores its generation result. I did not
  check the B2 gap on it (see section 7).

## 6. Injections and proofs

| Injection | Result |
|---|---|
| The count rule removed (`counted` accepts every op) | red: `only_done_ops_and_the_project_count` (verdict.rs:823) |
| `class_of` puts a not-current warn row in `to_act_on` | red: `the_class_reads_the_row_column_only` (verdict.rs:778) |
| Anchor depth 8.0 → 2.0 | red: the anchor assert (no `safety.cuts_into_model`) |

Each injection was restored with `command cp -f` and checked with `cmp`.

| Command | Result |
|---|---|
| `test -p rs_cam_core -q --lib session::verdict` | `test result: ok. 10 passed; 0 failed; ... 3004 filtered out` |
| `test -p rs_cam_core -q --test a_job_with_each_finding_exports_and_names_it_k6` | `test result: ok. 3 passed; 0 failed` |
| `test -p rs_cam_core -q --test one_run_state_for_every_surface_w1` | `test result: ok. 6 passed; 0 failed` |
| `test -p rs_cam_viz -q --test a_bottom_face_into_the_dome_is_to_act_on_s1c` | `test result: ok. 1 passed; 0 failed` (final run after the `_effects` edit; one earlier try failed on E0277 in `ui/components/drop_down.rs`, a file of another session; the retry after 5 minutes passed) |
| `test -p rs_cam_mcp -q` | `test result: ok. 42 passed; 0 failed` (and the doc-test line: `ok. 0 passed`) |
| `check -p rs_cam_viz -p rs_cam_cli --all-targets` | clean, exit 0 (the first run gave 3 `unused Effects` warnings in my test; fixed with `let _effects`) |
| `clippy -p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings` | clean, exit 0 after one fix (an unfulfilled `clippy::expect_used` expectation in the verdict test module, removed); time 1 m 44 s. `clippy -p rs_cam_viz --test a_bottom_face_into_the_dome_is_to_act_on_s1c -- -D warnings`: clean |
| `rustfmt --edition 2024 --check` on each changed file | clean; `git status --short -- crates/` unchanged by the format run |

## 7. What S2, S3 and S4 must know

- **S2 (the sentry):** start from the anchor test construction. Use the
  Face 5 config for the bottom face, not `FaceConfig::default()`. The
  scallop op blocks on `precondition.not_set`; if the design wants
  `compat.tool_kind_cannot_compute`, give the scallop config its values
  first. Face 5 also carries `project.air_cut_high` (warn Part, severity
  Hint) as to act on, so op 0 can read `ActOn` in pass A. The I2 to I7
  injections of section 4 are not run yet; they need the surfaces.
- **S2/S3, the B2 gap:** a 3D rough that cuts only its stock to leave
  raises `safety.cuts_into_model` at Caution, and its export does not warn
  (`warns_at_export()` is false). The row column says warn, so the verdict
  names it as to act on while the export omits it. I did not check if op 1
  of the fixture hits this. The pair assert (every export row is a
  finding) holds; the reverse (every to-act-on finding is an export row)
  does not hold in general.
- **S3 (the GUI):** call `verdict_findings` from the triage cache only.
  `TriageSessionKey` now has `inputs: u64`, a hash of the `Debug` text of
  each toolpath config, each setup, the post config and the machine. Any
  edit of those rebuilds the triage. It over-keys and never under-keys. The
  viz test `a_result_adoption_rebuilds_the_triage_once_g_cachekeys` was not
  run in S1. Pass the GUI export rows (`io::export::preflight_warnings`)
  to `verdict_report`; those rows need `toolpath_id` too, so check the viz
  builder of `ExportWarning` (it uses `export_warnings`, so it gets the id).
- **S4 (MCP, CLI):** pass `export_warnings` over `export_scope`, or the
  `warnings` of `export_gcode_checked`. `OpVerdict` and `VerdictCounts`
  serialise in snake_case. Then delete `ProjectVerdict`,
  `Severity::is_actionable` and the old readers; S1 left them.
- Break: none in S1. `ExportWarning` has a new public field; a struct
  literal of it outside `gcode/mod.rs` does not compile (none exists).
