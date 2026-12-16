//! Shared readiness-check computation (W3.8).
//!
//! The export pre-flight modal (`preflight.rs`) and the Readiness workspace
//! panel (`readiness_panel.rs`) both answer "is this safe to cut?" from the
//! same scattered producers — computed-op count, simulation freshness, rapid +
//! holder collisions, tool-load verdicts. Before W3.8 the pass/warn/fail
//! thresholds lived only inside the pre-flight modal; the dashboard would have
//! had to re-derive them, the exact duplication the IA audit fought. This
//! module is the single home for those thresholds, so the two surfaces can
//! never disagree on whether a check passes. It owns no rendering — each
//! surface renders the shared verdict its own way.
//!
//! G-TIMEEST (2026-08-22) put cycle time under the same roof for the same
//! reason. Four surfaces each carried their own `cutting_distance / feed`, and
//! on a real job they agreed with each other at 25 min while the machine took
//! ~3 h. [`toolpath_cycle_time`] is the single decision; a surface that wants
//! a different *population* sums it differently, it does not compute time
//! differently. [`CycleTimeBasis`] travels with the number so no surface can
//! print it under a name it hasn't earned.
//!
//! WP9 moved the decision itself, and the [`CycleTime`] / [`CycleTimeBasis`]
//! types it travels on, into `rs_cam_core::session` — the day-to-day cycle
//! time is one number every surface reads the same way, GUI or MCP. This
//! module re-exports both names so the many `readiness::CycleTime` and
//! `readiness::CycleTimeBasis` paths across viz keep resolving, and it adds
//! [`toolpath_cycle_time`] back as a thin wrapper over
//! [`rs_cam_core::session::ProjectSession::query`]. [`CycleTimeBasisExt`]
//! carries the two pieces that cannot move — `remedy()` names a GUI
//! affordance, and `status()` returns [`CheckStatus`], a viz-only type — as
//! an extension trait, because Rust forbids an inherent `impl` on a type
//! from another crate.

use std::sync::Arc;

use crate::state::AppState;
use crate::state::runtime::GuiState;
use crate::state::simulation::HolderCheckScope;
use rs_cam_core::ToolpathId;
use rs_cam_core::gcode::ExportWarning;
use rs_cam_core::session::{ProjectSession, Query, QueryAnswer, ToolpathCycleTimeArgs};
use rs_cam_core::stock::simulation_cut::SimulationCutTrace;
use rs_cam_core::tool_load::ToolLoadReport;

pub use rs_cam_core::session::{CycleTime, CycleTimeBasis, CycleTimeEvidence, MissingInput};

/// Pass/warn/fail tier shared by every readiness check and both surfaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckStatus {
    Pass,
    Warning,
    Fail,
}

impl CheckStatus {
    /// Combine two statuses, keeping the more severe (Fail > Warning > Pass).
    /// Used to fold per-check tiers into a single headline verdict.
    pub fn worse(self, other: Self) -> Self {
        match (self, other) {
            (CheckStatus::Fail, _) | (_, CheckStatus::Fail) => CheckStatus::Fail,
            (CheckStatus::Warning, _) | (_, CheckStatus::Warning) => CheckStatus::Warning,
            _ => CheckStatus::Pass,
        }
    }
}

/// One finding row of the Readiness page (S1C).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessRow {
    /// The name of the op that the finding is about; `None` for a project
    /// finding.
    pub op_name: Option<String>,
    /// The finding, as the core report gives it.
    pub finding: rs_cam_core::session::VerdictFinding,
}

impl ReadinessRow {
    /// The row text: the op name (if any), then the finding face.
    #[must_use]
    pub fn text(&self) -> String {
        match &self.op_name {
            Some(name) => format!("{name}: {}", self.finding.face),
            None => self.finding.face.clone(),
        }
    }
}

/// The verdict part of the Readiness page (S1C), all from the one
/// `ProjectSession::verdict_report`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessPage {
    /// `VerdictReport::headline`.
    pub headline: String,
    /// The tone of the project verdict.
    pub tone: rs_cam_core::session::VerdictTone,
    /// `VerdictCounts::ops_line`, for the "Ops" row.
    pub ops_line: String,
    /// `VerdictCounts::ops_stale`: the ops edited since their run.
    pub ops_stale: usize,
    /// One row per counted to-act-on finding, in the report order (core
    /// `list_rank`: Machine, then Part, then Tool). A cut into the model
    /// lists above a Tool finding.
    pub to_act_on: Vec<ReadinessRow>,
    /// One line per check that has not run on the current job
    /// ([`not_checked`]).
    pub not_checked: Vec<&'static str>,
    /// One row per counted note, for the folded "Notes" drawer.
    pub notes: Vec<ReadinessRow>,
    /// True when every enabled op has a current result (no op is blocked,
    /// out of date, not generated or generating).
    pub ops_ready: bool,
}

/// The verdict part of the Readiness page. `readiness_panel::draw` calls
/// it, and so does the S1C sentry.
#[must_use]
pub fn rows(state: &AppState) -> ReadinessPage {
    use rs_cam_core::session::OpVerdict;
    let report =
        crate::state::freshness::verdict_report(state.session(), &state.gui, &state.simulation);
    let row = |finding: &rs_cam_core::session::VerdictFinding| ReadinessRow {
        op_name: finding
            .op
            .and_then(|id| report.op(id))
            .map(|op| op.name.clone()),
        finding: finding.clone(),
    };
    let ops_ready = report.ops.iter().all(|op| match op.verdict {
        OpVerdict::ActOn | OpVerdict::Notes | OpVerdict::Clear | OpVerdict::Off => true,
        OpVerdict::Blocked | OpVerdict::Stale | OpVerdict::NotGenerated | OpVerdict::Working => {
            false
        }
    });
    ReadinessPage {
        headline: report.headline(),
        tone: report.project.tone(),
        ops_line: report.counts.ops_line(),
        ops_stale: report.counts.ops_stale,
        to_act_on: report.counted_to_act_on().map(row).collect(),
        notes: report.counted_notes().map(row).collect(),
        ops_ready,
        not_checked: not_checked(state),
    }
}

/// The Readiness line of the rapid check that has not run.
pub const RAPID_NOT_CHECKED: &str = "Rapid collisions: not checked";

/// One line per check that has not run on the current job (S1C follow-up).
///
/// The rapid check runs inside the simulation, so the owner of "did it run"
/// is `SimFreshness`. The core holds a run for the current inputs in
/// `Current`, `Ungenerated` (an op with no result has no rapid to check)
/// and `Released` (the view released the run, the core keeps it). The
/// holder clearance has no single owner of "did it run", so it has no
/// line here.
#[must_use]
pub fn not_checked(state: &AppState) -> Vec<&'static str> {
    use crate::state::freshness::SimFreshness;
    let rapid_checked = match state.simulation_freshness() {
        SimFreshness::Current | SimFreshness::Ungenerated(_) | SimFreshness::Released { .. } => {
            true
        }
        SimFreshness::NoRun | SimFreshness::Running | SimFreshness::EditedSince(_) => false,
    };
    let mut lines = Vec::new();
    if !rapid_checked {
        lines.push(RAPID_NOT_CHECKED);
    }
    lines
}

/// `(stale, pending)` over every toolpath, from the one freshness model.
///
/// Shared by the two workspace chips and the Readiness operations row so the
/// three cannot disagree about how many operations are outstanding (F2.2).
///
/// `Error` is in neither bucket: it will not resolve by waiting, and A/M11's
/// rule that a sequencing block is never counted as a failure has its mirror
/// here — a failure is never counted as a block. `Disabled` is excluded
/// because a switched-off operation is not work outstanding.
pub fn freshness_counts(state: &AppState) -> (usize, usize) {
    use crate::state::freshness::FreshnessState;

    let mut stale = 0usize;
    let mut pending = 0usize;
    for index in 0..state.session().toolpath_configs().len() {
        match crate::state::freshness::freshness_at(state.session(), &state.gui, index) {
            Some(FreshnessState::EditedSince) => stale += 1,
            Some(
                FreshnessState::NoResult
                | FreshnessState::Regenerating
                | FreshnessState::WaitingOnUpstream(_),
            ) => pending += 1,
            _ => {}
        }
    }
    (stale, pending)
}

/// Operations check — `(status, current, enabled)`. Warning while any enabled
/// operation is not [`crate::state::freshness::FreshnessState::Current`].
pub fn operations_check(state: &AppState) -> (CheckStatus, usize, usize) {
    let enabled = state
        .session()
        .toolpath_configs()
        .iter()
        .filter(|tc| tc.enabled)
        .count();
    // F1.17, folded into F2.2 as PLAN §11 directs. This counted the GUI
    // store (`gui.toolpath_rt[..].result`), which an operation KEEPS after
    // an edit so the viewport can go on drawing it. The core result — the
    // thing an export actually emits — was already gone. So Readiness could
    // read a confident "2/2 computed" beside an export row that refuses,
    // which is the readiness dashboard contradicting the gate it exists to
    // predict. `is_current()` is true for exactly one state, and it is the
    // state the core cache defines.
    let computed = (0..state.session().toolpath_configs().len())
        .filter(|index| {
            state
                .session()
                .toolpath_config_at(*index)
                .is_some_and(|tc| tc.enabled)
                && crate::state::freshness::freshness_at(state.session(), &state.gui, *index)
                    .is_some_and(|f| f.is_current())
        })
        .count();
    let status = if computed < enabled {
        CheckStatus::Warning
    } else {
        CheckStatus::Pass
    };
    (status, computed, enabled)
}

/// True when the controller's simulation builder would return `Some` —
/// i.e. a full-run request would actually simulate something.
///
/// `AppController::build_simulation_groups` is the executable truth, but it
/// needs `&mut self` so the panels cannot call it. This predicate mirrors its
/// admission rules: a group is emitted when it has at least one ENABLED
/// toolpath with a generated result AND a resolvable `tool_id`, OR when the
/// first enabled-but-ungenerated config is a pending `FromRemainingStock`
/// op (the phantom prior stock, F.4). Two predicates drift, and the drift
/// is a button that starts nothing; the controller test
/// `the_primary_and_the_builder_agree_about_a_runnable_project` holds the two
/// together.
pub fn simulation_request_is_buildable(session: &ProjectSession) -> bool {
    for setup in session.list_setups() {
        let mut phantom_scan = rs_cam_core::compute::simulate::PhantomPriorStockScan::default();
        let mut admissible = 0_usize;
        for &tp_idx in setup.toolpath_indices() {
            let Some(tc) = session.toolpath_configs().get(tp_idx) else {
                continue;
            };
            // G-RESTSTALE (M-C) / G-STALECARDS: the builder carves CORE
            // results only; the GUI copy is display-only.
            let generated = session.result_at(tp_idx).is_some();
            phantom_scan.visit(admissible, tc.enabled, generated, tc.id, tc.stock_source);
            if !tc.enabled || !generated {
                continue;
            }
            // The builder drops a config whose `tool_id` names no tool, so
            // the predicate must not admit it either.
            if session.tools().iter().any(|t| Some(t.id) == tc.tool_id) {
                admissible += 1;
            }
        }
        // S2: the builder emits a group for a setup with an enabled stock
        // change (`group_stock_changes` keeps the enabled ones only).
        let has_stock_change = setup.stock_changes.iter().any(|c| c.enabled);
        if admissible > 0 || phantom_scan.finish().is_some() || has_stock_change {
            return true;
        }
    }
    false
}

/// Simulation freshness — Pass when fresh results exist, Warning when missing
/// or stale.
pub fn simulation_check(state: &AppState) -> CheckStatus {
    // W4: one function answers this. Only the arm the core stands behind
    // passes; "no run", "in flight", "released", "edited since" and "not
    // generated" are each a reason the row cannot report evidence.
    match state.simulation_freshness() {
        crate::state::freshness::SimFreshness::Current => CheckStatus::Pass,
        crate::state::freshness::SimFreshness::NoRun
        | crate::state::freshness::SimFreshness::Running
        | crate::state::freshness::SimFreshness::Released { .. }
        | crate::state::freshness::SimFreshness::EditedSince(_)
        | crate::state::freshness::SimFreshness::Ungenerated(_) => CheckStatus::Warning,
    }
}

/// Q6 (feeds contract P8): the count of toolpaths with a rapid collision.
/// It counts the core `project.rapid_collision` rows of the export
/// warnings (one row per toolpath). The MCP export text and the CLI
/// `summary.json` give the same rows.
#[must_use]
pub fn rapid_collision_rows(warnings: &[ExportWarning]) -> usize {
    warnings
        .iter()
        .filter(|w| w.id == rs_cam_core::diagnostics::ids::PROJECT_RAPID_COLLISION)
        .count()
}

/// Operator ruling 2026-11-15: the export warnings of the toolpaths that
/// run above a stated feed (`export.feed_above_stated`, one row per
/// toolpath), in export order. The Readiness page lists them; the MCP
/// export text and the CLI `summary.json` give the same rows.
#[must_use]
pub fn feeds_above_stated_rows(warnings: &[ExportWarning]) -> Vec<&ExportWarning> {
    warnings
        .iter()
        .filter(|w| w.id == rs_cam_core::diagnostics::ids::EXPORT_FEED_ABOVE_STATED)
        .collect()
}

/// The detail of the Readiness line "Feeds above the stated feed": the
/// count of toolpaths.
#[must_use]
pub fn feeds_above_stated_detail(count: usize) -> String {
    match count {
        1 => "1 toolpath".to_owned(),
        n => format!("{n} toolpaths"),
    }
}

/// Rapid-traverse collisions: Fail on any `project.rapid_collision` row,
/// Warning until a current simulation (`SimulationState::is_current`,
/// S7-L11): an edit after the run reads as no run. `warnings` are the pre-flight
/// warnings (`io::export::preflight_warnings`), so the card reads the
/// rows the export names (Q6).
pub fn rapid_collision_check(state: &AppState, warnings: &[ExportWarning]) -> CheckStatus {
    if !state.simulation.is_current(state.session()) {
        CheckStatus::Warning
    } else if rapid_collision_rows(warnings) == 0 {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    }
}

/// The detail text of the rapid-collision row. The pre-flight card and the
/// Readiness panel read it. The unit is the toolpath (Q6), not the move.
/// The move list stays in the Simulation workspace.
pub fn rapid_collision_detail(state: &AppState, warnings: &[ExportWarning]) -> String {
    if !state.simulation.is_current(state.session()) {
        return "Run simulation first".to_owned();
    }
    match rapid_collision_rows(warnings) {
        0 => "None detected".to_owned(),
        1 => "1 toolpath".to_owned(),
        n => format!("{n} toolpaths"),
    }
}

/// Holder/collet clearance — Fail on any check that found a strike, current
/// or stale; Pass on a current check that found none; Warning when no check
/// has run, or when a check that found nothing has been overtaken by an edit.
///
/// F2.12, G-HOLDERSTALE. This row is the one that says the cutter will not
/// hit the workholding, and it used to answer from
/// [`crate::state::simulation::SimulationChecks`] alone. The check reads the
/// holder assembly, the workholding obstacles and the emitted motion; the
/// operator could change any of them and the row went on reporting the
/// verdict computed against the previous machine setup.
/// [`crate::state::simulation::SimulationState::collision_check_is_stale`]
/// compares `ProjectSession::simulation_epoch` against the epoch stamped at
/// SUBMIT, which is the same answer the simulation row reads (W4).
///
/// `min_safe_stickout` is no longer the freshness proxy. The drain writes it
/// only when the check FOUND collisions, so the old `Pass` arm was
/// unreachable from the shipped lane and a clean, current check reported
/// "Not checked".
/// [`crate::state::simulation::SimulationChecks::checked_at_epoch`]
/// answers "was it checked" directly, which is what that proxy stood in for.
///
/// **Staleness withdraws a CLEARANCE claim. It never withdraws a STRIKE.**
/// A stale clear verdict is an abstention — absence of a strike was never
/// proof of clearance, so "it was clear, then you edited" carries no evidence
/// about the state now, and `Warning` is the honest severity. A stale
/// colliding verdict is the opposite: it is positive evidence of a strike,
/// measured slightly earlier, and a feed-rate edit cannot move a holder out
/// of a clamp. De-escalating it to `Warning` would turn red into amber on the
/// one row an operator scans for red, so it stays `Fail` and the detail says
/// the evidence is old. This also keeps the row and the Export button in
/// agreement: `preflight.rs` gives the button the Danger style on the raw
/// holder collision count, and a stale strike keeps that count.
///
/// **F2.13, G-HOLDERSCOPE — the row must not overstate its SCOPE either.**
/// `AppController::request_collision_check` examines ONE toolpath: the first
/// that has a result, a cutter and a mesh. One toolpath, one tool, one holder.
/// A job whose second operation carries a longer holder is never asked about,
/// and the row read `Clear` for it. The verdict now travels with the
/// population it covers ([`crate::state::simulation::HolderCheckScope`]), and
/// a clear reading that does not cover every enabled operation is
/// [`HolderClearance::PartialClear`] — `Warning`, naming the operation it
/// measured. A measured strike keeps `Fail` whatever the scope: a partial
/// check that found a strike understates the job, it does not overstate it.
pub fn holder_clearance_check(state: &AppState) -> CheckStatus {
    match holder_clearance_state(state) {
        HolderClearance::NotChecked | HolderClearance::StaleClear => CheckStatus::Warning,
        HolderClearance::PartialClear(_) => CheckStatus::Warning,
        HolderClearance::Clear => CheckStatus::Pass,
        HolderClearance::StaleCollisions(_) | HolderClearance::Collisions(_) => CheckStatus::Fail,
    }
}

/// What the holder-clearance evidence amounts to right now.
///
/// One derivation for both surfaces (the Readiness panel and the export
/// pre-flight gate), because the two used to build their own detail strings
/// out of `min_safe_stickout` and could disagree — the duplication this
/// module exists to prevent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HolderClearance {
    /// No collision check has run. Absence of a strike is not clearance.
    NotChecked,
    /// A check found no strike, and the project has been edited since it was
    /// submitted. An abstention: no evidence either way about the state now.
    StaleClear,
    /// A check found this many strikes, and the project has been edited since
    /// it was submitted. **Not** an abstention — the strikes were measured.
    StaleCollisions(usize),
    /// A current check found no strike, and it covered every enabled
    /// operation.
    Clear,
    /// A current check found no strike — in the part of the job it examined.
    /// The rest of the job was never asked about, so this is **not** a
    /// clearance claim for the job (F2.13, G-HOLDERSCOPE).
    PartialClear(HolderCheckScope),
    /// A current check found this many strikes.
    Collisions(usize),
}

/// Derive [`HolderClearance`] from the check record, the edit counter and the
/// population the check covered.
pub fn holder_clearance_state(state: &AppState) -> HolderClearance {
    let sim = &state.simulation;
    if sim.checks.checked_at_epoch.is_none() {
        return HolderClearance::NotChecked;
    }
    let stale = sim.collision_check_is_stale(state.session().simulation_epoch());
    let scope = sim.checks.checked_scope;
    match (stale, sim.checks.holder_collision_count) {
        (true, 0) => HolderClearance::StaleClear,
        (true, count) => HolderClearance::StaleCollisions(count),
        // A stale verdict is withdrawn whatever its scope, so the two are not
        // crossed: the remedy is one re-check either way, and the scope shows
        // again on the answer.
        (false, 0) if scope.covers_the_job() => HolderClearance::Clear,
        (false, 0) => HolderClearance::PartialClear(scope),
        (false, count) => HolderClearance::Collisions(count),
    }
}

/// The row's detail text, shared by both surfaces.
///
/// A stale strike names BOTH facts, count first, so the severity and the
/// staleness are visible together without a hover. A partial verdict names
/// the operation it measured and how many it did not, for the same reason.
pub fn holder_clearance_detail(state: &AppState) -> String {
    let scope = state.simulation.checks.checked_scope;
    match holder_clearance_state(state) {
        HolderClearance::NotChecked => "Not checked".to_owned(),
        HolderClearance::StaleClear => "Checked, then edited — re-check".to_owned(),
        HolderClearance::StaleCollisions(count) => {
            format!("{count} collision(s) found, then edited — re-check")
        }
        HolderClearance::Clear => "Clear".to_owned(),
        HolderClearance::PartialClear(scope) => {
            let op = examined_operation(state, scope);
            let rest = scope.unexamined();
            format!("Clear in {op} only — {rest} more not checked")
        }
        HolderClearance::Collisions(count) if scope.covers_the_job() => {
            format!("{count} collision(s)")
        }
        HolderClearance::Collisions(count) => {
            let op = examined_operation(state, scope);
            let rest = scope.unexamined();
            format!("{count} collision(s) in {op} — {rest} more not checked")
        }
    }
}

/// Name the operation a partial verdict measured, the way the operation list
/// names it. Falls back to a count when the verdict covers more than one.
fn examined_operation(state: &AppState, scope: HolderCheckScope) -> String {
    let named = scope
        .position
        .and_then(|position| position.checked_sub(1))
        .and_then(|index| state.session().toolpath_config_at(index))
        .map(|tc| tc.name.clone());
    match named {
        Some(name) => name,
        None => format!("{} operation(s)", scope.examined),
    }
}

/// Tool-load verdict tier — Fail on any exceeded bound, Warning on unmodeled
/// criteria or an empty report, Pass when every modeled bound holds.
pub fn tool_load_check(report: &ToolLoadReport) -> CheckStatus {
    if report.any_exceeded() {
        CheckStatus::Fail
    } else if report.any_unmodeled() || report.per_toolpath.is_empty() {
        CheckStatus::Warning
    } else {
        CheckStatus::Pass
    }
}

/// The project tool-load report against the current simulation trace.
/// (The cut trace lives in viz sim state, not `session.simulation`.)
/// S7-L12: the trace counts only while the core holds the run on screen
/// (`SimulationState::current_load_report`); else the report after Reset.
///
/// The session memo builds it once per change; see
/// `ProjectSession::tool_load_report_for`.
pub fn load_report(state: &AppState) -> std::sync::Arc<ToolLoadReport> {
    state.simulation.current_load_report(state.session())
}

/// The viz-side half of [`CycleTimeBasis`] — the pieces core cannot own.
///
/// `remedy()` names a GUI affordance, and `status()` returns [`CheckStatus`],
/// a viz-only tier type. WP9 moved [`CycleTimeBasis`] itself into
/// `rs_cam_core::session`, and Rust forbids an inherent `impl` on a type from
/// another crate — this trait is the extension in its place. Any file that
/// calls `.remedy()` or `.status()` on a `CycleTimeBasis` value needs this
/// trait in scope.
pub trait CycleTimeBasisExt {
    /// The concrete next step that upgrades this basis, or `None` when there
    /// is nothing left to do.
    ///
    /// `SimulatedNoAccel` is the **common** case, not the exotic one: every
    /// shipped `MachineProfile` preset carries `kinematics: None`
    /// (`machine.rs:178, 204, 226`), so anyone who has not hand-authored or
    /// `$$`-imported a kinematics block gets an un-accelerated number even
    /// with a fresh simulation. Naming the remedy is worth more than naming
    /// the defect, and the remedy already ships.
    fn remedy(self) -> Option<&'static str>;

    /// Row tier. Information only — no cycle-time row folds into any surface's
    /// headline verdict; the tier just colours the caveat.
    fn status(self) -> CheckStatus;
}

impl CycleTimeBasisExt for CycleTimeBasis {
    fn remedy(self) -> Option<&'static str> {
        match self {
            CycleTimeBasis::MachineModel => None,
            CycleTimeBasis::SimulatedNoAccel => Some(
                "No machine kinematics set — Machine properties ▸ Kinematics ▸ \"Import GRBL $$\" \
                 (paste your controller's settings) turns this into a wall-clock estimate.",
            ),
            CycleTimeBasis::CuttingOnly => {
                Some("Run a simulation to get a modelled estimate for this project.")
            }
        }
    }

    fn status(self) -> CheckStatus {
        match self {
            CycleTimeBasis::MachineModel => CheckStatus::Pass,
            CycleTimeBasis::SimulatedNoAccel | CycleTimeBasis::CuttingOnly => CheckStatus::Warning,
        }
    }
}

/// The GUI remedy for one [`MissingInput`] cause (U3, 2026-10-01).
///
/// Each remedy names the control as the GUI shows it. A surface reads the
/// remedies through [`cycle_time_remedies`], not through
/// [`CycleTimeBasisExt::remedy`]: the basis alone cannot tell "never
/// simulated" from "simulated with no cut trace", and the old
/// `CuttingOnly` remedy said "Run a simulation" directly after a run.
pub trait MissingInputExt {
    /// One or two sentences: the cause, then the step that removes it.
    fn remedy(self) -> &'static str;
}

impl MissingInputExt for MissingInput {
    fn remedy(self) -> &'static str {
        match self {
            MissingInput::NoSimulation => {
                "No current simulation covers this project. Run the simulation \
                 (Simulation \u{25B8} Run Simulation) to get a modelled estimate."
            }
            MissingInput::NotInSimulation => {
                "The simulation does not include every enabled toolpath. Re-run the \
                 simulation (Simulation \u{25B8} Re-run Simulation) to measure them."
            }
            MissingInput::NoCutTrace => {
                "The simulation result holds no cut trace, so it measured no time. \
                 Re-run the simulation (Simulation \u{25B8} Re-run Simulation)."
            }
            MissingInput::KinematicsNotApplied => {
                "The machine profile has kinematics, but the simulation ran before they \
                 were set. Re-run the simulation to get a wall-clock estimate."
            }
            MissingInput::NoMachineKinematics => {
                "No machine kinematics set \u{2014} Machine properties \u{25B8} Kinematics \
                 \u{25B8} \"Import GRBL $$\" (paste your controller's settings) turns this \
                 into a wall-clock estimate."
            }
        }
    }
}

/// The remedies for every cause on `cycle`, in display order.
///
/// Empty for a `MachineModel` estimate and for no estimate. When a weak
/// estimate carries no cause (the caller supplied no evidence), this falls
/// back to the basis remedy.
pub fn cycle_time_remedies(cycle: &CycleTime) -> Vec<&'static str> {
    if cycle.missing.is_empty() {
        return cycle
            .basis
            .and_then(CycleTimeBasisExt::remedy)
            .into_iter()
            .collect();
    }
    cycle.missing.iter().map(MissingInputExt::remedy).collect()
}

/// The hover text for a cycle-time row: the basis caveat, then each
/// remedy on its own paragraph.
pub fn cycle_time_hover(cycle: &CycleTime) -> String {
    let Some(basis) = cycle.basis else {
        return "No estimate: no enabled toolpath has a computed result.".to_owned();
    };
    let mut text = basis.caveat().to_owned();
    for remedy in cycle_time_remedies(cycle) {
        text.push_str("\n\n");
        text.push_str(remedy);
    }
    text
}

/// The project facts that name the causes of a weak estimate.
///
/// `trace` is the cut trace the caller measures against. The session slot
/// says whether a simulation ran at all: the GUI drain adopts every run
/// into the session, with or without a trace (`Command::AdoptSimulation`),
/// and an edit that drops the run clears the slot.
pub fn cycle_time_evidence(
    session: &ProjectSession,
    trace: Option<&Arc<SimulationCutTrace>>,
) -> CycleTimeEvidence {
    CycleTimeEvidence {
        simulation_present: session.simulation_result().is_some(),
        cut_trace_present: trace.is_some(),
        machine_kinematics_present: session.machine().kinematics.is_some(),
    }
}

/// **The** cycle-time decision, for one toolpath. Every operator-facing
/// surface routes through here, so the four re-implementations G-TIMEEST found
/// cannot come back: a caller that wants a different population sums this
/// differently, it does not compute time differently.
///
/// WP9 moved the decision itself into `rs_cam_core::session`, behind
/// [`ProjectSession::query`]. This function is the viz-side wrapper every
/// call site keeps calling: it resolves `id` to an index, builds the
/// `Query`, and unwraps the one `QueryAnswer` variant. A refusal — which
/// happens only when `id` names no toolpath in `session`, a case none of the
/// five call sites can hit today — reads as [`CycleTime::NONE`], the same
/// "no estimate" answer an uncovered toolpath already produced pre-WP9.
///
/// `trace` is the current simulation's cut trace, if any. It travels as an
/// `Arc` because that is what the GUI's own simulation state holds
/// (`state.simulation.results.cut_trace`). The GUI simulates off the frame
/// loop rather than through [`ProjectSession::run_simulation`], and since
/// N12 item 10 the drain adopts that answer into the session as well
/// (`Command::AdoptSimulation`). `simulation_result()` therefore holds
/// the same run and shares this `Arc`, from the drain's adopt until a
/// session mutation clears the slot.
///
/// U3 (2026-10-01): the answer also carries its causes
/// ([`CycleTime::missing`]), from [`cycle_time_evidence`]. Every fold site
/// calls this wrapper, so every project total names each cause.
pub fn toolpath_cycle_time(
    session: &ProjectSession,
    trace: Option<&Arc<SimulationCutTrace>>,
    id: ToolpathId,
    cutting_distance_mm: f64,
    // S11: `None` when the op has no feed.
    nominal_feed_mm_min: Option<f64>,
) -> CycleTime {
    let Some((index, _)) = session.find_toolpath_config_by_id(id) else {
        return CycleTime::NONE;
    };
    let query = Query::ToolpathCycleTime(ToolpathCycleTimeArgs {
        index,
        trace: trace.map(Arc::clone),
        cutting_distance_mm: Some(cutting_distance_mm),
        nominal_feed_mm_min,
    });
    match session.query(query) {
        Ok(QueryAnswer::ToolpathCycleTime(answer)) => answer
            .cycle_time
            .with_evidence(cycle_time_evidence(session, trace)),
        // WP13 added a second `Query` row. A different answer to this
        // read is not a measurement, so it reads NOT MEASURED.
        Ok(_) | Err(_) => CycleTime::NONE,
    }
}

/// Project cycle time over enabled, computed toolpaths — the figure the
/// readiness panel, the pre-flight gate, the export wizard's Save step and the
/// printed setup sheet all publish.
///
/// Takes its inputs loose rather than as an `AppState` so the setup-sheet
/// generator (which is handed `session` + `gui`, never the whole state) shares
/// this exact fold instead of writing its own.
///
/// The timeline is the one surface that does NOT call this: it sums
/// [`toolpath_cycle_time`] over the *simulated* population instead, because
/// its playback baseline divides by that population's move count. Different
/// population, same decision.
pub fn project_cycle_time(
    session: &ProjectSession,
    gui: &GuiState,
    trace: Option<&Arc<SimulationCutTrace>>,
) -> CycleTime {
    let mut total = CycleTime::NONE;
    for tc in session.toolpath_configs() {
        if tc.enabled
            && let Some(rt) = gui.toolpath_rt.get(&tc.id)
            && let Some(result) = rt.run.result()
        {
            total.fold(toolpath_cycle_time(
                session,
                trace,
                tc.id,
                result.stats.cutting_distance,
                tc.operation.feed_rate(),
            ));
        }
    }
    // G5: the controller's spindle wait (`$394`) at each spindle start.
    // The toolpath estimates hold only motion.
    if total.basis.is_some() {
        total.seconds += rs_cam_core::session::controller_spindle_wait_s(session);
    }
    total
}

/// [`project_cycle_time`] against the live app state. The trace counts
/// only while the run is current (S7-L11); an out-of-date run gives the
/// estimate that Reset gives.
pub fn estimate_total_time(state: &AppState) -> CycleTime {
    project_cycle_time(
        state.session(),
        &state.gui,
        state.simulation.current_cut_trace_arc(state.session()),
    )
}

/// `h:mm:ss` once past an hour, `m:ss` below it.
///
/// The pre-G-TIMEEST spellings were `m:ss` (timeline, setup sheet) and
/// `"{mins}m {secs}s"` (setup sheet's private copy), both of which render the
/// three-hour job that motivated this row as ~180 minutes — a number an
/// operator reads as minutes because that is what it says.
///
/// A non-finite input is a dash, matching how an absent estimate renders. The
/// setup sheet's deleted `format_time` returned `"N/A"` for the same case.
pub fn format_cycle_time(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "\u{2014}".to_owned();
    }
    let total = seconds.max(0.0).round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Number of tool changes across the enabled toolpath sequence.
pub fn count_tool_changes(state: &AppState) -> usize {
    let mut count = 0;
    let mut last_tool: Option<Option<rs_cam_core::ids::ToolId>> = None;
    for tc in state.session().toolpath_configs() {
        if !tc.enabled {
            continue;
        }
        if let Some(last) = last_tool
            && tc.tool_id != last
        {
            count += 1;
        }
        last_tool = Some(tc.tool_id);
    }
    count
}
