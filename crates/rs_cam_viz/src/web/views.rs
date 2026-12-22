//! The `Snapshot`: everything the page needs to draw its frame, its rail and
//! its states. It is small and always complete, so a client that lost an
//! event needs no repair.
//!
//! It holds no rule. Each value is an answer of core or of the one GUI door
//! that the desktop panels read.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::Arc;

use rmcp::schemars;
use rs_cam_core::session::dependencies::{self, EdgeKind};
use rs_cam_core::session::{NextAction, ProjectSession, RunState};
use serde::Serialize;

use crate::app::RsCamApp;
use crate::compute::LaneState;
use crate::controller::Severity;
use crate::mcp_bridge::RequestAuthor;
use crate::state::freshness::{SimFreshness, run_state_of, simulation_freshness};
use crate::state::toolpath::ToolpathResult;
use crate::state::wizard::WizardState;

/// The state that `GET /api/state` and each `state` event carry.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct Snapshot {
    /// Grows by one for each event.
    pub seq: u64,
    pub project: ProjectView,
    pub undo: UndoView,
    pub setups: Vec<SetupView>,
    /// In plan order.
    pub toolpaths: Vec<ToolpathView>,
    /// The dependency lines: `from` needs `to`.
    pub edges: Vec<EdgeView>,
    pub tools: Vec<ToolView>,
    pub models: Vec<ModelView>,
    pub jobs: JobsView,
    pub sim: SimView,
    pub notices: Vec<NoticeView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ProjectView {
    pub name: String,
    pub path: Option<String>,
    pub dirty: bool,
    /// Grows with each edit.
    pub revision: u64,
    pub load_warnings: Vec<String>,
    /// The view size of the stock box, before any setup turn (mm).
    pub stock: [f64; 3],
    /// The corner of the stock box in the frame of the models (mm). It
    /// moves the models in each setup view.
    pub stock_origin: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct UndoView {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    /// The newest 40 steps, newest last.
    pub steps: Vec<UndoStepView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct UndoStepView {
    pub id: u64,
    pub label: String,
    /// `user` or `ai`.
    pub author: String,
    pub toolpath_id: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct SetupView {
    pub id: usize,
    pub index: usize,
    pub name: String,
    pub toolpath_ids: Vec<usize>,
    pub face_up: String,
    pub z_rotation: String,
    /// The stock size in the view frame of this setup (mm).
    pub stock: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ToolpathView {
    pub id: usize,
    pub index: usize,
    pub setup_id: Option<usize>,
    pub name: String,
    pub kind: String,
    pub kind_label: String,
    pub enabled: bool,
    pub tool_id: Option<usize>,
    pub model_id: usize,
    /// The word of the core run state.
    pub state: String,
    pub reason: Option<String>,
    pub waits_on: Vec<usize>,
    /// The word of the core next action, or `none`.
    pub next_action: String,
    /// Changes when the path changes. `null` with no path.
    pub result_key: Option<String>,
    /// Changes when an input of this toolpath changes.
    pub revision: u64,
    pub locked: bool,
    pub auto_regen: bool,
    pub time_s: Option<f64>,
    /// What the time was measured on, in the words of core.
    pub time_basis: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct EdgeView {
    pub from: usize,
    pub to: usize,
    pub kind: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ToolView {
    pub id: usize,
    pub number: u32,
    pub name: String,
    pub kind: String,
    pub kind_label: String,
    pub diameter: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ModelView {
    pub id: usize,
    pub name: String,
    pub path: String,
    pub kind: Option<String>,
    /// Changes when the geometry changes.
    pub key: String,
    pub has_mesh: bool,
    pub items: usize,
    /// `drawing` for a 2D drawing and `edges` for the edges of a solid:
    /// `GET /api/bulk/drawing/{id}` gives them. Null when it holds no line.
    pub lines: Option<&'static str>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct JobsView {
    pub lanes: Vec<LaneView>,
    pub plan: Option<PlanView>,
    pub confirm: Option<ConfirmView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct LaneView {
    pub lane: String,
    pub active: bool,
    pub job: Option<String>,
    pub phase: Option<String>,
    pub queued: usize,
    pub elapsed_s: Option<u64>,
    pub toolpath_id: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct PlanView {
    /// The steps that are complete.
    pub done: usize,
    pub total: usize,
    pub label: String,
    pub toolpath_id: Option<usize>,
    /// `generating` or `simulating`.
    pub phase: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ConfirmView {
    pub message: String,
    pub accept_label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct SimView {
    /// Changes with each run. `null` with no run on show.
    pub key: Option<String>,
    /// True when the run answers the present project.
    pub fresh: bool,
    /// `no_run`, `running`, `released`, `current`, `out_of_date` or
    /// `not_generated`.
    pub status: String,
    /// The toolpath that holds no result, for `not_generated`.
    pub missing_toolpath_id: Option<usize>,
    pub total_moves: usize,
    /// The time of the whole run, `null` with no run.
    pub total_s: Option<f64>,
    pub playhead: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct NoticeView {
    pub id: u64,
    /// `info`, `warning` or `error`.
    pub severity: String,
    pub text: String,
}

/// The wire word of an enum that core serializes as one word.
fn word<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        Ok(other) => other.to_string(),
        Err(_) => String::new(),
    }
}

/// The identity of a shared value as text. The browser compares it and
/// reads nothing from it.
pub(super) fn arc_key<T>(value: &Arc<T>) -> String {
    format!("{:x}", Arc::as_ptr(value).addr())
}

/// The identity of a path. A new result can get the address of a released
/// one, so the size of the path is part of the key.
fn result_key(result: &ToolpathResult) -> String {
    let stats = &result.stats;
    format!(
        "{}-{}-{:x}",
        arc_key(&result.annotated),
        stats.move_count,
        stats.cutting_distance.to_bits()
    )
}

/// All that the emitted program reads: the project, the results, the
/// simulation and the options of the export.
pub(super) fn export_key(app: &RsCamApp) -> String {
    let state = app.controller.state();
    let mut hash = DefaultHasher::new();
    state.gui.edit_counter.hash(&mut hash);
    // The folder of the last save changes no byte of the program.
    let options = WizardState {
        last_save_dir: None,
        ..state.gui.wizard.clone()
    };
    format!("{options:?}").hash(&mut hash);
    let session = state.session();
    for (index, config) in session.toolpath_configs().iter().enumerate() {
        config.id.raw().hash(&mut hash);
        session.toolpath_revision_at(index).hash(&mut hash);
        let result = session.result_at(index);
        result
            .map(|r| Arc::as_ptr(r.annotated()).addr())
            .hash(&mut hash);
        let shown = state.gui.toolpath_rt.get(&config.id);
        shown
            .and_then(|rt| rt.run.result())
            .map(result_key)
            .hash(&mut hash);
    }
    let run = state.simulation.results.as_ref();
    run.map(|run| arc_key(&run.mesh)).hash(&mut hash);
    state
        .simulation
        .current_cut_trace_arc(session)
        .map(arc_key)
        .hash(&mut hash);
    format!("{:x}", hash.finish())
}

/// The severity word of a notice.
fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}

fn author_word(author: RequestAuthor) -> &'static str {
    match author {
        RequestAuthor::User => "user",
        RequestAuthor::Ai => "ai",
    }
}

/// The cause of a state in words, and the toolpaths that it waits for.
fn reason_of(
    session: &ProjectSession,
    index: usize,
    state: &RunState,
) -> (Option<String>, Vec<usize>) {
    match state {
        RunState::Failed { reason } => (Some(reason.clone()), Vec::new()),
        RunState::NotReady { blocking } => {
            // The state names the findings. The gate list holds their text.
            let text: Vec<String> = session
                .diagnose_toolpath_gate(index)
                .unwrap_or_default()
                .into_iter()
                .filter(|d| blocking.contains(&d.id))
                .map(|d| d.message)
                .collect();
            ((!text.is_empty()).then(|| text.join(" ")), Vec::new())
        }
        RunState::Waiting { on } => (None, on.iter().map(|id| id.raw()).collect()),
        RunState::Disabled
        | RunState::Ready
        | RunState::Generating
        | RunState::Done
        | RunState::OutOfDate => (None, Vec::new()),
    }
}

impl RsCamApp {
    /// Build the snapshot. `seq` is the number of the event that carries it.
    pub(crate) fn web_snapshot(&self, seq: u64) -> Snapshot {
        Snapshot {
            seq,
            project: self.project_view(),
            undo: self.undo_view(),
            setups: self.setup_views(),
            toolpaths: self.toolpath_views(),
            edges: self.edge_views(),
            tools: self.tool_views(),
            models: self.model_views(),
            jobs: self.jobs_view(),
            sim: self.sim_view(),
            notices: self
                .controller
                .active_notifications()
                .map(|notice| NoticeView {
                    id: notice_id(notice.created_at),
                    severity: severity_word(notice.severity).to_owned(),
                    text: notice.message.trim_start_matches("MCP: ").to_owned(),
                })
                .collect(),
        }
    }

    fn project_view(&self) -> ProjectView {
        let state = self.controller.state();
        let stock = state.session().stock_config();
        ProjectView {
            name: state.session().name().to_owned(),
            path: state
                .gui
                .file_path
                .as_ref()
                .map(|path| path.display().to_string()),
            dirty: state.gui.dirty,
            revision: state.gui.edit_counter,
            load_warnings: self.controller.load_warnings().to_vec(),
            stock: [stock.x, stock.y, stock.box_height()],
            stock_origin: [stock.origin_x, stock.origin_y, stock.origin_z],
        }
    }

    fn undo_view(&self) -> UndoView {
        const SHOWN: usize = 40;
        let Some(undo) = self.host_undo.as_ref() else {
            return UndoView {
                can_undo: false,
                can_redo: false,
                undo_label: None,
                redo_label: None,
                steps: Vec::new(),
            };
        };
        let mut steps: Vec<UndoStepView> = undo
            .steps()
            .rev()
            .take(SHOWN)
            .map(|step| UndoStepView {
                id: step.id,
                label: step.label.clone(),
                author: author_word(step.author).to_owned(),
                toolpath_id: step.toolpath.map(|id| id.raw()),
            })
            .collect();
        steps.reverse();
        let redo_label = undo.next_redo().map(|step| step.label.clone());
        UndoView {
            can_undo: !steps.is_empty(),
            can_redo: redo_label.is_some(),
            undo_label: steps.last().map(|step| step.label.clone()),
            redo_label,
            steps,
        }
    }

    fn setup_views(&self) -> Vec<SetupView> {
        let session = self.controller.state().session();
        let configs = session.toolpath_configs();
        session
            .list_setups()
            .iter()
            .enumerate()
            .map(|(index, setup)| {
                let (x, y, z) = crate::state::job::SetupFrame::of(setup)
                    .effective_stock(session.stock_config());
                SetupView {
                    id: setup.id.raw(),
                    index,
                    name: setup.name.clone(),
                    toolpath_ids: setup
                        .toolpath_indices()
                        .iter()
                        .filter_map(|&i| configs.get(i).map(|tc| tc.id.raw()))
                        .collect(),
                    face_up: setup.face_up.label().to_lowercase(),
                    z_rotation: setup.z_rotation.to_key().to_owned(),
                    stock: [x, y, z],
                }
            })
            .collect()
    }

    fn toolpath_views(&self) -> Vec<ToolpathView> {
        let state = self.controller.state();
        let session = state.session();
        session
            .toolpath_configs()
            .iter()
            .enumerate()
            .map(|(index, tc)| {
                let runtime = state.gui.toolpath_rt.get(&tc.id);
                let run_state =
                    run_state_of(session, &state.gui, tc.id).unwrap_or(RunState::Disabled);
                let next = rs_cam_core::session::next_action(&run_state);
                let (reason, waits_on) = reason_of(session, index, &run_state);
                let result = runtime.and_then(|rt| rt.run.result());
                let time = self.cycle_time(tc.id);
                ToolpathView {
                    id: tc.id.raw(),
                    index,
                    setup_id: session
                        .setup_of_toolpath_id(tc.id)
                        .and_then(|i| session.list_setups().get(i))
                        .map(|setup| setup.id.raw()),
                    name: tc.name.clone(),
                    kind: tc.operation.op_type().kind_str().to_owned(),
                    kind_label: tc.operation.op_type().label().to_owned(),
                    enabled: tc.enabled,
                    tool_id: tc.tool_id.map(|id| id.raw()),
                    model_id: tc.model_id.raw(),
                    state: run_state.label().to_owned(),
                    reason,
                    waits_on,
                    next_action: match next {
                        NextAction::None => "none".to_owned(),
                        NextAction::ChooseTool
                        | NextAction::FixInputs
                        | NextAction::Generate
                        | NextAction::Regenerate
                        | NextAction::Retry => word(&next),
                    },
                    result_key: result.map(result_key),
                    revision: session.toolpath_revision_at(index),
                    locked: runtime.is_some_and(|rt| rt.locked),
                    auto_regen: runtime.is_some_and(|rt| rt.auto_regen),
                    time_s: time.as_ref().map(|time| time.seconds),
                    time_basis: time.as_ref().map(|time| time.label()),
                }
            })
            .collect()
    }

    fn edge_views(&self) -> Vec<EdgeView> {
        let session = self.controller.state().session();
        dependencies::primary_edges(session)
            .into_iter()
            .filter_map(|edge| {
                let to = edge.on?;
                Some(EdgeView {
                    from: edge.from.raw(),
                    to: to.raw(),
                    kind: match edge.kind {
                        EdgeKind::Stock => "stock",
                        EdgeKind::Regions => "regions",
                    }
                    .to_owned(),
                    state: word(&dependencies::state(&edge, session)),
                })
            })
            .collect()
    }

    fn tool_views(&self) -> Vec<ToolView> {
        self.controller
            .state()
            .session()
            .tools()
            .iter()
            .map(|tool| ToolView {
                id: tool.id.raw(),
                number: tool.tool_number,
                name: tool.name.clone(),
                kind: word(&tool.tool_type),
                kind_label: tool.tool_type.label().to_owned(),
                diameter: tool.diameter,
            })
            .collect()
    }

    fn model_views(&self) -> Vec<ModelView> {
        self.controller
            .state()
            .session()
            .models()
            .iter()
            .map(|model| ModelView {
                id: model.id.raw(),
                name: model.name.clone(),
                path: model.path.display().to_string(),
                kind: model.kind.as_ref().map(word),
                key: model
                    .mesh
                    .as_ref()
                    .map_or_else(|| arc_key(&model.items), arc_key),
                has_mesh: model.mesh.is_some() || model.enriched_mesh.is_some(),
                items: model.items.len(),
                lines: if model.items.has_drawing() {
                    Some("drawing")
                } else {
                    model.items.has_model_edges().then_some("edges")
                },
                error: model.load_error.clone(),
            })
            .collect()
    }

    fn jobs_view(&self) -> JobsView {
        use crate::controller::generate_all::Activity;
        JobsView {
            lanes: self
                .controller
                .lane_snapshots()
                .into_iter()
                .map(|lane| LaneView {
                    lane: format!("{:?}", lane.lane).to_lowercase(),
                    active: !matches!(lane.state, LaneState::Idle),
                    job: lane.current_job.clone(),
                    phase: lane.current_phase.clone(),
                    queued: lane.queue_depth,
                    elapsed_s: lane.started_at.map(|at| at.elapsed().as_secs()),
                    toolpath_id: lane.active_toolpath_id,
                })
                .collect(),
            plan: self
                .controller
                .generation_plan_progress()
                .map(|progress| PlanView {
                    done: progress.step.saturating_sub(1),
                    total: progress.of,
                    label: match &progress.activity {
                        Activity::Generating(_, name) | Activity::Simulating(_, name) => {
                            name.clone()
                        }
                    },
                    phase: if progress.is_simulating() {
                        "simulating"
                    } else {
                        "generating"
                    }
                    .to_owned(),
                    toolpath_id: match progress.activity {
                        Activity::Generating(id, _) => Some(id.raw()),
                        Activity::Simulating(..) => None,
                    },
                }),
            confirm: self
                .controller
                .pending_plan_confirm()
                .map(|confirm| ConfirmView {
                    message: confirm.message.clone(),
                    accept_label: confirm.accept_label.clone(),
                }),
        }
    }

    fn sim_view(&self) -> SimView {
        let state = self.controller.state();
        let sim = &state.simulation;
        let freshness = simulation_freshness(state.session(), sim);
        let missing_toolpath_id = match &freshness {
            SimFreshness::Ungenerated(id) => Some(id.raw()),
            SimFreshness::NoRun
            | SimFreshness::Running
            | SimFreshness::Released { .. }
            | SimFreshness::Current
            | SimFreshness::EditedSince(_) => None,
        };
        SimView {
            key: sim.results.as_ref().map(|results| arc_key(&results.mesh)),
            fresh: matches!(freshness, SimFreshness::Current),
            status: match freshness {
                SimFreshness::NoRun => "no_run",
                SimFreshness::Running | SimFreshness::Released { in_flight: true } => "running",
                SimFreshness::Released { in_flight: false } => "released",
                SimFreshness::Current => "current",
                SimFreshness::EditedSince(_) => "out_of_date",
                SimFreshness::Ungenerated(_) => "not_generated",
            }
            .to_owned(),
            missing_toolpath_id,
            total_moves: sim.total_moves(),
            total_s: sim.has_results().then(|| self.stated_run_seconds()),
            playhead: sim.playback.current_move,
        }
    }
}

/// A stable number for a notice: the time since the process started its
/// first notice clock.
pub(super) fn notice_id(created_at: std::time::Instant) -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let start = *START.get_or_init(std::time::Instant::now);
    let nanos = match created_at.checked_duration_since(start) {
        Some(after) => after.as_nanos() + 1_000_000_000_000,
        None => {
            1_000_000_000_000
                - start
                    .duration_since(created_at)
                    .as_nanos()
                    .min(999_999_999_999)
        }
    };
    u64::try_from(nanos / 1000).unwrap_or(u64::MAX)
}
