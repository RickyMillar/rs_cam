//! Undo for each command, from each author (rulings D5 and D10).
//!
//! The step holds the whole project before the command
//! ([`ProjectSnapshot`]) and the view result of each toolpath. Both share
//! their large data by `Arc`.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use rs_cam_core::ToolpathId;
use rs_cam_core::session::ProjectSnapshot;

use crate::app::RsCamApp;
use crate::mcp_bridge::{CoreRequest, McpRequest, McpRequestKind, RequestAuthor};
use crate::state::runtime::{ToolpathRun, ToolpathRuntime};

/// The steps that keep their results. An older step gives the settings back
/// and asks for a new generation, so the history has a memory bound.
const STEPS_WITH_RESULTS: usize = 12;

/// The part of a toolpath's view state that an undo puts back.
#[derive(Clone)]
struct RuntimeSnapshot {
    visible: bool,
    locked: bool,
    auto_regen: bool,
    result: Option<crate::state::toolpath::ToolpathResult>,
}

/// The project and its view results at one moment.
#[derive(Clone)]
struct Moment {
    project: ProjectSnapshot,
    runtimes: HashMap<ToolpathId, RuntimeSnapshot>,
}

/// One step of the history.
#[derive(Clone)]
pub(crate) struct UndoStep {
    pub(crate) id: u64,
    pub(crate) label: String,
    pub(crate) author: RequestAuthor,
    pub(crate) toolpath: Option<ToolpathId>,
    gesture: Option<String>,
    moment: Moment,
}

/// The two stacks of the host.
pub(crate) struct HostUndo {
    done: VecDeque<UndoStep>,
    undone: Vec<UndoStep>,
    limit: usize,
    next_id: u64,
    /// The gesture of the next request from the browser.
    gesture: Option<String>,
    /// The label and the author of the request whose events are not run
    /// yet. `None` when that request made a step.
    unsettled: Option<(String, RequestAuthor)>,
}

/// What [`RsCamApp::begin_host_step`] saw before the request.
pub(crate) struct OpenStep {
    label: String,
    author: RequestAuthor,
    toolpath: Option<ToolpathId>,
    edit_counter: u64,
    notices: usize,
    /// The request opens another project: its history starts empty.
    opens_project: bool,
    moment: Moment,
}

impl HostUndo {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            done: VecDeque::new(),
            undone: Vec::new(),
            limit: limit.max(1),
            next_id: 1,
            gesture: None,
            unsettled: None,
        }
    }

    /// The request whose view events run now.
    pub(crate) fn take_unsettled(&mut self) -> Option<(String, RequestAuthor)> {
        self.unsettled.take()
    }

    /// The steps that an undo can take back, oldest first.
    pub(crate) fn steps(&self) -> impl DoubleEndedIterator<Item = &UndoStep> {
        self.done.iter()
    }

    /// The step that a redo applies.
    pub(crate) fn next_redo(&self) -> Option<&UndoStep> {
        self.undone.last()
    }

    /// Name the gesture of the next browser request. Two steps with one
    /// gesture name are one step.
    pub(crate) fn set_gesture(&mut self, gesture: Option<String>) {
        self.gesture = gesture;
    }

    fn push(&mut self, open: OpenStep) {
        let gesture = match open.author {
            RequestAuthor::User => self.gesture.take(),
            RequestAuthor::Ai => None,
        };
        self.undone.clear();
        if gesture.is_some()
            && let Some(last) = self.done.back_mut()
            && last.gesture == gesture
            && last.author == open.author
        {
            // The step keeps the project before the gesture and names the
            // last value.
            last.label = open.label;
            return;
        }
        self.done.push_back(UndoStep {
            id: self.next_id,
            label: open.label,
            author: open.author,
            toolpath: open.toolpath,
            gesture,
            moment: open.moment,
        });
        self.next_id += 1;
        while self.done.len() > self.limit {
            self.done.pop_front();
        }
        let old = self.done.len().saturating_sub(STEPS_WITH_RESULTS);
        for step in self.done.iter_mut().take(old) {
            step.moment.project.release_results();
            for runtime in step.moment.runtimes.values_mut() {
                runtime.result = None;
            }
        }
    }

    fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
        self.gesture = None;
    }
}

/// False for the reads that arrive most: they make no step, and the host
/// copies no project for them. For every other request the edit counter
/// decides.
fn can_edit(kind: &McpRequestKind) -> bool {
    !matches!(
        kind,
        McpRequestKind::ProjectSummary
            | McpRequestKind::ListToolpaths
            | McpRequestKind::ListTools
            | McpRequestKind::ListSetups
            | McpRequestKind::GetToolpathParams { .. }
            | McpRequestKind::GetOperationSchema { .. }
            | McpRequestKind::GetToolpathDiagnostics { .. }
            | McpRequestKind::GetProjectDiagnostics
            | McpRequestKind::GetSafeEnvelope { .. }
            | McpRequestKind::GetSuggestRationale { .. }
            | McpRequestKind::UiQuery(_)
            | McpRequestKind::Ui(_)
    )
}

impl RsCamApp {
    /// The project before a request. `None` when the host keeps no undo or
    /// the request cannot edit.
    pub(crate) fn begin_host_step(&self, request: &McpRequest) -> Option<OpenStep> {
        self.host_undo.as_ref()?;
        if !can_edit(&request.kind) {
            return None;
        }
        let label = match &request.kind {
            McpRequestKind::Core(core) => self.core_step_label(core),
            McpRequestKind::PlanMultitoolFinishing { .. } => Some("Plan the finish tools".into()),
            McpRequestKind::ApplyFeeds { .. } => Some("Apply feeds".into()),
            McpRequestKind::AddToolpathViaGui { operation_type, .. } => {
                Some(format!("Add {}", operation_type.label()))
            }
            McpRequestKind::ProjectSummary
            | McpRequestKind::ListToolpaths
            | McpRequestKind::ListTools
            | McpRequestKind::ListSetups
            | McpRequestKind::GetToolpathParams { .. }
            | McpRequestKind::GetOperationSchema { .. }
            | McpRequestKind::GetToolpathDiagnostics { .. }
            | McpRequestKind::GetProjectDiagnostics
            | McpRequestKind::GetGenerationDebugTrace { .. }
            | McpRequestKind::NarrateToolpath { .. }
            | McpRequestKind::RecommendClearingStrategy { .. }
            | McpRequestKind::GetSuggestRationale { .. }
            | McpRequestKind::GetSafeEnvelope { .. }
            | McpRequestKind::GetToolpathLineage { .. }
            | McpRequestKind::InspectModel
            | McpRequestKind::InspectStock
            | McpRequestKind::InspectMachine
            | McpRequestKind::InspectBrepFaces { .. }
            | McpRequestKind::SelectionStatus { .. }
            | McpRequestKind::ListModelItems(_)
            | McpRequestKind::RuleOffers { .. }
            | McpRequestKind::TabLayout { .. }
            | McpRequestKind::InspectSpans { .. }
            | McpRequestKind::LoadProject { .. }
            | McpRequestKind::ExportGcode(_)
            | McpRequestKind::PreviewTierMap { .. }
            | McpRequestKind::GenerateToolpath { .. }
            | McpRequestKind::GenerateAll { .. }
            | McpRequestKind::RunSimulation { .. }
            | McpRequestKind::CompareRestWithFresh { .. }
            | McpRequestKind::CollisionCheck { .. }
            | McpRequestKind::ReachMap { .. }
            | McpRequestKind::UiQuery(_)
            | McpRequestKind::Ui(_) => None,
        }
        .map_or_else(
            || "Edit".to_owned(),
            |text| text.trim_start_matches("MCP: ").to_owned(),
        );
        let mut step = self.open_step(label, request.author);
        step.opens_project = matches!(request.kind, McpRequestKind::LoadProject { .. });
        Some(step)
    }

    /// The label of one core request: the text of its notice, or a short
    /// text for the requests that give no notice.
    fn core_step_label(&self, request: &CoreRequest) -> Option<String> {
        if let CoreRequest::SetToolpathEnabled(param) = request {
            let session = self.controller.state().session();
            let name = &session.toolpath_configs().get(param.index)?.name;
            let word = if param.enabled { "on" } else { "off" };
            return Some(format!("Turn '{name}' {word}"));
        }
        self.core_toast_for(request).or_else(|| {
            let words = request.id().wire_name().replace('_', " ");
            let mut letters = words.chars();
            let first = letters.next()?.to_uppercase();
            Some(first.chain(letters).collect())
        })
    }

    /// Open a step for an edit that the browser sends with no MCP tool.
    pub(crate) fn open_step(&self, label: String, author: RequestAuthor) -> OpenStep {
        let state = self.controller.state();
        OpenStep {
            label,
            author,
            toolpath: None,
            edit_counter: state.gui.edit_counter,
            notices: self.controller.notifications().len(),
            opens_project: false,
            moment: self.moment(),
        }
    }

    /// Keep the step when the request changed the project.
    pub(crate) fn end_host_step(&mut self, step: Option<OpenStep>) {
        let Some(mut step) = step else {
            return;
        };
        if step.author == RequestAuthor::User {
            // The person sees the change in the page. The notice of the
            // AI act ("MCP: ..") is for the acts of the AI.
            self.controller.drop_info_notices_after(step.notices);
        }
        if self.controller.state().gui.edit_counter == step.edit_counter {
            if let Some(undo) = self.host_undo.as_mut() {
                undo.unsettled = Some((step.label, step.author));
            }
            return;
        }
        if step.opens_project {
            self.clear_host_undo();
            return;
        }
        step.toolpath = self.changed_toolpath(&step.moment);
        if let Some(undo) = self.host_undo.as_mut() {
            undo.push(step);
        }
    }

    /// The one toolpath whose inputs moved since `before`, if exactly one
    /// kept its place and changed.
    fn changed_toolpath(&self, before: &Moment) -> Option<ToolpathId> {
        let mut changed = before
            .project
            .changed_toolpaths(self.controller.state().session())
            .into_iter();
        let first = changed.next()?;
        changed.next().is_none().then_some(first)
    }

    /// Forget the history: another project is open.
    pub(crate) fn clear_host_undo(&mut self) {
        if let Some(undo) = self.host_undo.as_mut() {
            undo.clear();
        }
    }

    fn moment(&self) -> Moment {
        let state = self.controller.state();
        Moment {
            project: ProjectSnapshot::of(state.session()),
            runtimes: state
                .gui
                .toolpath_rt
                .iter()
                .map(|(id, rt)| {
                    let snapshot = RuntimeSnapshot {
                        visible: rt.visible,
                        locked: rt.locked,
                        auto_regen: rt.auto_regen,
                        result: rt.run.result().cloned(),
                    };
                    (*id, snapshot)
                })
                .collect(),
        }
    }

    /// Take the newest step back. Returns its label, or `None` when there
    /// is no step.
    pub(crate) fn host_undo_step(&mut self) -> Option<String> {
        let step = self.host_undo.as_mut()?.done.pop_back()?;
        let now = self.moment();
        let label = step.label.clone();
        self.install_moment(step.moment.clone());
        if let Some(undo) = self.host_undo.as_mut() {
            undo.undone.push(UndoStep {
                moment: now,
                ..step
            });
        }
        Some(label)
    }

    /// Apply the newest undone step again.
    pub(crate) fn host_redo_step(&mut self) -> Option<String> {
        let step = self.host_undo.as_mut()?.undone.pop()?;
        let now = self.moment();
        let label = step.label.clone();
        self.install_moment(step.moment.clone());
        if let Some(undo) = self.host_undo.as_mut() {
            undo.done.push_back(UndoStep {
                moment: now,
                ..step
            });
        }
        Some(label)
    }

    fn install_moment(&mut self, moment: Moment) {
        self.controller.stop_work_for_a_restored_project();
        let state = self.controller.state_mut();
        let session = moment.project.restore(state.session());
        state.gui.toolpath_rt = session
            .toolpath_configs()
            .iter()
            .enumerate()
            .map(|(index, tc)| {
                let mut rt = ToolpathRuntime::new(tc.operation.default_auto_regen());
                if let Some(old) = moment.runtimes.get(&tc.id) {
                    rt.visible = old.visible;
                    rt.locked = old.locked;
                    rt.auto_regen = old.auto_regen;
                    if let Some(result) = &old.result {
                        rt.run = ToolpathRun::Done(result.clone());
                    }
                }
                if session.result_at(index).is_none() && rt.auto_regen {
                    rt.stale_since = Some(Instant::now());
                }
                (tc.id, rt)
            })
            .collect();
        state.replace_session(session);
        // The selection of the desktop view can name an item that is gone.
        let _ = self
            .controller
            .state_mut()
            .set_focus(crate::state::selection::Selection::None);
        self.controller.state_mut().gui.mark_edited();
        self.controller.set_pending_upload();
    }
}
