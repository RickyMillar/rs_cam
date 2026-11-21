//! PR-2B / A1: project_curve depth-sign convention.
//!
//! The `ProjectCurveParams::depth` field is documented as "positive = into
//! material" (see `project_curve.rs:37`). This test pins that convention
//! down with explicit numerical assertions across all four combinations of
//! `(depth_sign, direction)` so a future refactor can't silently flip the
//! sign — and so the next reader can derive the user-facing meaning from
//! the test rather than re-deriving it from the math.
//!
//! Context: the review `planning/UX_DIALIN_REVIEW_2026-05-20.md` Phase A,
//! TP3. The `GeneratedEmpty` verdict (`session/compute.rs::diagnostics()`)
//! names a toolpath that cuts nothing after generation. Before generation
//! the `ProjectCurveTipAboveSurface` rule of `compute::validate` states
//! the tip position. P47: that rule reads the sign rule of the op
//! (`tip_depth_into_material_mm`, direction and setup flip) and has no
//! auto-fix. The Z values below are in the frame of this standalone
//! kernel call (no setup flip); the machine cuts from +Z, so by the sign
//! rule `FromBelow` with depth -2 is 2 mm INTO the material from the top.
//!
//! This test stays at the `project_curve_toolpath_with_cancel` level (the
//! kernel the Curve runner calls) so the
//! convention is locked at the geometric boundary, independent of GUI /
//! MCP wiring.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::geo::P2;
use rs_cam_core::mesh::{SpatialIndex, make_test_flat};
use rs_cam_core::ops::project_curve::{
    ProjectCurveParams, ProjectDirection, ProjectSide, project_curve_toolpath_with_cancel,
};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::MoveType;

fn small_square() -> Polygon2 {
    Polygon2::new(vec![
        P2::new(-15.0, -15.0),
        P2::new(15.0, -15.0),
        P2::new(15.0, 15.0),
        P2::new(-15.0, 15.0),
    ])
}

/// Min and max Z of all feed moves (skips rapids). Returns None if the
/// toolpath has no feed moves.
fn feed_z_range(tp: &rs_cam_core::toolpath::Toolpath) -> Option<(f64, f64)> {
    let zs: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| matches!(m.move_type, MoveType::Linear { .. }))
        .map(|m| m.target.z)
        .collect();
    if zs.is_empty() {
        return None;
    }
    let mut zmin = f64::INFINITY;
    let mut zmax = f64::NEG_INFINITY;
    for z in zs {
        if z < zmin {
            zmin = z;
        }
        if z > zmax {
            zmax = z;
        }
    }
    Some((zmin, zmax))
}

fn run(direction: ProjectDirection, depth: f64) -> Option<(f64, f64)> {
    let mesh = make_test_flat(100.0);
    let idx = SpatialIndex::build_auto(&mesh);
    let cutter = FlatEndmill::new(6.0, 25.0);
    let poly = small_square();
    let params = ProjectCurveParams {
        depth,
        feed_rate: 800.0,
        plunge_rate: 400.0,
        safe_z: 10.0,
        point_spacing: 1.0,
        direction,
        tool_radius: 3.0,
        side: ProjectSide::Center,
        projection: rs_cam_core::ops::project_curve::ProjectProjection::Cutter,
        setup_z_flipped: false,
    };
    let tp = rs_cam_core::interrupt::run_uncancellable(|cancel| {
        project_curve_toolpath_with_cancel(&poly, &mesh, &idx, &cutter, &params, cancel)
    });
    feed_z_range(&tp)
}

#[test]
fn convention_positive_depth_from_above_cuts_below_surface() {
    // Surface is at z=0; depth=+2 should put cutter at z=-2 (into material).
    let (zmin, zmax) = run(ProjectDirection::FromAbove, 2.0).expect("feed moves emitted");
    assert!(
        (zmin + 2.0).abs() < 1e-6 && (zmax + 2.0).abs() < 1e-6,
        "FromAbove + depth=+2 should put cutter at z=-2 (in material); got z range ({zmin:.3}, {zmax:.3})"
    );
}

#[test]
fn convention_negative_depth_from_above_lifts_above_surface() {
    // depth=-2 from above puts the cutter 2 mm *above* the surface. The
    // ProjectCurveTipAboveSurface rule states this before generation.
    let (zmin, zmax) = run(ProjectDirection::FromAbove, -2.0).expect("feed moves emitted");
    assert!(
        (zmin - 2.0).abs() < 1e-6 && (zmax - 2.0).abs() < 1e-6,
        "FromAbove + depth=-2 should put cutter at z=+2 (in air above surface); \
         got z range ({zmin:.3}, {zmax:.3})"
    );
}

#[test]
fn convention_positive_depth_from_below_cuts_above_bottom_surface() {
    // FromBelow flips the mesh, finds top contact, then unflips and offsets
    // by depth in the cutter-approach direction. For a flat mesh at z=0,
    // depth=+2 puts the cutter at z=+2 (into the material *above* the
    // bottom face, since the cutter approaches from below pointing up).
    let (zmin, zmax) = run(ProjectDirection::FromBelow, 2.0).expect("feed moves emitted");
    assert!(
        (zmin - 2.0).abs() < 1e-6 && (zmax - 2.0).abs() < 1e-6,
        "FromBelow + depth=+2 should put cutter at z=+2 (into material from below); \
         got z range ({zmin:.3}, {zmax:.3})"
    );
}

#[test]
fn convention_negative_depth_from_below_drops_below_bottom_surface() {
    // depth=-2 with from_below puts the cutter at z=-2: 2 mm below the
    // bottom face. A machine that cuts from +Z reaches that point through
    // the material (the sign rule gives +2 mm), so the rule of
    // `compute::validate` is silent here (P47).
    let (zmin, zmax) = run(ProjectDirection::FromBelow, -2.0).expect("feed moves emitted");
    assert!(
        (zmin + 2.0).abs() < 1e-6 && (zmax + 2.0).abs() < 1e-6,
        "FromBelow + depth=-2 should put cutter at z=-2 (2 mm below the bottom face); \
         got z range ({zmin:.3}, {zmax:.3})"
    );
}
