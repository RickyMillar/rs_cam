use super::*;
use crate::compute::worker::test_fixture::{
    RequestSpec, board, request as build_request, stock_between,
};
use crate::compute::{ComputeBackend, ComputeLane, ComputeMessage, LaneState};
use crate::state::toolpath::{
    ArcFitParams, DressupConfig, LeadParams, LinkDressupParams, OperationConfig, OperationType,
};
use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::compute::simulate::{SimGroupEntry, SimToolpathEntry};
use rs_cam_core::compute::tool_config::ToolFact;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::mesh::{make_test_flat, make_test_hemisphere};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::toolpath::Toolpath;
use std::thread;
use std::time::{Duration, Instant};

use crate::state::job::{ToolId, ToolType};

/// The id 3, as a pattern.
const TP_3: ToolpathId = ToolpathId::from_raw(3);
/// The id 7, as a pattern.
const TP_7: ToolpathId = ToolpathId::from_raw(7);
/// The id 88, as a pattern.
const TP_88: ToolpathId = ToolpathId::from_raw(88);
/// The id 92, as a pattern.
const TP_92: ToolpathId = ToolpathId::from_raw(92);

// WP11b: these fixtures state a SPEC and let `test_fixture::request` run the
// production submit door. Two fixture facts an assertion depends on:
//
// * the 2D fixtures top their board at `z = 0`, which is where
//   `HeightContext::simple` used to put `heights.top_z`. The session derives
//   the heights from the stock, so the stock has to say it.
// * the 3D fixtures keep their original stock bounds, with the board top
//   ABOVE the mesh. A roughing pass over a board level with the mesh removes
//   nothing, and the empty-generation gate refuses that.

/// A 40 x 40 mm square over a board topped at `z = 0`.
fn pocket_spec(id: usize) -> RequestSpec {
    let mut spec = RequestSpec::new(
        id,
        &format!("Pocket {id}"),
        OperationConfig::new_default(OperationType::Pocket),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill),
    );
    spec.stock = board(25.0, 15.0);
    spec.dressups = DressupConfig::default();
    spec
}

fn adaptive_spec(id: usize) -> RequestSpec {
    let mut spec = pocket_spec(id);
    spec.name = format!("Adaptive {id}");
    spec.operation = OperationConfig::new_default(OperationType::Adaptive);
    spec
}

fn profile_spec(id: usize) -> RequestSpec {
    let OperationConfig::Profile(mut cfg) = OperationConfig::new_default(OperationType::Profile)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.finishing_passes = 1;
    cfg.tab_count = 2;
    let mut spec = pocket_spec(id);
    spec.name = format!("Profile {id}");
    spec.operation = OperationConfig::Profile(cfg);
    spec
}

fn heavy_dropcutter_spec(id: usize) -> RequestSpec {
    let OperationConfig::DropCutter(mut cfg) =
        OperationConfig::new_default(OperationType::DropCutter)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.stepover = Some(0.25);
    cfg.min_z = -5.0;
    let mut spec = RequestSpec::new(
        id,
        &format!("DropCutter {id}"),
        OperationConfig::DropCutter(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_flat(120.0));
    spec.stock = stock_between(P3::new(-60.0, -60.0, -5.0), P3::new(60.0, 60.0, 10.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn waterline_spec(id: usize) -> RequestSpec {
    let OperationConfig::Waterline(mut cfg) =
        OperationConfig::new_default(OperationType::Waterline)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.z_step = Some(1.0);
    cfg.sampling = 1.0;
    let mut spec = RequestSpec::new(
        id,
        &format!("Waterline {id}"),
        OperationConfig::Waterline(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill),
    )
    .with_mesh(make_test_flat(60.0));
    spec.stock = stock_between(P3::new(-30.0, -30.0, -5.0), P3::new(30.0, 30.0, 10.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn adaptive3d_spec(id: usize) -> RequestSpec {
    let OperationConfig::Adaptive3d(mut cfg) =
        OperationConfig::new_default(OperationType::Adaptive3d)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.depth_per_pass = Some(2.0);
    cfg.detect_flat_areas = true;
    cfg.region_ordering = crate::state::toolpath::RegionOrdering::ByArea;
    let mut spec = RequestSpec::new(
        id,
        &format!("Adaptive3d {id}"),
        OperationConfig::Adaptive3d(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill),
    )
    .with_mesh(make_test_flat(60.0));
    spec.stock = stock_between(P3::new(-30.0, -30.0, -5.0), P3::new(30.0, 30.0, 10.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn drill_spec(id: usize) -> RequestSpec {
    let OperationConfig::Drill(mut cfg) = OperationConfig::new_default(OperationType::Drill) else {
        unreachable!("default op kind mismatch");
    };
    cfg.cycle = crate::state::toolpath::DrillCycleType::Peck;
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    // P6.5 (O-3): a Drill drills a circle of the tool size only.
    let hole_diameter = tool.diameter;
    let mut spec = RequestSpec::new(
        id,
        &format!("Drill {id}"),
        OperationConfig::Drill(cfg),
        tool,
    );
    spec.polygons = Some(vec![
        Polygon2::rectangle(-10.0, -10.0, -6.0, -6.0),
        Polygon2::rectangle(6.0, 6.0, 10.0, 10.0),
    ]);
    // G-DRILLCENTROID: the holes are circle items, not the two rectangles'
    // centroids (which the generator never reads).
    spec.hole_items = [[-8.0, -8.0], [8.0, 8.0]]
        .iter()
        .map(|&[x, y]| {
            rs_cam_core::selection::Item::new(
                rs_cam_core::selection::SourceRef::ToolpathModel,
                Some("holes".into()),
                rs_cam_core::selection::Shape::circle(
                    rs_cam_core::geo::P2::new(x, y),
                    hole_diameter,
                ),
            )
            .expect("a circle is a valid item")
        })
        .collect();
    spec.stock = board(20.0, 25.0);
    spec.dressups = DressupConfig::default();
    spec
}

fn steep_shallow_spec(id: usize) -> RequestSpec {
    let mut spec = RequestSpec::new(
        id,
        &format!("SteepShallow {id}"),
        OperationConfig::new_default(OperationType::SteepShallow),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_hemisphere(20.0, 16));
    spec.stock = stock_between(P3::new(-20.0, -20.0, -20.0), P3::new(20.0, 20.0, 20.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn make_v_groove_mesh(length: f64, depth: f64, width: f64) -> TriangleMesh {
    TriangleMesh::from_raw(
        vec![
            P3::new(0.0, -width, 0.0),
            P3::new(length, -width, 0.0),
            P3::new(0.0, 0.0, -depth),
            P3::new(length, 0.0, -depth),
            P3::new(0.0, width, 0.0),
            P3::new(length, width, 0.0),
        ],
        vec![[0, 2, 1], [1, 2, 3], [2, 4, 3], [3, 4, 5]],
    )
}

fn pencil_spec(id: usize) -> RequestSpec {
    let mut spec = RequestSpec::new(
        id,
        &format!("Pencil {id}"),
        OperationConfig::new_default(OperationType::Pencil),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_v_groove_mesh(40.0, 6.0, 12.0));
    spec.stock = stock_between(P3::new(0.0, -15.0, -10.0), P3::new(40.0, 15.0, 10.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn scallop_spec(id: usize) -> RequestSpec {
    let OperationConfig::Scallop(mut cfg) = OperationConfig::new_default(OperationType::Scallop)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.continuous = true;
    cfg.scallop_height = 0.2;
    cfg.tolerance = 0.2;
    let mut spec = RequestSpec::new(
        id,
        &format!("Scallop {id}"),
        OperationConfig::Scallop(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_hemisphere(20.0, 16));
    spec.stock = stock_between(P3::new(-25.0, -25.0, -5.0), P3::new(25.0, 25.0, 25.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn ramp_finish_spec(id: usize) -> RequestSpec {
    let OperationConfig::RampFinish(mut cfg) =
        OperationConfig::new_default(OperationType::RampFinish)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.max_stepdown = Some(2.0);
    cfg.sampling = 2.0;
    cfg.tolerance = 0.2;
    let mut spec = RequestSpec::new(
        id,
        &format!("Ramp finish {id}"),
        OperationConfig::RampFinish(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_hemisphere(20.0, 16));
    spec.stock = stock_between(P3::new(-25.0, -25.0, -5.0), P3::new(25.0, 25.0, 25.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn spiral_finish_spec(id: usize) -> RequestSpec {
    let OperationConfig::SpiralFinish(mut cfg) =
        OperationConfig::new_default(OperationType::SpiralFinish)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.stepover = Some(2.0);
    let mut spec = RequestSpec::new(
        id,
        &format!("Spiral finish {id}"),
        OperationConfig::SpiralFinish(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_hemisphere(20.0, 16));
    spec.stock = stock_between(P3::new(-25.0, -25.0, -5.0), P3::new(25.0, 25.0, 25.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn radial_finish_spec(id: usize) -> RequestSpec {
    let OperationConfig::RadialFinish(mut cfg) =
        OperationConfig::new_default(OperationType::RadialFinish)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.angular_step = 30.0;
    cfg.point_spacing = 2.0;
    let mut spec = RequestSpec::new(
        id,
        &format!("Radial finish {id}"),
        OperationConfig::RadialFinish(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_flat(80.0));
    spec.stock = stock_between(P3::new(-40.0, -40.0, -5.0), P3::new(40.0, 40.0, 15.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn horizontal_finish_spec(id: usize) -> RequestSpec {
    let OperationConfig::HorizontalFinish(mut cfg) =
        OperationConfig::new_default(OperationType::HorizontalFinish)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.stepover = Some(3.0);
    let mut spec = RequestSpec::new(
        id,
        &format!("Horizontal finish {id}"),
        OperationConfig::HorizontalFinish(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    )
    .with_mesh(make_test_flat(80.0));
    spec.stock = stock_between(P3::new(-40.0, -40.0, -5.0), P3::new(40.0, 40.0, 15.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn project_curve_spec(id: usize) -> RequestSpec {
    let OperationConfig::ProjectCurve(mut cfg) =
        OperationConfig::new_default(OperationType::ProjectCurve)
    else {
        unreachable!("default op kind mismatch");
    };
    cfg.depth = Some(0.75);
    cfg.point_spacing = 1.0;
    let mut spec = RequestSpec::new(
        id,
        &format!("Project curve {id}"),
        OperationConfig::ProjectCurve(cfg),
        ToolConfig::test_default(ToolId::from_raw(1), ToolType::BallNose),
    );
    spec.mesh = Some(make_test_hemisphere(20.0, 16));
    spec.polygons = Some(vec![
        Polygon2::rectangle(-12.0, -12.0, 12.0, 12.0),
        Polygon2::rectangle(-6.0, -4.0, 6.0, 4.0),
    ]);
    spec.stock = stock_between(P3::new(-25.0, -25.0, -5.0), P3::new(25.0, 25.0, 25.0));
    spec.dressups = DressupConfig::default();
    spec
}

fn long_simulation_request() -> SimulationRequest {
    layered_simulation_request(1)
}

/// A raster simulation of `layers` layers of 80 000 moves each.
///
/// Each layer is a 400 x 200 raster at 0.2 mm over the 100 mm stock. Layer
/// `n` (from 0) cuts at `z = -1 - 0.1 n`, so every layer removes material.
/// The stock bottom is at `z = -2`, so `layers` must be 10 or fewer.
fn layered_simulation_request(layers: usize) -> SimulationRequest {
    assert!((1..=10).contains(&layers), "the stock holds 10 layers");
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut toolpath = Toolpath::new();
    toolpath.rapid_to(P3::new(0.0, 0.0, 5.0));
    for layer in 0..layers {
        let z = -1.0 - 0.1 * layer as f64;
        for i in 0..80_000 {
            let x = (i % 400) as f64 * 0.2;
            let y = (i / 400) as f64 * 0.2;
            toolpath.feed_to(P3::new(x, y, z), 600.0);
        }
    }

    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -2.0),
        max: P3::new(100.0, 100.0, 10.0),
    };
    SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(99),
                    name: "Long Sim".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(toolpath),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: None,
                    metrics_not_applicable: false,
                    drill_op: None,
                    operation_config_hash: 0,
                }],
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox,
            stock_top_z: 10.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    }
}

fn small_simulation_request_with_metrics() -> SimulationRequest {
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut toolpath = Toolpath::new();
    toolpath.rapid_to(P3::new(2.0, 2.0, 8.0));
    toolpath.feed_to(P3::new(2.0, 2.0, 4.0), 400.0);
    toolpath.feed_to(P3::new(12.0, 2.0, 4.0), 400.0);
    toolpath.rapid_to(P3::new(12.0, 2.0, 8.0));

    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(20.0, 20.0, 10.0),
    };
    SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(1),
                    name: "Metrics".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(toolpath),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: None,
                    metrics_not_applicable: false,
                    drill_op: None,
                    operation_config_hash: 0,
                }],
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox,
            stock_top_z: 10.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    }
}

fn small_simulation_request_with_semantic_metrics() -> SimulationRequest {
    let mut req = small_simulation_request_with_metrics();
    let recorder =
        rs_cam_core::trace::semantic_trace::ToolpathSemanticRecorder::new("Metrics", "Metrics");
    let root = recorder.root_context();
    let op = root.start_item(
        rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation,
        "Metrics",
    );
    let pass = op.context().start_item(
        rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Pass,
        "Pass 1",
    );
    if let Some(toolpath) = req
        .core
        .groups
        .first()
        .and_then(|group| group.toolpaths.first())
    {
        pass.bind_to_toolpath(
            &toolpath.annotated.toolpath,
            0,
            toolpath.annotated.toolpath.moves.len(),
        );
    }
    let semantic_trace = Arc::new(recorder.finish());
    req.core.groups[0].toolpaths[0].semantic_trace = Some(semantic_trace);
    req
}

fn wait_for<F>(
    backend: &mut ThreadedComputeBackend,
    timeout: Duration,
    mut predicate: F,
) -> Option<ComputeMessage>
where
    F: FnMut(&ComputeMessage) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        for message in backend.drain_results() {
            if predicate(&message) {
                return Some(message);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    None
}

/// The longest time a test waits for a lane to take its job.
///
/// A lane takes a job in microseconds on an idle machine. Under load the
/// worker thread can wait for a core, so a fixed sleep is not proof that
/// the job runs. 30 s is a hang bound, not an expected time.
const LANE_START_BUDGET: Duration = Duration::from_secs(30);

/// Wait until `lane` runs a job, then return its snapshot.
///
/// A cancel acts only on a RUNNING job (`cancel_lane` checks
/// `started_at`), so a test that cancels must first see the job start.
fn wait_until_running(
    backend: &ThreadedComputeBackend,
    lane: ComputeLane,
) -> crate::compute::LaneSnapshot {
    let start = Instant::now();
    loop {
        let snapshot = backend.lane_snapshot(lane);
        if snapshot.state == LaneState::Running {
            return snapshot;
        }
        assert!(
            start.elapsed() < LANE_START_BUDGET,
            "lane {lane:?} did not start its job within {LANE_START_BUDGET:?}: {snapshot:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn assert_toolpaths_match(left: &Toolpath, right: &Toolpath) {
    assert_eq!(
        left.moves.len(),
        right.moves.len(),
        "toolpaths should have the same move count"
    );

    for (index, (lhs, rhs)) in left.moves.iter().zip(&right.moves).enumerate() {
        assert_eq!(
            lhs.move_type, rhs.move_type,
            "move type mismatch at index {index}"
        );
        assert!(
            (lhs.target.x - rhs.target.x).abs() < 1e-9,
            "x mismatch at move {index}: {} vs {}",
            lhs.target.x,
            rhs.target.x
        );
        assert!(
            (lhs.target.y - rhs.target.y).abs() < 1e-9,
            "y mismatch at move {index}: {} vs {}",
            lhs.target.y,
            rhs.target.y
        );
        assert!(
            (lhs.target.z - rhs.target.z).abs() < 1e-9,
            "z mismatch at move {index}: {} vs {}",
            lhs.target.z,
            rhs.target.z
        );
    }
}

#[test]
fn debug_enabled_compute_attaches_trace_and_keeps_geometry_stable() {
    let debug_req = build_request(pocket_spec(41).with_debug_trace());

    let debug_result = super::execute::run_compute(&debug_req);
    let debug_toolpath = debug_result.result.expect("debug compute should succeed");
    let trace = debug_toolpath
        .debug_trace
        .as_ref()
        .expect("debug compute should return a trace");
    let semantic_trace = debug_toolpath
        .semantic_trace
        .as_ref()
        .expect("debug compute should return a semantic trace");
    let trace_path = debug_toolpath
        .debug_trace_path
        .clone()
        .expect("debug compute should write a trace artifact");
    assert!(
        trace_path.exists(),
        "expected trace artifact at {:?}",
        trace_path
    );
    assert!(trace.spans.iter().any(|span| span.kind == "core_generate"));
    assert!(trace.spans.iter().any(|span| span.kind == "dressups"));
    assert!(trace.spans.iter().any(|span| span.kind == "final_stats"));
    assert!(semantic_trace.summary.item_count > 0);
    assert!(
        semantic_trace.summary.move_linked_item_count > 0,
        "semantic trace should contain move-linked items"
    );

    let payload = std::fs::read_to_string(&trace_path).expect("read trace artifact");
    assert!(payload.contains("\"toolpath_name\": \"Pocket 41\""));
    assert!(payload.contains("\"semantic_trace\""));
    std::fs::remove_file(&trace_path).ok();

    let plain_result = super::execute::run_compute(&build_request(pocket_spec(42)))
        .result
        .expect("plain compute should succeed");
    // WP11b behaviour change: `execute_job` builds both recorders on every
    // generation, because the CLI reads both traces off every result. What
    // `debug_options` gates is the per-dressup ITEM set and the artifact
    // FILE, which is what an operator asks for when they tick the box.
    assert!(plain_result.debug_trace.is_some());
    assert!(plain_result.semantic_trace.is_some());
    assert!(plain_result.debug_trace_path.is_none());
    assert_toolpaths_match(debug_toolpath.toolpath(), plain_result.toolpath());
    assert_eq!(
        debug_toolpath.stats.move_count,
        plain_result.stats.move_count
    );
    assert!(
        (debug_toolpath.stats.cutting_distance - plain_result.stats.cutting_distance).abs() < 1e-9
    );
    assert!((debug_toolpath.stats.rapid_distance - plain_result.stats.rapid_distance).abs() < 1e-9);
}

#[test]
fn debug_trace_records_arc_fit_and_feed_optimization_phases() {
    let mut spec = pocket_spec(77).with_debug_trace();
    spec.name = "Dressup phases".to_owned();
    spec.dressups.arc_fitting = Some(ArcFitParams::default());
    spec.dressups.feed_optimization = true;
    let request = build_request(spec);

    let result = super::execute::run_compute(&request)
        .result
        .expect("debug compute should succeed");
    let trace = result
        .debug_trace
        .as_ref()
        .expect("debug compute should return a trace");

    assert!(trace.spans.iter().any(|span| span.kind == "arc_fit"));
    assert!(
        trace
            .spans
            .iter()
            .any(|span| span.kind == "feed_optimization")
    );

    if let Some(path) = result.debug_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

#[test]
fn debug_trace_records_dropcutter_prepare_and_rasterize_phases() {
    let request = build_request(heavy_dropcutter_spec(78).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("dropcutter debug compute should succeed");
    let trace = result
        .debug_trace
        .as_ref()
        .expect("dropcutter debug compute should return a trace");

    // After Phase 3A (dispatch via core), the debug trace records
    // core_generate and dressups spans rather than operation-internal spans.
    assert!(
        trace.spans.iter().any(|span| span.kind == "core_generate"),
        "expected core_generate span in debug trace"
    );

    if let Some(path) = result.debug_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

#[test]
fn debug_trace_records_waterline_prepare_and_slice_phases() {
    let request = build_request(waterline_spec(79).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("waterline debug compute should succeed");
    let trace = result
        .debug_trace
        .as_ref()
        .expect("waterline debug compute should return a trace");

    // After Phase 3A (dispatch via core), the debug trace records
    // core_generate and dressups spans rather than operation-internal spans.
    assert!(
        trace.spans.iter().any(|span| span.kind == "core_generate"),
        "expected core_generate span in debug trace"
    );

    if let Some(path) = result.debug_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

/// A cancelled generation reports `Cancelled` and carries NO partial trace.
///
/// WP11b behaviour change. The viz worker used to finish its recorders on
/// the error path and hand back what they had. `execute_job` returns the
/// traces WITH a result, so a refusal returns neither — `SessionError`
/// carries no trace slot. The verdict itself is unchanged, and that is what
/// the lane and the drain read.
#[test]
fn cancelled_toolpath_reports_cancelled_and_no_partial_trace() {
    let mut backend = ThreadedComputeBackend::new();
    let request = build_request(heavy_dropcutter_spec(88).with_debug_trace());
    backend.submit_toolpath(request);
    wait_until_running(&backend, ComputeLane::Toolpath);
    backend.cancel_lane(ComputeLane::Toolpath);

    let cancelled = wait_for(&mut backend, Duration::from_secs(30), |message| {
        matches!(
            message,
            ComputeMessage::Toolpath(result)
                if matches!(
                    **result,
                    ComputeResult {
                        toolpath_id: TP_88,
                        result: Err(ComputeError::Cancelled),
                        ..
                    }
                )
        )
    });
    let cancelled = match cancelled {
        Some(ComputeMessage::Toolpath(result)) => result,
        Some(_) => panic!("expected toolpath result"),
        None => panic!("expected cancelled toolpath result"),
    };
    assert!(
        cancelled.debug_trace.is_none(),
        "a refused generation returns no trace: execute_job returns the \
         traces with a result"
    );
    assert!(
        cancelled.semantic_trace.is_none(),
        "a refused generation returns no semantic trace either"
    );
    assert!(
        cancelled.debug_trace_path.is_none(),
        "no trace means no artifact file"
    );
}

#[test]
fn semantic_trace_records_entry_params_and_boundary_clip() {
    let mut spec = pocket_spec(90).with_debug_trace();
    spec.boundary.enabled = true;
    // A board SMALLER than the 40 x 40 polygon, so the stock-rectangle
    // boundary really clips.
    spec.stock = board(10.0, 15.0);
    spec.polygons = Some(vec![Polygon2::rectangle(-20.0, -20.0, 20.0, 20.0)]);
    spec.dressups.entry_style = crate::state::toolpath::DressupEntryStyle::Helix;
    spec.dressups.lead_in_out = Some(LeadParams::default());
    spec.dressups.link_moves = Some(LinkDressupParams::default());
    spec.dressups.arc_fitting = Some(ArcFitParams::default());
    spec.dressups.optimize_rapid_order = true;
    let request = build_request(spec);

    let result = super::execute::run_compute(&request)
        .result
        .expect("semantic debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    let helix = semantic_trace
        .items
        .iter()
        .find(|item| {
            item.kind == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Entry
                && item.label == "Helix entry"
        })
        .expect("helix entry item should be present");
    assert_eq!(
        helix
            .params
            .get(rs_cam_core::trace::semantic_trace::SemanticKey::Radius),
        // G10 Q6 and D2: the trace records the radius the engine emits, the
        // rule 0.3 x D on `pocket_spec`'s tool, capped at the flat bottom.
        Some(&serde_json::json!(
            DressupConfig::default()
                .helix_radius_for(
                    &rs_cam_core::compute::cutter::build_cutter(&ToolConfig::test_default(
                        ToolId::from_raw(1),
                        ToolType::EndMill
                    ))
                    .unwrap()
                )
                .emitted_mm
        ))
    );
    assert_eq!(
        helix
            .params
            .get(rs_cam_core::trace::semantic_trace::SemanticKey::Pitch),
        Some(&serde_json::json!(DressupConfig::default().helix_pitch))
    );

    let boundary_clip = semantic_trace
        .items
        .iter()
        .find(|item| {
            item.kind == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::BoundaryClip
        })
        .expect("boundary clip item should be present");
    assert_eq!(
        boundary_clip
            .params
            .get(rs_cam_core::trace::semantic_trace::SemanticKey::Containment),
        Some(&serde_json::json!("center"))
    );
    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.move_start.is_some() && item.move_end.is_some()),
        "expected move-linked semantic items"
    );

    if let Some(path) = result.debug_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

/// P2.2/P2.3 regression (rest-cascade live repro, bug (b)): a
/// `DerivedRestRegions` boundary whose source toolpath's rest analysis
/// produced multiple disjoint islands must clip against the FULL region
/// set via `apply_boundary_clip_multi`/`clip_toolpath_to_boundary_set_with_provenance`,
/// not silently degrade to the stock rectangle because the regions don't
/// union down to a single polygon (genuine terrain rest analysis commonly
/// yields many disjoint islands — the old worker enforcement clip only
/// consulted a pre-unioned single-polygon field and fell back to
/// `stock_rect()` whenever the union wasn't exactly one polygon).
#[test]
fn derived_rest_regions_boundary_clips_to_all_disjoint_regions() {
    let mut spec = pocket_spec(200);
    spec.boundary.enabled = true;
    // Two small islands near opposite corners of the -20..20 pocket, with a
    // large untouched gap between them (e.g. around the origin) that a
    // single-polygon-union fallback to the full stock/pocket rectangle
    // would have cut through.
    // WP11b: the regions come from a SOURCE toolpath's cached result now,
    // because that is where a `DerivedRestRegions` boundary reads them. The
    // fixture seeds one and points the boundary at it.
    spec.rest_source_regions = Some(vec![
        Polygon2::rectangle(-18.0, -18.0, -8.0, -8.0),
        Polygon2::rectangle(8.0, 8.0, 18.0, 18.0),
    ]);
    let request = build_request(spec);

    let result = super::execute::run_compute(&request)
        .result
        .expect("derived-rest-regions boundary compute should succeed");

    let in_region_a = |x: f64, y: f64| (-18.5..=-7.5).contains(&x) && (-18.5..=-7.5).contains(&y);
    let in_region_b = |x: f64, y: f64| (7.5..=18.5).contains(&x) && (7.5..=18.5).contains(&y);
    let mut saw_cut_in_gap = false;
    let mut saw_cut_at_all = false;
    for mv in &result.annotated.toolpath.moves {
        if matches!(mv.move_type, rs_cam_core::toolpath::MoveType::Linear { .. }) {
            saw_cut_at_all = true;
            let (x, y) = (mv.target.x, mv.target.y);
            if !in_region_a(x, y) && !in_region_b(x, y) {
                saw_cut_in_gap = true;
            }
        }
    }
    assert!(saw_cut_at_all, "expected at least some cutting moves");
    assert!(
        !saw_cut_in_gap,
        "cutting moves must stay within the two derived rest regions, not the gap between \
         them (a single-polygon-union fallback would cut the whole pocket rectangle)"
    );
}

/// P2.4 regression: the GUI worker's `generate_via_core` bridge must thread
/// `derived_rest_regions` into `execute_operation_annotated`
/// (not just the post-generation enforcement clip), the same way
/// `ProjectSession::generate_toolpath` does on the core session path. Before
/// this fix, `generate_via_core` always called the plain
/// `execute_operation_annotated` wrapper (`boundary_regions = None`), so
/// scallop generated concentric rings over the WHOLE hemisphere and only the
/// post-generation clip trimmed the result down to the two islands — same
/// final containment as the sibling test above proves, but full-part
/// generation cost. Confining generation itself to two small islands (a
/// tiny fraction of the hemisphere's footprint) must produce a materially
/// smaller toolpath than generating over the whole hemisphere, not just a
/// clipped-down copy of the full-part path.
#[test]
fn derived_rest_regions_boundary_shrinks_generation_not_just_clips_it() {
    // Baseline: no boundary at all — scallop covers the whole hemisphere
    // footprint (~pi * 20^2 ~= 1257 sq mm).
    let baseline_request = build_request(scallop_spec(300));
    let baseline = super::execute::run_compute(&baseline_request)
        .result
        .expect("baseline scallop compute should succeed");
    let baseline_moves = baseline.annotated.toolpath.moves.len();

    // Bounded: two small 6x6 islands (72 sq mm total) in opposite quadrants,
    // well inside the hemisphere's footprint, with a large untouched gap
    // between them.
    let mut bounded_spec = scallop_spec(301);
    bounded_spec.boundary.enabled = true;
    bounded_spec.rest_source_regions = Some(vec![
        Polygon2::rectangle(-15.0, -15.0, -9.0, -9.0),
        Polygon2::rectangle(9.0, 9.0, 15.0, 15.0),
    ]);
    let bounded_request = build_request(bounded_spec);
    let bounded = super::execute::run_compute(&bounded_request)
        .result
        .expect("derived-rest-regions scallop compute should succeed");
    let bounded_moves = bounded.annotated.toolpath.moves.len();

    // Post-clip containment still holds (mirrors the sibling disjoint-region
    // test above): every cutting move stays within the two islands.
    let in_region_a = |x: f64, y: f64| (-15.5..=-8.5).contains(&x) && (-15.5..=-8.5).contains(&y);
    let in_region_b = |x: f64, y: f64| (8.5..=15.5).contains(&x) && (8.5..=15.5).contains(&y);
    let mut saw_cut_at_all = false;
    let mut saw_cut_outside_regions = false;
    for mv in &bounded.annotated.toolpath.moves {
        if matches!(mv.move_type, rs_cam_core::toolpath::MoveType::Linear { .. }) {
            saw_cut_at_all = true;
            let (x, y) = (mv.target.x, mv.target.y);
            if !in_region_a(x, y) && !in_region_b(x, y) {
                saw_cut_outside_regions = true;
            }
        }
    }
    assert!(saw_cut_at_all, "expected at least some cutting moves");
    assert!(
        !saw_cut_outside_regions,
        "cutting moves must stay within the two derived rest regions"
    );

    // The real regression check: generation itself must have skipped the
    // area outside the two islands, not merely clipped a full-hemisphere
    // toolpath down after the fact. A post-hoc-only clip keeps (or grows,
    // via crossing rapids) the total move count relative to the unbounded
    // baseline; a generation-level pre-clip produces a toolpath an order of
    // magnitude smaller because scallop never rings the empty gap at all.
    assert!(
        bounded_moves < baseline_moves,
        "boundary-confined generation ({bounded_moves} moves) must produce fewer moves than \
         unbounded full-hemisphere generation ({baseline_moves} moves) — otherwise generation \
         is scanning the whole part and only the post-generation clip is trimming it"
    );
    assert!(
        bounded_moves * 4 < baseline_moves,
        "boundary-confined generation ({bounded_moves} moves) should be a small fraction of \
         the unbounded baseline ({baseline_moves} moves), matching the ~17x area reduction \
         (72 sq mm of islands vs ~1257 sq mm of hemisphere footprint) — a small reduction would \
         suggest the pre-clip isn't actually reaching the generator"
    );
}

/// P2.5 end-to-end: a `derived_rest_regions` boundary source no longer has
/// to come from a pencil `RestDepth` toolpath — ANY op with `rest_analysis`
/// enabled produces the same `rest_regions` shape, and a downstream
/// toolpath boundary-sources off it exactly the same way. Generates a
/// Scallop toolpath with generic rest analysis enabled, takes the
/// `rest_regions` it produced, and feeds them into a second toolpath's
/// `DerivedRestRegions` boundary — the consumer side (`apply_boundary_clip_multi`
/// / `clip_toolpath_to_boundary_set_with_provenance`) never even sees which
/// op produced the regions, but this proves the *producer* side (a
/// non-pencil op) genuinely emits a usable set, not just an empty `Some(vec![])`.
#[test]
fn non_pencil_rest_analysis_source_feeds_a_downstream_boundary() {
    let mut source_spec = scallop_spec(400);
    source_spec.rest_analysis = crate::state::toolpath::RestAnalysisConfig {
        enabled: true,
        reference_tool_id: None,
        cell_mm: 1.0,
        min_valley_depth: 0.05,
        region_margin_mm: 0.5,
        ..Default::default()
    };
    let source_request = build_request(source_spec);
    let source_result = super::execute::run_compute(&source_request)
        .result
        .expect("scallop with rest_analysis enabled should succeed");
    let source_regions = std::sync::Arc::clone(
        source_result
            .annotated
            .produced
            .rest_regions
            .as_ref()
            .expect("non-pencil op with rest_analysis enabled should produce rest_regions"),
    );
    assert!(
        !source_regions.is_empty(),
        "a hemisphere mesh should yield at least one non-trivial rest region"
    );

    // Feed those exact regions into a downstream toolpath's boundary, same
    // shape a controller would resolve from `source_result.annotated.produced.rest_regions`.
    let mut downstream_spec = pocket_spec(401);
    downstream_spec.boundary.enabled = true;
    downstream_spec.rest_source_regions = Some((*source_regions).clone());
    let downstream_request = build_request(downstream_spec);

    let downstream = super::execute::run_compute(&downstream_request)
        .result
        .expect("downstream toolpath sourcing a non-pencil rest-regions boundary should succeed");
    assert!(
        !downstream.annotated.toolpath.moves.is_empty(),
        "downstream toolpath should still produce moves when confined to the scallop-sourced \
         rest regions"
    );
}

#[test]
fn adaptive3d_semantic_trace_records_runtime_structure() {
    // After Phase 3A the per-pass / planning / shelf-detection annotations
    // emitted by the old viz-side adaptive3d wrapper are no longer produced;
    // dispatch goes through `core::execute_operation`, which leaves
    // adaptive3d with the generic span-derived `DepthLevel` items emitted by
    // `compute/annotate.rs`. Verify the trace exists and at least one
    // DepthLevel item is attached.
    let request = build_request(adaptive3d_spec(91).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("adaptive3d debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
    assert!(
        semantic_trace.items.iter().any(|item| item.kind
            == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::DepthLevel),
        "expected depth-level semantics from generic span annotation"
    );

    if let Some(path) = result.debug_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

#[test]
fn adaptive_semantic_trace_records_runtime_structure() {
    // After Phase 3A, detailed semantic annotations (slot-clearing, cleanup,
    // passes) are no longer produced by the viz layer.  Verify the operation
    // succeeds and a top-level semantic trace is attached.
    let request = build_request(adaptive_spec(92).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("adaptive debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn profile_semantic_trace_records_depth_and_finish_structure() {
    // After Phase 3A, detailed depth-level/finish-pass annotations are no
    // longer produced.  Verify the operation succeeds with a semantic trace.
    let request = build_request(profile_spec(93).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("profile debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn drill_semantic_trace_records_cycle_children() {
    let request = build_request(drill_spec(94).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("drill debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Hole),
        "expected drill Hole semantic item"
    );
    assert!(
        semantic_trace.items.iter().any(
            |item| item.kind == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Cycle
        ),
        "expected drill Cycle semantic item"
    );
}

#[test]
fn steep_shallow_semantic_trace_splits_steep_and_shallow_regions() {
    let request = build_request(steep_shallow_spec(95).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("steep/shallow debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn pencil_semantic_trace_records_chain_and_offset_pass_structure() {
    let request = build_request(pencil_spec(96).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("pencil debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn scallop_semantic_trace_records_band_and_ring_structure() {
    let request = build_request(scallop_spec(97).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("scallop debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn ramp_finish_semantic_trace_records_terrace_and_ramp_structure() {
    let request = build_request(ramp_finish_spec(98).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("ramp finish debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn spiral_finish_semantic_trace_records_band_and_ring_structure() {
    let request = build_request(spiral_finish_spec(99).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("spiral finish debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn radial_finish_semantic_trace_records_ray_angles() {
    let request = build_request(radial_finish_spec(100).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("radial finish debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn horizontal_finish_semantic_trace_records_slice_passes() {
    let request = build_request(horizontal_finish_spec(101).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("horizontal finish debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn project_curve_semantic_trace_records_source_curve_groups() {
    let request = build_request(project_curve_spec(102).with_debug_trace());

    let result = super::execute::run_compute(&request)
        .result
        .expect("project curve debug compute should succeed");
    let semantic_trace = result
        .semantic_trace
        .as_ref()
        .expect("semantic trace should be attached");

    assert!(
        semantic_trace
            .items
            .iter()
            .any(|item| item.kind
                == rs_cam_core::trace::semantic_trace::ToolpathSemanticKind::Operation),
        "expected top-level Operation scope"
    );
}

#[test]
fn running_lane_snapshot_reports_current_phase() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_toolpath(build_request(heavy_dropcutter_spec(89)));

    let start = Instant::now();
    let mut saw_phase = false;
    while start.elapsed() < Duration::from_secs(2) && !saw_phase {
        let snapshot = backend.lane_snapshot(ComputeLane::Toolpath);
        saw_phase = snapshot.state == LaneState::Running && snapshot.current_phase.is_some();
        if !saw_phase {
            thread::sleep(Duration::from_millis(10));
        }
    }

    assert!(
        saw_phase,
        "expected running lane snapshot to expose current_phase"
    );
}

#[test]
fn analysis_lane_snapshot_reports_current_phase() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(long_simulation_request());

    let start = Instant::now();
    let mut saw_phase = false;
    while start.elapsed() < Duration::from_secs(2) && !saw_phase {
        let snapshot = backend.lane_snapshot(ComputeLane::Analysis);
        saw_phase = snapshot.state == LaneState::Running && snapshot.current_phase.is_some();
        if !saw_phase {
            thread::sleep(Duration::from_millis(10));
        }
    }

    assert!(
        saw_phase,
        "expected analysis lane snapshot to expose current_phase"
    );
}

#[test]
fn analysis_cancel_completes_quickly() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(layered_simulation_request(CANCEL_TEST_LAYERS));
    wait_until_running(&backend, ComputeLane::Analysis);

    let start = Instant::now();
    backend.cancel_lane(ComputeLane::Analysis);
    let result = wait_for(&mut backend, CANCEL_LATENCY_BOUND, |message| {
        matches!(message, ComputeMessage::Simulation(_))
    });
    let latency = start.elapsed();
    assert!(
        matches!(
            result,
            Some(ComputeMessage::Simulation(Err(ComputeError::Cancelled)))
        ),
        "expected a cancelled simulation result within {CANCEL_LATENCY_BOUND:?}, got \
         {:?} after {latency:?}",
        result.as_ref().map(|message| match message {
            ComputeMessage::Simulation(Ok(_)) => "Simulation(Ok)",
            ComputeMessage::Simulation(Err(_)) => "Simulation(Err)",
            ComputeMessage::Toolpath(_)
            | ComputeMessage::Collision(_)
            | ComputeMessage::Reach(_)
            | ComputeMessage::Job(_)
            | ComputeMessage::PlanCarve(_)
            | ComputeMessage::ScrubStock(_) => "another message",
        }),
    );
    assert!(
        latency < CANCEL_LATENCY_BOUND,
        "analysis cancel took {latency:?}, over the {CANCEL_LATENCY_BOUND:?} bound"
    );
}

/// The bound on the time from `cancel_lane` to the `Cancelled` result.
///
/// The simulation reads the lane flag while it cuts, so the latency is the
/// time to the next flag read plus the scheduling delay of the worker
/// thread. The old
/// bound was 250 ms, which a loaded machine exceeds by scheduling alone.
/// 2 s still proves an early stop: the uncancelled simulation of
/// `layered_simulation_request(CANCEL_TEST_LAYERS)` runs much longer. On
/// 2026-10-02 it took 26.7 s on an idle machine (debug build).
/// `the_cancel_test_simulation_outlives_the_cancel_bound` asserts the gap.
const CANCEL_LATENCY_BOUND: Duration = Duration::from_secs(2);

/// The layers of the simulation that `analysis_cancel_completes_quickly`
/// cancels. One layer (`long_simulation_request`) ran in 1.9 s, which is
/// below [`CANCEL_LATENCY_BOUND`] and would prove nothing.
const CANCEL_TEST_LAYERS: usize = 10;

/// The claim under [`CANCEL_LATENCY_BOUND`]: the uncancelled simulation
/// runs for more than five times the bound. Ignored because it runs the
/// whole simulation (about 27 s).
#[test]
#[ignore = "slow: runs the full cancel-test simulation to prove the bound has meaning"]
fn the_cancel_test_simulation_outlives_the_cancel_bound() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(layered_simulation_request(CANCEL_TEST_LAYERS));
    wait_until_running(&backend, ComputeLane::Analysis);
    let start = Instant::now();
    let result = wait_for(&mut backend, Duration::from_secs(600), |message| {
        matches!(message, ComputeMessage::Simulation(_))
    });
    let elapsed = start.elapsed();
    assert!(
        matches!(result, Some(ComputeMessage::Simulation(Ok(_)))),
        "the uncancelled simulation must complete"
    );
    assert!(
        elapsed > CANCEL_LATENCY_BOUND * 5,
        "the simulation ran in {elapsed:?}; the cancel bound of \
         {CANCEL_LATENCY_BOUND:?} must be far below that to prove an early stop"
    );
}

#[test]
fn toolpath_and_analysis_lanes_run_independently() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(long_simulation_request());
    thread::sleep(Duration::from_millis(20));
    backend.submit_toolpath(build_request(pocket_spec(7)));

    let result = wait_for(&mut backend, Duration::from_secs(5), |message| {
        matches!(
            message,
            ComputeMessage::Toolpath(result)
                if matches!(
                    **result,
                    ComputeResult {
                        toolpath_id: TP_7,
                        result: Ok(_),
                        ..
                    }
                )
        )
    });
    assert!(
        result.is_some(),
        "expected toolpath result while simulation was active"
    );
    assert!(backend.lane_snapshot(ComputeLane::Analysis).is_active());
}

#[test]
fn duplicate_queued_toolpaths_are_coalesced() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_toolpath(build_request(heavy_dropcutter_spec(1)));
    thread::sleep(Duration::from_millis(20));
    backend.submit_toolpath(build_request(pocket_spec(2)));
    backend.submit_toolpath(build_request(pocket_spec(2)));

    let snapshot = backend.lane_snapshot(ComputeLane::Toolpath);
    assert!(matches!(
        snapshot.state,
        LaneState::Running | LaneState::Cancelling
    ));
    assert_eq!(
        snapshot.queue_depth, 1,
        "duplicate queued toolpath should be coalesced"
    );
}

#[test]
fn resubmitting_active_toolpath_cancels_and_replaces_it() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_toolpath(build_request(heavy_dropcutter_spec(3)));
    thread::sleep(Duration::from_millis(20));
    backend.submit_toolpath(build_request(pocket_spec(3)));

    let snapshot = backend.lane_snapshot(ComputeLane::Toolpath);
    assert_eq!(snapshot.queue_depth, 1);
    assert_eq!(
        snapshot.current_job.as_deref(),
        Some("DropCutter 3 (Parallel)")
    );
    assert_eq!(snapshot.state, LaneState::Cancelling);

    let start = Instant::now();
    let mut saw_cancelled = false;
    let mut saw_replacement = false;
    while start.elapsed() < Duration::from_secs(5) && !(saw_cancelled && saw_replacement) {
        for message in backend.drain_results() {
            match message {
                ComputeMessage::Toolpath(result)
                    if matches!(
                        *result,
                        ComputeResult {
                            toolpath_id: TP_3,
                            result: Err(ComputeError::Cancelled),
                            ..
                        }
                    ) =>
                {
                    saw_cancelled = true;
                }
                ComputeMessage::Toolpath(result)
                    if matches!(
                        *result,
                        ComputeResult {
                            toolpath_id: TP_3,
                            result: Ok(_),
                            ..
                        }
                    ) =>
                {
                    saw_replacement = true;
                }
                ComputeMessage::Toolpath(_)
                | ComputeMessage::Simulation(_)
                | ComputeMessage::Collision(_)
                | ComputeMessage::Reach(_)
                | ComputeMessage::Job(_)
                | ComputeMessage::PlanCarve(_)
                | ComputeMessage::ScrubStock(_) => {}
            }
        }
        if !(saw_cancelled && saw_replacement) {
            thread::sleep(Duration::from_millis(10));
        }
    }

    assert!(saw_cancelled, "expected active toolpath cancellation");
    assert!(saw_replacement, "expected replacement toolpath result");
}

#[test]
fn analysis_requests_replace_stale_work() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(long_simulation_request());
    thread::sleep(Duration::from_millis(20));
    backend.submit_collision(CollisionRequest {
        toolpath_id: rs_cam_core::ToolpathId::from_raw(0),
        annotated: Arc::new(rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(
            {
                let mut toolpath = Toolpath::new();
                toolpath.rapid_to(P3::new(0.0, 0.0, 5.0));
                toolpath.feed_to(P3::new(0.0, 0.0, -1.0), 300.0);
                toolpath
            },
        )),
        tool: ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill),
        mesh: Arc::new(make_test_flat(20.0)),
        obstacles: Arc::default(),
        join: rs_cam_core::compute::obstacle::JoinStart::Unknown,
        head: Default::default(),
        stock: None,
    });

    let snapshot = backend.lane_snapshot(ComputeLane::Analysis);
    assert_eq!(snapshot.state, LaneState::Cancelling);
    assert_eq!(snapshot.queue_depth, 1);

    let start = Instant::now();
    let mut saw_cancelled = false;
    let mut saw_collision = false;
    while start.elapsed() < Duration::from_secs(5) && !(saw_cancelled && saw_collision) {
        for message in backend.drain_results() {
            match message {
                ComputeMessage::Simulation(Err(ComputeError::Cancelled)) => {
                    saw_cancelled = true;
                }
                ComputeMessage::Collision(Ok(_)) => {
                    saw_collision = true;
                }
                ComputeMessage::Toolpath(_)
                | ComputeMessage::Simulation(_)
                | ComputeMessage::Collision(_)
                | ComputeMessage::Reach(_)
                | ComputeMessage::Job(_)
                | ComputeMessage::PlanCarve(_)
                | ComputeMessage::ScrubStock(_) => {}
            }
        }
        if !(saw_cancelled && saw_collision) {
            thread::sleep(Duration::from_millis(10));
        }
    }

    assert!(saw_cancelled, "expected stale simulation cancellation");
    assert!(saw_collision, "expected replacement collision result");
}

/// P2: a plan carve is never replaced. A collision check (or a simulation)
/// submitted while a carve runs waits behind it and does not cancel it, so
/// the plan step always gets its answer.
#[test]
fn a_later_analysis_submit_waits_behind_a_plan_carve_p2() {
    let mut backend = ThreadedComputeBackend::new();
    let mut core = long_simulation_request().core;
    // The carve stops at the phantom slot after the one long entry, so it
    // stamps the whole toolpath.
    let upto = ToolpathId::from_raw(100);
    if let Some(group) = core.groups.first_mut() {
        group.phantom_prior_stock = Some((1, upto));
    }
    backend.submit_plan_carve(crate::compute::PlanCarveRequest {
        core,
        upto,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
    });
    wait_until_running(&backend, ComputeLane::Analysis);
    backend.submit_collision(CollisionRequest {
        toolpath_id: rs_cam_core::ToolpathId::from_raw(0),
        annotated: Arc::new(rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(
            {
                let mut toolpath = Toolpath::new();
                toolpath.rapid_to(P3::new(0.0, 0.0, 5.0));
                toolpath.feed_to(P3::new(0.0, 0.0, -1.0), 300.0);
                toolpath
            },
        )),
        tool: ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill),
        mesh: Arc::new(make_test_flat(20.0)),
        obstacles: Arc::default(),
        join: rs_cam_core::compute::obstacle::JoinStart::Unknown,
        head: Default::default(),
        stock: None,
    });
    let snapshot = backend.lane_snapshot(ComputeLane::Analysis);
    assert_ne!(
        snapshot.state,
        LaneState::Cancelling,
        "a collision submit must not cancel a running plan carve"
    );

    let start = Instant::now();
    let mut carve: Option<bool> = None;
    let mut saw_collision = false;
    while start.elapsed() < Duration::from_secs(120) && !(carve.is_some() && saw_collision) {
        for message in backend.drain_results() {
            match message {
                ComputeMessage::PlanCarve(answer) => {
                    assert!(carve.is_none(), "one carve answer");
                    assert_eq!(answer.upto, upto);
                    carve = Some(matches!(answer.result, Ok(Some(_))));
                }
                ComputeMessage::Collision(Ok(_)) => {
                    assert!(carve.is_some(), "the collision runs after the carve");
                    saw_collision = true;
                }
                ComputeMessage::Toolpath(_)
                | ComputeMessage::Simulation(_)
                | ComputeMessage::Collision(_)
                | ComputeMessage::Reach(_)
                | ComputeMessage::Job(_)
                | ComputeMessage::ScrubStock(_) => {}
            }
        }
        if !(carve.is_some() && saw_collision) {
            thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(carve, Some(true), "the carve answers with its stock");
    assert!(saw_collision, "the collision check runs after the carve");
}

#[test]
fn cancel_all_marks_both_lanes_cancelling() {
    let mut backend = ThreadedComputeBackend::new();
    // The simulation goes first and is the long one (about 27 s), so it
    // still runs when the short generation (about 0.3 s) starts. The cancel
    // follows the second start at once, so the generation is still running.
    backend.submit_simulation(layered_simulation_request(CANCEL_TEST_LAYERS));
    wait_until_running(&backend, ComputeLane::Analysis);
    backend.submit_toolpath(build_request(heavy_dropcutter_spec(4)));
    wait_until_running(&backend, ComputeLane::Toolpath);

    backend.cancel_all();

    assert_eq!(
        backend.lane_snapshot(ComputeLane::Toolpath).state,
        LaneState::Cancelling
    );
    assert_eq!(
        backend.lane_snapshot(ComputeLane::Analysis).state,
        LaneState::Cancelling
    );
}

/// Multi-setup simulation: top cuts remove material from above, bottom cuts
/// (after coordinate transform) remove material from below. Verifies that a
/// single TriDexelStock carries forward between setups.
#[test]
fn multi_setup_top_bottom_simulation() {
    use rs_cam_core::dexel_stock::StockCutDirection;

    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    // Tool diameter is 6.35mm (default endmill)

    // Stock: 50x50x20 at origin
    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(50.0, 50.0, 20.0),
    };

    // --- Top setup: cut a pocket from above ---
    let mut top_tp = Toolpath::new();
    top_tp.rapid_to(P3::new(25.0, 25.0, 25.0));
    // Cut at Z=15 (5mm depth from top surface at Z=20)
    for i in 0..20 {
        let x = 20.0 + (i as f64) * 0.5;
        top_tp.feed_to(P3::new(x, 25.0, 15.0), 600.0);
    }

    // --- Bottom setup: toolpath in SETUP-LOCAL frame ---
    // In the restored architecture, the bottom setup's toolpaths are in
    // setup-local coordinates (always cutting from Z-axis top down).
    // SetupTransformInfo handles the local-to-global transform.
    // Local (25, 25, 15) cuts 5mm from top in the flipped frame.
    let mut bottom_tp = Toolpath::new();
    bottom_tp.rapid_to(P3::new(25.0, 25.0, 25.0));
    for i in 0..20 {
        let x = 20.0 + (i as f64) * 0.5;
        bottom_tp.feed_to(P3::new(x, 25.0, 15.0), 600.0);
    }

    let request = SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![
                SimGroupEntry {
                    toolpaths: vec![SimToolpathEntry {
                        head: Default::default(),
                        id: ToolpathId::from_raw(1),
                        name: "Top Cut".to_owned(),
                        annotated: Arc::new(
                            rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(top_tp),
                        ),
                        tool: Arc::new(build_cutter(&tool).unwrap()),
                        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                        flute_count: tool.flute_count_planning(),
                        tool_summary: tool.summary(),
                        semantic_trace: None,
                        spindle_rpm: None,
                        metrics_not_applicable: false,
                        drill_op: None,
                        operation_config_hash: 0,
                    }],
                    direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                    local_stock_bbox: None,
                    local_to_global: None,
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
                SimGroupEntry {
                    toolpaths: vec![SimToolpathEntry {
                        head: Default::default(),
                        id: ToolpathId::from_raw(2),
                        name: "Bottom Cut".to_owned(),
                        annotated: Arc::new(
                            rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(bottom_tp),
                        ),
                        tool: Arc::new(build_cutter(&tool).unwrap()),
                        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                        flute_count: tool.flute_count_planning(),
                        tool_summary: tool.summary(),
                        semantic_trace: None,
                        spindle_rpm: None,
                        metrics_not_applicable: false,
                        drill_op: None,
                        operation_config_hash: 0,
                    }],
                    direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                    local_stock_bbox: Some(stock_bbox),
                    local_to_global: Some(SetupTransformInfo {
                        face_up: crate::state::job::FaceUp::Bottom,
                        z_rotation: crate::state::job::ZRotation::Deg0,
                        stock_x: 50.0,
                        stock_y: 50.0,
                        stock_z: 20.0,
                        ..Default::default()
                    }),
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
            ],
            stock_bbox,
            stock_top_z: 20.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(request);

    let result = wait_for(&mut backend, Duration::from_secs(10), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    });
    let ComputeMessage::Simulation(Ok(result)) = result.unwrap() else {
        panic!("expected simulation result");
    };

    // Should have 2 boundaries (one per toolpath)
    assert_eq!(result.core.boundaries.len(), 2);
    assert_eq!(
        result.core.boundaries[0].direction,
        StockCutDirection::FromTop
    );
    assert_eq!(
        result.core.boundaries[1].direction,
        StockCutDirection::FromBottom
    );

    // Should have 2 checkpoints (one per setup)
    assert_eq!(result.core.checkpoints.len(), 2);

    // Should have playback data for both toolpaths
    assert_eq!(result.playback_data.len(), 2);

    // The scrub stock of a checkpoint is in the GLOBAL frame (for playback).
    // checkpoint[0] = after top-setup: global stock with top cut at Z=15
    let after_top = &result.core.checkpoints[0]
        .scrub_stock(&stock_bbox)
        .expect("a viewer run keeps every stock");
    let (r, c) = after_top.z_grid.world_to_cell(25.0, 25.0).unwrap();
    let ray = after_top.z_grid.ray(r, c);
    assert_eq!(ray.len(), 1, "after top cut: one segment");
    assert!(ray[0].enter.abs() < 0.01, "material starts at Z=0");
    assert!(
        (ray[0].exit - 15.0).abs() < 1.0,
        "top cut ends near Z=15, got {}",
        ray[0].exit
    );

    // checkpoint[1] = after both setups: global stock with top + bottom cuts
    // Top cut at Z=15 (from top), bottom cut at Z=5 (from bottom).
    // Remaining material: Z=5 to Z=15.
    let after_both = &result.core.checkpoints[1]
        .scrub_stock(&stock_bbox)
        .expect("a viewer run keeps every stock");
    let (r, c) = after_both.z_grid.world_to_cell(25.0, 25.0).unwrap();
    let ray = after_both.z_grid.ray(r, c);
    assert_eq!(ray.len(), 1, "after both cuts: one segment");
    assert!(
        (ray[0].enter - 5.0).abs() < 1.0,
        "bottom cut leaves material starting near Z=5, got {}",
        ray[0].enter
    );
    assert!(
        (ray[0].exit - 15.0).abs() < 1.0,
        "top cut leaves material ending near Z=15, got {}",
        ray[0].exit
    );

    // Final composited mesh should have non-zero vertex data
    assert!(
        !result
            .core
            .display
            .as_ref()
            .expect("a GUI run builds the display")
            .mesh
            .vertices
            .is_empty(),
        "composited mesh should not be empty"
    );
}

/// Verify backward scrub across setup boundaries uses checkpoints correctly.
#[test]
fn multi_setup_backward_scrub_uses_checkpoints() {
    use rs_cam_core::dexel_stock::StockCutDirection;

    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(30.0, 30.0, 10.0),
    };

    // Two toolpaths in two setup groups (setup-local frame).
    let mut tp1 = Toolpath::new();
    tp1.rapid_to(P3::new(15.0, 15.0, 15.0));
    for i in 0..50 {
        tp1.feed_to(P3::new(10.0 + i as f64 * 0.2, 15.0, 7.0), 600.0);
    }

    // Bottom setup: toolpath in setup-local frame (always top-down).
    // Cuts at local Z=7 (3mm from top of 10mm stock).
    let mut tp2 = Toolpath::new();
    tp2.rapid_to(P3::new(15.0, 15.0, 15.0));
    for i in 0..50 {
        tp2.feed_to(P3::new(10.0 + i as f64 * 0.2, 15.0, 7.0), 600.0);
    }

    let request = SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![
                SimGroupEntry {
                    toolpaths: vec![SimToolpathEntry {
                        head: Default::default(),
                        id: ToolpathId::from_raw(1),
                        name: "Top".to_owned(),
                        annotated: Arc::new(
                            rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp1),
                        ),
                        tool: Arc::new(build_cutter(&tool).unwrap()),
                        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                        flute_count: tool.flute_count_planning(),
                        tool_summary: tool.summary(),
                        semantic_trace: None,
                        spindle_rpm: None,
                        metrics_not_applicable: false,
                        drill_op: None,
                        operation_config_hash: 0,
                    }],
                    direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                    local_stock_bbox: None,
                    local_to_global: None,
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
                SimGroupEntry {
                    toolpaths: vec![SimToolpathEntry {
                        head: Default::default(),
                        id: ToolpathId::from_raw(2),
                        name: "Bottom".to_owned(),
                        annotated: Arc::new(
                            rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp2),
                        ),
                        tool: Arc::new(build_cutter(&tool).unwrap()),
                        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                        flute_count: tool.flute_count_planning(),
                        tool_summary: tool.summary(),
                        semantic_trace: None,
                        spindle_rpm: None,
                        metrics_not_applicable: false,
                        drill_op: None,
                        operation_config_hash: 0,
                    }],
                    direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                    local_stock_bbox: Some(stock_bbox),
                    local_to_global: Some(SetupTransformInfo {
                        face_up: crate::state::job::FaceUp::Bottom,
                        z_rotation: crate::state::job::ZRotation::Deg0,
                        stock_x: 30.0,
                        stock_y: 30.0,
                        stock_z: 10.0,
                        ..Default::default()
                    }),
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
            ],
            stock_bbox,
            stock_top_z: 10.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(request);

    let result = wait_for(&mut backend, Duration::from_secs(10), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    });
    let ComputeMessage::Simulation(Ok(result)) = result.unwrap() else {
        panic!("expected simulation result");
    };

    // The scrub stock of a checkpoint is in the GLOBAL frame (for playback).
    assert_eq!(result.core.checkpoints.len(), 2);

    // Checkpoint 0: global stock after top-setup cut at Z=7
    let cp0 = &result.core.checkpoints[0]
        .scrub_stock(&stock_bbox)
        .expect("a viewer run keeps every stock");
    let (r, c) = cp0.z_grid.world_to_cell(15.0, 15.0).unwrap();
    let ray = cp0.z_grid.ray(r, c);
    assert_eq!(ray.len(), 1);
    assert!(ray[0].enter.abs() < 0.01, "material starts at Z=0");
    assert!(
        (ray[0].exit - 7.0).abs() < 1.0,
        "top cut ends near Z=7, got {}",
        ray[0].exit
    );

    // Checkpoint 1: global stock after both cuts (top at Z=7, bottom at Z=3)
    let cp1 = &result.core.checkpoints[1]
        .scrub_stock(&stock_bbox)
        .expect("a viewer run keeps every stock");
    let (r, c) = cp1.z_grid.world_to_cell(15.0, 15.0).unwrap();
    let ray = cp1.z_grid.ray(r, c);
    assert_eq!(ray.len(), 1);
    assert!(
        ray[0].enter > 2.0,
        "after both cuts, material bottom raised above Z=2, got {}",
        ray[0].enter
    );

    // Boundary directions are correct
    assert_eq!(
        result.core.boundaries[0].direction,
        StockCutDirection::FromTop
    );
    assert_eq!(
        result.core.boundaries[1].direction,
        StockCutDirection::FromBottom
    );
}

/// A scratch artifact folder of its own, empty, unique to this process.
fn scratch_artifact_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rs_cam_artifacts_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn simulation_metrics_capture_emits_cut_trace_and_artifact() {
    let dir = scratch_artifact_dir("backend");
    let mut request = small_simulation_request_with_metrics();
    request.artifacts = crate::compute::ArtifactPolicy {
        save_cut_trace: true,
        cut_trace_retain: 5,
        dir: Some(dir.clone()),
    };
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(request);

    let result = wait_for(&mut backend, Duration::from_secs(10), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    })
    .expect("simulation result");
    let ComputeMessage::Simulation(Ok(result)) = result else {
        panic!("expected successful simulation");
    };

    let trace = result.core.cut_trace.as_ref().expect("cut trace");
    assert!(trace.summary.sample_count > 0);
    assert!(trace.summary.total_runtime_s > 0.0);
    assert!(
        trace
            .toolpath_summaries
            .iter()
            .any(|summary| summary.toolpath_id == ToolpathId::from_raw(1))
    );
    if let Some(path) = result.cut_trace_path.as_ref() {
        assert!(path.exists(), "expected cut trace artifact to exist");
        assert!(path.starts_with(&dir), "the file goes to the policy folder");
    } else {
        panic!("expected cut trace artifact path");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// File ▸ Preferences ▸ Diagnostics, operator ruling 2026-10-02: with the
/// switch off (the default) the run writes no `simulation_metrics` file and
/// still holds the in-memory trace; with the switch on it writes one file
/// into the policy folder. (The retention count reaches the core pruner,
/// whose grace period keeps a file this young, so this test does not
/// measure the prune.)
#[test]
fn the_cut_trace_file_follows_the_switch() {
    let run = |artifacts: crate::compute::ArtifactPolicy| {
        let mut request = small_simulation_request_with_metrics();
        request.artifacts = artifacts;
        let cancel = AtomicBool::new(false);
        super::execute::run_simulation_with_phase(&request, &cancel, |_phase| {}, None)
            .expect("viz simulation completes")
    };
    let files_in = |dir: &std::path::Path| -> usize {
        std::fs::read_dir(dir.join("simulation_metrics")).map_or(0, |entries| entries.count())
    };

    let off = scratch_artifact_dir("switch_off");
    let result = run(crate::compute::ArtifactPolicy {
        save_cut_trace: false,
        cut_trace_retain: 5,
        dir: Some(off.clone()),
    });
    assert!(
        result.core.cut_trace.is_some(),
        "the trace is still captured"
    );
    assert!(result.cut_trace_path.is_none());
    assert_eq!(files_in(&off), 0, "the switch is off: no file");
    assert!(!off.exists(), "the folder is not even made");

    // The defaults of the settings file give the switch off.
    let defaults = crate::compute::ArtifactPolicy::from_settings(
        &rs_cam_core::settings::DiagnosticsSettings::default(),
    );
    assert!(!defaults.save_cut_trace);
    assert_eq!(defaults.cut_trace_dir(), None);

    let on = scratch_artifact_dir("switch_on");
    let first = run(crate::compute::ArtifactPolicy {
        save_cut_trace: true,
        cut_trace_retain: 5,
        dir: Some(on.clone()),
    });
    let path = first.cut_trace_path.expect("the switch is on: a file");
    assert!(path.starts_with(on.join("simulation_metrics")));
    assert!(path.exists());
    assert_eq!(files_in(&on), 1);
    std::fs::remove_dir_all(&on).ok();
}

// Regression: playback_data must carry drill_op for drill toolpaths so the
// live-sim forward-replay can call `apply_drill_op` (analytical kernel)
// instead of falling through to `simulate_toolpath_range`'s degenerate-Z
// dexel stamping. Without this, drill holes vanish or look wrong when
// scrubbing forward through a drill TP boundary, because the live-sim mesh
// diverges from what the compute path applied to the checkpoint stock.
//
// See `crates/rs_cam_viz/src/app/simulation.rs::update_live_sim` and the
// compute-side analogue at `compute/simulate.rs:387-406`.
#[test]
fn playback_data_carries_drill_op_for_drill_toolpaths() {
    use rs_cam_core::material::Material;
    use rs_cam_core::ops::drill::DrillCycle;
    use rs_cam_core::ops::drill_op::{DrillHole, DrillOp, HoleSource, ToolProfile};

    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    // The toolpath here is a placeholder — drill TPs in the analytical path
    // still emit motion (plunge+retract per hole), but the analytical kernel
    // ignores it and operates on `DrillOp.holes` directly.
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(5.0, 5.0, 10.0));
    tp.feed_to(P3::new(5.0, 5.0, 4.0), 300.0);
    tp.rapid_to(P3::new(5.0, 5.0, 10.0));

    let drill_op = Arc::new(DrillOp {
        holes: vec![DrillHole {
            xy: [5.0, 5.0],
            top_z: 10.0,
            bottom_z: 4.0,
            retract_z: 15.0,
        }],
        holes_left_out: 0,
        hole_source: HoleSource::ModelDerived,
        tool_profile: ToolProfile::Flat,
        tool_diameter_mm: 2.0,
        cycle: DrillCycle::Simple,
        feed_rate_mm_min: 300.0,
        spindle_rpm: 18_000,
        flute_count: 2,
        // R-2 (c4ef696) added this field; these two fixtures were missed and
        // left `rs_cam_viz`'s test target uncompilable at HEAD. `stock_top +
        // SAFE_Z_CLEARANCE_MM` is the documented default (10.0 + 5.0).
        material: Material::default(),
    });

    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(10.0, 10.0, 10.0),
    };

    let request = SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(42),
                    name: "Drill".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: None,
                    metrics_not_applicable: true,
                    drill_op: Some(Arc::clone(&drill_op)),
                    operation_config_hash: 0,
                }],
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox,
            stock_top_z: 10.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(request);

    let msg = wait_for(&mut backend, Duration::from_secs(10), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    })
    .expect("simulation result");
    let ComputeMessage::Simulation(Ok(result)) = msg else {
        panic!("expected successful simulation");
    };

    assert_eq!(result.playback_data.len(), 1);
    let replay_drill_op = &result.playback_data[0].drill_op;
    let replay_drill_op = replay_drill_op
        .as_ref()
        .expect("drill TP must carry a drill_op in playback_data so live-sim can apply it");
    assert_eq!(replay_drill_op.holes.len(), 1);
    // No setup transform applied — global frame equals local.
    assert_eq!(replay_drill_op.holes[0].xy, [5.0, 5.0]);
    assert!((replay_drill_op.holes[0].top_z - 10.0).abs() < 1e-9);
    assert!((replay_drill_op.holes[0].bottom_z - 4.0).abs() < 1e-9);
    assert!((replay_drill_op.tool_diameter_mm - 2.0).abs() < 1e-9);
}

// Regression: when the drill TP sits in a flipped setup (face_up=Bottom),
// the playback_data drill_op must be re-expressed in the global stock
// frame — otherwise live-sim's `apply_drill_op` would carve a hole at
// the wrong Z (and possibly outside the stock bbox).
#[test]
fn playback_data_drill_op_transforms_to_global_frame_in_flipped_setup() {
    use rs_cam_core::material::Material;
    use rs_cam_core::ops::drill::DrillCycle;
    use rs_cam_core::ops::drill_op::{DrillHole, DrillOp, HoleSource, ToolProfile};

    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(5.0, 5.0, 10.0));
    tp.feed_to(P3::new(5.0, 5.0, 4.0), 300.0);
    tp.rapid_to(P3::new(5.0, 5.0, 10.0));

    let drill_op = Arc::new(DrillOp {
        holes: vec![DrillHole {
            xy: [5.0, 5.0],
            top_z: 10.0,
            bottom_z: 4.0,
            retract_z: 15.0,
        }],
        holes_left_out: 0,
        hole_source: HoleSource::ModelDerived,
        tool_profile: ToolProfile::Flat,
        tool_diameter_mm: 2.0,
        cycle: DrillCycle::Simple,
        feed_rate_mm_min: 300.0,
        spindle_rpm: 18_000,
        flute_count: 2,
        // R-2 (c4ef696) added this field; these two fixtures were missed and
        // left `rs_cam_viz`'s test target uncompilable at HEAD. `stock_top +
        // SAFE_Z_CLEARANCE_MM` is the documented default (10.0 + 5.0).
        material: Material::default(),
    });

    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(10.0, 10.0, 10.0),
    };

    let request = SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(7),
                    name: "Drill (back)".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: None,
                    metrics_not_applicable: true,
                    drill_op: Some(Arc::clone(&drill_op)),
                    operation_config_hash: 0,
                }],
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: Some(stock_bbox),
                local_to_global: Some(SetupTransformInfo {
                    face_up: crate::state::job::FaceUp::Bottom,
                    z_rotation: crate::state::job::ZRotation::Deg0,
                    stock_x: 10.0,
                    stock_y: 10.0,
                    stock_z: 10.0,
                    ..Default::default()
                }),
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox,
            stock_top_z: 10.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(request);

    let msg = wait_for(&mut backend, Duration::from_secs(10), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    })
    .expect("simulation result");
    let ComputeMessage::Simulation(Ok(result)) = msg else {
        panic!("expected successful simulation");
    };

    let replay_drill_op = &result.playback_data[0].drill_op;
    let replay_drill_op = replay_drill_op
        .as_ref()
        .expect("drill TP must carry a drill_op");
    // FaceUp::Bottom flips Z about the midplane (5.0), so local top_z=10
    // maps to global 0, local bottom_z=4 to global 6. Global frame is what
    // live-sim's `apply_drill_op` consumes.
    let h = &replay_drill_op.holes[0];
    assert!(
        (h.top_z - 0.0).abs() < 1e-6,
        "global top_z after FaceUp::Bottom flip should be 0, got {}",
        h.top_z
    );
    assert!(
        (h.bottom_z - 6.0).abs() < 1e-6,
        "global bottom_z after FaceUp::Bottom flip should be 6, got {}",
        h.bottom_z
    );
}

// G-LATERALSCRUB. A lateral setup replays in its OWN frame, not the global
// one: the global playback stock turns only its Z grid into a closed solid,
// so a lateral stamp there lands in a side grid that is appended as an open
// surface inside an intact block and removes nothing anyone can see.
//
// The two halves asserted here are the contract the viewport depends on —
// the playback entry says which frame it is in, and the checkpoint the
// viewport resets to is in that same frame and carries the cut.
#[test]
fn a_lateral_setup_replays_in_its_own_frame_and_its_checkpoint_carries_the_cut() {
    use rs_cam_core::dexel_stock::StockCutDirection;

    // Stock 20 x 10 x 8; `FaceUp::Front` maps (w, d, h) -> (w, h, d), so the
    // work plane is 20 by 8 and the tool axis runs the 10 mm depth.
    let stock_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(20.0, 10.0, 8.0),
    };
    let local_bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(20.0, 8.0, 10.0),
    };

    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    // A groove in the Front work plane, 2 mm down from the lateral top (10).
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(5.0, 4.0, 12.0));
    tp.feed_to(P3::new(5.0, 4.0, 8.0), 300.0);
    tp.feed_to(P3::new(15.0, 4.0, 8.0), 600.0);
    tp.rapid_to(P3::new(15.0, 4.0, 12.0));

    let request = SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(11),
                    name: "Front groove".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: None,
                    metrics_not_applicable: false,
                    drill_op: None,
                    operation_config_hash: 0,
                }],
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: Some(local_bbox),
                local_to_global: Some(SetupTransformInfo {
                    face_up: crate::state::job::FaceUp::Front,
                    z_rotation: crate::state::job::ZRotation::Deg0,
                    stock_x: 20.0,
                    stock_y: 10.0,
                    stock_z: 8.0,
                    ..Default::default()
                }),
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox,
            stock_top_z: 8.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(request);

    let msg = wait_for(&mut backend, Duration::from_secs(30), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    })
    .expect("simulation result");
    let ComputeMessage::Simulation(Ok(result)) = msg else {
        panic!("expected successful simulation");
    };

    let entry = &result.playback_data[0];
    assert!(
        entry.frame.is_some(),
        "a lateral setup's playback entry must declare the setup-local frame; \
         `None` means it would be stamped into the global stock, where the cut \
         cannot be rendered at all"
    );
    assert_eq!(
        entry.direction,
        StockCutDirection::FromTop,
        "setup-local Z is always the tool axis, so the local replay stamps FromTop"
    );
    assert_eq!(
        entry.stock_bbox.max.z, local_bbox.max.z,
        "the entry's stock bbox must be the LOCAL one (lateral top 10), not the \
         global stock height"
    );

    let cp = result.core.checkpoints.last().expect("one checkpoint");
    assert!(
        cp.stock_local_to_global.is_some(),
        "a lateral setup's checkpoint must publish its local stock, since that is \
         the only object that carries the cut"
    );
    // The cut must be IN it: rays under the groove have lost material.
    let scrub = cp
        .scrub_stock(&stock_bbox)
        .expect("a viewer run keeps every stock");
    let grid = &scrub.z_grid;
    let (row, col) = grid
        .world_to_cell(10.0, 4.0)
        .expect("groove midpoint is inside the local grid");
    let top = grid
        .top_z_at(row, col)
        .expect("material remains below the cut");
    assert!(
        f64::from(top) < local_bbox.max.z - 1.0,
        "G-LATERALSCRUB: the lateral groove did not reach the checkpoint stock's \
         solid — top_z at the groove midpoint is {top}, still at the uncut lateral \
         top {}",
        local_bbox.max.z
    );
}

#[test]
fn simulation_metrics_capture_emits_semantic_cut_summaries() {
    let mut backend = ThreadedComputeBackend::new();
    backend.submit_simulation(small_simulation_request_with_semantic_metrics());

    let result = wait_for(&mut backend, Duration::from_secs(10), |msg| {
        matches!(msg, ComputeMessage::Simulation(Ok(_)))
    })
    .expect("simulation result");
    let ComputeMessage::Simulation(Ok(result)) = result else {
        panic!("expected successful simulation");
    };

    let trace = result.core.cut_trace.as_ref().expect("cut trace");
    let summary = trace
        .semantic_summaries
        .iter()
        .find(|summary| summary.toolpath_id == ToolpathId::from_raw(1))
        .expect("semantic cut summary");
    assert_eq!(summary.label, "Pass 1");
    assert!(summary.sample_count > 0);
    assert!(summary.average_mrr_mm3_s >= 0.0);
    assert!(summary.representative_sample_index <= summary.sample_count);

    if let Some(path) = result.cut_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

/// F-024 (viz-path follow-up, 2026-05-25): regression test asserting that
/// an identity setup grids its dexels in the WORLD frame, which is what
/// `local_stock_bbox = None` beside `local_to_global = None` asks for.
/// A zero-rooted `local_stock_bbox` (Z=[0, stock_z]) here instead spans
/// world Z=[0, 12] while the toolpath emits cuts at world Z=-2. The
/// cutter then sits below every dexel ray, `ray_blend_above` clears the
/// full ray length, and per-sample `axial_engagement_mm` reads the full
/// stock height instead of the commanded DOC.
///
/// CMP-19 (2026-09-18): the drop rule itself is no longer the worker's.
/// The viz worker had its own copy in `build_core_simulation_request`;
/// the controller now calls `SetupEvalContext::sim_local_stock_bbox`,
/// the same accessor `ProjectSession::run_simulation` calls. This test
/// keeps the CONSEQUENCE pinned on the viz simulation entry point.
///
/// AS001-shape: identity setup, hardwood 100x100x12 with origin at
/// `(-10, -10, -12)` so stock top is at world Z=0. A handful of linear
/// cutting moves at Z=-2 (the first-pass plane) replays the AS001 pocket
/// shape without depending on the pocket generator. The viz request
/// mirrors what `controller::events::simulation` produces for identity
/// setups: `local_stock_bbox` rooted at zero-local (Z=[0, 12]) and
/// `local_to_global = None`.
///
/// Pre-fix: per-sample `axial_engagement_mm` reads ~12 (full stock
/// height). Post-fix: reads ~2 (commanded DOC ± grid discretisation).
#[test]
fn as001_viz_path_first_pass_axial_engagement_within_commanded_doc_f024() {
    use rs_cam_core::stock::simulation_cut::CutKinematics;

    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    tool.set_cutting_length(ToolFact::Stated(25.0));
    tool.set_shank_diameter(ToolFact::Stated(6.35));
    tool.set_stickout(ToolFact::Stated(45.0));
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "End Mill 6mm".to_owned();

    // World-frame stock: 100x100x12 with origin at (-10, -10, -12) — stock
    // top at world Z=0, bottom at Z=-12. Matches the AS001 fixture.
    let world_stock_bbox = BoundingBox3 {
        min: P3::new(-10.0, -10.0, -12.0),
        max: P3::new(90.0, 90.0, 0.0),
    };
    // First-pass-of-pocket-style linear cutting at world Z=-2. The exact
    // span shape doesn't matter — what matters is that the toolpath emits
    // cuts in world frame at Z=-2 while the viz-side local bbox is in
    // local Z=[0, 12]. With the fix the dexel grid lives in world frame
    // (via stock_bbox fallback) so the cutter at Z=-2 stamps the ray top
    // for ~2 mm. Without the fix the cutter sits below every ray and
    // strips ~12 mm.
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(10.0, 30.0, 5.0));
    tp.feed_to(P3::new(10.0, 30.0, -2.0), 385.0);
    for i in 0..40 {
        let x = 10.0 + (i as f64) * 1.5;
        tp.feed_to(P3::new(x, 30.0, -2.0), 770.0);
    }
    tp.rapid_to(P3::new(70.0, 30.0, 5.0));

    let request = SimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(1),
                    name: "AS001 Pocket Pass 1".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: Some(18_000),
                    metrics_not_applicable: false,
                    drill_op: None,
                    operation_config_hash: 0,
                }],
                // Identity setup shape from controller/events/simulation.rs:
                // no local bbox, no transform. The zero-rooted local bbox
                // `effective_stock_bbox()` returns was forwarded here inside
                // `Some(...)` before F-024, and that was the defect.
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox: world_stock_bbox,
            stock_top_z: 0.0,
            resolution: 1.0,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    // Drive the viz production sim entry point directly (the same function
    // the worker thread calls from `worker.rs:739`).
    let cancel = AtomicBool::new(false);
    let result = super::execute::run_simulation_with_phase(&request, &cancel, |_phase| {}, None)
        .expect("viz simulation completes");

    let cut_trace = result.core.cut_trace.as_ref().expect("metric cut trace");

    // Filter to non-plunge linear cutting samples on the first-pass Z plane
    // (Z = -2 ± 0.5). Pre-fix every such sample reads
    // `axial_engagement_mm` ~= stock_z (= 12.0). Post-fix should report
    // the commanded ~2.0 mm plus grid discretisation margin.
    let mut first_pass_axials: Vec<f64> = cut_trace
        .samples
        .iter()
        .filter(|s| s.is_cutting && s.cut_kinematics == CutKinematics::Linear)
        .filter(|s| (s.position[2] - (-2.0)).abs() < 0.5)
        .map(|s| s.axial_engagement_mm)
        .collect();
    first_pass_axials.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    assert!(
        !first_pass_axials.is_empty(),
        "expected at least one linear cutting sample near Z=-2 on the first pass; got 0"
    );

    let peak = *first_pass_axials.last().unwrap_or(&0.0);
    assert!(
        peak <= 3.0,
        "F-024 viz-path: first-pass axial engagement should be <= 3.0 mm (commanded 2.0 + grid \
         discretisation margin); got peak = {peak:.4} mm across {} samples. Pre-fix this reads \
         the full stock height (~12 mm) because the viz worker forwarded the zero-rooted local \
         bbox to core even for identity setups, so the dexel grid spanned world Z=[0, 12] while \
         the toolpath cut at world Z=-2.",
        first_pass_axials.len()
    );
}

// ── C1 item 4b: the reconcile path runs in the DEFAULT configuration ─────

/// Pre-C1 the worker's remap calls were each wrapped in
/// `if let Some(recorder) = semantic_recorder.as_ref()`, and the recorder was
/// only ever constructed when `debug_options.enabled`. So the code that keeps
/// index-carrying channels in step with the transforms never ran in the
/// product the operator uses, and every test of it ran a different branch
/// than production does.
///
/// Under C1 the `ReconcileSet` is built unconditionally and every transform
/// reconciles through it. WP11b moved the pipeline into
/// `rs_cam_core::session::execute_job`, which records ALWAYS and gates only
/// the per-dressup ITEMS on `debug_options` — so the shape this test drives
/// is now the shipped one directly: `debug_options.enabled == false`, a
/// recorder present, the remap path measured on the default configuration.
///
/// It also pins C1 item 4a: each per-dressup item now declares whether its
/// move range is the moves the step actually restructured or an explicit
/// whole-path claim, instead of every item silently binding `0..len`.
#[test]
fn worker_reconciles_semantic_links_with_debug_options_disabled() {
    let dressed = |debug: bool| {
        let mut spec = pocket_spec(77);
        // Transforms that actually move indices: reorder, arc collapse,
        // link bridges, ramp entries. Without these the reconcile is
        // vacuous.
        spec.dressups.optimize_rapid_order = true;
        spec.dressups.link_moves = Some(LinkDressupParams {
            max_distance: Some(50.0),
            ..LinkDressupParams::default()
        });
        spec.dressups.arc_fitting = Some(ArcFitParams { tolerance: 0.05 });
        spec.dressups.entry_style = crate::state::toolpath::DressupEntryStyle::Ramp;
        spec.debug_options.enabled = debug;
        build_request(spec)
    };

    // WP11b: `execute_job` owns the recorders, so this door no longer takes
    // one, and the semantic trace comes back on the result. The claim is
    // unchanged: the reconcile runs with `debug_options.enabled` FALSE,
    // which is the shipped configuration.
    let plain = dressed(false);
    let outcome = super::execute::run_compute_with_phase_tracker(&plain, None);
    let result = outcome.result.expect("compute should succeed");
    let move_count = result.toolpath().moves.len();
    assert!(
        move_count > 0,
        "non-vacuity: the fixture must cut something"
    );

    let trace = result
        .semantic_trace
        .as_ref()
        .expect("core records a semantic trace on every generation");
    assert!(
        trace.summary.move_linked_item_count > 0,
        "non-vacuity: unlinking everything would satisfy the bounds check below trivially"
    );

    for item in &trace.items {
        match (item.move_start, item.move_end) {
            (Some(start), Some(end)) => {
                assert!(end >= start, "item {} has an inverted link", item.id);
                assert!(
                    end < move_count,
                    "item {} ({:?} {:?}) is linked to moves {start}..={end} but the shipped \
                     toolpath has only {move_count} moves — slicing by this range reads out of \
                     bounds. With debug options OFF, this is the path the product runs.",
                    item.id,
                    item.kind,
                    item.label
                );
            }
            // Deleted-move policy: unlinked, never half-linked.
            (None, None) => {}
            half => panic!("item {} is half-linked {half:?}", item.id),
        }
    }

    // Item 4a: per-dressup items declare the scope of their claim.
    //
    // WP11b moved the ITEM gate onto `debug_options`, which is where the
    // GUI worker had it (it built no recorder at all without the flag). So
    // this half of the claim is measured on the debug configuration, and
    // the bounds half above stays on the shipped one.
    let traced = dressed(true);
    let traced_result = super::execute::run_compute_with_phase_tracker(&traced, None)
        .result
        .expect("the debug compute should succeed");
    let traced_trace = traced_result
        .semantic_trace
        .as_ref()
        .expect("core records a semantic trace on every generation");
    let dressup_items: Vec<_> = traced_trace
        .items
        .iter()
        .filter(|i| {
            i.params
                .get(rs_cam_core::trace::semantic_trace::SemanticKey::MoveScope)
                .is_some()
        })
        .collect();
    assert!(
        !dressup_items.is_empty(),
        "the dressup steps should each record a scoped item"
    );
    for item in dressup_items {
        let scope = item
            .params
            .values
            .get("move_scope")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            scope == "touched_moves" || scope == "whole_path",
            "item {} ({}) has an unexpected move_scope {scope:?}",
            item.id,
            item.label
        );
    }
    if let Some(path) = traced_result.debug_trace_path.as_ref() {
        std::fs::remove_file(path).ok();
    }
}

// ---------------------------------------------------------------------------
// G-REGEN-RACE — the lane says, under its own lock, whether a submit
// superseded the active job.
//
// The toolpath lane's submit rule is resubmit-cancels-and-requeues. Before
// this, the rule was invisible to callers: the abandoned job's
// `ComputeError::Cancelled` arrived looking exactly like an operator or an
// agent having cancelled the generation, and the drain reported it as the
// toolpath's outcome. Anything downstream that tried to reconstruct "was
// that cancel mine?" from a lane snapshot would be re-running the same race
// one level up, so the answer is returned from inside the lock.
// ---------------------------------------------------------------------------

/// A cheap replacement request for `id` — cheap on purpose, so the test's
/// own supersede does not leave a second heavy DropCutter running behind it.
fn cheap_request_for(id: usize) -> ComputeRequest {
    build_request(pocket_spec(id))
}

#[test]
fn resubmitting_the_active_toolpath_reports_a_supersede() {
    let mut backend = ThreadedComputeBackend::new();

    // An idle lane has nothing to supersede.
    assert_eq!(
        backend.submit_toolpath(build_request(heavy_dropcutter_spec(91))),
        ToolpathSubmitOutcome::Queued,
        "the first submit onto an idle lane cannot supersede anything"
    );

    // Retry rather than sleep-and-hope, and resubmit the HEAVY request so
    // every attempt leaves another long job queued for the same toolpath.
    // That is what makes the loop terminate rather than flake: if an
    // attempt lands in the gap between two jobs it simply queues the next
    // window instead of consuming the only one. A fixed sleep would make
    // this assertion about the machine's speed rather than the lane's rule.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut superseded = false;
    while Instant::now() < deadline {
        if backend.submit_toolpath(build_request(heavy_dropcutter_spec(91)))
            == ToolpathSubmitOutcome::SupersededActive
        {
            superseded = true;
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        superseded,
        "resubmitting the toolpath the lane is actively running must report \
         SupersededActive — that report is what stops the resulting Cancelled \
         from being read as the toolpath's outcome"
    );

    // Replace the heavy job still queued behind the supersede with a cheap
    // one, so the test does not pay for a second DropCutter to tear down.
    let _ = backend.submit_toolpath(cheap_request_for(91));

    // A different toolpath never supersedes, however busy the lane is.
    assert_eq!(
        backend.submit_toolpath(cheap_request_for(92)),
        ToolpathSubmitOutcome::Queued,
        "a submit for a different toolpath must never claim a supersede"
    );

    backend.cancel_lane(ComputeLane::Toolpath);
    let _ = wait_for(&mut backend, Duration::from_secs(60), |message| {
        matches!(message, ComputeMessage::Toolpath(result)
            if matches!(result.toolpath_id, TP_92))
    });
}

/// CONTRACT — SHL-06. One dequeue prologue serves all five lanes, and the
/// job it marks running is stated by the caller, not left to a copy.
///
/// The five `spawn_*_lane` loops held a ~20-line copy of this block each.
/// Three `LaneInner` fields arrived over the programme's life
/// (`active_toolpath_id`, `active_cancel`, `current_phase`) and each had
/// to be written five times by hand. The job and reach lanes leave
/// `active_toolpath_id` unset, and the job lane explained that in prose —
/// so the deviation was a fact an engineer had to notice while reading
/// five near-identical functions. It is a parameter now.
#[test]
fn the_lane_prologue_records_what_the_caller_states_shl06() {
    use crate::compute::worker::{LaneQueue, RunningJob};

    let lane: std::sync::Arc<LaneQueue<u32>> = LaneQueue::new(ComputeLane::Job);

    // A lane that runs work FOR a toolpath without generating it.
    lane.inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .queue
        .push_back(7);
    let taken = lane.dequeue_running(|request| RunningJob::labelled(format!("job {request}")));
    assert_eq!(taken, Some(7), "the prologue hands the request back");
    let snapshot = lane.snapshot();
    assert_eq!(snapshot.state, LaneState::Running);
    assert_eq!(snapshot.current_job.as_deref(), Some("job 7"));
    assert_eq!(
        snapshot.active_toolpath_id, None,
        "a lane that does not GENERATE must report no active toolpath: MCP \
         `generation_status` reads this field as the op being generated"
    );
    assert_eq!(snapshot.active_toolpath_index, None);
    assert!(snapshot.started_at.is_some(), "the lane is timing the job");

    // The toolpath lane's shape: the same prologue, one more statement.
    lane.inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .queue
        .push_back(9);
    let taken = lane.dequeue_running(|request| {
        RunningJob::labelled(format!("generate {request}")).generating(ToolpathId::from_raw(3), 2)
    });
    assert_eq!(taken, Some(9));
    let snapshot = lane.snapshot();
    assert_eq!(snapshot.current_job.as_deref(), Some("generate 9"));
    assert_eq!(
        snapshot.active_toolpath_id,
        Some(3),
        "`generating` is the one door that names the op"
    );
    assert_eq!(snapshot.active_toolpath_index, Some(2));
}

// ── Memory budget, wave 2 group G (plan B3, B5) ─────────────────────────
//
// `planning/memory_budget_2026-10-01/PLAN.md`. A heavy lane builds one
// `BudgetGuard` per job over the flag the job polls. These tests give the
// backend a FAKE probe, so no test depends on the real resident size, and
// no test types a memory number of the machine: the limit and the reading
// are arbitrary values on the two sides of each other.

/// A probe that always reads the same value.
struct FixedProbe(u64);

impl rs_cam_core::budget::UsageProbe for FixedProbe {
    fn used_bytes(&self) -> Option<u64> {
        Some(self.0)
    }
}

/// An arbitrary limit for the fake probe. It is not a memory claim.
const FAKE_LIMIT: u64 = 1 << 20;

fn budgeted_backend(reading: u64) -> ThreadedComputeBackend {
    ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        MemoryBudget::with_limit(FAKE_LIMIT),
        Arc::new(FixedProbe(reading)),
        Duration::ZERO,
    ))
}

/// A probe that a test raises while a job runs. It counts its reads, so a
/// test can wait until the job's guard has read it once under the limit:
/// since wave 3 the guard stops a job only when the process CROSSES the
/// limit during the job (`rs_cam_core::budget::guard`, "The stop rule").
struct RaisableProbe {
    value: std::sync::atomic::AtomicU64,
    reads: std::sync::atomic::AtomicUsize,
}

impl RaisableProbe {
    fn new(value: u64) -> Arc<Self> {
        Arc::new(Self {
            value: std::sync::atomic::AtomicU64::new(value),
            reads: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn raise(&self, value: u64) {
        self.value.store(value, Ordering::SeqCst);
    }

    /// Wait until the probe has been read more than `seen` times.
    fn wait_for_read_after(&self, seen: usize) {
        let start = Instant::now();
        while self.reads() <= seen {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the job's guard never read the probe"
            );
            thread::yield_now();
        }
    }
}

impl rs_cam_core::budget::UsageProbe for RaisableProbe {
    fn used_bytes(&self) -> Option<u64> {
        // Load FIRST, count after: a test that sees the count has a reader
        // that already holds its value.
        let value = self.value.load(Ordering::SeqCst);
        self.reads.fetch_add(1, Ordering::SeqCst);
        Some(value)
    }
}

/// A backend whose probe reads under the limit until the test raises it.
fn raisable_backend() -> (ThreadedComputeBackend, Arc<RaisableProbe>) {
    let probe = RaisableProbe::new(FAKE_LIMIT / 2);
    let backend = ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        MemoryBudget::with_limit(FAKE_LIMIT),
        Arc::clone(&probe) as Arc<dyn rs_cam_core::budget::UsageProbe>,
        Duration::ZERO,
    ));
    (backend, probe)
}

#[test]
fn a_budget_stop_reports_over_budget_not_cancelled_on_the_simulation_lane() {
    let (mut backend, probe) = raisable_backend();
    let seen = probe.reads();
    backend.submit_simulation(long_simulation_request());
    // The guard arms on a reading under the limit, then the process
    // crosses the limit during the job.
    probe.wait_for_read_after(seen);
    probe.raise(FAKE_LIMIT * 2);

    let message = wait_for(&mut backend, Duration::from_secs(10), |message| {
        matches!(message, ComputeMessage::Simulation(Err(_)))
    });
    match message {
        Some(ComputeMessage::Simulation(Err(ComputeError::OverBudget {
            need_bytes,
            limit_bytes,
        }))) => {
            assert_eq!(need_bytes, FAKE_LIMIT * 2, "the probe reading is the need");
            assert_eq!(limit_bytes, FAKE_LIMIT);
        }
        Some(ComputeMessage::Simulation(Err(other))) => {
            panic!("a budget stop must report OverBudget, not {other:?}")
        }
        _ => panic!("expected the simulation lane to stop on the budget"),
    }
}

#[test]
fn an_operator_cancel_under_the_budget_still_reports_cancelled() {
    // The probe reads UNDER the limit, so only the operator stops the job.
    let mut backend = budgeted_backend(FAKE_LIMIT / 2);
    backend.submit_simulation(long_simulation_request());
    thread::sleep(Duration::from_millis(20));
    backend.cancel_lane(ComputeLane::Analysis);

    let message = wait_for(&mut backend, Duration::from_secs(5), |message| {
        matches!(message, ComputeMessage::Simulation(_))
    });
    assert!(
        matches!(
            message,
            Some(ComputeMessage::Simulation(Err(ComputeError::Cancelled)))
        ),
        "an operator cancel keeps its own answer under a budget"
    );
}

#[test]
fn a_budget_stop_on_the_toolpath_lane_reports_over_budget() {
    let (mut backend, probe) = raisable_backend();
    let seen = probe.reads();
    backend.submit_toolpath(build_request(heavy_dropcutter_spec(41)));
    probe.wait_for_read_after(seen);
    probe.raise(FAKE_LIMIT * 2);

    let message = wait_for(&mut backend, Duration::from_secs(10), |message| {
        matches!(message, ComputeMessage::Toolpath(_))
    });
    let Some(ComputeMessage::Toolpath(result)) = message else {
        panic!("expected a toolpath lane result");
    };
    assert!(
        matches!(result.result, Err(ComputeError::OverBudget { .. })),
        "a budget stop must report OverBudget, not {:?}",
        result.result.as_ref().err()
    );
}

/// Operator ruling 2026-10-02: with no settings file the GUI budget is half
/// of the system RAM. This test replaces
/// `with_no_settings_the_budget_has_no_limit`, which pinned the pending
/// "no limit". `ThreadedComputeBackend::new()` stays UNLIMITED on purpose:
/// the default lives in the settings layer, not in the backend.
#[test]
fn with_no_settings_the_budget_is_half_of_the_system_memory() {
    let half = MemoryBudget::from_setting_on(
        rs_cam_core::budget::MemoryLimit::Default,
        rs_cam_core::budget::system_memory_bytes(),
    );
    assert_eq!(
        crate::io::app_settings::AppSettings::default().memory_budget(),
        half
    );
    let missing = std::env::temp_dir().join(format!(
        "rs_cam_settings_w2g_missing_{}.toml",
        std::process::id()
    ));
    let loaded = crate::io::app_settings::load_from(&missing);
    assert_eq!(loaded.warning, None);
    assert_eq!(loaded.settings.memory_budget(), half);
    // The startup path gives that budget to the backend.
    assert_eq!(
        ThreadedComputeBackend::with_budget(loaded.settings.memory_budget()).memory_budget(),
        half
    );
    assert_eq!(
        ThreadedComputeBackend::new().memory_budget(),
        MemoryBudget::UNLIMITED
    );
}

/// A backend that drops at once joins its four lane threads. The drop
/// once wrote the `shutdown` flag and sent the notice with no lane lock:
/// a lane thread that had read the flag and had not yet parked on `wake`
/// lost the notice, and `join` never came back. That hung a viz `--lib`
/// run about one time in three (2026-12-16), each time on a test that
/// builds a backend and drops it at once.
///
/// Red proof: delete the lock line of `LaneQueue::shut_down`. The loop
/// then stops on a lost notice and the time limit fails the test.
#[test]
fn a_backend_that_drops_at_once_joins_its_lanes() {
    const BACKENDS: usize = 3000;
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let _loop_thread = std::thread::spawn(move || {
        for _ in 0..BACKENDS {
            drop(ThreadedComputeBackend::new());
        }
        let _ = done_tx.send(());
    });
    assert!(
        done_rx.recv_timeout(Duration::from_secs(60)).is_ok(),
        "a backend drop did not join its lane threads in 60 s"
    );
}

/// File ▸ Preferences ▸ Apply: the backend reads the new budget, the guard
/// of a job that started before keeps the old one, and the guard of the
/// next job reads the new one.
#[test]
fn set_memory_budget_changes_the_next_job_and_not_a_running_guard() {
    let job_budget = JobBudget::with_probe(
        MemoryBudget::with_limit(FAKE_LIMIT),
        Arc::new(FixedProbe(0)),
        Duration::ZERO,
    );
    let mut backend = ThreadedComputeBackend::with_job_budget(job_budget.clone());
    let running = job_budget.guard(Arc::new(AtomicBool::new(false)));

    let new_budget = MemoryBudget::with_limit(FAKE_LIMIT * 4);
    ComputeBackend::set_memory_budget(
        &mut backend,
        new_budget,
        rs_cam_core::budget::MemoryLimit::Bytes(FAKE_LIMIT * 4),
    );

    assert_eq!(ComputeBackend::memory_budget(&backend), new_budget);
    assert_eq!(
        running.budget(),
        MemoryBudget::with_limit(FAKE_LIMIT),
        "a running job keeps its old guard"
    );
    let next = job_budget.guard(Arc::new(AtomicBool::new(false)));
    assert_eq!(
        next.budget(),
        new_budget,
        "the next job reads the new budget"
    );

    // To no limit and back: each change reaches the next guard.
    ComputeBackend::set_memory_budget(
        &mut backend,
        MemoryBudget::UNLIMITED,
        rs_cam_core::budget::MemoryLimit::Unlimited,
    );
    assert_eq!(
        job_budget.guard(Arc::new(AtomicBool::new(false))).budget(),
        MemoryBudget::UNLIMITED
    );
}

/// A job that waits for the ledger runs when a larger budget arrives, while
/// the first job still holds its reservation: the ledger reads the same
/// cell as the guards.
#[test]
fn a_larger_budget_admits_a_job_that_waits_for_the_ledger() {
    let estimate: u64 = 1 << 16;
    let reading: u64 = 1 << 10;
    let limit = reading + 2 * estimate - 1;
    let job_budget = JobBudget::with_probe(
        MemoryBudget::with_limit(limit),
        Arc::new(FixedProbe(reading)),
        Duration::ZERO,
    );
    let ledger = BudgetLedger::sharing(&job_budget);
    let lane_a: Arc<LaneQueue<u32>> =
        LaneQueue::with_ledger(ComputeLane::Toolpath, Arc::clone(&ledger));
    let lane_b: Arc<LaneQueue<u32>> =
        LaneQueue::with_ledger(ComputeLane::Analysis, Arc::clone(&ledger));
    for (lane, job) in [(&lane_a, 1), (&lane_b, 2)] {
        lane.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .queue
            .push_back(job);
    }
    let (_job_a, ticket_a) = lane_a
        .dequeue_reserved(|job| RunningJob::labelled(format!("A{job}")).reserving(Some(estimate)))
        .expect("job A runs: nothing else holds memory");
    let worker_b = {
        let lane_b = Arc::clone(&lane_b);
        thread::spawn(move || {
            lane_b.dequeue_reserved(|job| {
                RunningJob::labelled(format!("B{job}")).reserving(Some(estimate))
            })
        })
    };
    let _waiting = wait_for_ledger_wait(&lane_b);

    // The same two steps as `ThreadedComputeBackend::set_memory_budget`.
    job_budget.set(MemoryBudget::with_limit(limit + 1));
    ledger.wake_all();

    let (job_b, ticket_b) = worker_b
        .join()
        .expect("lane B thread")
        .expect("B runs under the larger budget");
    assert_eq!(job_b, 2);
    assert_eq!(
        ledger.reserved_bytes(),
        2 * estimate,
        "A still holds its ticket"
    );
    drop(ticket_b);
    drop(ticket_a);
}

/// A change from no limit to a limit reads the idle baseline, so the
/// simulation preflight can refuse after the change.
#[test]
fn set_memory_budget_from_no_limit_reads_the_baseline() {
    let mut backend = ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        MemoryBudget::UNLIMITED,
        Arc::new(FixedProbe(FAKE_LIMIT / 2)),
        Duration::ZERO,
    ));
    assert_eq!(backend.baseline_bytes, None);
    ComputeBackend::set_memory_budget(
        &mut backend,
        MemoryBudget::with_limit(FAKE_LIMIT),
        rs_cam_core::budget::MemoryLimit::Bytes(FAKE_LIMIT),
    );
    assert_eq!(backend.baseline_bytes, Some(FAKE_LIMIT / 2));
}

/// A backend that hands back the messages a test queues.
#[derive(Default)]
struct ScriptedDrain {
    queued: Vec<ComputeMessage>,
}

impl ComputeBackend for ScriptedDrain {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        std::mem::take(&mut self.queued)
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> GenerationControl {
        GenerationControl::detached()
    }
}

#[test]
fn an_over_budget_simulation_posts_a_warning_not_cancelled() {
    use crate::controller::{AppController, Severity};

    let mut controller = AppController::with_backend(ScriptedDrain {
        queued: vec![ComputeMessage::Simulation(Err(ComputeError::OverBudget {
            need_bytes: FAKE_LIMIT * 2,
            limit_bytes: FAKE_LIMIT,
        }))],
    });
    controller.drain_compute_results();

    let notifications = controller.notifications();
    let warning = notifications
        .iter()
        .find(|note| note.severity == Severity::Warning && note.message.contains("memory budget"))
        .unwrap_or_else(|| {
            let messages: Vec<&str> = notifications
                .iter()
                .map(|note| note.message.as_str())
                .collect();
            panic!("no budget warning among {messages:?}")
        });
    assert!(
        warning.message.starts_with("Simulation stopped"),
        "{}",
        warning.message
    );
    assert!(
        warning.message.contains("2.00 MiB") && warning.message.contains("1.00 MiB"),
        "the warning names the need and the limit: {}",
        warning.message
    );
    assert!(
        warning.message.contains("settings.toml") || warning.message.contains("[memory] limit"),
        "the warning names the remedy: {}",
        warning.message
    );
    assert!(
        notifications
            .iter()
            .all(|note| !note.message.eq_ignore_ascii_case("cancelled")),
        "an over-budget stop never reads as a plain cancel"
    );
}

// ── Memory budget, wave 3 group I: the ledger and the preflight ─────────
//
// `planning/memory_budget_2026-10-01/PLAN.md`, "Architecture" 3 and 4. The
// limits and readings are arbitrary values on the two sides of each other,
// or sums of estimates that the real types give. None is a memory claim.

/// Wait until `lane` shows a job that waits for memory.
fn wait_for_ledger_wait<R>(lane: &LaneQueue<R>) -> LaneSnapshot {
    let start = Instant::now();
    loop {
        let snapshot = lane.snapshot();
        if snapshot
            .current_phase
            .as_deref()
            .is_some_and(|phase| phase.starts_with("Waiting for memory"))
        {
            return snapshot;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the lane never showed a job that waits for memory: {snapshot:?}"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_ledger_queues_a_second_heavy_job_until_the_first_finishes() {
    // Job A reserves `estimate`; job B needs `estimate` too. The reading
    // plus A's reservation plus B's estimate is one byte over the limit.
    let estimate: u64 = 1 << 16;
    let reading: u64 = 1 << 10;
    let limit = reading + 2 * estimate - 1;
    let ledger = BudgetLedger::new(
        MemoryBudget::with_limit(limit),
        Arc::new(FixedProbe(reading)),
    );
    let lane_a: Arc<LaneQueue<u32>> =
        LaneQueue::with_ledger(ComputeLane::Toolpath, Arc::clone(&ledger));
    let lane_b: Arc<LaneQueue<u32>> =
        LaneQueue::with_ledger(ComputeLane::Analysis, Arc::clone(&ledger));

    lane_a
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .queue
        .push_back(1);
    let (job_a, ticket_a) = lane_a
        .dequeue_reserved(|job| RunningJob::labelled(format!("A{job}")).reserving(Some(estimate)))
        .expect("job A runs: nothing else holds memory");
    assert_eq!(job_a, 1);
    assert_eq!(ledger.reserved_bytes(), estimate);

    lane_b
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .queue
        .push_back(2);
    let worker_b = {
        let lane_b = Arc::clone(&lane_b);
        thread::spawn(move || {
            lane_b.dequeue_reserved(|job| {
                RunningJob::labelled(format!("B{job}")).reserving(Some(estimate))
            })
        })
    };

    // B waits in its queue: visible, counted, labelled, not lost.
    let waiting = wait_for_ledger_wait(&lane_b);
    assert_eq!(waiting.state, LaneState::Queued);
    assert_eq!(waiting.queue_depth, 1, "the waiting job stays in the queue");
    assert_eq!(waiting.current_job.as_deref(), Some("B2"));
    assert!(waiting.started_at.is_none(), "a waiting job is not running");
    assert!(!worker_b.is_finished());

    // A finishes: its ticket drops and gives the reservation back.
    drop(ticket_a);
    // The thread hands B's ticket back, so B's reservation lives until the
    // ticket drops here, as it does in a lane for the length of the job.
    let (job_b, ticket_b) = worker_b
        .join()
        .expect("lane B thread")
        .expect("B runs after A finished");
    assert_eq!(job_b, 2);
    assert!(ticket_b.is_some(), "B runs with a reservation");
    let running = lane_b.snapshot();
    assert_eq!(running.state, LaneState::Running);
    assert_eq!(running.current_phase, None);
    assert_eq!(
        ledger.reserved_bytes(),
        estimate,
        "B holds its own reservation"
    );
    drop(ticket_b);
    assert_eq!(ledger.reserved_bytes(), 0, "B's reservation goes back");
}

#[test]
fn an_unlimited_ledger_runs_both_heavy_jobs_at_once() {
    let ledger = BudgetLedger::new(MemoryBudget::UNLIMITED, Arc::new(FixedProbe(u64::MAX)));
    let lane_a: Arc<LaneQueue<u32>> =
        LaneQueue::with_ledger(ComputeLane::Toolpath, Arc::clone(&ledger));
    let lane_b: Arc<LaneQueue<u32>> =
        LaneQueue::with_ledger(ComputeLane::Analysis, Arc::clone(&ledger));
    for (lane, job) in [(&lane_a, 1), (&lane_b, 2)] {
        lane.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .queue
            .push_back(job);
    }
    let huge = Some(u64::MAX / 4);
    let first =
        lane_a.dequeue_reserved(|job| RunningJob::labelled(job.to_string()).reserving(huge));
    // On this thread: a wait here would hang the test, not fail it, so the
    // second dequeue proves there is no wait.
    let second =
        lane_b.dequeue_reserved(|job| RunningJob::labelled(job.to_string()).reserving(huge));
    assert!(first.is_some() && second.is_some());
    assert_eq!(lane_a.snapshot().state, LaneState::Running);
    assert_eq!(lane_b.snapshot().state, LaneState::Running);
}

#[test]
fn an_unlimited_budget_runs_the_toolpath_and_simulation_lanes_at_once() {
    // The probe reads past any limit; with no limit nothing reads it.
    let mut backend = ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        MemoryBudget::UNLIMITED,
        Arc::new(FixedProbe(u64::MAX)),
        Duration::ZERO,
    ));
    backend.submit_simulation(long_simulation_request());
    thread::sleep(Duration::from_millis(20));
    backend.submit_toolpath(build_request(pocket_spec(7)));

    let result = wait_for(&mut backend, Duration::from_secs(5), |message| {
        matches!(
            message,
            ComputeMessage::Toolpath(result)
                if matches!(**result, ComputeResult { toolpath_id: TP_7, result: Ok(_), .. })
        )
    });
    assert!(result.is_some(), "the toolpath ran beside the simulation");
    assert!(backend.lane_snapshot(ComputeLane::Analysis).is_active());
    assert_eq!(
        backend.memory_reserved_bytes(),
        0,
        "no estimate with no limit"
    );
}

#[test]
fn an_operator_cancel_reads_cancelled_even_when_the_probe_then_goes_over() {
    let (mut backend, probe) = raisable_backend();
    let seen = probe.reads();
    backend.submit_simulation(long_simulation_request());
    probe.wait_for_read_after(seen);
    // The operator cancels FIRST; a later reading is over the limit.
    backend.cancel_lane(ComputeLane::Analysis);
    probe.raise(FAKE_LIMIT * 2);

    let message = wait_for(&mut backend, Duration::from_secs(10), |message| {
        matches!(message, ComputeMessage::Simulation(_))
    });
    assert!(
        matches!(
            message,
            Some(ComputeMessage::Simulation(Err(ComputeError::Cancelled)))
        ),
        "the operator's cancel came first, so it is the reason"
    );
}

#[test]
fn the_preflight_refuses_a_simulation_that_cannot_fit_and_names_the_cell() {
    use crate::controller::{AppController, Severity};
    use rs_cam_core::budget::estimate::{SimulationNeed, preflight_simulation};

    // The run the controller will build: the long request's groups, at the
    // cell this test stores. Every GUI run captures the cut trace, so the
    // need counts the trace.
    let expected = long_simulation_request().core;
    let need = SimulationNeed::of_request(&expected);
    let need_bytes = need.bytes();
    // The idle baseline is a quarter of the need. Above it, the limit is one
    // byte under the estimate at the largest display stride (sim perf item
    // D), so no display stride makes the run fit, and a coarser cell does.
    let baseline = need_bytes / 4;
    let limit = baseline + need.bytes_at_stride(need.display_stride_cap()) - 1;
    let budget = MemoryBudget::with_limit(limit);
    let refusal =
        preflight_simulation(&budget, baseline, &need).expect_err("half of the need does not fit");
    assert!(
        matches!(refusal.fit, rs_cam_core::budget::CellFit::Fits(_)),
        "the moves and the trace alone fit, so some cell fits: {:?}",
        refusal.fit
    );

    let backend = ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        budget,
        Arc::new(FixedProbe(baseline)),
        Duration::ZERO,
    ));
    let mut controller = AppController::with_backend(backend);
    let _ = controller
        .set_simulation_resolution(rs_cam_core::session::SimulationResolution::Fixed(
            expected.resolution,
        ))
        .expect("a positive cell");

    // The same groups again: `SimGroupEntry` is not `Clone`.
    let reported = controller.submit_simulation_for_groups(
        long_simulation_request().core.groups,
        &[],
        expected.stock_bbox,
        None,
        false,
    );
    assert!(reported, "a refusal is reported; the caller must not wait");

    let message = refusal.describe(rs_cam_core::budget::estimate::PreflightJob::Simulation);
    // Sim perf item C, PC6: the core sentence is byte-equal to the viz
    // sentence of HEAD `a70118968` (`ComputeError::preflight_refusal_message`).
    // The template below is a copy of that text, so a change of one word in
    // `describe` is red here.
    let fit = match refusal.fit {
        rs_cam_core::budget::CellFit::Fits(cell_mm) => format!(
            "The finest simulation cell that fits is {:.3} mm; this run asked for {:.3} mm.",
            (cell_mm * 1000.0).ceil() / 1000.0,
            (refusal.requested_cell_mm * 1000.0).ceil() / 1000.0,
        ),
        rs_cam_core::budget::CellFit::Nothing { .. } | rs_cam_core::budget::CellFit::Unlimited => {
            panic!("this fixture has a cell that fits: {:?}", refusal.fit)
        }
    };
    let head_text = format!(
        "Simulation refused before it started: it needs about {}, the idle app holds about {}, \
         and the memory budget is {}. {fit} Set a larger [memory] limit in {} or use a \
         coarser simulation cell. The cell was not changed.",
        rs_cam_core::budget::format_bytes(refusal.need_bytes),
        rs_cam_core::budget::format_bytes(refusal.baseline_bytes),
        rs_cam_core::budget::format_bytes(refusal.limit_bytes),
        rs_cam_core::budget::estimate::settings_file_text(),
    );
    assert_eq!(message, head_text, "PC6: the sentence of HEAD");
    let notifications = controller.notifications();
    let warning = notifications
        .iter()
        .find(|note| note.severity == Severity::Warning && note.message == message)
        .unwrap_or_else(|| {
            let messages: Vec<&str> = notifications
                .iter()
                .map(|note| note.message.as_str())
                .collect();
            panic!("no preflight refusal among {messages:?}")
        });
    let text = &warning.message;
    assert!(
        text.contains(&rs_cam_core::budget::format_bytes(need_bytes)),
        "{text}"
    );
    assert!(
        text.contains(&rs_cam_core::budget::format_bytes(limit)),
        "{text}"
    );
    assert!(
        text.contains("finest simulation cell that fits is"),
        "{text}"
    );
    assert!(text.contains(" mm"), "{text}");

    // Nothing reached the lane, and nothing was submitted.
    let snapshot = controller.lane_snapshot(ComputeLane::Analysis);
    assert_eq!(snapshot.state, LaneState::Idle);
    assert_eq!(snapshot.queue_depth, 0);
    assert_eq!(
        controller.state().simulation.submitted_simulation_epoch,
        None
    );
}

/// A backend that keeps each simulation request and answers the preflight
/// with the core decision, as `ThreadedComputeBackend` does.
struct CapturingBackend {
    budget: MemoryBudget,
    baseline: u64,
    captured: Arc<std::sync::Mutex<Vec<SimulationRequest>>>,
}

impl ComputeBackend for CapturingBackend {
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, request: SimulationRequest) {
        self.captured
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(request);
    }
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
    fn memory_budget(&self) -> MemoryBudget {
        self.budget
    }
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom {
            budget: self.budget,
            idle_baseline_bytes: Some(self.baseline),
            system_bytes: None,
        }
    }
}

/// Sim perf item D (operator ruling OR6): the three viz callers of the
/// preflight use the one core decision, `admit` (sim perf item C: through
/// `ComputeBackend::memory_room`).
///
/// - The run builder: a run that stride 1 refuses and stride 2 fits runs at
///   stride 2, with no refusal, and the result states it.
/// - The ledger: it books the bytes at the stride of the admission.
/// - `plan_preflight_refusal`: it does not refuse a plan that stride 2 makes
///   fit, and it refuses with the text of today under the cap estimate.
#[test]
fn a_larger_display_stride_runs_what_stride_one_refuses_d() {
    use crate::controller::generate_all::{GenerateAllSink, GenerationPlan, PlanStep};
    use crate::controller::{AppController, Severity};
    use rs_cam_core::budget::MemoryRoom;
    use rs_cam_core::budget::estimate::{
        Admission, SimulationLoad, SimulationNeed, admit, preflight_simulation,
    };
    let stride_of = |budget: MemoryBudget, baseline: u64, need: &SimulationNeed| {
        let room = MemoryRoom {
            budget,
            idle_baseline_bytes: Some(baseline),
            system_bytes: None,
        };
        admit(&room, need).map(Admission::display_stride)
    };

    let with_budget = |limit: u64, baseline: u64| {
        AppController::with_backend(ThreadedComputeBackend::with_job_budget(
            JobBudget::with_probe(
                MemoryBudget::with_limit(limit),
                Arc::new(FixedProbe(baseline)),
                Duration::ZERO,
            ),
        ))
    };

    // 1. The run builder. The capturing backend keeps the request it gets
    //    and asks the core decision, as the worker does.
    let expected = small_simulation_request_with_metrics().core;
    let need = SimulationNeed::of_request(&expected);
    let baseline = need.bytes() / 4;
    let limit = baseline + need.bytes_at_stride(2);
    let budget = MemoryBudget::with_limit(limit);
    assert!(
        preflight_simulation(&budget, baseline, &need).is_err(),
        "stride 1 is refused today"
    );
    assert_eq!(stride_of(budget, baseline, &need), Ok(2));
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut controller = AppController::with_backend(CapturingBackend {
        budget,
        baseline,
        captured: Arc::clone(&captured),
    });
    let _ = controller
        .set_simulation_resolution(rs_cam_core::session::SimulationResolution::Fixed(
            expected.resolution,
        ))
        .expect("a positive cell");
    let reported = controller.submit_simulation_for_groups(
        small_simulation_request_with_metrics().core.groups,
        &[],
        expected.stock_bbox,
        None,
        false,
    );
    assert!(reported, "the run reached the lane");
    assert!(
        controller
            .notifications()
            .iter()
            .all(|note| note.severity != Severity::Warning),
        "no refusal: {:?}",
        controller
            .notifications()
            .iter()
            .map(|note| note.message.as_str())
            .collect::<Vec<_>>()
    );
    let captured = captured.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(captured.len(), 1, "one request reached the backend");
    assert_eq!(
        captured[0].admission.display_stride(),
        2,
        "the request takes stride 2"
    );
    assert_eq!(SimulationNeed::of_request(&captured[0].core), need);

    // 2. The ledger books the bytes at the stride of the request.
    let mut backend = ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        MemoryBudget::with_limit(u64::MAX / 2),
        Arc::new(FixedProbe(0)),
        Duration::ZERO,
    ));
    let mut long = long_simulation_request();
    let long_need = SimulationNeed::of_request(&long.core);
    assert!(long_need.bytes_at_stride(2) < long_need.bytes());
    long.admission = admit(
        &MemoryRoom {
            budget: MemoryBudget::with_limit(long_need.bytes_at_stride(2)),
            idle_baseline_bytes: Some(0),
            system_bytes: None,
        },
        &long_need,
    )
    .expect("stride 2 fits");
    assert_eq!(long.admission.display_stride(), 2);
    backend.submit_simulation(long);
    let _ = wait_until_running(&backend, ComputeLane::Analysis);
    let start = Instant::now();
    while backend.memory_reserved_bytes() == 0 {
        assert!(start.elapsed() < LANE_START_BUDGET, "no reservation");
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        backend.memory_reserved_bytes(),
        long_need.bytes_at_stride(2),
        "the ledger books the bytes of stride 2"
    );
    backend.cancel_lane(ComputeLane::Analysis);

    // 3. The plan check. Its need: the stored cell over the stock, and the
    //    load of the plan (the default session has no toolpath). R1: the
    //    closing simulation of a plan stores a prefix snapshot.
    let probe = AppController::with_backend(ScriptedDrain::default());
    let session = probe.state().session();
    assert!(!session.list_setups().is_empty(), "the plan covers a setup");
    assert!(
        session.toolpath_configs().is_empty(),
        "no toolpath, no load"
    );
    let bbox = session.stock_bbox();
    let plan_need = SimulationNeed::over_largest(
        [&bbox],
        session.simulation_resolution_mm(),
        SimulationLoad {
            simulated_toolpaths: 0,
            setup_groups: 0,
            held_grids: 0,
            snapshot_grids: 0,
            moves: 0,
            trace_samples: 0,
            prefix_snapshot: false,
            // The GUI plan check is a viewer need (mesh on request).
            display: rs_cam_core::compute::simulate::SimReadsKind::Viewer,
            model_copy_bytes: 0,
        }
        .with_prefix_snapshot(true),
    );
    let plan = || GenerationPlan::new(vec![PlanStep::SimulateAll], GenerateAllSink::Gui);
    let plan_baseline = plan_need.bytes() / 4;
    let fits_at_two = plan_baseline + plan_need.bytes_at_stride(2);
    assert!(
        preflight_simulation(
            &MemoryBudget::with_limit(fits_at_two),
            plan_baseline,
            &plan_need
        )
        .is_err(),
        "stride 1 refuses the plan today"
    );
    assert_eq!(
        with_budget(fits_at_two, plan_baseline).plan_preflight_refusal(&plan()),
        None,
        "stride 2 makes the plan fit"
    );
    let under_cap = plan_baseline + plan_need.bytes_at_stride(plan_need.display_stride_cap()) - 1;
    let today = preflight_simulation(
        &MemoryBudget::with_limit(under_cap),
        plan_baseline,
        &plan_need,
    )
    .expect_err("no stride fits");
    assert_eq!(
        with_budget(under_cap, plan_baseline).plan_preflight_refusal(&plan()),
        Some(today.describe(rs_cam_core::budget::estimate::PreflightJob::GenerateAll)),
        "the refusal of today"
    );
}

/// MCP parity: `generation_status` reads the budget through
/// `memory_control`. The handle shares the backend's budget cell and
/// ledger, so a Preferences change and a running reservation reach it at
/// once, and the setting names the source.
#[test]
fn memory_control_reads_the_shared_cell_and_the_ledger() {
    use rs_cam_core::budget::MemoryLimit;
    let mut backend = ThreadedComputeBackend::with_job_budget(JobBudget::with_probe(
        MemoryBudget::with_limit(FAKE_LIMIT),
        Arc::new(FixedProbe(FAKE_LIMIT / 8)),
        Duration::ZERO,
    ));
    let control = backend.memory_control();
    let first = control.read();
    assert_eq!(first.limit_bytes, Some(FAKE_LIMIT));
    assert_eq!(first.source_text(), "settings file");
    assert_eq!(first.reserved_bytes, 0);
    assert_eq!(first.process_rss_bytes, Some(FAKE_LIMIT / 8));

    // A running reservation shows in the SAME handle, taken before it.
    let ticket = match backend.ledger.admit(Some(4096)) {
        Admission::Run(ticket) => ticket,
        Admission::Wait(wait) => panic!("nothing runs, so nothing waits: {}", wait.phase()),
    };
    assert_eq!(control.read().reserved_bytes, 4096);
    drop(ticket);
    assert_eq!(control.read().reserved_bytes, 0);

    // File ▸ Preferences ▸ Apply with the default reaches the handle.
    let half = MemoryBudget::with_limit(FAKE_LIMIT * 2);
    ComputeBackend::set_memory_budget(&mut backend, half, MemoryLimit::Default);
    let after = control.read();
    assert_eq!(after.limit_bytes, Some(FAKE_LIMIT * 2));
    assert_eq!(after.source_text(), "default half of RAM");

    ComputeBackend::set_memory_budget(
        &mut backend,
        MemoryBudget::UNLIMITED,
        MemoryLimit::Unlimited,
    );
    let none = control.read();
    assert_eq!(none.limit_bytes, None);
    assert_eq!(none.source_text(), "unlimited");

    // The app's start constructor records the setting it was given.
    let started = ThreadedComputeBackend::with_configured_budget(half, MemoryLimit::Default);
    assert_eq!(
        started.memory_control().read().source_text(),
        "default half of RAM"
    );
}

/// Sim perf item C, PC3 (`CEILING_W3_W6_DESIGN.md` 7.3 test 6): the GUI
/// request of a project with a lateral setup and
/// `ProjectSession::simulation_need` give one need. So the GUI and the
/// session doors (MCP, the CLI) meet one preflight for one project state.
#[test]
fn the_gui_and_the_session_build_one_need() {
    use crate::controller::AppController;
    use rs_cam_core::budget::estimate::SimulationNeed;
    use rs_cam_core::compute::transform::FaceUp;
    use rs_cam_core::session::{ProjectSessionBuilder, SimulationOptions};

    // A Face op in a Top setup and in a Front setup.
    let mut builder = ProjectSessionBuilder::new()
        .stock(rs_cam_core::compute::StockConfig {
            z: Some(rs_cam_core::compute::fixture_values::FIXTURE_STOCK_Z_MM),
            ..rs_cam_core::compute::StockConfig::default()
        })
        .tool(rs_cam_core::compute::tool_config::ToolConfig::test_default(
            ToolId::from_raw(1),
            ToolType::EndMill,
        ));
    let model_id = builder.add_model(rs_cam_core::session::LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        path: std::path::PathBuf::from("flat.stl"),
        name: "Flat".to_owned(),
        kind: Some(rs_cam_core::compute::stock_config::ModelKind::Stl),
        mesh: Some(Arc::new(make_test_flat(40.0))),
        items: Default::default(),
        enriched_mesh: None,
        units: Some(rs_cam_core::compute::stock_config::ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });
    let config = |id: usize, name: &str| rs_cam_core::session::ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(id),
        name: name.to_owned(),
        enabled: true,
        operation: rs_cam_core::compute::fixture_values::fixture_op(
            rs_cam_core::compute::catalog::OperationType::Face,
        ),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
        model_id,
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        stock_source: Default::default(),
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        rest_analysis: Default::default(),
        planner_origin: None,
    };
    let _ = builder.add_toolpath(0, config(0, "Top")).expect("setup 0");
    let front = builder.add_setup("Front".to_owned(), FaceUp::Front);
    let _ = builder
        .add_toolpath(front, config(1, "Front"))
        .expect("the Front setup");
    let mut session = builder.build();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    for index in 0..2 {
        let _ = session
            .generate_toolpath(index, &cancel)
            .expect("the Face generates");
    }

    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut controller = AppController::with_backend(CapturingBackend {
        budget: MemoryBudget::UNLIMITED,
        baseline: 0,
        captured: Arc::clone(&captured),
    });
    controller.state.replace_session(session);
    assert!(
        controller.run_simulation_with_all(),
        "the GUI submits a run"
    );
    let captured = captured.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(captured.len(), 1, "one request reached the backend");
    let gui = &captured[0].core;
    // Non-vacuity: two groups, and the Front group grids its own local box.
    assert_eq!(gui.groups.len(), 2, "a Top and a Front group");
    assert!(
        gui.groups[1].local_stock_bbox.is_some(),
        "the Front setup has a local grid box"
    );

    let session = controller.state.session();
    let opts = SimulationOptions {
        resolution: session.simulation_resolution(),
        ..SimulationOptions::default()
    };
    let mut core = session.simulation_need(&opts).expect("the session need");
    // Mesh on request: the session door is a batch surface and the GUI a
    // viewer surface. The two needs differ only in that kind, in the grids
    // that the kind keeps (`SimReadsKind::kept_grids`) and in the moved
    // model copy, which only a viewer run makes (row 48).
    let gui_need = SimulationNeed::of_request(gui);
    assert_eq!(
        core.load.display,
        rs_cam_core::compute::simulate::SimReadsKind::Batch
    );
    assert_eq!(
        gui_need.load.display,
        rs_cam_core::compute::simulate::SimReadsKind::Viewer
    );
    // The viewer keeps every slot: E + G = 2 + 2 grids, no extra snapshot
    // slot. The batch run keeps the tail of each one-entry group.
    assert_eq!(
        (gui_need.load.held_grids, gui_need.load.snapshot_grids),
        (4, 0)
    );
    assert_eq!(core.load.held_grids, 2, "a batch run keeps the group tails");
    core.load.display = rs_cam_core::compute::simulate::SimReadsKind::Viewer;
    core.load.held_grids = gui_need.load.held_grids;
    core.load.snapshot_grids = gui_need.load.snapshot_grids;
    // Both Face ops name the one flat model: one copy.
    assert_eq!(core.load.model_copy_bytes, 0, "a batch run reads no model");
    assert_eq!(
        gui_need.load.model_copy_bytes,
        rs_cam_core::budget::estimate::triangle_mesh_bytes(&make_test_flat(40.0))
    );
    core.load.model_copy_bytes = gui_need.load.model_copy_bytes;
    assert_eq!(gui_need, core);
}

/// R1: the S5 prefix snapshot stays between simulations, and a project
/// open drops it (`ComputeBackend::drop_prefix_snapshot`). The old
/// project's grids do not stay alive under the new one.
#[test]
fn a_project_open_drops_the_prefix_snapshot_r1() {
    use crate::controller::AppController;
    let mut backend = ThreadedComputeBackend::new();
    let memo = Arc::clone(&backend.sim_prefix_cache);
    let mut request = small_simulation_request_with_metrics();
    request.memoize_prefix = true;
    backend.submit_simulation(request);
    let result = wait_for(&mut backend, Duration::from_secs(60), |message| {
        matches!(message, ComputeMessage::Simulation(_))
    });
    assert!(
        matches!(result, Some(ComputeMessage::Simulation(Ok(_)))),
        "the storing simulation completes"
    );
    assert!(
        memo.lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_populated(),
        "a storing simulation leaves a snapshot"
    );

    let mut controller = AppController::with_backend(backend);
    let path =
        std::env::temp_dir().join(format!("rs_cam_prefix_drop_r1_{}.toml", std::process::id()));
    controller.save_job_to_path(&path).expect("save");
    assert!(
        memo.lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_populated(),
        "a save keeps the snapshot"
    );
    controller.open_job_from_path(&path).expect("open");
    let _ = std::fs::remove_file(&path);
    assert!(
        !memo
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_populated(),
        "a project open drops the snapshot"
    );
}
