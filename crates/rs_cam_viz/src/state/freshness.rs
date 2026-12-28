//! One freshness state per toolpath, derived — never stored.
//!
//! Implements `planning/ui_fix_2026-09-09/research/R0.1.md` §4 option A.
//! Before this module three stores each held a piece of the answer and
//! disagreed: the core result cache (`ProjectSession::results`), a GUI
//! timestamp (`ToolpathRuntime::stale_since`) and a project-wide edit
//! counter. The core cache is now the truth about result validity; the
//! GUI adds only what the core cannot know — that the operator is looking
//! at drawable geometry from a previous generation.
//!
//! `stale_since` keeps its remaining job, the 500 ms auto-regeneration
//! debounce clock, and stops being a claim about correctness.

use crate::state::toolpath::ToolpathId;
use rs_cam_core::compute::config::AwaitingPriorStock;
use rs_cam_core::session::{ProjectSession, SimulationDropCauses, ToolpathConfig};

use super::runtime::{GuiState, ToolpathRun, ToolpathRuntime};

/// Where a toolpath stands, as every surface should read it.
///
/// Derived on every read from the core result cache plus the compute
/// lane's own status. Never stored and never persisted, so it cannot
/// drift from the thing it describes.
#[derive(Debug, Clone, PartialEq)]
pub enum FreshnessState {
    /// The core holds a result generated from the current inputs.
    Current,
    /// An input changed after the last generation. The GUI's own
    /// `ToolpathRuntime::result` still holds the old geometry so the
    /// viewport can draw it; the core holds nothing.
    EditedSince,
    /// The compute lane owns it right now.
    Regenerating,
    /// Blocked on upstream simulated stock (A/M11) — sequencing, not
    /// failure.
    WaitingOnUpstream(AwaitingPriorStock),
    /// Generation failed.
    Error(String),
    /// Never generated, or cancelled / forgotten.
    NoResult,
    /// `enabled == false`. Wins over everything else.
    Disabled,
}

impl FreshnessState {
    /// Stable machine-readable label, for the MCP wire and for tests.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::EditedSince => "edited_since",
            Self::Regenerating => "regenerating",
            Self::WaitingOnUpstream(_) => "awaiting_prior_stock",
            Self::Error(_) => "error",
            Self::NoResult => "no_result",
            Self::Disabled => "disabled",
        }
    }

    /// Whether a consumer may treat this toolpath's geometry as the
    /// answer for the configuration on screen. Only [`Self::Current`] may.
    ///
    /// `EditedSince` is deliberately NOT current: the geometry the GUI
    /// still draws was generated from inputs the project no longer has.
    pub fn is_current(&self) -> bool {
        matches!(self, Self::Current)
    }
}

/// Derive the state for one toolpath.
///
/// `core_has_result` is `session.result_at(index).is_some()` — the core
/// cache is the truth about result validity, and every mutating path in
/// `ProjectSession` drops the entry through `drop_result`.
///
/// The core alone cannot tell "never generated" from "had a result, then
/// edited": both are an absent entry. The GUI supplies that distinction
/// from its retained `ToolpathRuntime::result`, which is a display matter
/// and stays a display matter.
pub fn freshness(
    tc: &ToolpathConfig,
    rt: Option<&ToolpathRuntime>,
    core_has_result: bool,
) -> FreshnessState {
    if !tc.enabled {
        return FreshnessState::Disabled;
    }
    match rt.map(|r| &r.run) {
        Some(ToolpathRun::Computing) => FreshnessState::Regenerating,
        Some(ToolpathRun::AwaitingPriorStock(blocked)) => {
            FreshnessState::WaitingOnUpstream(blocked.clone())
        }
        Some(ToolpathRun::Failed(message)) => FreshnessState::Error(message.clone()),
        _ if core_has_result => FreshnessState::Current,
        _ if rt.is_some_and(|r| r.run.result().is_some()) => FreshnessState::EditedSince,
        _ => FreshnessState::NoResult,
    }
}

/// Derive the state for the toolpath at `index`, or `None` when no
/// toolpath has that index.
pub fn freshness_at(
    session: &ProjectSession,
    gui: &GuiState,
    index: usize,
) -> Option<FreshnessState> {
    let tc = session.toolpath_config_at(index)?;
    let rt = gui.toolpath_rt.get(&tc.id);
    Some(freshness(tc, rt, session.result_at(index).is_some()))
}

/// W2b: THE run state of toolpath `id` as the GUI header and the MCP
/// `list_toolpaths` reply read it. It is core `toolpath_run_state`; the GUI
/// supplies the one fact the session cannot see, a compute in flight on the
/// worker lane. One function for both surfaces, so the two words agree.
pub fn run_state_of(
    session: &ProjectSession,
    gui: &GuiState,
    id: ToolpathId,
) -> Option<rs_cam_core::session::RunState> {
    let in_flight = gui
        .toolpath_rt
        .get(&id)
        .is_some_and(|rt| matches!(rt.run, ToolpathRun::Computing));
    rs_cam_core::session::toolpath_run_state(session, id, in_flight)
}

/// S1C: THE verdict report of the GUI. Every GUI surface prints this one
/// value (`planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` 2.3).
///
/// - The findings come from the triage cache
///   ([`super::simulation::SimulationState::cached_verdict_findings`]), so
///   a frame that hits the cache builds no diagnostics.
/// - The export rows are [`crate::io::export::preflight_warnings`], the
///   rows that the export names.
/// - The ops in flight are the `ToolpathRun::Computing` entries, as
///   [`run_state_of`] reads them.
pub fn verdict_report(
    session: &ProjectSession,
    gui: &GuiState,
    sim: &super::simulation::SimulationState,
) -> rs_cam_core::session::VerdictReport {
    let findings = sim.cached_verdict_findings(session);
    let export = crate::io::export::preflight_warnings(session, gui, sim);
    let in_flight = gui
        .toolpath_rt
        .iter()
        .filter(|(_, rt)| matches!(rt.run, ToolpathRun::Computing))
        .map(|(id, _)| *id)
        .collect();
    session.verdict_report(&findings, &export, &in_flight)
}

/// Where the SIMULATION stands, as every surface should read it.
///
/// The toolpath sibling of [`FreshnessState`], and derived the same way:
/// computed on every read, never stored, so it cannot drift from the thing
/// it describes. The core answers for every project input, because
/// `ProjectSession::drop_simulation` is the one site that clears the field.
/// The GUI answers only for its own view: a release, a run in flight, and
/// the result it draws.
///
/// Before this enum the answer lived in `SimulationState::is_stale`, a
/// comparison of the project-wide edit counter against a stamp. That
/// counter moves for edits the core keeps a simulation through (an export
/// wizard field, a machine saved to the library) and stays still for edits
/// the core clears it on, so the two stores disagreed (G-FRESHNESSDISAGREE).
///
/// [`Self::EditedSince`] is the normal state after an edit (stage 7 F02,
/// operator ruling O5). Every controller door mirrors
/// `Effects::simulation_cleared` into
/// `AppController::mark_simulation_out_of_date`, which keeps the results
/// and `last_run`, so the viewport shows the old stock under "Out of
/// date". The findings read empty evidence in this arm
/// (`SimulationState::cached_verdict_findings`): an old finding never counts
/// as current. Only Reset (`AppController::reset_simulation`) clears the
/// view and gives [`Self::NoRun`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimFreshness {
    /// No run has landed, or an edit cleared both the core and the view.
    NoRun,
    /// A run is in flight, and the view released no previous run for it.
    /// The submit door stamped `SimulationState::submitted_simulation_epoch`
    /// and no result has consumed it yet.
    Running,
    /// The view released the previous run for a new run (M1, memory
    /// programme 2026-10-01; `SimulationState::release_for_new_run`).
    ///
    /// The view holds no result, so the viewport shows no simulated stock.
    /// The core still holds the previous run: rest generation reads its
    /// prior stocks, and export reads its trace. `last_run` still names
    /// that run. `in_flight` is `true` while the new run works, and `false`
    /// after the new run was cancelled or failed.
    Released {
        /// `true` while the run that caused the release is in flight.
        in_flight: bool,
    },
    /// The core holds the simulation these inputs produce.
    Current,
    /// The core dropped the simulation; the view still draws the trace.
    ///
    /// The set names the edits that dropped it after the run was submitted
    /// (`ProjectSession::simulation_drop_causes_since`). It is empty when
    /// the view cannot say when its run was submitted.
    EditedSince(SimulationDropCauses),
    /// An enabled operation holds no core result (G-STALECARDS). An edit
    /// dropped it and nothing regenerated it, so no simulation can carve it:
    /// a re-run does not help, a regenerate of this operation does. The id
    /// is the first such operation in plan order.
    Ungenerated(ToolpathId),
}

impl SimFreshness {
    /// Stable machine-readable label, for the MCP wire and for tests.
    pub fn label(self) -> &'static str {
        match self {
            Self::NoRun => "no_run",
            Self::Running => "running",
            Self::Released { in_flight: true } => "released_running",
            Self::Released { in_flight: false } => "released",
            Self::Current => "current",
            Self::EditedSince(_) => "edited_since",
            Self::Ungenerated(_) => "operation_not_generated",
        }
    }

    /// Every arm a reader must not present as current evidence.
    ///
    /// [`Self::NoRun`] and [`Self::Running`] are false here: neither one
    /// holds a result to mislabel. A reader that wants "there is nothing
    /// to show" asks for the arm, not for this predicate.
    ///
    /// [`Self::Released`] is true. The view shows nothing, but the core
    /// still holds the previous run and other surfaces read it. That run
    /// is not the answer the operator asked for when the new run started.
    pub fn is_stale(self) -> bool {
        matches!(
            self,
            Self::Released { .. } | Self::EditedSince(_) | Self::Ungenerated(_)
        )
    }

    /// Why the result is stale, as a short phrase, or `None` when the arm
    /// is not stale ([`Self::is_stale`] is false).
    ///
    /// Every stale label reads this, so a machine import does not read as
    /// "parameters changed". Examples: "machine settings changed after
    /// this run", "previous result released", and for an op with no
    /// result its `OpReport::line`: "Rough: Out of date: regenerate".
    pub fn stale_reason(self, session: &ProjectSession) -> Option<String> {
        match self {
            Self::NoRun | Self::Running | Self::Current => None,
            Self::Released { .. } => Some("previous result released".to_owned()),
            Self::EditedSince(causes) => Some(format!(
                "{} after this run",
                causes
                    .short_label()
                    .unwrap_or_else(|| "the project changed".to_owned())
            )),
            // S1C: the op line of the core verdict ("Out of date:
            // regenerate", "Not generated"). The run state alone decides
            // it, so the report reads no findings.
            Self::Ungenerated(id) => Some(
                session
                    .verdict_report(
                        &rs_cam_core::session::VerdictFindings::default(),
                        &[],
                        &std::collections::HashSet::new(),
                    )
                    .op(id)
                    .map_or_else(
                        || "an operation is not generated".to_owned(),
                        |op| format!("{}: {}", op.name, op.line()),
                    ),
            ),
        }
    }

    /// True while a simulation run is in flight: [`Self::Running`], and
    /// [`Self::Released`] with `in_flight`. A "computing" indicator reads
    /// this, not `== Running`, because a re-run reads `Released`.
    pub fn is_in_flight(self) -> bool {
        matches!(self, Self::Running | Self::Released { in_flight: true })
    }
}

/// Derive the simulation's state from the core and the view together.
///
/// The order of the arms is the order of the questions.
/// 1. A release. The submit door releases the view of the previous run
///    before the new run starts, and keeps `last_run` and the core
///    simulation. So "the view holds no result, `last_run` names a run, and
///    the core holds a simulation" is a release, with the run in flight or
///    not. Reset (`reset_simulation`) clears `last_run`, so it never reads
///    as a release. An edit (`mark_simulation_out_of_date`) keeps the
///    results, so it never reads as a release either.
/// 2. A run in flight with no release: the first run of the project, or a
///    run after Reset.
/// 3. The view: with nothing to draw there is no claim to qualify.
/// 4. The core, which owns every project input. The GUI holds no capture
///    option of its own: every run captures the cut trace (operator ruling
///    2026-10-02, "always capture").
pub fn simulation_freshness(
    session: &ProjectSession,
    sim: &crate::state::simulation::SimulationState,
) -> SimFreshness {
    let in_flight = sim.submitted_simulation_epoch.is_some();
    if !sim.has_results() && sim.last_run.is_some() && session.simulation_result().is_some() {
        return SimFreshness::Released { in_flight };
    }
    if in_flight {
        return SimFreshness::Running;
    }
    if !sim.has_results() {
        return SimFreshness::NoRun;
    }
    if !core_holds_the_view_run(session, sim) {
        // The causes of the drops after the run on screen was submitted.
        // A core run that is not the view's run counts here too.
        // A run with no submit stamp cannot name them.
        let causes = sim
            .last_run
            .as_ref()
            .and_then(|run| run.epoch)
            .map_or(SimulationDropCauses::EMPTY, |epoch| {
                session.simulation_drop_causes_since(epoch)
            });
        return SimFreshness::EditedSince(causes);
    }
    // G-STALECARDS: the builder carves core results only, so an enabled
    // operation without one is missing from the run. The core's per-row
    // evidence calls that row stale, and so does this.
    if let Some(ungenerated) = first_ungenerated(session) {
        return SimFreshness::Ungenerated(ungenerated);
    }
    SimFreshness::Current
}

/// True when the core holds THE run on screen: the view's `last_run`
/// recorded a core run number at its adopt, and the core's run number is
/// that number now (amendment to S7-L12). THE one identity test;
/// [`simulation_freshness`] and `SimulationState::is_current` read it.
///
/// Presence (`session.simulation_result().is_some()`) is not enough: the
/// view keeps its result across an edit (O5), and a later store in the
/// core (a run that the view did not adopt) gives the core a run that is
/// not the one on screen.
pub fn core_holds_the_view_run(
    session: &ProjectSession,
    sim: &crate::state::simulation::SimulationState,
) -> bool {
    sim.last_run
        .as_ref()
        .and_then(|run| run.core_run)
        .is_some_and(|run| session.simulation_run() == Some(run))
}

/// The first enabled operation, in plan order, with no core result.
fn first_ungenerated(session: &ProjectSession) -> Option<ToolpathId> {
    session.list_setups().iter().find_map(|setup| {
        setup.toolpath_indices().iter().find_map(|&index| {
            let tc = session.toolpath_config_at(index)?;
            (tc.enabled && session.result_at(index).is_none()).then_some(tc.id)
        })
    })
}

/// The text for a simulation run in flight.
///
/// A run reads as running whatever the core holds. When the view released
/// a previous run for it (`SimulationState::last_run` names one), the text
/// says so, also when an edit dropped the core copy of that run.
pub fn running_label(sim: &crate::state::simulation::SimulationState) -> &'static str {
    if sim.last_run.is_some() {
        "Running \u{2014} previous result released"
    } else {
        "Running"
    }
}

/// Feeds contract P5b (K8) + P13b: the reply of MCP `get_toolpath_lineage`
/// for the toolpath at `index`: the lineage of its result, else its stored
/// lineage (core `ProjectSession::lineage_measured`, the step records of
/// the project file), with THE run state (`run_state_of`), which says
/// whether the lineage is the current result's ("done") or not. With a
/// fresh trace the lineage records the measured placement (K7).
#[must_use]
pub fn toolpath_lineage_reply(state: &crate::state::AppState, index: usize) -> serde_json::Value {
    let session = state.session();
    let Some(tc) = session.toolpath_config_at(index) else {
        return serde_json::json!({
            "error": format!("Toolpath index {index} not found")
        });
    };
    let run_state = run_state_of(session, &state.gui, tc.id).map(|s| s.label());
    // S7-L11: the gated door, so an out-of-date trace measures nothing.
    let evidence = state.simulation.project_evidence_for(session);
    match session.lineage_measured(index, evidence.cut_trace) {
        None => serde_json::json!({
            "toolpath_id": tc.id,
            "toolpath_name": tc.name,
            "run_state": run_state,
            "error": "The toolpath has no tool, so it has no lineage. Set a tool first.",
        }),
        Some(lineage) => serde_json::json!({
            "toolpath_id": tc.id,
            "toolpath_name": tc.name,
            "run_state": run_state,
            "lineage": lineage.to_json(),
        }),
    }
}
