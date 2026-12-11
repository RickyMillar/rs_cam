//! Sim perf, scrub off the UI thread: the frame maps no stock.
//!
//! A backward scrub sends the start stock build to the analysis lane. These
//! tests drive [`super::step_live_stock`] (the frame-free half of
//! `update_live_sim`) and the compute drain, and compare the live stock with
//! the stock that the frame built before the move: `scrub_stock` on the
//! checkpoint, then the same forward stamps.
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::compute::simulate::{SimGroupEntry, SimToolpathEntry};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::transform::{FaceUp, SetupTransformInfo};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::session::{Command, SetStockConfigArgs};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

use crate::compute::{
    CollisionRequest, ComputeBackend, ComputeLane, ComputeMessage, ComputeRequest, LaneSnapshot,
    ScrubStockRequest, ScrubStockResult, SimulationRequest, SimulationResult,
    ThreadedComputeBackend, ToolpathSubmitOutcome,
};
use crate::controller::AppController;
use crate::state::job::{ToolConfig, ToolId, ToolType};
use crate::state::simulation::{ScrubStock, SimCheckpoint, SimulationResults};

use super::{LiveStep, step_live_stock};

/// The stock of every fixture: 20 x 10 x 8 mm at the origin.
const STOCK_X: f64 = 20.0;
const STOCK_Y: f64 = 10.0;
const STOCK_Z: f64 = 8.0;

fn stock_bbox() -> BoundingBox3 {
    BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(STOCK_X, STOCK_Y, STOCK_Z),
    }
}

/// A groove along X at `y`, `depth` mm under the top `top` of the frame.
fn groove(y: f64, top: f64, depth: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(4.0, y, top + 4.0));
    tp.feed_to(P3::new(4.0, y, top - depth), 300.0);
    for i in 1..=20 {
        tp.feed_to(P3::new(4.0 + f64::from(i) * 0.6, y, top - depth), 600.0);
    }
    tp.rapid_to(P3::new(16.0, y, top + 4.0));
    tp
}

fn entry(id: usize, tp: Toolpath) -> SimToolpathEntry {
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(id),
        name: format!("tp{id}"),
        annotated: Arc::new(AnnotatedToolpath::new(tp)),
        tool: Arc::new(build_cutter(&tool).unwrap()),
        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
        flute_count: tool.flute_count_planning(),
        tool_summary: tool.summary(),
        semantic_trace: None,
        spindle_rpm: None,
        metrics_not_applicable: false,
        drill_op: None,
        operation_config_hash: 0,
    }
}

/// A Top group of two grooves, then a second group of two grooves in the
/// setup `second`: `FaceUp::Bottom` replays in the global frame (its
/// checkpoint stock is mapped), `FaceUp::Front` replays in its own frame
/// (its checkpoint stock is a clone).
fn two_setup_request(second: FaceUp) -> SimulationRequest {
    let info = SetupTransformInfo {
        face_up: second,
        stock_x: STOCK_X,
        stock_y: STOCK_Y,
        stock_z: STOCK_Z,
        ..SetupTransformInfo::default()
    };
    let local_bbox = info.effective_stock_bbox();
    let local_top = local_bbox.max.z;
    let local_mid_y = (local_bbox.min.y + local_bbox.max.y) / 2.0;
    SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![
                SimGroupEntry {
                    toolpaths: vec![
                        entry(1, groove(3.0, STOCK_Z, 1.0)),
                        entry(2, groove(7.0, STOCK_Z, 2.0)),
                    ],
                    direction: StockCutDirection::FromTop,
                    local_stock_bbox: None,
                    local_to_global: None,
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
                SimGroupEntry {
                    toolpaths: vec![
                        entry(3, groove(local_mid_y - 1.5, local_top, 1.5)),
                        entry(4, groove(local_mid_y + 1.5, local_top, 2.5)),
                    ],
                    direction: StockCutDirection::FromTop,
                    local_stock_bbox: Some(local_bbox),
                    local_to_global: Some(info),
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
            ],
            stock_bbox: stock_bbox(),
            stock_top_z: STOCK_Z,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_model: None,
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    }
}

/// Run the simulation on a real lane and give back its answer.
fn simulate(backend: &mut ThreadedComputeBackend, second: FaceUp) -> SimulationResult {
    backend.submit_simulation(two_setup_request(second));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        for message in backend.drain_results() {
            if let ComputeMessage::Simulation(result) = message {
                return *result.unwrap_or_else(|e| panic!("the simulation failed: {e}"));
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no simulation answer in 60 s");
}

/// The view results of one simulation, as the drain builds them.
fn view_results(result: SimulationResult) -> SimulationResults {
    let SimulationResult {
        core,
        playback_data,
        ..
    } = result;
    SimulationResults {
        mesh: Arc::clone(
            &core
                .display
                .as_ref()
                .expect("a GUI run builds the display")
                .mesh,
        ),
        total_moves: core.total_moves,
        boundaries: core.boundaries.clone(),
        setup_boundaries: Vec::new(),
        checkpoints: core
            .checkpoints
            .iter()
            .enumerate()
            .map(|(i, cp)| SimCheckpoint::new(i, Arc::clone(cp)))
            .collect(),
        selected_toolpaths: None,
        playback_data,
        stock_bbox: stock_bbox(),
        cut_trace: None,
        cut_trace_path: None,
        column_grid_cell_mm: 0.5,
        prior_stocks: core.prior_stocks.clone(),
    }
}

/// Put the fixture stock on the session (through `apply`, which also
/// clears the simulation), then install `results`.
fn install<B: ComputeBackend>(controller: &mut AppController<B>, results: SimulationResults) {
    set_stock(controller);
    let session_box = controller.state().session().stock_bbox();
    assert_eq!(
        (session_box.min, session_box.max),
        (stock_bbox().min, stock_bbox().max)
    );
    controller.state_mut().simulation.results = Some(results);
}

fn set_stock<B: ComputeBackend>(controller: &mut AppController<B>) {
    let stock = StockConfig {
        x: STOCK_X,
        y: STOCK_Y,
        z: Some(STOCK_Z),
        origin_x: 0.0,
        origin_y: 0.0,
        origin_z: 0.0,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let _effects = controller
        .apply(Command::SetStockConfig(SetStockConfigArgs {
            stock: Box::new(stock),
        }))
        .expect("the stock edit applies");
}

/// Drain until the open scrub request closes.
fn pump_until_ready<B: ComputeBackend>(controller: &mut AppController<B>) {
    let start = Instant::now();
    while matches!(
        controller.state().simulation.playback.scrub_stock,
        ScrubStock::Waiting(_)
    ) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no scrub answer in 60 s"
        );
        std::thread::sleep(Duration::from_millis(2));
        controller.drain_compute_results();
    }
}

/// Move the playhead to `target` and step until the live stock is there.
fn scrub_to<B: ComputeBackend>(controller: &mut AppController<B>, target: usize) {
    controller.state_mut().simulation.playback.current_move = target;
    for _ in 0..4 {
        match step_live_stock(controller) {
            LiveStep::Waiting => pump_until_ready(controller),
            LiveStep::Stepped(_) => break,
            LiveStep::Idle => panic!("the step found nothing to do"),
        }
    }
    assert_eq!(controller.state().simulation.playback.live_sim_move, target);
}

fn assert_same_stock(got: &TriDexelStock, want: &TriDexelStock, what: &str) {
    assert_eq!(
        (got.stock_bbox.min, got.stock_bbox.max),
        (want.stock_bbox.min, want.stock_bbox.max),
        "{what}: the stock box"
    );
    assert_eq!(
        got.z_grid.cell_count(),
        want.z_grid.cell_count(),
        "{what}: the Z cell count"
    );
    assert!(
        got.z_grid.rays().eq(want.z_grid.rays()),
        "{what}: the Z rays differ"
    );
    for (axis, g, w) in [
        ("X", &got.x_grid, &want.x_grid),
        ("Y", &got.y_grid, &want.y_grid),
    ] {
        assert_eq!(g.is_some(), w.is_some(), "{what}: the {axis} grid presence");
        if let (Some(g), Some(w)) = (g, w) {
            assert!(g.rays().eq(w.rays()), "{what}: the {axis} rays differ");
        }
    }
}

/// The stock that the frame built before the move off the UI thread: the
/// checkpoint `cp` mapped on the session stock box, then entry `cp + 1`
/// stamped from its first move to `k`.
fn frame_stock_after(results: &SimulationResults, cp: usize, k: usize) -> TriDexelStock {
    let mut stock = results.checkpoints[cp]
        .core
        .scrub_stock(&stock_bbox())
        .expect("a viewer run keeps every stock");
    let next = &results.playback_data[cp + 1];
    stock.simulate_toolpath_range(&next.toolpath, next.tool.as_ref(), next.direction, 0, k);
    stock
}

/// Scrub back to a checkpoint of the second setup through the real lane.
fn scrub_back_matches_the_frame_stock(second: FaceUp) {
    let mut backend = ThreadedComputeBackend::new();
    let results = view_results(simulate(&mut backend, second));
    let lateral = results.checkpoints[2].stock_local_to_global().is_some();
    assert_eq!(
        lateral,
        second == FaceUp::Front,
        "non-vacuity: the fixture gives the frame kind it names"
    );
    let total = results.total_moves;
    let cp_end = results.boundaries[2].end_move;
    let mut controller = AppController::with_backend(backend);
    install(&mut controller, results);

    // The first frame claims the stock at the end of the run.
    scrub_to(&mut controller, total);

    // A backward scrub: the frame sends a request and keeps its stock.
    let k = 5;
    controller.state_mut().simulation.playback.current_move = cp_end + k;
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    let pb = &controller.state().simulation.playback;
    assert_eq!(
        pb.live_sim_move, total,
        "no stamp while the request is open"
    );
    assert!(pb.live_stock.is_some(), "the shown stock stays");
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    pump_until_ready(&mut controller);
    assert_eq!(controller.state().simulation.playback.live_sim_move, cp_end);
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Stepped(_)
    ));

    let state = controller.state();
    let pb = &state.simulation.playback;
    assert_eq!(pb.live_sim_move, cp_end + k);
    assert_eq!(pb.live_stock_group, Some(1));
    let want = frame_stock_after(state.simulation.results.as_ref().unwrap(), 2, k);
    assert_same_stock(pb.live_stock.as_ref().unwrap(), &want, "the scrub stock");
}

#[test]
fn a_backward_scrub_to_a_flipped_checkpoint_builds_the_frame_stock_off_the_ui_thread() {
    scrub_back_matches_the_frame_stock(FaceUp::Bottom);
}

#[test]
fn a_backward_scrub_to_a_lateral_checkpoint_builds_the_frame_stock_off_the_ui_thread() {
    scrub_back_matches_the_frame_stock(FaceUp::Front);
}

/// A backend that keeps each scrub request and sends only the answers that
/// the test puts in its outbox.
#[derive(Clone, Default)]
struct HeldScrubs {
    requests: Arc<Mutex<Vec<ScrubStockRequest>>>,
    outbox: Arc<Mutex<Vec<ComputeMessage>>>,
}

impl HeldScrubs {
    /// Build the answer of the request at `index` and put it in the outbox.
    fn answer(&self, index: usize) {
        let requests = self.requests.lock().unwrap();
        let request = &requests[index];
        let message = ComputeMessage::ScrubStock(Box::new(ScrubStockResult {
            generation: request.generation,
            stock: Ok(request
                .source
                .build()
                .expect("a viewer run keeps every stock")),
        }));
        self.outbox.lock().unwrap().push(message);
    }

    /// Put a failed build of the request at `index` in the outbox.
    fn fail(&self, index: usize) {
        let requests = self.requests.lock().unwrap();
        let message = ComputeMessage::ScrubStock(Box::new(ScrubStockResult {
            generation: requests[index].generation,
            stock: Err(crate::compute::ComputeError::Message(
                "an injected build failure".to_owned(),
            )),
        }));
        self.outbox.lock().unwrap().push(message);
    }

    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

impl ComputeBackend for HeldScrubs {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn submit_scrub_stock(&mut self, request: ScrubStockRequest) {
        self.requests.lock().unwrap().push(request);
    }
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        std::mem::take(&mut *self.outbox.lock().unwrap())
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> crate::compute::GenerationControl {
        crate::compute::GenerationControl::detached()
    }
}

/// A controller on [`HeldScrubs`] with the Top + Bottom fixture, its stock
/// claimed at the end of the run.
fn held_controller() -> (AppController<HeldScrubs>, HeldScrubs) {
    let mut lane = ThreadedComputeBackend::new();
    let results = view_results(simulate(&mut lane, FaceUp::Bottom));
    let total = results.total_moves;
    let held = HeldScrubs::default();
    let mut controller = AppController::with_backend(held.clone());
    install(&mut controller, results);
    controller.state_mut().simulation.playback.current_move = total;
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    held.answer(0);
    controller.drain_compute_results();
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Stepped(_)
    ));
    assert_eq!(controller.state().simulation.playback.live_sim_move, total);
    (controller, held)
}

/// The newest request wins: two scrubs in a row give the stock of the
/// second target, and the drain drops the answer of the first.
#[test]
fn two_scrubs_in_a_row_give_the_stock_of_the_second_target() {
    let (mut controller, held) = held_controller();
    let (total, a_target, b_target) = {
        let results = controller.state().simulation.results.as_ref().unwrap();
        (
            results.total_moves,
            results.boundaries[2].end_move + 3,
            results.boundaries[0].end_move + 4,
        )
    };

    controller.state_mut().simulation.playback.current_move = a_target;
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    controller.state_mut().simulation.playback.current_move = b_target;
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    assert_eq!(held.count(), 3, "one request per scrub");
    let ScrubStock::Waiting(open) = controller.state().simulation.playback.scrub_stock else {
        panic!("the second scrub keeps a request open");
    };

    // The answer of the first scrub arrives while the second is open.
    held.answer(1);
    controller.drain_compute_results();
    let pb = &controller.state().simulation.playback;
    assert_eq!(
        pb.scrub_stock,
        ScrubStock::Waiting(open),
        "the drain drops the answer of an old generation"
    );
    assert_eq!(pb.live_sim_move, total, "the old answer installs no stock");

    held.answer(2);
    controller.drain_compute_results();
    assert_eq!(
        controller.state().simulation.playback.scrub_stock,
        ScrubStock::Ready
    );
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Stepped(_)
    ));
    let state = controller.state();
    let pb = &state.simulation.playback;
    assert_eq!(pb.live_sim_move, b_target);
    let want = frame_stock_after(state.simulation.results.as_ref().unwrap(), 0, 4);
    assert_same_stock(pb.live_stock.as_ref().unwrap(), &want, "the second target");
}

/// A failed build holds its target: over several frames the frame sends
/// one request, keeps the stock it shows and stamps nothing. A different
/// target asks again.
#[test]
fn a_failed_scrub_build_asks_once_per_target() {
    let (mut controller, held) = held_controller();
    let (total, a_target, b_target) = {
        let results = controller.state().simulation.results.as_ref().unwrap();
        (
            results.total_moves,
            results.boundaries[2].end_move + 3,
            results.boundaries[0].end_move + 4,
        )
    };

    controller.state_mut().simulation.playback.current_move = a_target;
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    assert_eq!(held.count(), 2, "the scrub sends one request");
    held.fail(1);
    controller.drain_compute_results();
    assert!(
        matches!(
            controller.state().simulation.playback.scrub_stock,
            ScrubStock::Failed(_)
        ),
        "the failed answer holds the target"
    );

    // Several frames, and a playhead move inside the same target.
    for target in [a_target, a_target, a_target, a_target + 1] {
        controller.state_mut().simulation.playback.current_move = target;
        assert!(
            matches!(step_live_stock(&mut controller), LiveStep::Idle),
            "a failed target opens no request"
        );
        assert_eq!(held.count(), 2, "a failed target asks once");
        let pb = &controller.state().simulation.playback;
        assert_eq!(pb.live_sim_move, total, "a failed target stamps nothing");
        assert!(pb.live_stock.is_some(), "the shown stock stays");
    }

    // A different target asks again.
    controller.state_mut().simulation.playback.current_move = b_target;
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Waiting
    ));
    assert_eq!(held.count(), 3, "a different target asks again");
    held.answer(2);
    controller.drain_compute_results();
    assert!(matches!(
        step_live_stock(&mut controller),
        LiveStep::Stepped(_)
    ));
    let state = controller.state();
    let pb = &state.simulation.playback;
    assert_eq!(pb.live_sim_move, b_target);
    let want = frame_stock_after(state.simulation.results.as_ref().unwrap(), 0, 4);
    assert_same_stock(pb.live_stock.as_ref().unwrap(), &want, "the new target");
}

/// A release of the live stock (the adopt of a new result calls
/// `release_live_stock`, `release_for_new_run` calls it too), the reset of
/// the simulation (`invalidate_simulation`) and a project open (a new
/// `SimulationState`) each drop the open request; the late answer then
/// installs no stock.
#[test]
fn a_release_or_an_edit_drops_an_open_scrub_request() {
    type Drop = fn(&mut AppController<HeldScrubs>);
    let doors: [(&str, Drop); 4] = [
        ("release_live_stock", |c| {
            c.state_mut().simulation.playback.release_live_stock();
        }),
        ("release_for_new_run", |c| {
            c.state_mut().simulation.release_for_new_run();
        }),
        (
            "invalidate_simulation",
            AppController::invalidate_simulation,
        ),
        ("a project open", |c| {
            c.state_mut().simulation = crate::state::simulation::SimulationState::new();
        }),
    ];
    for (door, drop_request) in doors {
        let (mut controller, held) = held_controller();
        let target = controller
            .state()
            .simulation
            .results
            .as_ref()
            .unwrap()
            .boundaries[0]
            .end_move
            + 2;
        controller.state_mut().simulation.playback.current_move = target;
        assert!(matches!(
            step_live_stock(&mut controller),
            LiveStep::Waiting
        ));
        drop_request(&mut controller);
        let pb = &controller.state().simulation.playback;
        assert_eq!(
            pb.scrub_stock,
            ScrubStock::Ready,
            "{door}: the request goes"
        );
        assert!(pb.live_stock.is_none(), "{door}: the stock goes");

        held.answer(1);
        controller.drain_compute_results();
        let pb = &controller.state().simulation.playback;
        assert!(
            pb.live_stock.is_none(),
            "{door}: the late answer installs no stock"
        );
        assert_eq!(pb.live_stock_group, None, "{door}: no group claimed");
    }
}

/// The frame maps no stock: `app/simulation.rs` outside its test module
/// calls neither `scrub_stock(` nor `map_stock_to_global(`, and it sends
/// the request.
#[test]
fn the_frame_maps_no_stock() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/simulation.rs");
    let source = std::fs::read_to_string(path).unwrap();
    let body = source
        .split("#[cfg(test)]")
        .next()
        .expect("the file has a body");
    let code: String = body
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        code.contains("fn update_live_sim") && code.contains("request_scrub_stock("),
        "non-vacuity: the scan reads the frame code"
    );
    for token in ["scrub_stock(", "map_stock_to_global(", "from_bounds("] {
        let hits = code
            .match_indices(token)
            .filter(|(at, _)| {
                // `request_scrub_stock(` is the request, not a build.
                !code[..*at].ends_with("request_")
            })
            .count();
        assert_eq!(hits, 0, "the frame calls `{token}`");
    }
}
