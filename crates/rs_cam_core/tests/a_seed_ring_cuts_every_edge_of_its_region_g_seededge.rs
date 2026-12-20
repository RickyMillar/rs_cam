//! G-SEEDEDGE (`planning/territory_finish_2026-12-20/seedring_fix_report_2026-12-20.md`,
//! section 10): the scallop seed ring is the region boundary itself, so each
//! of its points lies exactly on a region edge. The emission sent those
//! points through `RegionSet::contains`, which is half-open on an edge: it
//! kept the bottom and left edges and dropped the top and right edges. So
//! the top and right edges of a region stayed uncut, and the place where the
//! seed emission ended depended on how densely the seed was sampled.
//!
//! The fix keeps the seed rings out of the region test; coverage and the
//! slope band still apply (`finish/scallop/research.rs`, `keep_point`).
//!
//! This sentry runs a scallop over a rectangle region on a flat plane, in
//! the discrete and in the continuous emission, and checks that each of the
//! four edges is cut: the fed points on the edge reach both of its ends and
//! no gap between them is longer than the ring sample bound.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use common::meshes::height_field;
use rs_cam_core::finish::scallop::{RingSampleBound, ScallopParams};
use rs_cam_core::geo::P2;
use rs_cam_core::geometry::region_set::RegionSet;
use rs_cam_core::mesh::SpatialIndex;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::BallEndmill;
use rs_cam_core::toolpath::{MoveType, Toolpath};

/// The plane covers `[-HALF, HALF]` in X and Y, well past the region.
const HALF: f64 = 10.0;
const STEP: f64 = 0.5;
const PLANE_Z: f64 = 2.0;
/// The region rectangle `(x0, y0, x1, y1)`, inside the plane on every side.
const RECT: (f64, f64, f64, f64) = (-6.0, -4.0, 6.0, 4.0);
const BALL_D: f64 = 2.0;
const SCALLOP_H: f64 = 0.03;
const TOL: f64 = 0.05;
/// A fed point is on an edge when it is this close to the edge line (mm).
const ON_EDGE_MM: f64 = 1e-6;

fn rect() -> Polygon2 {
    let (x0, y0, x1, y1) = RECT;
    Polygon2::new(vec![
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ])
}

fn generate(continuous: bool) -> Toolpath {
    let mesh = height_field(HALF, STEP, |_, _| PLANE_Z);
    let index = SpatialIndex::build_auto(&mesh);
    let cutter = BallEndmill::new(BALL_D, 25.0);
    let region = RegionSet::new(vec![rect()]);
    let params = ScallopParams {
        scallop_height: SCALLOP_H,
        tolerance: TOL,
        continuous,
        ..ScallopParams::default()
    };
    rs_cam_core::finish::scallop::scallop_toolpath_structured_annotated_with_cancel(
        &mesh,
        &index,
        &cutter,
        &params,
        None,
        Some(&region),
        &rs_cam_core::interrupt::NeverCancel,
    )
    .unwrap()
    .0
}

/// The largest uncut length along the edge `a -> b`: the gaps between the
/// fed points on the edge, and from each end to the nearest of them. The
/// full edge length when no fed point is on it.
fn largest_uncut(tp: &Toolpath, a: P2, b: P2) -> (f64, usize) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    let mut ts: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| !matches!(m.move_type, MoveType::Rapid))
        .filter_map(|m| {
            let p = m.target;
            let perp = ((p.x - a.x) * dy - (p.y - a.y) * dx).abs() / len;
            let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / len;
            (perp < ON_EDGE_MM && t > -ON_EDGE_MM && t < len + ON_EDGE_MM).then_some(t)
        })
        .collect();
    ts.sort_by(f64::total_cmp);
    let count = ts.len();
    let mut ends = vec![0.0];
    ends.extend(ts);
    ends.push(len);
    let worst = ends.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    (worst, count)
}

fn check(continuous: bool) {
    let tp = generate(continuous);
    // The ring sample bound of the shipped policy: the longest chord a seed
    // ring has after `FlattenPolicy::apply_sample_bound`.
    let bound = RingSampleBound::FlatGroundStepover
        .max_segment_mm(BALL_D / 2.0, SCALLOP_H, TOL)
        .unwrap();
    let (x0, y0, x1, y1) = RECT;
    let edges = [
        ("bottom", P2::new(x0, y0), P2::new(x1, y0)),
        ("right", P2::new(x1, y0), P2::new(x1, y1)),
        ("top", P2::new(x1, y1), P2::new(x0, y1)),
        ("left", P2::new(x0, y1), P2::new(x0, y0)),
    ];
    let mut failures = Vec::new();
    for (name, a, b) in edges {
        let (worst, count) = largest_uncut(&tp, a, b);
        eprintln!(
            "continuous {continuous}: {name} edge: {count} fed points, largest uncut \
             {worst:.4} mm (bound {bound:.4} mm), {} moves",
            tp.moves.len()
        );
        if worst > bound + ON_EDGE_MM {
            failures.push(format!("{name}: {worst:.4} mm uncut ({count} fed points)"));
        }
    }
    assert!(
        failures.is_empty(),
        "continuous {continuous}: the seed ring leaves an edge of its region uncut \
         (bound {bound:.4} mm): {failures:?}"
    );
}

#[test]
fn a_discrete_scallop_cuts_every_edge_of_its_region() {
    check(false);
}

#[test]
fn a_continuous_scallop_cuts_every_edge_of_its_region() {
    check(true);
}
