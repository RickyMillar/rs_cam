//! G-DEVMODEL: `collect_checkpoint_column_deviations` takes a world-frame model and gives
//! the numbers of the simulation's own `column_deviations` for that model.
//! The stock origin is not zero. One test uses an identity setup; one uses a
//! setup that is flipped and turned 90 degrees. A third test shows that a
//! checkpoint keeps its group ordinal when the prefix memo replays it.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::sim_prefix::{SimMemo, SimPrefixCache};
use rs_cam_core::compute::simulate::{
    ColumnDeviation, SimGroupEntry, SimToolpathEntry, SimulationRequest,
    collect_checkpoint_column_deviations, group_stock_cut_direction, run_simulation,
    run_simulation_memoized,
};
use rs_cam_core::compute::tool_config::{ToolId, ToolMaterial};
use rs_cam_core::compute::transform::{FaceUp, SetupTransformInfo, ZRotation};
use rs_cam_core::dexel_stock::StockCutDirection;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

const ORIGIN_X: f64 = -7.0;
const ORIGIN_Y: f64 = 11.0;
const ORIGIN_Z: f64 = 23.0;
const W: f64 = 20.0;
const D: f64 = 16.0;
const H: f64 = 10.0;

fn tool() -> Arc<ToolDefinition> {
    Arc::new(ToolDefinition::new(
        Box::new(FlatEndmill::new(2.0, 20.0)),
        2.0,
        30.0,
        2,
        ToolMaterial::Carbide,
    ))
}

/// The memo keys a toolpath by the identity of its `Arc`, so a test that
/// resumes a prefix gives both requests the same `Arc`.
fn entry(id: usize, annotated: &Arc<AnnotatedToolpath>) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(id),
        name: format!("checkpoint{id}"),
        annotated: Arc::clone(annotated),
        tool: tool(),
        tool_id: ToolId::from_raw(0),
        flute_count: 2,
        tool_summary: "2mm Flat".to_owned(),
        semantic_trace: None,
        spindle_rpm: None,
        metrics_not_applicable: false,
        drill_op: None,
        operation_config_hash: id as u64,
    }
}

fn top_pass() -> Arc<AnnotatedToolpath> {
    let mut path = Toolpath::new();
    path.rapid_to(P3::new(ORIGIN_X + 3.0, ORIGIN_Y + 3.0, ORIGIN_Z + H + 2.0));
    path.feed_to(
        P3::new(ORIGIN_X + 3.0, ORIGIN_Y + 3.0, ORIGIN_Z + H - 1.0),
        600.0,
    );
    path.feed_to(
        P3::new(ORIGIN_X + W - 3.0, ORIGIN_Y + 3.0, ORIGIN_Z + H - 1.0),
        600.0,
    );
    Arc::new(AnnotatedToolpath::new(path))
}

/// This is setup-local: Bottom + 90° is deliberately not the identity map.
fn bottom_pass(y: f64) -> Arc<AnnotatedToolpath> {
    let mut path = Toolpath::new();
    path.rapid_to(P3::new(3.0, y, H + 2.0));
    path.feed_to(P3::new(3.0, y, H - 1.0), 600.0);
    path.feed_to(P3::new(D - 3.0, y, H - 1.0), 600.0);
    Arc::new(AnnotatedToolpath::new(path))
}

fn flipped_rotated() -> SetupTransformInfo {
    SetupTransformInfo {
        face_up: FaceUp::Bottom,
        z_rotation: ZRotation::Deg90,
        stock_x: W,
        stock_y: D,
        stock_z: H,
        stock_origin_x: ORIGIN_X,
        stock_origin_y: ORIGIN_Y,
        stock_origin_z: ORIGIN_Z,
    }
}

/// Model height (above the stock bottom) that the flipped group samples:
/// it is 1 mm from the flipped group's column tops and 9 mm from the top
/// group's.
const MODEL_NEAR_BOTTOM: f64 = 1.0;
/// Model height that the identity top group samples: it is 0.5 mm below
/// the uncut top and 0.5 mm above the floor of the top pass.
const MODEL_NEAR_TOP: f64 = H - 0.5;

/// The shared inputs of a request: the toolpaths and the models.
struct Parts {
    top: Arc<AnnotatedToolpath>,
    bottom: [Arc<AnnotatedToolpath>; 2],
    /// The stock-relative model of `SimulationRequest::model_mesh`.
    relative_model: Arc<TriangleMesh>,
    /// The same model in the world frame, as a project holds it.
    world_model: TriangleMesh,
}

fn request(bottom_entries: usize) -> (SimulationRequest, TriangleMesh) {
    request_with_model(bottom_entries, MODEL_NEAR_BOTTOM)
}

fn request_with_model(bottom_entries: usize, model_z: f64) -> (SimulationRequest, TriangleMesh) {
    let parts = parts(model_z);
    (build(&parts, bottom_entries), parts.world_model)
}

fn parts(model_z: f64) -> Parts {
    let world_model = TriangleMesh::from_raw(
        vec![
            P3::new(ORIGIN_X, ORIGIN_Y, ORIGIN_Z + model_z),
            P3::new(ORIGIN_X + W, ORIGIN_Y, ORIGIN_Z + model_z),
            P3::new(ORIGIN_X + W, ORIGIN_Y + D, ORIGIN_Z + model_z),
            P3::new(ORIGIN_X, ORIGIN_Y + D, ORIGIN_Z + model_z),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    // `SimulationRequest::model_mesh` is stock-relative, while checkpoint
    // collection accepts this world-frame mesh.
    let relative_model = TriangleMesh::from_raw(
        world_model
            .vertices
            .iter()
            .map(|p| P3::new(p.x - ORIGIN_X, p.y - ORIGIN_Y, p.z - ORIGIN_Z))
            .collect(),
        world_model.triangles.clone(),
    );
    Parts {
        top: top_pass(),
        bottom: [bottom_pass(4.0), bottom_pass(8.0)],
        relative_model: Arc::new(relative_model),
        world_model,
    }
}

fn build(parts: &Parts, bottom_entries: usize) -> SimulationRequest {
    let bottom = flipped_rotated();
    SimulationRequest {
        groups: vec![
            SimGroupEntry {
                toolpaths: vec![entry(1, &parts.top)],
                direction: StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            },
            SimGroupEntry {
                toolpaths: parts
                    .bottom
                    .iter()
                    .zip(2..)
                    .take(bottom_entries)
                    .map(|(annotated, id)| entry(id, annotated))
                    .collect(),
                direction: group_stock_cut_direction(bottom.face_up),
                local_stock_bbox: Some(bottom.effective_stock_bbox()),
                local_to_global: Some(bottom),
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            },
        ],
        stock_bbox: BoundingBox3 {
            min: P3::new(ORIGIN_X, ORIGIN_Y, ORIGIN_Z),
            max: P3::new(ORIGIN_X + W, ORIGIN_Y + D, ORIGIN_Z + H),
        },
        stock_top_z: ORIGIN_Z + H,
        resolution: 1.0,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5_000.0,
        model_mesh: Some(Arc::clone(&parts.relative_model)),
        kinematics: None,
    }
}

fn columns_bits(columns: &[ColumnDeviation]) -> Vec<(usize, usize, u64, u64, u32, u32)> {
    columns
        .iter()
        .map(|column| {
            (
                column.row,
                column.col,
                column.x.to_bits(),
                column.y.to_bits(),
                column.dev.to_bits(),
                column.top_z.to_bits(),
            )
        })
        .collect()
}

#[test]
fn checkpoint_deviations_match_the_completed_group_under_nonzero_origin_and_flip() {
    let (request, world_model) = request(2);
    let result = run_simulation(
        &request,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        &AtomicBool::new(false),
    )
    .expect("simulation");
    let ordinary: Vec<_> = result
        .column_deviations
        .as_ref()
        .expect("a stated model produces column deviations")
        .iter()
        .filter(|column| column.group == 1)
        .cloned()
        .collect();
    let checkpoint = result
        .checkpoints
        .last()
        .expect("the second group has checkpoints");

    assert_eq!(checkpoint.group_ordinal, 1, "target checkpoint is group 1");
    assert!(
        !ordinary.is_empty(),
        "the flipped group samples the flat model"
    );
    let checkpoint_columns = collect_checkpoint_column_deviations(checkpoint, &world_model);
    assert_eq!(
        columns_bits(&checkpoint_columns),
        columns_bits(&ordinary),
        "checkpoint deviations must equal the completed simulation's group-1 columns"
    );
}

#[test]
fn checkpoint_deviations_match_the_completed_identity_group_under_nonzero_origin() {
    let (request, world_model) = request_with_model(2, MODEL_NEAR_TOP);
    let result = run_simulation(
        &request,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        &AtomicBool::new(false),
    )
    .expect("simulation");
    let ordinary: Vec<_> = result
        .column_deviations
        .as_ref()
        .expect("a stated model produces column deviations")
        .iter()
        .filter(|column| column.group == 0)
        .cloned()
        .collect();
    // Group 0 holds one toolpath, so its first checkpoint is its final one.
    let checkpoint = result
        .checkpoints
        .first()
        .expect("group 0 has a checkpoint");

    assert_eq!(checkpoint.group_ordinal, 0, "target checkpoint is group 0");
    assert!(
        checkpoint.mesh_frame.is_none(),
        "group 0 is an identity setup"
    );
    assert!(
        !ordinary.is_empty(),
        "the identity group samples the flat model"
    );
    // The identity group reports world x: with ORIGIN_X < 0, some columns
    // have x < 0, which a stock-relative x (0..W) never has.
    assert!(
        ordinary.iter().any(|column| column.x < 0.0),
        "identity columns are in the world frame"
    );
    let checkpoint_columns = collect_checkpoint_column_deviations(checkpoint, &world_model);
    assert_eq!(
        columns_bits(&checkpoint_columns),
        columns_bits(&ordinary),
        "checkpoint deviations must equal the completed simulation's group-0 columns"
    );
}

#[test]
fn memo_replay_preserves_target_checkpoint_group_ordinal() {
    let parts = parts(MODEL_NEAR_BOTTOM);
    let warm = build(&parts, 1);
    let resumed_request = build(&parts, 2);
    let mut cache = SimPrefixCache::new();
    let cancel = AtomicBool::new(false);

    run_simulation_memoized(
        &warm,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        &cancel,
        |_| {},
        Some(SimMemo {
            cache: &mut cache,
            store: true,
        }),
    )
    .expect("warm simulation");
    let resumed = run_simulation_memoized(
        &resumed_request,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        &cancel,
        |_| {},
        Some(SimMemo {
            cache: &mut cache,
            store: true,
        }),
    )
    .expect("resumed simulation");

    assert_eq!(cache.stats().hits, 1, "the second run replays the memo");
    assert!(
        resumed
            .checkpoints
            .iter()
            .filter(|checkpoint| checkpoint.group_ordinal == 1)
            .count()
            == 2,
        "both target-group checkpoints retain group ordinal 1 after replay"
    );
}
