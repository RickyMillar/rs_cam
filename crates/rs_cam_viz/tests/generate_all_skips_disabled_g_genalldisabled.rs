//! G-GENALLDISABLED — Generate All submits only ENABLED operations.
//!
//! `handle_generate_all` has two arms. The ladder arm submits
//! `generate_all_scope(..).enabled`. The arm beside it — taken whenever the
//! project holds no enabled `FromRemainingStock` op, which is most projects —
//! iterated `toolpath_configs()` and submitted every one of them, enabled or
//! not. So whether the enable toggle was honoured depended on whether the
//! project happened to contain a rest chain.
//!
//! Disabling an op promises exclusion "from generation, simulation and
//! output" (the hover of the old row controls). Core's own `generate_all` skips
//! disabled ops and `io::export::emitted_toolpaths` filters them out, so this
//! was the one surface that generated them anyway: compute-lane time spent on
//! work nothing downstream would read, and a disabled card left reading `OK`.
//!
//! Source: `planning/ui_review_2026-09-09/results/W03/support/r05_source_track.md`
//! §4 item 2 and §8.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::sync::{Arc, Mutex};

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::generation_plan::{Scope, Step, plan};
use rs_cam_core::session::{ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::compute::{
    CollisionRequest, ComputeBackend, ComputeLane, ComputeMessage, ComputeRequest,
    GenerationControl, LaneSnapshot, SimulationRequest, ToolpathSubmitOutcome,
};
use rs_cam_viz::controller::AppController;
use rs_cam_viz::state::toolpath::{StockSource, ToolpathId};
use rs_cam_viz::ui::AppEvent;

/// A backend that accepts everything and records which toolpath ids reached
/// the lane. What Generate All SUBMITS is the whole question here, so the
/// submission list is the measurement.
#[derive(Clone, Default)]
struct RecordingBackend {
    submitted: Arc<Mutex<Vec<ToolpathId>>>,
}

impl ComputeBackend for RecordingBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, request: ComputeRequest) -> ToolpathSubmitOutcome {
        self.submitted
            .lock()
            .expect("submission log")
            .push(request.viz.toolpath_id);
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        Vec::new()
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> GenerationControl {
        GenerationControl::detached()
    }
}

/// One Face op that is Ready. S11 (`74af0f8e1`, operator ruling
/// 2026-10-23) left the feeds of a default op unset, and W2c (`14285edf6`)
/// makes an automatic plan step skip an op that is not ready, so the
/// fixture states the fixed pre-S11 values through `fill_unset`.
fn toolpath(id: usize, enabled: bool) -> ToolpathConfig {
    let mut operation = OperationConfig::new_default(OperationType::Face);
    rs_cam_core::compute::fixture_values::fill_unset(&mut operation);
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(id),
        name: format!("Op {id}"),
        enabled,
        operation,
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
        model_id: rs_cam_core::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        rest_analysis: Default::default(),
        stock_source: StockSource::Fresh,
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        planner_origin: None,
    }
}

/// Three ops, the middle one disabled, and no rest chain anywhere — the arm
/// that used to ignore `enabled`.
fn controller_with_a_disabled_op() -> (AppController<RecordingBackend>, Arc<Mutex<Vec<ToolpathId>>>)
{
    let backend = RecordingBackend::default();
    let log = Arc::clone(&backend.submitted);
    let mut controller = AppController::with_backend(backend);
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    // S11 (`74af0f8e1`): the default stock has no thickness, and a stock
    // with no thickness makes every op Not ready, so the fixture states the
    // fixed fixture thickness.
    let mut stock = rs_cam_core::compute::StockConfig::default();
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock).tool(tool);
    for (id, enabled) in [(0, true), (1, false), (2, true)] {
        let _ = builder
            .add_toolpath(0, toolpath(id, enabled))
            .expect("add op");
    }
    controller.state.replace_session(builder.build());
    (controller, log)
}

/// THE sentry. The disabled op must not reach the compute lane. Pre-fix the
/// log reads `[0, 1, 2]`.
///
/// W1 split the measurement in two, because the plan submits ONE step at a
/// time and this backend never answers: the WALK is what names every
/// operation Generate All will submit, and the lane log is what proves the
/// walk really drives the lane. The enable filter now has one owner,
/// `rs_cam_core::session::generation_plan::plan`, and both halves read it.
#[test]
fn generate_all_without_a_chain_submits_only_enabled_ops() {
    let (mut controller, log) = controller_with_a_disabled_op();

    controller.handle_internal_event(AppEvent::GenerateAll);

    let generates: Vec<ToolpathId> = plan(controller.state.session(), Scope::Project)
        .into_iter()
        .filter_map(|step| match step {
            Step::Generate { toolpath, .. } => Some(toolpath),
            Step::Simulate { .. } => None,
        })
        .collect();
    assert_eq!(
        generates,
        vec![ToolpathId::from_raw(0), ToolpathId::from_raw(2)],
        "the walk holds exactly the enabled ops, in plan order"
    );

    let submitted = log.lock().expect("submission log").clone();
    assert!(
        !submitted.contains(&ToolpathId::from_raw(1)),
        "a disabled operation must not be generated: {submitted:?}"
    );
    assert_eq!(
        submitted,
        vec![ToolpathId::from_raw(0)],
        "the plan submits its first step and waits for the completion: \
         {submitted:?}"
    );
    assert!(
        controller.drain_events().is_empty(),
        "no plan step hands off through the event queue"
    );
}

/// A project with nothing enabled says so rather than firing a Generate All
/// that submits nothing. The ladder arm already did this; the other arm was
/// silent.
#[test]
fn generate_all_with_nothing_enabled_tells_the_operator() {
    let backend = RecordingBackend::default();
    let log = Arc::clone(&backend.submitted);
    let mut controller = AppController::with_backend(backend);
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut builder = ProjectSessionBuilder::new().tool(tool);
    let _ = builder.add_toolpath(0, toolpath(0, false)).expect("add op");
    controller.state.replace_session(builder.build());

    controller.handle_internal_event(AppEvent::GenerateAll);
    for event in controller.drain_events() {
        controller.handle_internal_event(event);
    }

    assert!(
        log.lock().expect("submission log").is_empty(),
        "nothing enabled means nothing submitted"
    );
    assert!(
        controller
            .active_notifications()
            .any(|n| n.message.contains("No enabled toolpaths")),
        "the operator must be told why Generate All did nothing"
    );
}
