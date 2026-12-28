//! CDEV (sim perf 2026-12, `COLUMN_DEV_DESIGN.md` 2.5): a simulation run
//! stores no column deviations. A reader collects them from the tail
//! checkpoint of each group through `collect_checkpoint_column_deviations`
//! (`common/column_deviations.rs`, `tail_column_deviations`).
//!
//! The fixture has two groups with two entries each. Group 0 is an identity
//! setup; group 1 is flipped and turned 90 degrees. The stock origin is not
//! zero. The model is one flat plate, so the relevance threshold of
//! `collect_column_deviations` is its 2 mm floor. Some columns of each group
//! lie between 1 mm and 2 mm from the plate, so a change of that floor moves
//! the column count.
//!
//! - C1: the count and the FNV-1a digest of the helper output equal a pin.
//! - C2: each group gives a non-empty set, and the groups come in order 0, 1.
//! - C3: the memory estimate of the request equals a pin.
//!
//! The pins are regression pins for the injections I1 to I4 of the design.
//! The proof that the door gives the old stored field is perf4
//! (`column_deviation_is_the_same_and_fast_perf4.rs`), not this file.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

#[path = "common/column_deviations.rs"]
mod column_deviations;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use column_deviations::{columns_digest, tail_column_deviations};
use rs_cam_core::budget::estimate::{Admission, SimulationNeed, triangle_mesh_bytes};
use rs_cam_core::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationRequest, collect_checkpoint_column_deviations,
    group_stock_cut_direction, run_simulation,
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
const H: f64 = 4.0;
/// The plate height above the stock bottom. Group 0 cuts its columns to
/// `H - 1` (0.8 mm from the plate) and leaves others at `H` (1.8 mm).
/// Group 1 cuts from the bottom to 1 mm above it (1.2 mm from the plate)
/// and leaves others at 0 (2.2 mm, out of the 2 mm threshold).
const PLATE_Z: f64 = 2.2;

/// The pinned (count, digest) of the helper output (C1), from the first
/// run (COLUMN_DEV compile-and-gate stage, 2026-12-11). This fixture is
/// new, so no stored field ever existed for it. The ties: the per-group
/// counts and the `dev` values are derived and asserted in C1 below, and
/// the helper output equals the door on the two tail checkpoints of the
/// same run. The door equals the old stored field by perf4 and devmodel.
const C1_PIN: Option<(usize, u64)> = Some((427, 4_964_962_029_753_583_535));

/// The pinned `SimulationNeed::of_request(..).bytes()` of the request
/// (C3), from the first run (2026-12-11). The tie: `budget/` reads no
/// deleted field, and the change to `budget/estimate.rs` is a doc comment
/// only, so the value is the value of HEAD 35882545e.
const C3_PIN: Option<u64> = Some(208_164);

/// The columns that one group-1 pass cuts: the 2 mm tool covers the cells
/// within 1 mm of the 10 mm segment at the 1 mm cell. That is 11 cells
/// along the segment times 3 rows (the centre row and the rows at 1 mm),
/// plus the 2 end cells on the centre row.
const CUT_COLUMNS_PER_PASS: usize = 11 * 3 + 2;

fn tool() -> Arc<ToolDefinition> {
    Arc::new(ToolDefinition::new(
        Box::new(FlatEndmill::new(2.0, 20.0)),
        2.0,
        30.0,
        2,
        ToolMaterial::Carbide,
    ))
}

fn entry(id: usize, annotated: Arc<AnnotatedToolpath>) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(id),
        name: format!("cdev{id}"),
        annotated,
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

/// A world-frame pass 1 mm into the top of the stock, along X at `y`.
fn top_pass(y: f64) -> Arc<AnnotatedToolpath> {
    let mut path = Toolpath::new();
    path.rapid_to(P3::new(ORIGIN_X + 3.0, ORIGIN_Y + y, ORIGIN_Z + H + 2.0));
    path.feed_to(
        P3::new(ORIGIN_X + 3.0, ORIGIN_Y + y, ORIGIN_Z + H - 1.0),
        600.0,
    );
    path.feed_to(
        P3::new(ORIGIN_X + W - 3.0, ORIGIN_Y + y, ORIGIN_Z + H - 1.0),
        600.0,
    );
    Arc::new(AnnotatedToolpath::new(path))
}

/// A setup-local pass 1 mm into the flipped stock, along local X at `y`.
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

/// The request and the world model. The world model comes first; the
/// request holds it moved by `-origin`, as `ProjectSession::run_simulation`
/// does.
fn request() -> (SimulationRequest, TriangleMesh) {
    let world_model = TriangleMesh::from_raw(
        vec![
            P3::new(ORIGIN_X, ORIGIN_Y, ORIGIN_Z + PLATE_Z),
            P3::new(ORIGIN_X + W, ORIGIN_Y, ORIGIN_Z + PLATE_Z),
            P3::new(ORIGIN_X + W, ORIGIN_Y + D, ORIGIN_Z + PLATE_Z),
            P3::new(ORIGIN_X, ORIGIN_Y + D, ORIGIN_Z + PLATE_Z),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    let relative_model = TriangleMesh::from_raw(
        world_model
            .vertices
            .iter()
            .map(|p| P3::new(p.x - ORIGIN_X, p.y - ORIGIN_Y, p.z - ORIGIN_Z))
            .collect(),
        world_model.triangles.clone(),
    );
    let bottom = flipped_rotated();
    let request = SimulationRequest {
        groups: vec![
            SimGroupEntry {
                toolpaths: vec![entry(1, top_pass(4.0)), entry(2, top_pass(9.0))],
                direction: StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            },
            SimGroupEntry {
                toolpaths: vec![entry(3, bottom_pass(4.0)), entry(4, bottom_pass(8.0))],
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
        reads: rs_cam_core::compute::simulate::SimReads::Viewer {
            deviation_models: vec![Arc::new(relative_model)],
        },
        kinematics: None,
    };
    (request, world_model)
}

/// C1 and C2: the helper output of the run equals the pin, and each group
/// gives a non-empty set, in group order.
#[test]
fn the_tail_checkpoints_give_the_pinned_column_deviations() {
    let (request, world_model) = request();
    let result = run_simulation(&request, Admission::unbudgeted(), &AtomicBool::new(false))
        .expect("simulation");
    assert_eq!(
        result.checkpoints.len(),
        4,
        "one checkpoint per entry, two groups of two entries"
    );
    let cols = tail_column_deviations(&result, &world_model);

    // C2: non-vacuity and group order.
    let mut groups: Vec<usize> = cols.iter().map(|c| c.group).collect();
    groups.dedup();
    assert_eq!(
        groups,
        vec![0, 1],
        "each group gives columns, in group order (group 0, then group 1)"
    );

    // C1, derived part. Group 0: every column is inside the 2 mm floor
    // (0.8 mm cut, 1.8 mm uncut), so the count is the grid count of
    // `budget::grid::grid_cells`, 21 x 17. Group 1: only the cut columns
    // (1.2 mm) are inside it; the uncut ones (2.2 mm) are not.
    let group_0: Vec<_> = cols.iter().filter(|c| c.group == 0).collect();
    let group_1: Vec<_> = cols.iter().filter(|c| c.group == 1).collect();
    assert_eq!(
        group_0.len(),
        rs_cam_core::budget::grid::grid_cells(W, D, 1.0),
        "group 0 gives one column per grid cell"
    );
    assert_eq!(
        group_1.len(),
        2 * CUT_COLUMNS_PER_PASS,
        "group 1 gives its cut columns only"
    );
    // A column top lies between the cut floor and the uncut face of its
    // group (an edge cell of a pass can sit between the two). Group 0 tops
    // lie in [H - 1, H], so `dev` lies in [0.8, 1.8]. Group 1 tops lie in
    // [0, 1] above the stock bottom, and only tops at 0.2 or more are
    // inside the 2 mm floor, so `dev` lies in [-2.0, -1.2].
    let within = |dev: f32, lo: f64, hi: f64| {
        let d = f64::from(dev);
        d >= lo - 1e-4 && d <= hi + 1e-4
    };
    assert!(
        group_0
            .iter()
            .all(|c| within(c.dev, H - 1.0 - PLATE_Z, H - PLATE_Z)),
        "a group-0 column lies 0.8 mm to 1.8 mm above the plate"
    );
    assert!(
        group_1.iter().all(|c| within(c.dev, -2.0, 1.0 - PLATE_Z)),
        "a group-1 column lies 1.2 mm to 2.0 mm below the plate"
    );

    // Same-run cross-check: the helper equals the door on the tail
    // checkpoint of each group (entries 2 and 4).
    let mut by_door = Vec::new();
    for tail in [1, 3] {
        let checkpoint = result.checkpoints.get(tail).expect("a tail checkpoint");
        by_door.extend(
            collect_checkpoint_column_deviations(checkpoint, &world_model)
                .expect("a viewer run keeps every stock"),
        );
    }
    assert_eq!(
        columns_digest(&by_door),
        columns_digest(&cols),
        "the helper reads the tail checkpoint of each group"
    );

    // C1: the pinned digest.
    let actual = columns_digest(&cols);
    assert_eq!(
        Some(actual),
        C1_PIN,
        "the column deviations of the group tails moved; pin C1_PIN = Some({actual:?}) \
         only at the compile-and-gate stage"
    );
}

/// C3: the memory estimate of the request does not move. The run stores no
/// column deviations, and the estimate never booked them. Row 48: the stock
/// is not at the world origin, so the estimate books the moved copy of the
/// one deviation model above the pin.
#[test]
fn the_estimate_of_the_request_is_pinned() {
    let (request, world_model) = request();
    let model_copy = triangle_mesh_bytes(&world_model);
    let actual = SimulationNeed::of_request(&request).bytes() - model_copy;
    assert_eq!(
        Some(actual),
        C3_PIN,
        "the estimate of the request moved; pin C3_PIN = Some({actual}) only at the \
         compile-and-gate stage"
    );
}
