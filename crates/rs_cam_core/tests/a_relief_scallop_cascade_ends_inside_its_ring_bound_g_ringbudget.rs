//! G-RINGBUDGET (2026-12-21): the ring limit of the scallop offset cascade
//! is a BOUND, so a correct cascade on relief never reaches it
//! (`planning/territory_finish_2026-12-20/ringbudget_fix_2026-12-21.md`).
//!
//! The defect. The limit was budgeted from the flat-ground stepover, the
//! WIDEST step that the cusp target allows. On relief each ring steps less
//! than that, so the limit was an estimate and not a bound: a correct
//! cascade ran out of rings with interior left and refused
//! (`OperationError::RingLimit`, G-RINGLIMIT). On wanaka a whole-board tier
//! refused with 154 rings and 4 914 mm² uncut.
//!
//! The fix. The cascade clamps every ring step at a floor
//! (`ring_step_floor_mm`), so the limit comes from that floor and the
//! region's own extent (`scallop_cascade_ring_bound`).
//!
//! The fixture is the A/M9 corrugation: a sharp convex apex every 2 mm
//! narrows every ring below the flat-ground step. The guard below proves that
//! the flat-ground budget truncates this cascade, so the test is not vacuous.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::meshes::sawtooth_plate;
use common::session::{mesh_model, single_op_session, stock_over};
use common::tools::ball_tool_config;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::ScallopConfig;
use rs_cam_core::finish::scallop::{
    ScallopParams, scallop_toolpath_structured_annotated_with_cancel,
};
use rs_cam_core::finish::scallop_math::stepover_from_scallop_flat;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::tool::{BallEndmill, MillingCutter};

/// Half side (mm) of the corrugated plate.
const HALF: f64 = 25.0;
/// Period and amplitude (mm) of the corrugation (the A/M9 fixture).
const PERIOD: f64 = 2.0;
const AMPLITUDE: f64 = 1.0;
/// Ball diameter (mm), cusp target and chord tolerance (mm) of the A/M9 op.
const BALL_D: f64 = 3.0;
const CUSP: f64 = 0.005;
const TOLERANCE: f64 = 0.1;

fn corrugation() -> TriangleMesh {
    sawtooth_plate(HALF, PERIOD, AMPLITUDE)
}

/// The OLD ring limit (`research.rs` before G-RINGBUDGET): the mesh extent
/// plus the tool radius on each side, over twice the flat-ground stepover,
/// plus ten.
fn flat_ground_budget(mesh: &TriangleMesh, cutter: &dyn MillingCutter) -> usize {
    let cusp_r = cutter.cusp_radius_mm();
    let r = cutter.envelope_radius_mm();
    let step = stepover_from_scallop_flat(cusp_r, CUSP).max(cusp_r * 0.05);
    let b = &mesh.bbox;
    let extent = (b.max.x - b.min.x + 2.0 * r).max(b.max.y - b.min.y + 2.0 * r);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a positive ring count far below usize::MAX"
    )]
    let rings = ((extent / step) * 0.5).ceil() as usize;
    rings + 10
}

/// The kernel: the cascade on the mesh rectangle ends with no interior
/// left, and it needs more offsets than the flat-ground budget gave it.
#[test]
fn a_relief_cascade_ends_inside_its_ring_bound() {
    let mesh = corrugation();
    let index = SpatialIndex::build(&mesh, 10.0);
    let cutter = BallEndmill::new(BALL_D, 25.0);
    let params = ScallopParams {
        scallop_height: CUSP,
        tolerance: TOLERANCE,
        ..ScallopParams::default()
    };
    let never_cancel = || false;
    let (_tp, _anns, report) = scallop_toolpath_structured_annotated_with_cancel(
        &mesh,
        &index,
        &cutter,
        &params,
        None,
        None,
        &never_cancel,
    )
    .unwrap_or_else(|stop| panic!("a correct relief cascade must end inside its bound: {stop}"));

    assert_eq!(
        report.untouched_mm2, 0.0,
        "the cascade collapses: no interior is left"
    );
    // On a rectangle each offset is one rectangle, so each offset lifts one
    // ring; the seed ring is the first ring.
    let offsets = report.cascade_ring_count.saturating_sub(1);
    let flat = flat_ground_budget(&mesh, &cutter);
    assert!(
        offsets > flat,
        "vacuity guard: the flat-ground budget ({flat} rings) must truncate this \
         cascade ({offsets} offsets), else the fixture proves nothing"
    );
}

/// The session door (GUI, MCP and CLI): the same op generates and measures
/// zero standing material.
#[test]
fn a_relief_cascade_generates_through_the_session() {
    let op = OperationConfig::Scallop(ScallopConfig {
        scallop_height: CUSP,
        tolerance: TOLERANCE,
        iso_field: false,
        ..ScallopConfig::default()
    });
    let mut session = single_op_session(
        stock_over(HALF, 1.5),
        ball_tool_config(BALL_D),
        mesh_model(corrugation(), "corrugation"),
        "Scallop",
        op,
    );
    let cancel = std::sync::atomic::AtomicBool::new(false);
    if let Err(error) = session.generate_toolpath(0, &cancel).map(|_| ()) {
        panic!("a correct relief cascade must generate: {error}");
    }
    let measured = session
        .result_at(0)
        .expect("generated result")
        .stats
        .truncated_core_mm2;
    assert_eq!(measured, Some(0.0), "a measured zero of standing material");
}
