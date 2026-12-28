//! S1C (Stage 1 item 3): THE verdict of each op and of the project.
//!
//! One owner answers "what must the operator act on?" for every surface:
//! the GUI, MCP and the CLI. The design is
//! `planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` (sections 2.1 to
//! 2.5).
//!
//! The work has two halves:
//! 1. [`ProjectSession::verdict_findings`] is the costly half. It reads
//!    the diagnostics of each enabled op and the project findings. A caller
//!    keeps the result in a cache.
//! 2. [`ProjectSession::verdict_report`] is the cheap half. It joins the
//!    findings with the run state of each op and with the export rows.
//!
//! The verdict axis is the `diag_ids!` row column
//! ([`crate::diagnostics::ids::row_kind`]), the same axis that the export
//! reads (K6). [`Severity`] only orders the findings inside one verdict.

use std::collections::HashSet;
use std::sync::Arc;

use serde::Serialize;

use super::ProjectSession;
use super::diagnostics_types::ProjectEvidence;
use super::run_state::{RunState, toolpath_run_state};
use crate::diagnostics::{
    Consequence, Danger, Diagnostic, DiagnosticId, DiagnosticState, RowKind, Scope, Severity, ids,
};
use crate::gcode::ExportWarning;
use crate::ids::{SetupId, ToolpathId};
use crate::stock::simulation_cut::SimulationCutTrace;

/// The verdict of one op, or of the project. Worst first: `Ord` is the
/// declared order, so the worst verdict is the minimum. The project
/// verdict is the worst op verdict of the enabled ops, joined with the
/// project findings.
///
/// Ruling R-C: `ActOn` is worse than `Blocked`. A measured risk can damage
/// a part; a blocked op is left out of the program and damages nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpVerdict {
    /// The op is done, and a current finding warns.
    ActOn,
    /// A current not-ready finding refuses generation, or the last run
    /// failed.
    Blocked,
    /// The op had a result, and an edit dropped it.
    Stale,
    /// The op has no result and no refusal.
    NotGenerated,
    /// A compute is in flight for the op.
    Working,
    /// The op is done, and only notes stand.
    Notes,
    /// The op is done, and nothing stands.
    Clear,
    /// The op is switched off.
    Off,
}

/// The role of a verdict. The GUI maps it to a colour in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictTone {
    Danger,
    Caution,
    Neutral,
    Good,
}

impl OpVerdict {
    /// The word that every surface prints for this verdict.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::ActOn => "To act on",
            Self::Blocked => "Blocked",
            Self::Stale => "Out of date",
            Self::NotGenerated => "Not generated",
            Self::Working => "Generating",
            Self::Notes | Self::Clear => "Done",
            Self::Off => "Off",
        }
    }

    /// The role of this verdict.
    #[must_use]
    pub const fn tone(self) -> VerdictTone {
        match self {
            Self::ActOn => VerdictTone::Danger,
            Self::Blocked | Self::Stale | Self::NotGenerated => VerdictTone::Caution,
            Self::Working | Self::Off => VerdictTone::Neutral,
            Self::Notes | Self::Clear => VerdictTone::Good,
        }
    }
}

/// One finding of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictFinding {
    /// The `diag_ids!` id.
    pub id: DiagnosticId,
    /// The op that the finding is about; `None` for a project finding.
    pub op: Option<ToolpathId>,
    /// The setup that the finding is about; `None` for a finding of an op
    /// or of the project. The findings of two setups are two findings.
    pub setup: Option<SetupId>,
    /// `Some` for a to-act-on finding (a warn row with current evidence);
    /// `None` for a note.
    pub danger: Option<Danger>,
    /// The order inside one verdict only. It decides no verdict.
    pub severity: Severity,
    /// The short face of the finding, at most
    /// [`crate::diagnostics::FACE_MAX_CHARS`] characters.
    pub face: String,
    /// The one-line cause.
    pub detail: String,
}

/// The costly half of the report: the findings of the enabled ops and of
/// the project. [`ProjectSession::verdict_findings`] builds it; the caller
/// keeps it in a cache.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerdictFindings {
    /// The warn rows with state `Current`.
    pub to_act_on: Vec<VerdictFinding>,
    /// The `INFO` rows, the warn rows whose evidence is not current, and
    /// the ids that have no row.
    pub notes: Vec<VerdictFinding>,
}

/// The verdict of one op.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpReport {
    pub id: ToolpathId,
    pub name: String,
    pub verdict: OpVerdict,
    /// THE run state of the op ([`toolpath_run_state`]).
    pub run: RunState,
    /// The to-act-on findings of the op.
    pub to_act_on: usize,
    /// The notes of the op.
    pub notes: usize,
    /// The cause that [`Self::line`] names: the face of the first
    /// to-act-on finding (`ActOn`), the face of the first refusing
    /// diagnostic of the op (`Blocked`; the table face of the first
    /// blocking id when the op has none), or the name of the op that a waiting op waits on
    /// (`NotGenerated`). `None` for every other verdict.
    pub cause: Option<String>,
}

impl OpReport {
    /// The word of the verdict of this op.
    #[must_use]
    pub const fn word(&self) -> &'static str {
        self.verdict.word()
    }

    /// The text of the status line of the toolpath inspector (L10): the
    /// line ([`Self::line`]) when the line holds a reason (`ActOn`,
    /// `Blocked`, a `NotGenerated` op that waits); the verdict word for
    /// every other verdict, so the status line keeps room for the move
    /// count. L13: a `Blocked` op with a failed run gives the word too; the
    /// refusal row of the panel owns the refusal (G-E), and the face limit
    /// of IC1 holds.
    #[must_use]
    pub fn status_text(&self) -> String {
        match self.verdict {
            OpVerdict::Blocked if matches!(self.run, RunState::Failed { .. }) => {
                self.word().to_owned()
            }
            OpVerdict::ActOn | OpVerdict::Blocked => self.line(),
            OpVerdict::NotGenerated if self.cause.is_some() => self.line(),
            OpVerdict::NotGenerated
            | OpVerdict::Stale
            | OpVerdict::Working
            | OpVerdict::Notes
            | OpVerdict::Clear
            | OpVerdict::Off => self.word().to_owned(),
        }
    }

    /// The one line that every surface prints for this op.
    #[must_use]
    pub fn line(&self) -> String {
        match self.verdict {
            OpVerdict::ActOn => match &self.cause {
                Some(face) => format!("{} to act on: {face}", self.to_act_on),
                None => format!("{} to act on", self.to_act_on),
            },
            OpVerdict::Blocked => match (&self.run, &self.cause) {
                (RunState::Failed { reason }, _) => format!("Failed: {reason}"),
                (
                    RunState::NotReady { .. }
                    | RunState::Disabled
                    | RunState::Ready
                    | RunState::Generating
                    | RunState::Done
                    | RunState::OutOfDate
                    | RunState::Waiting { .. },
                    Some(face),
                ) => format!("Blocked: {face}"),
                (
                    RunState::NotReady { .. }
                    | RunState::Disabled
                    | RunState::Ready
                    | RunState::Generating
                    | RunState::Done
                    | RunState::OutOfDate
                    | RunState::Waiting { .. },
                    None,
                ) => "Blocked".to_owned(),
            },
            OpVerdict::Stale => "Out of date: regenerate".to_owned(),
            OpVerdict::NotGenerated => match &self.cause {
                Some(name) => format!("Waits on {name}"),
                None => "Not generated".to_owned(),
            },
            OpVerdict::Working => "Generating".to_owned(),
            OpVerdict::Notes => format!("Done · {}", notes_text(self.notes)),
            OpVerdict::Clear => "Done · nothing to act on".to_owned(),
            OpVerdict::Off => "Off".to_owned(),
        }
    }
}

/// The counts of the report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct VerdictCounts {
    pub ops_enabled: usize,
    /// The ops with run state `Done` (verdict `ActOn`, `Notes` or `Clear`).
    pub ops_current: usize,
    /// The ops with run state `NotReady` or `Failed`.
    pub ops_blocked: usize,
    /// The ops with run state `OutOfDate`.
    pub ops_stale: usize,
    /// The ops with run state `Ready` or `Waiting`.
    pub ops_not_generated: usize,
    /// The to-act-on findings, one per `(id, op, setup)`, of the `Done` ops and of
    /// the project only (the count rule).
    pub to_act_on: usize,
    /// The notes, one per `(id, op, setup)`, of the `Done` ops and of the project
    /// only (the count rule).
    pub notes: usize,
    /// `to_act_on` per danger, in [`Danger::ALL`] order.
    pub by_danger: [usize; 3],
}

impl VerdictCounts {
    /// "Ops {current}/{enabled} current".
    #[must_use]
    pub fn ops_line(&self) -> String {
        format!("Ops {}/{} current", self.ops_current, self.ops_enabled)
    }

    /// "{to act on} to act on · {notes} notes" ("1 note" for one).
    #[must_use]
    pub fn act_line(&self) -> String {
        format!("{} to act on · {}", self.to_act_on, notes_text(self.notes))
    }
}

/// "1 note" or "{n} notes".
fn notes_text(n: usize) -> String {
    if n == 1 {
        "1 note".to_owned()
    } else {
        format!("{n} notes")
    }
}

/// THE count rule (F04): a finding counts when it is a project finding
/// (`op` is `None`) or when its op has run state `Done`. A finding of a
/// stale, unbuilt or blocked op shows under that op and does not count.
fn is_counted(finding: &VerdictFinding, ops: &[OpReport]) -> bool {
    match finding.op {
        None => true,
        Some(id) => ops.iter().any(|op| op.id == id && op.run == RunState::Done),
    }
}

/// The verdict of the project and of each op.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictReport {
    pub project: OpVerdict,
    /// One row per op, in session order. A disabled op reads `Off`.
    pub ops: Vec<OpReport>,
    /// The findings, joined with the export rows and deduped on
    /// `(id, op, setup)`. The order is: the verdict of the op, then a
    /// Machine danger, then the severity with the worst first, then
    /// `list_rank` of the danger (Part before Tool).
    pub findings: VerdictFindings,
    pub counts: VerdictCounts,
}

impl VerdictReport {
    /// The project word, then the worst op line, or the first project
    /// finding. Row 49: `and N more` closes the line of a finding when the
    /// job counts N findings that the line does not count.
    #[must_use]
    pub fn headline(&self) -> String {
        let word = self.project.word();
        if self.project == OpVerdict::ActOn {
            // The first counted to-act-on finding names the cause: a
            // project finding, or the line of its op.
            let first = self.findings.to_act_on.iter().find(|f| match f.op {
                None => true,
                Some(id) => self
                    .ops
                    .iter()
                    .any(|op| op.id == id && op.verdict == OpVerdict::ActOn),
            });
            if let Some(finding) = first {
                // The line of an op holds the count of that op.
                let (line, held) = match finding
                    .op
                    .and_then(|id| self.ops.iter().find(|op| op.id == id))
                {
                    Some(op) => (format!("{word} · {}: {}", op.name, op.line()), op.to_act_on),
                    None => (format!("{word} · {}", finding.face), 1),
                };
                return match self.counts.to_act_on.saturating_sub(held) {
                    0 => line,
                    more => format!("{line}, and {more} more"),
                };
            }
        }
        match self
            .ops
            .iter()
            .find(|op| op.verdict != OpVerdict::Off && op.verdict == self.project)
        {
            Some(op) => format!("{word} · {}: {}", op.name, op.line()),
            None => word.to_owned(),
        }
    }

    /// The row of the op `id`.
    #[must_use]
    pub fn op(&self, id: ToolpathId) -> Option<&OpReport> {
        self.ops.iter().find(|op| op.id == id)
    }

    /// The to-act-on findings that the count rule counts, in list order.
    /// Their number is `counts.to_act_on`. A surface that lists the
    /// counted findings (the Readiness rows) reads this iterator.
    pub fn counted_to_act_on(&self) -> impl Iterator<Item = &VerdictFinding> {
        self.findings
            .to_act_on
            .iter()
            .filter(|f| is_counted(f, &self.ops))
    }

    /// The notes that the count rule counts, in list order. Their number
    /// is `counts.notes`.
    pub fn counted_notes(&self) -> impl Iterator<Item = &VerdictFinding> {
        self.findings
            .notes
            .iter()
            .filter(|f| is_counted(f, &self.ops))
    }
}

/// The class of one finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    ToActOn(Danger),
    Note,
}

/// The class of `d`, from its `diag_ids!` row only:
/// - a warn row with state `Current` is to act on;
/// - a warn row in any other state, an `INFO` row and an id with no row
///   are a note;
/// - a `NOT_READY` row is no finding here; `RunState::NotReady` carries it.
fn class_of(d: &Diagnostic) -> Option<Class> {
    match ids::row_kind(d.id.as_str()) {
        Some(RowKind::Finding(Consequence::Warn(danger))) => {
            Some(if d.state == DiagnosticState::Current {
                Class::ToActOn(danger)
            } else {
                Class::Note
            })
        }
        Some(RowKind::Finding(Consequence::Info)) | None => Some(Class::Note),
        Some(RowKind::NotReady) => None,
    }
}

/// The danger of `d` when it is to act on, else `None`. The export door
/// (`Gate::CurrentFindings`) reads the rule of [`class_of`] here, so the
/// program names each finding that the verdict counts.
pub(in crate::session) fn danger_to_act_on(d: &Diagnostic) -> Option<Danger> {
    match class_of(d)? {
        Class::ToActOn(danger) => Some(danger),
        Class::Note => None,
    }
}

/// The setup of a finding with the scope of a setup.
pub(in crate::session) fn setup_of(d: &Diagnostic) -> Option<SetupId> {
    match d.scope {
        Scope::Setup { id } => Some(id),
        Scope::Project | Scope::Toolpath { .. } | Scope::Tool { .. } => None,
    }
}

/// The verdict of one op, from its run state and its findings. Strict:
/// the first row that matches wins.
fn op_verdict(run: &RunState, to_act_on: usize, notes: usize) -> OpVerdict {
    match run {
        RunState::Disabled => OpVerdict::Off,
        RunState::Done if to_act_on > 0 => OpVerdict::ActOn,
        RunState::NotReady { .. } | RunState::Failed { .. } => OpVerdict::Blocked,
        RunState::OutOfDate => OpVerdict::Stale,
        RunState::Ready | RunState::Waiting { .. } => OpVerdict::NotGenerated,
        RunState::Generating => OpVerdict::Working,
        RunState::Done if notes > 0 => OpVerdict::Notes,
        RunState::Done => OpVerdict::Clear,
    }
}

/// The danger index of `danger` in [`Danger::ALL`].
fn danger_index(danger: Danger) -> usize {
    match danger {
        Danger::Machine => 0,
        Danger::Tool => 1,
        Danger::Part => 2,
    }
}

/// The list rank of a danger: Machine first, then Part, then Tool. A cut
/// into the model ruins the part, so it lists above a Tool finding of the
/// same severity (lead ruling on R-A, 2026-12-12). [`FindingSet::split`]
/// reads the severity between the Machine rank and the other two (row 49).
/// Every surface that lists findings reads the report lists.
/// The count slots (`VerdictCounts::by_danger`) keep the [`Danger::ALL`]
/// order.
const fn list_rank(danger: Danger) -> usize {
    match danger {
        Danger::Machine => 0,
        Danger::Part => 1,
        Danger::Tool => 2,
    }
}

/// The first line of `message`: the one-line cause of a diagnostic.
fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or_default().trim().to_owned()
}

/// The findings deduped on `(id, op, setup)`. A to-act-on finding replaces
/// a note of the same key: no surface shows as a note a finding that the
/// export warns on.
#[derive(Default)]
struct FindingSet {
    items: Vec<VerdictFinding>,
}

impl FindingSet {
    fn add(&mut self, finding: VerdictFinding) {
        match self
            .items
            .iter_mut()
            .find(|f| f.id == finding.id && f.op == finding.op && f.setup == finding.setup)
        {
            Some(held) => {
                if held.danger.is_none() && finding.danger.is_some() {
                    *held = finding;
                }
            }
            None => self.items.push(finding),
        }
    }

    fn add_diagnostic(&mut self, d: &Diagnostic, op: Option<ToolpathId>) {
        let Some(class) = class_of(d) else {
            return;
        };
        self.add(VerdictFinding {
            id: d.id.clone(),
            op,
            setup: setup_of(d),
            danger: match class {
                Class::ToActOn(danger) => Some(danger),
                Class::Note => None,
            },
            severity: d.severity,
            face: d.face.clone(),
            detail: first_line(&d.message),
        });
    }

    /// The two lists, each in THE order (row 49): a Machine danger first,
    /// then the worst severity first, then Part before Tool
    /// ([`list_rank`]). So a severe Tool finding lists above a small Part
    /// finding.
    fn split(self) -> VerdictFindings {
        let (mut to_act_on, mut notes): (Vec<_>, Vec<_>) =
            self.items.into_iter().partition(|f| f.danger.is_some());
        let key = |f: &VerdictFinding| {
            (
                f.danger != Some(Danger::Machine),
                std::cmp::Reverse(f.severity),
                f.danger.map_or(Danger::ALL.len(), list_rank),
            )
        };
        to_act_on.sort_by_key(key);
        notes.sort_by_key(key);
        VerdictFindings { to_act_on, notes }
    }
}

/// One op as [`assemble`] reads it.
struct OpInput {
    id: ToolpathId,
    name: String,
    run: RunState,
    /// The name of the op that a waiting op waits on.
    waits_on: Option<String>,
    /// The face of the first refusing diagnostic of a `NotReady` op
    /// (`run_state::refusing_diagnostics`). `None` for every other run.
    blocked_by: Option<String>,
}

/// The severity of an export row that no diagnostic gives: no held finding
/// of the same key, and no finding that the walk made the row from
/// (`ExportWarning::severity`). Such a row states a fact of the program (an
/// op left out, no simulation, a feed over the stated feed) and proves no
/// damage. That is the `Caution` definition: "the operator should
/// consciously approve before running" (`diagnostics::Severity`). The value
/// only orders the list.
const EXPORT_ROW_SEVERITY: Severity = Severity::Caution;

/// The cheap half: join the run states, the findings and the export rows.
/// It reads no session, so the unit tests call it directly.
fn assemble(
    ops: Vec<OpInput>,
    findings: &VerdictFindings,
    export: &[ExportWarning],
) -> VerdictReport {
    let mut set = FindingSet::default();
    for finding in findings.to_act_on.iter().chain(&findings.notes) {
        set.add(finding.clone());
    }
    for warning in export {
        let held_severity = set
            .items
            .iter()
            .find(|f| {
                f.id.as_str() == warning.id
                    && f.op == warning.toolpath_id
                    && f.setup == warning.setup_id
            })
            .map(|f| f.severity);
        set.add(VerdictFinding {
            id: DiagnosticId::from(warning.id),
            op: warning.toolpath_id,
            setup: warning.setup_id,
            danger: Some(warning.danger),
            severity: held_severity
                .or(warning.severity)
                .unwrap_or(EXPORT_ROW_SEVERITY),
            face: warning.face.clone(),
            detail: warning.detail.clone(),
        });
    }
    let mut merged = set.split();

    let mut reports: Vec<OpReport> = ops
        .into_iter()
        .map(|op| {
            let to_act_on = merged
                .to_act_on
                .iter()
                .filter(|f| f.op == Some(op.id))
                .count();
            let notes = merged.notes.iter().filter(|f| f.op == Some(op.id)).count();
            let verdict = op_verdict(&op.run, to_act_on, notes);
            OpReport {
                id: op.id,
                name: op.name,
                verdict,
                run: op.run,
                to_act_on,
                notes,
                // At most one of the two is `Some`: `waits_on` for a
                // waiting op, `blocked_by` for a `NotReady` op. The loop
                // below keeps or clears it by the verdict.
                cause: op.waits_on.or(op.blocked_by),
            }
        })
        .collect();

    // The verdict of the op of a finding orders the lists first. A project
    // finding reads `ActOn` (to act on) or `Notes` (a note).
    let verdict_of = |f: &VerdictFinding, reports: &[OpReport]| match f.op {
        Some(id) => reports
            .iter()
            .find(|op| op.id == id)
            .map_or(OpVerdict::Off, |op| op.verdict),
        None if f.danger.is_some() => OpVerdict::ActOn,
        None => OpVerdict::Notes,
    };
    merged.to_act_on.sort_by_key(|f| verdict_of(f, &reports));
    merged.notes.sort_by_key(|f| verdict_of(f, &reports));

    for report in &mut reports {
        match report.verdict {
            OpVerdict::ActOn => {
                report.cause = merged
                    .to_act_on
                    .iter()
                    .find(|f| f.op == Some(report.id))
                    .map(|f| f.face.clone());
            }
            OpVerdict::Blocked => {
                // F07 (L9): the face of the first refusing diagnostic of
                // the op (`OpInput::blocked_by`, "Tool fact not stated")
                // names the cause. The table face of the first blocking id
                // ("Value not set") is the fallback.
                report.cause = match &report.run {
                    RunState::NotReady { blocking } => report.cause.take().or_else(|| {
                        blocking
                            .first()
                            .map(|id| crate::diagnostics::presentation::face(id.as_str()))
                    }),
                    RunState::Disabled
                    | RunState::Ready
                    | RunState::Generating
                    | RunState::Done
                    | RunState::OutOfDate
                    | RunState::Failed { .. }
                    | RunState::Waiting { .. } => None,
                };
            }
            OpVerdict::NotGenerated => {}
            OpVerdict::Stale
            | OpVerdict::Working
            | OpVerdict::Notes
            | OpVerdict::Clear
            | OpVerdict::Off => report.cause = None,
        }
    }

    // The count rule (F04): `is_counted` is the one predicate.
    let counted = |f: &&VerdictFinding| is_counted(f, &reports);
    let mut counts = VerdictCounts::default();
    for report in &reports {
        let run = &report.run;
        if *run == RunState::Disabled {
            continue;
        }
        counts.ops_enabled += 1;
        match run {
            RunState::Done => counts.ops_current += 1,
            RunState::NotReady { .. } | RunState::Failed { .. } => counts.ops_blocked += 1,
            RunState::OutOfDate => counts.ops_stale += 1,
            RunState::Ready | RunState::Waiting { .. } => counts.ops_not_generated += 1,
            RunState::Disabled | RunState::Generating => {}
        }
    }
    for finding in merged.to_act_on.iter().filter(counted) {
        counts.to_act_on += 1;
        if let Some(danger) = finding.danger
            && let Some(slot) = counts.by_danger.get_mut(danger_index(danger))
        {
            *slot += 1;
        }
    }
    counts.notes = merged.notes.iter().filter(counted).count();

    let project_acts = merged.to_act_on.iter().any(|f| f.op.is_none());
    let project = if project_acts {
        OpVerdict::ActOn
    } else {
        reports
            .iter()
            .filter(|op| op.run != RunState::Disabled)
            .map(|op| op.verdict)
            .min()
            .unwrap_or(OpVerdict::Off)
    };

    VerdictReport {
        project,
        ops: reports,
        findings: merged,
        counts,
    }
}

impl ProjectSession {
    /// **S1C: the costly half of the verdict.** The findings of each
    /// enabled op, with or without a result, and the project findings
    /// that the simulation triage reads. The caller keeps the result in a
    /// cache (the GUI: its triage cache); MCP and the CLI call it directly.
    ///
    /// Each op reads [`Self::diagnose_toolpath_with_held_trace`]: the load
    /// report comes from the session memo ([`Self::tool_load_report_for`]),
    /// so the walk builds the report at most once. The GUI load report
    /// (`SimulationState::cached_load_report`) reads the same memo. An op
    /// whose list cannot be built (a tool id that names no tool) adds no
    /// finding; its run state reads `NotReady`.
    ///
    /// `evidence` gives the project findings (collisions, the holder
    /// check, air cuts); `trace` is the cut trace in its `Arc` that the
    /// load report memo keys on.
    #[must_use]
    pub fn verdict_findings(
        &self,
        evidence: &ProjectEvidence<'_>,
        trace: Option<&Arc<SimulationCutTrace>>,
    ) -> VerdictFindings {
        let mut set = FindingSet::default();
        for (index, tc) in self.toolpath_configs.iter().enumerate() {
            if !tc.enabled {
                continue;
            }
            let Ok(diagnostics) = self.diagnose_toolpath_with_held_trace(index, trace) else {
                continue;
            };
            for d in &diagnostics {
                set.add_diagnostic(d, Some(tc.id));
            }
        }
        for d in self.project_findings(evidence) {
            let op = match d.scope {
                Scope::Toolpath { id } => Some(id),
                Scope::Project | Scope::Setup { .. } | Scope::Tool { .. } => None,
            };
            set.add_diagnostic(&d, op);
        }
        set.split()
    }

    /// The project findings of `evidence`: the second source of
    /// [`Self::verdict_findings`]. The export walk reads the same list. The
    /// thin wood of each setup is the last part (row 34, stage 2).
    pub(in crate::session) fn project_findings(
        &self,
        evidence: &ProjectEvidence<'_>,
    ) -> Vec<Diagnostic> {
        let mut found =
            crate::diagnostics::adapters::from_project_diagnostics::diagnostics_from_project(
                &self.diagnostics_with_evidence(evidence),
            );
        found.extend(self.thin_wood_findings(evidence));
        found
    }

    /// **S1C: the cheap half of the verdict.** Join `findings`
    /// ([`Self::verdict_findings`]) with THE run state of each op
    /// ([`toolpath_run_state`]) and with the export rows `export`.
    ///
    /// `export` is the list that the surface exports: the GUI passes
    /// `io::export::preflight_warnings`; MCP and the CLI pass
    /// [`Self::export_warnings`] over [`Self::export_scope`]. The door
    /// groups the rows by [`ExportWarning::toolpath_id`]. `in_flight` holds
    /// the ops with a compute in flight.
    #[must_use]
    pub fn verdict_report(
        &self,
        findings: &VerdictFindings,
        export: &[ExportWarning],
        in_flight: &HashSet<ToolpathId>,
    ) -> VerdictReport {
        let name_of = |id: ToolpathId| {
            self.toolpath_configs
                .iter()
                .find(|tc| tc.id == id)
                .map(|tc| tc.name.clone())
        };
        let ops = self
            .toolpath_configs
            .iter()
            .enumerate()
            .filter_map(|(index, tc)| {
                let run = toolpath_run_state(self, tc.id, in_flight.contains(&tc.id))?;
                let waits_on = match &run {
                    RunState::Waiting { on } => on.first().and_then(|id| name_of(*id)),
                    RunState::Disabled
                    | RunState::NotReady { .. }
                    | RunState::Ready
                    | RunState::Generating
                    | RunState::Done
                    | RunState::OutOfDate
                    | RunState::Failed { .. } => None,
                };
                // L9: the refusing list is read again only for a `NotReady`
                // op, so a repaint of a ready project builds no second gate
                // list.
                let blocked_by = match &run {
                    RunState::NotReady { .. } => {
                        super::run_state::refusing_diagnostics(self, index)
                            .ok()
                            .and_then(|list| list.into_iter().next())
                            .map(|d| d.face)
                    }
                    RunState::Disabled
                    | RunState::Waiting { .. }
                    | RunState::Ready
                    | RunState::Generating
                    | RunState::Done
                    | RunState::OutOfDate
                    | RunState::Failed { .. } => None,
                };
                Some(OpInput {
                    id: tc.id,
                    name: tc.name.clone(),
                    run,
                    waits_on,
                    blocked_by,
                })
            })
            .collect();
        assemble(ops, findings, export)
    }

    /// **S1C S4: the verdict of a batch surface (the CLI).** The two
    /// halves of the verdict over the session's own simulation:
    /// 1. the findings read the evidence of
    ///    [`Self::diagnostics`]: the stored simulation and the stored holder
    ///    checks ([`Self::run_holder_checks`]);
    /// 2. the export rows are [`Self::export_warnings`] over
    ///    [`Self::batch_export_scope`], the rows that
    ///    [`Self::export_gcode_checked`] writes.
    ///
    /// A batch surface has no compute in flight.
    #[must_use]
    pub fn batch_verdict_report(&self) -> VerdictReport {
        let evidence = self.session_evidence();
        let trace = self
            .simulation
            .as_ref()
            .and_then(|sim| sim.cut_trace.as_ref());
        let findings = self.verdict_findings(&evidence, trace);
        let scope = self.batch_export_scope();
        let export = self.export_warnings(
            &scope.emitted,
            &scope.left_out,
            &self.tool_load_report_for(trace),
            trace,
        );
        self.verdict_report(&findings, &export, &HashSet::new())
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test: a failed lookup ends the test"
)]
mod tests {
    use super::*;
    use crate::diagnostics::{Category, Confidence, Source};

    fn tp(raw: usize) -> ToolpathId {
        ToolpathId::from_raw(raw)
    }

    fn op(raw: usize, run: RunState) -> OpInput {
        OpInput {
            id: tp(raw),
            name: format!("Op {raw}"),
            run,
            waits_on: None,
            blocked_by: None,
        }
    }

    fn finding(id: &str, op: Option<usize>, danger: Option<Danger>) -> VerdictFinding {
        VerdictFinding {
            id: DiagnosticId::from(id),
            op: op.map(tp),
            setup: None,
            danger,
            severity: Severity::Caution,
            face: crate::diagnostics::presentation::face(id),
            detail: String::new(),
        }
    }

    fn diagnostic(id: &str, state: DiagnosticState) -> Diagnostic {
        Diagnostic {
            id: DiagnosticId::from(id),
            scope: Scope::Project,
            category: Category::Safety,
            severity: Severity::Severe,
            confidence: Confidence::Static,
            state,
            source: Source::StaticValidation,
            message: "first line\nsecond line".to_owned(),
            face: crate::diagnostics::presentation::face(id),
            anchor: crate::diagnostics::presentation::anchor(id),
            evidence: None,
            fix: None,
            supersedes: vec![],
            suppressed_diagnostics: vec![],
            group: None,
        }
    }

    #[test]
    fn the_verdict_order_is_strict_worst_first() {
        let order = [
            OpVerdict::ActOn,
            OpVerdict::Blocked,
            OpVerdict::Stale,
            OpVerdict::NotGenerated,
            OpVerdict::Working,
            OpVerdict::Notes,
            OpVerdict::Clear,
            OpVerdict::Off,
        ];
        for pair in order.windows(2) {
            assert!(
                pair[0] < pair[1],
                "{:?} must rank worse than {:?}",
                pair[0],
                pair[1]
            );
        }
        // Ruling R-C: a measured risk ranks worse than a blocked op.
        assert!(OpVerdict::ActOn < OpVerdict::Blocked);
    }

    #[test]
    fn each_op_verdict_row_holds() {
        let failed = RunState::Failed {
            reason: "x".to_owned(),
        };
        let not_ready = RunState::NotReady { blocking: vec![] };
        let waiting = RunState::Waiting { on: vec![] };
        // Disabled: any findings.
        assert_eq!(op_verdict(&RunState::Disabled, 3, 3), OpVerdict::Off);
        // Done with a to-act-on finding.
        assert_eq!(op_verdict(&RunState::Done, 1, 0), OpVerdict::ActOn);
        assert_eq!(op_verdict(&RunState::Done, 1, 4), OpVerdict::ActOn);
        // NotReady and Failed, with or without findings.
        assert_eq!(op_verdict(&not_ready, 0, 0), OpVerdict::Blocked);
        assert_eq!(op_verdict(&not_ready, 2, 2), OpVerdict::Blocked);
        assert_eq!(op_verdict(&failed, 1, 0), OpVerdict::Blocked);
        // OutOfDate.
        assert_eq!(op_verdict(&RunState::OutOfDate, 1, 1), OpVerdict::Stale);
        // Ready and Waiting.
        assert_eq!(op_verdict(&RunState::Ready, 1, 0), OpVerdict::NotGenerated);
        assert_eq!(op_verdict(&waiting, 0, 1), OpVerdict::NotGenerated);
        // Generating.
        assert_eq!(op_verdict(&RunState::Generating, 1, 1), OpVerdict::Working);
        // Done with notes only, and with nothing.
        assert_eq!(op_verdict(&RunState::Done, 0, 2), OpVerdict::Notes);
        assert_eq!(op_verdict(&RunState::Done, 0, 0), OpVerdict::Clear);
    }

    #[test]
    fn the_class_reads_the_row_column_only() {
        // A warn row with current evidence is to act on, with its danger.
        let current = diagnostic(ids::SAFETY_CUTS_INTO_MODEL, DiagnosticState::Current);
        assert_eq!(class_of(&current), Some(Class::ToActOn(Danger::Part)));
        let rapid = diagnostic(ids::PROJECT_RAPID_COLLISION, DiagnosticState::Current);
        assert_eq!(class_of(&rapid), Some(Class::ToActOn(Danger::Machine)));
        // A warn row in any other state is a note.
        for state in [
            DiagnosticState::NeedsSimulation,
            DiagnosticState::StaleEvidence,
            DiagnosticState::NotApplicable,
        ] {
            let d = diagnostic(ids::SAFETY_CUTS_INTO_MODEL, state);
            assert_eq!(class_of(&d), Some(Class::Note), "{state:?}");
        }
        // An INFO row is a note, whatever its severity.
        let info = diagnostic(ids::LOAD_CHIPLOAD_WITHIN, DiagnosticState::Current);
        assert_eq!(info.severity, Severity::Severe);
        assert_eq!(class_of(&info), Some(Class::Note));
        // A NOT_READY row is no finding here.
        let not_ready = diagnostic(ids::PRECOND_NO_TOOL, DiagnosticState::Current);
        assert_eq!(class_of(&not_ready), None);
        // An id with no row is a note.
        let unknown = diagnostic("no.such.row", DiagnosticState::Current);
        assert_eq!(class_of(&unknown), Some(Class::Note));
    }

    #[test]
    fn only_done_ops_and_the_project_count() {
        let findings = VerdictFindings {
            to_act_on: vec![
                finding(ids::SAFETY_CUTS_INTO_MODEL, Some(1), Some(Danger::Part)),
                finding(ids::SAFETY_CUTS_INTO_MODEL, Some(2), Some(Danger::Part)),
                finding(ids::PROJECT_RAPID_COLLISION, None, Some(Danger::Machine)),
            ],
            notes: vec![
                finding(ids::LOAD_CHIPLOAD_WITHIN, Some(1), None),
                finding(ids::LOAD_CHIPLOAD_WITHIN, Some(3), None),
            ],
        };
        // The export names the op left out (op 2) and a load row of op 3.
        let export = vec![
            ExportWarning::new(ids::EXPORT_OP_LEFT_OUT, "Op 2", "no result".to_owned())
                .unwrap()
                .of_toolpath(Some(tp(2))),
        ];
        let report = assemble(
            vec![
                op(1, RunState::Done),
                op(2, RunState::OutOfDate),
                op(3, RunState::Ready),
                op(4, RunState::Disabled),
            ],
            &findings,
            &export,
        );
        // Op 1 (Done): one to act on and one note count. The project
        // finding counts. Op 2 (stale) and op 3 (not generated) do not.
        assert_eq!(report.counts.to_act_on, 2);
        assert_eq!(report.counts.notes, 1);
        assert_eq!(report.counts.by_danger, [1, 0, 1]);
        // Op 2 still shows its two findings under its own line.
        let op2 = report.op(tp(2)).unwrap();
        assert_eq!(op2.verdict, OpVerdict::Stale);
        assert_eq!(op2.to_act_on, 2);
        assert_eq!(report.counts.ops_enabled, 3);
        assert_eq!(report.counts.ops_current, 1);
        assert_eq!(report.counts.ops_stale, 1);
        assert_eq!(report.counts.ops_not_generated, 1);
        assert_eq!(report.counts.ops_blocked, 0);
        assert_eq!(report.op(tp(4)).unwrap().verdict, OpVerdict::Off);
        assert_eq!(report.project, OpVerdict::ActOn);
        // Danger order: the Machine finding comes first.
        assert_eq!(
            report.findings.to_act_on[0].id.as_str(),
            ids::PROJECT_RAPID_COLLISION
        );
    }

    #[test]
    fn a_cut_into_the_model_lists_above_a_tool_finding() {
        let findings = VerdictFindings {
            to_act_on: vec![
                finding(ids::EXPORT_FEED_ABOVE_STATED, Some(1), Some(Danger::Tool)),
                finding(ids::SAFETY_CUTS_INTO_MODEL, Some(1), Some(Danger::Part)),
            ],
            notes: vec![],
        };
        let report = assemble(vec![op(1, RunState::Done)], &findings, &[]);
        let order: Vec<&str> = report
            .findings
            .to_act_on
            .iter()
            .map(|f| f.id.as_str())
            .collect();
        assert_eq!(
            order,
            [ids::SAFETY_CUTS_INTO_MODEL, ids::EXPORT_FEED_ABOVE_STATED]
        );
        // The op line names the first finding.
        assert_eq!(
            report.op(tp(1)).unwrap().cause.as_deref(),
            Some(crate::diagnostics::presentation::face(ids::SAFETY_CUTS_INTO_MODEL).as_str())
        );
        // The count slots keep the `Danger::ALL` order.
        assert_eq!(report.counts.by_danger, [0, 1, 1]);
        // Machine stays first.
        assert!(list_rank(Danger::Machine) < list_rank(Danger::Part));
    }

    /// Row 49: Machine first, then the severity, then Part before Tool.
    #[test]
    fn a_severe_finding_lists_above_a_small_one_row49() {
        let rated = |id: &str, danger: Danger, severity: Severity| VerdictFinding {
            severity,
            ..finding(id, Some(1), Some(danger))
        };
        let findings = VerdictFindings {
            to_act_on: vec![
                rated(
                    ids::PROJECT_THIN_WOOD_STAYS,
                    Danger::Part,
                    Severity::Caution,
                ),
                rated(ids::LOAD_CHIPLOAD_HIGH, Danger::Tool, Severity::Caution),
                rated(ids::LOAD_POWER_EXCEEDS, Danger::Tool, Severity::Severe),
                rated(
                    ids::PROJECT_RAPID_COLLISION,
                    Danger::Machine,
                    Severity::Caution,
                ),
            ],
            notes: vec![],
        };
        // An export row that the walk made from a finding keeps the severity
        // of that finding. A row with no finding reads `Caution`, so a Part
        // finding of that severity stands above it.
        let row = |id| {
            ExportWarning::new(id, "Op 1", String::new())
                .unwrap()
                .of_toolpath(Some(tp(1)))
        };
        let export = vec![
            row(ids::PROJECT_LINK_CUTS_STOCK).of_severity(Severity::Hint),
            row(ids::EXPORT_FEED_ABOVE_STATED),
        ];
        let report = assemble(vec![op(1, RunState::Done)], &findings, &export);
        let order: Vec<&str> = report
            .findings
            .to_act_on
            .iter()
            .map(|f| f.id.as_str())
            .collect();
        assert_eq!(
            order,
            [
                ids::PROJECT_RAPID_COLLISION,
                ids::LOAD_POWER_EXCEEDS,
                ids::PROJECT_THIN_WOOD_STAYS,
                ids::LOAD_CHIPLOAD_HIGH,
                ids::EXPORT_FEED_ABOVE_STATED,
                ids::PROJECT_LINK_CUTS_STOCK,
            ]
        );
    }

    /// Row 49: the headline says how many counted findings it does not
    /// count. The op line holds the count of its op, so no finding counts
    /// two times. A finding of an op with no current result does not count.
    #[test]
    fn the_headline_says_that_more_findings_exist_row49() {
        let cut = ids::SAFETY_CUTS_INTO_MODEL;
        let face = |id: &str| crate::diagnostics::presentation::face(id);
        let part = |raw: usize| finding(cut, Some(raw), Some(Danger::Part));
        let rapid = finding(ids::PROJECT_RAPID_COLLISION, None, Some(Danger::Machine));
        let headline = |to_act_on: Vec<VerdictFinding>| {
            let ops = vec![
                op(1, RunState::Done),
                op(2, RunState::Done),
                op(3, RunState::OutOfDate),
            ];
            let findings = VerdictFindings {
                to_act_on,
                notes: vec![],
            };
            assemble(ops, &findings, &[]).headline()
        };
        let one = format!("To act on · Op 1: 1 to act on: {}", face(cut));
        assert_eq!(headline(vec![part(1)]), one);
        assert_eq!(headline(vec![part(1), part(3)]), one);
        assert_eq!(
            headline(vec![part(1), part(2)]),
            format!("{one}, and 1 more")
        );
        let feed = finding(ids::EXPORT_FEED_ABOVE_STATED, Some(1), Some(Danger::Tool));
        assert_eq!(
            headline(vec![part(1), feed, part(2)]),
            format!("To act on · Op 1: 2 to act on: {}, and 1 more", face(cut))
        );
        let project = format!("To act on · {}", face(ids::PROJECT_RAPID_COLLISION));
        assert_eq!(headline(vec![rapid.clone()]), project);
        assert_eq!(
            headline(vec![part(1), rapid, part(2)]),
            format!("{project}, and 2 more")
        );
    }

    #[test]
    fn an_export_row_dedups_and_lifts_a_note() {
        let findings = VerdictFindings {
            to_act_on: vec![finding(
                ids::SAFETY_CUTS_INTO_MODEL,
                Some(1),
                Some(Danger::Part),
            )],
            notes: vec![finding(ids::EXPORT_STATED_CUT_OVER_LIMIT, Some(1), None)],
        };
        let export = vec![
            ExportWarning::new(ids::SAFETY_CUTS_INTO_MODEL, "Op 1", String::new())
                .unwrap()
                .of_toolpath(Some(tp(1))),
            ExportWarning::new(ids::EXPORT_STATED_CUT_OVER_LIMIT, "Op 1", String::new())
                .unwrap()
                .of_toolpath(Some(tp(1))),
        ];
        let report = assemble(vec![op(1, RunState::Done)], &findings, &export);
        assert_eq!(report.findings.to_act_on.len(), 2, "one per (id, op)");
        assert!(
            report.findings.notes.is_empty(),
            "the export row lifts the note"
        );
        // The held diagnostic severity stays.
        assert_eq!(report.findings.to_act_on[0].severity, Severity::Caution);
        // A row with no toolpath id is a project finding.
        let unowned =
            vec![ExportWarning::new(ids::EXPORT_OP_LEFT_OUT, "?", String::new()).unwrap()];
        let report = assemble(
            vec![op(1, RunState::Done)],
            &VerdictFindings::default(),
            &unowned,
        );
        assert_eq!(report.findings.to_act_on[0].op, None);
        assert_eq!(report.project, OpVerdict::ActOn);
        assert_eq!(report.counts.to_act_on, 1);
    }

    #[test]
    fn the_project_is_the_worst_enabled_op() {
        let report = assemble(
            vec![
                op(1, RunState::Done),
                op(2, RunState::NotReady { blocking: vec![] }),
                op(3, RunState::Disabled),
            ],
            &VerdictFindings::default(),
            &[],
        );
        assert_eq!(report.project, OpVerdict::Blocked);
        let none = assemble(
            vec![op(1, RunState::Disabled)],
            &VerdictFindings::default(),
            &[],
        );
        assert_eq!(none.project, OpVerdict::Off);
        assert_eq!(none.headline(), "Off");
        let empty = assemble(Vec::new(), &VerdictFindings::default(), &[]);
        assert_eq!(empty.project, OpVerdict::Off);
    }

    #[test]
    fn each_word_and_tone() {
        let rows = [
            (OpVerdict::ActOn, "To act on", VerdictTone::Danger),
            (OpVerdict::Blocked, "Blocked", VerdictTone::Caution),
            (OpVerdict::Stale, "Out of date", VerdictTone::Caution),
            (
                OpVerdict::NotGenerated,
                "Not generated",
                VerdictTone::Caution,
            ),
            (OpVerdict::Working, "Generating", VerdictTone::Neutral),
            (OpVerdict::Notes, "Done", VerdictTone::Good),
            (OpVerdict::Clear, "Done", VerdictTone::Good),
            (OpVerdict::Off, "Off", VerdictTone::Neutral),
        ];
        for (verdict, word, tone) in rows {
            assert_eq!(verdict.word(), word);
            assert_eq!(verdict.tone(), tone);
        }
    }

    #[test]
    fn each_op_line() {
        let cut = ids::SAFETY_CUTS_INTO_MODEL;
        let findings = VerdictFindings {
            to_act_on: vec![finding(cut, Some(1), Some(Danger::Part))],
            notes: vec![
                finding(ids::LOAD_CHIPLOAD_WITHIN, Some(6), None),
                finding(ids::LOAD_POWER_WITHIN, Some(6), None),
            ],
        };
        let mut waiting = op(5, RunState::Waiting { on: vec![tp(1)] });
        waiting.waits_on = Some("Op 1".to_owned());
        let report = assemble(
            vec![
                op(1, RunState::Done),
                op(
                    2,
                    RunState::NotReady {
                        blocking: vec![DiagnosticId::from(ids::PRECOND_NO_TOOL)],
                    },
                ),
                op(
                    3,
                    RunState::Failed {
                        reason: "the planner stopped".to_owned(),
                    },
                ),
                op(4, RunState::OutOfDate),
                waiting,
                op(6, RunState::Done),
                op(7, RunState::Done),
                op(8, RunState::Generating),
                op(9, RunState::Disabled),
                op(10, RunState::Ready),
            ],
            &findings,
            &[],
        );
        let line = |raw: usize| report.op(tp(raw)).unwrap().line();
        assert_eq!(
            line(1),
            format!(
                "1 to act on: {}",
                crate::diagnostics::presentation::face(cut)
            )
        );
        assert_eq!(
            line(2),
            format!(
                "Blocked: {}",
                crate::diagnostics::presentation::face(ids::PRECOND_NO_TOOL)
            )
        );
        assert_eq!(line(3), "Failed: the planner stopped");
        assert_eq!(line(4), "Out of date: regenerate");
        assert_eq!(line(5), "Waits on Op 1");
        assert_eq!(line(6), "Done · 2 notes");
        assert_eq!(line(7), "Done · nothing to act on");
        assert_eq!(line(8), "Generating");
        assert_eq!(line(9), "Off");
        assert_eq!(line(10), "Not generated");
        assert_eq!(report.op(tp(1)).unwrap().word(), "To act on");

        // The count lines.
        assert_eq!(report.counts.ops_line(), "Ops 3/9 current");
        assert_eq!(report.counts.act_line(), "1 to act on · 2 notes");
        // One note reads in the singular.
        let one = VerdictCounts {
            to_act_on: 0,
            notes: 1,
            ..VerdictCounts::default()
        };
        assert_eq!(one.act_line(), "0 to act on · 1 note");
        let one_note = assemble(
            vec![op(1, RunState::Done)],
            &VerdictFindings {
                to_act_on: vec![],
                notes: vec![finding(ids::LOAD_CHIPLOAD_WITHIN, Some(1), None)],
            },
            &[],
        );
        assert_eq!(one_note.op(tp(1)).unwrap().line(), "Done · 1 note");
        assert_eq!(one_note.counted_notes().count(), one_note.counts.notes);
        assert_eq!(
            report.counted_to_act_on().count(),
            report.counts.to_act_on,
            "the iterator and the count read one rule"
        );
        // The headline: the project word, then the worst op line.
        assert_eq!(
            report.headline(),
            format!(
                "To act on · Op 1: 1 to act on: {}",
                crate::diagnostics::presentation::face(cut)
            )
        );
    }

    /// F07 (L9): a Blocked line names the face of the first refusing
    /// diagnostic of the op (`blocked_by`, "Tool fact not stated"), not
    /// the table face of its id ("Value not set"). An op with no
    /// `blocked_by` keeps the table face.
    #[test]
    fn a_blocked_line_names_the_finding_face() {
        let not_set = ids::PRECOND_NOT_SET;
        let blocked = |raw: usize, face: Option<&str>| {
            let mut input = op(
                raw,
                RunState::NotReady {
                    blocking: vec![DiagnosticId::from(not_set)],
                },
            );
            input.blocked_by = face.map(str::to_owned);
            input
        };
        let report = assemble(
            vec![blocked(1, Some("Tool fact not stated")), blocked(2, None)],
            &VerdictFindings::default(),
            &[],
        );
        let line = |raw: usize| report.op(tp(raw)).unwrap().line();
        assert_eq!(line(1), "Blocked: Tool fact not stated");
        assert_ne!(
            crate::diagnostics::presentation::face(not_set),
            "Tool fact not stated",
            "non-vacuity: the table face is another text"
        );
        assert_eq!(
            line(2),
            format!(
                "Blocked: {}",
                crate::diagnostics::presentation::face(not_set)
            ),
            "op 2 has no blocked_by: the table face stays"
        );
    }

    /// L10: the status text is the line for a verdict whose line holds a
    /// reason, and the verdict word for every other verdict.
    #[test]
    fn the_status_text_is_the_line_only_with_a_reason() {
        let cut = ids::SAFETY_CUTS_INTO_MODEL;
        let findings = VerdictFindings {
            to_act_on: vec![finding(cut, Some(1), Some(Danger::Part))],
            notes: vec![finding(ids::LOAD_CHIPLOAD_WITHIN, Some(6), None)],
        };
        let mut waiting = op(5, RunState::Waiting { on: vec![tp(1)] });
        waiting.waits_on = Some("Op 1".to_owned());
        let mut not_ready = op(
            2,
            RunState::NotReady {
                blocking: vec![DiagnosticId::from(ids::PRECOND_NOT_SET)],
            },
        );
        not_ready.blocked_by = Some("Tool fact not stated".to_owned());
        let report = assemble(
            vec![
                op(1, RunState::Done),
                not_ready,
                op(
                    3,
                    RunState::Failed {
                        reason: "the planner stopped".to_owned(),
                    },
                ),
                op(4, RunState::OutOfDate),
                waiting,
                op(6, RunState::Done),
                op(7, RunState::Done),
                op(8, RunState::Generating),
                op(9, RunState::Disabled),
                op(10, RunState::Ready),
            ],
            &findings,
            &[],
        );
        let text = |raw: usize| report.op(tp(raw)).unwrap().status_text();
        let line = |raw: usize| report.op(tp(raw)).unwrap().line();
        // The line: a reason.
        for raw in [1, 2, 5] {
            assert_eq!(text(raw), line(raw), "op {raw}");
        }
        assert_eq!(text(2), "Blocked: Tool fact not stated");
        assert_eq!(text(5), "Waits on Op 1");
        // L13: a failed run paints the word; the refusal row owns the
        // refusal. The line still names it.
        assert_eq!(text(3), "Blocked");
        assert!(line(3).contains("the planner stopped"), "{}", line(3));
        // The word: no reason in the line.
        assert_eq!(text(4), "Out of date");
        assert_eq!(text(6), "Done");
        assert_eq!(text(7), "Done");
        assert_eq!(text(8), "Generating");
        assert_eq!(text(9), "Off");
        assert_eq!(text(10), "Not generated");
    }

    #[test]
    fn the_headline_names_a_project_finding_and_a_worst_op() {
        let findings = VerdictFindings {
            to_act_on: vec![finding(
                ids::PROJECT_RAPID_COLLISION,
                None,
                Some(Danger::Machine),
            )],
            notes: vec![],
        };
        let report = assemble(vec![op(1, RunState::Done)], &findings, &[]);
        assert_eq!(
            report.headline(),
            format!(
                "To act on · {}",
                crate::diagnostics::presentation::face(ids::PROJECT_RAPID_COLLISION)
            )
        );
        let stale = assemble(
            vec![op(1, RunState::Done), op(2, RunState::OutOfDate)],
            &VerdictFindings::default(),
            &[],
        );
        assert_eq!(
            stale.headline(),
            "Out of date · Op 2: Out of date: regenerate"
        );
    }

    #[test]
    fn a_diagnostic_detail_is_its_first_line() {
        let mut set = FindingSet::default();
        set.add_diagnostic(
            &diagnostic(ids::SAFETY_CUTS_INTO_MODEL, DiagnosticState::Current),
            Some(tp(1)),
        );
        set.add_diagnostic(
            &diagnostic(ids::SAFETY_CUTS_INTO_MODEL, DiagnosticState::Current),
            Some(tp(1)),
        );
        let split = set.split();
        assert_eq!(split.to_act_on.len(), 1, "one per (id, op)");
        assert_eq!(split.to_act_on[0].detail, "first line");
    }
}
