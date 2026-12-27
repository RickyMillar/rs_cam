//! G-RINGORDER: a finish with separate rings takes the next ring.
//!
//! # The defect
//!
//! The order step of the relink measured a closed ring at no more than 16
//! of its points. On a long ring these points stand farther apart than the
//! rings do. A ring that is two or more pitches away can then look nearer
//! than the next ring. The walk leaves the next ring uncut, and a thin
//! strip stays between two cut areas.
//!
//! # The rule
//!
//! The order step measures a closed ring at all of its vertices. The
//! rotation starts the ring at one of the same vertices. So the distance
//! that selects a ring is the length of the hop to it.
//!
//! # Arms
//!
//! - `a`: nested rings. The visit order is the nesting order, and each hop
//!   is one pitch long.
//! - `b`: an outer family goes in and a hole family goes out, emitted in
//!   turn. The walk goes through the two families from the outer edge in.
//! - `c`: an open run keeps its direction, so only its entry counts.
//!
//! `planning/cut_safety_review_2026-12-23/design_36_ring_order.md` section 4
//! gives the fixtures.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::f64::consts::TAU;

use rs_cam_core::finish::surface_link::{FragmentKind, RelinkParams, relink_fragments_with_kinds};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_core::trace::transform_provenance::ReconcileSet;

const SAFE_Z: f64 = 12.0;
const CUT_FEED: f64 = 800.0;
const PLUNGE_RATE: f64 = 200.0;
const RINGS: usize = 24;
const OUTER_RADIUS_MM: f64 = 20.0;
const PITCH_MM: f64 = 0.5;

/// A closed ring round (`cx`, 0) that starts `first` vertices round.
fn ring(cx: f64, radius: f64, vertices: usize, first: usize) -> Vec<P3> {
    let mut points: Vec<P3> = (0..vertices)
        .map(|k| {
            // The remainder keeps each vertex of one spoke at one angle.
            let spoke = (first + k) % vertices;
            let angle = TAU * spoke as f64 / vertices as f64;
            P3::new(cx + radius * angle.cos(), radius * angle.sin(), 0.0)
        })
        .collect();
    points.push(points[0]);
    points
}

/// Emit each run as a discrete finish does: rapid, plunge, cut, retract.
fn emit(runs: &[Vec<P3>]) -> Toolpath {
    let mut tp = Toolpath::new();
    for run in runs {
        let (first, last) = (run[0], *run.last().unwrap());
        tp.rapid_to_with_intent(P3::new(first.x, first.y, SAFE_Z), MoveIntent::Linking);
        tp.feed_to_with_intent(first, PLUNGE_RATE, MoveIntent::EntryPlunge);
        for p in &run[1..] {
            tp.feed_to_with_intent(*p, CUT_FEED, MoveIntent::FinishingCut);
        }
        tp.rapid_to_with_intent(P3::new(last.x, last.y, SAFE_Z), MoveIntent::Retract);
    }
    tp
}

/// Relink `runs` with the reorder on and the links off. Return the fed
/// points of each fragment, in the order that the tool visits them.
fn visit(runs: &[Vec<P3>], kinds: &[FragmentKind]) -> Vec<Vec<P3>> {
    let mesh = TriangleMesh::from_raw(
        vec![
            P3::new(-50.0, -50.0, 0.0),
            P3::new(50.0, -50.0, 0.0),
            P3::new(50.0, 50.0, 0.0),
            P3::new(-50.0, 50.0, 0.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    let index = SpatialIndex::build(&mesh, 10.0);
    let params = RelinkParams {
        link_tolerance: None,
        // No link: each junction is a retract, so the rapids split the
        // output into the fragments.
        hookup_distance: 0.0,
        stock_to_leave: 0.0,
        sampling: 0.25,
        feed_rate: CUT_FEED,
        plunge_rate: PLUNGE_RATE,
        safe_z: SAFE_Z,
        link_kinematics: None,
        reorder: true,
        boundary: None,
        link_ceiling: None,
        flush_ride: false,
        airborne_links_may_leave_territory: false,
    };
    let (transformed, report) = relink_fragments_with_kinds(
        AnnotatedToolpath::new(emit(runs)),
        &mesh,
        &index,
        &FlatEndmill::new(2.0, 20.0),
        &params,
        Some(kinds),
    );
    assert_eq!(report.fragments, runs.len(), "{report:?}");
    let out = transformed
        .reconcile(&mut ReconcileSet::empty())
        .into_inner()
        .toolpath;
    let fragments: Vec<Vec<P3>> = out
        .moves
        .split(|m| matches!(m.move_type, MoveType::Rapid))
        .filter(|run| !run.is_empty())
        .map(|run| run.iter().map(|m| m.target).collect())
        .collect();
    assert_eq!(
        fragments.len(),
        runs.len(),
        "the pass must keep each fragment, and an empty pass is not green"
    );
    fragments
}

/// The number of pitches from the outer ring to the ring of `run`.
fn ring_number(run: &[P3]) -> usize {
    let steps = (OUTER_RADIUS_MM - run[0].x.hypot(run[0].y)) / PITCH_MM;
    assert!((steps - steps.round()).abs() < 1e-6, "{steps} is no ring");
    steps.round() as usize
}

fn radius_of(number: usize) -> f64 {
    OUTER_RADIUS_MM - PITCH_MM * number as f64
}

#[test]
fn a_nested_rings_are_cut_in_nesting_order() {
    // Ring k starts 8k vertices round. That is half of the old sample
    // stride (16 of 241 moves), so the exit of a ring is as far as possible
    // from the samples of the next ring.
    let runs: Vec<Vec<P3>> = (0..RINGS)
        .map(|k| ring(0.0, radius_of(k), 240, 8 * k))
        .collect();
    let out = visit(&runs, &[FragmentKind::ClosedLoop; RINGS]);

    let order: Vec<usize> = out.iter().map(|run| ring_number(run)).collect();
    assert_eq!(
        order,
        (0..RINGS).collect::<Vec<_>>(),
        "the walk must take the next ring"
    );
    for (k, pair) in out.windows(2).enumerate() {
        let (exit, entry) = (*pair[0].last().unwrap(), pair[1][0]);
        let hop = (entry.x - exit.x).hypot(entry.y - exit.y);
        assert!(
            (hop - PITCH_MM).abs() < 1e-6,
            "the hop from ring {k} is {hop:.6} mm; the pitch is {PITCH_MM} mm"
        );
    }
}

#[test]
fn b_two_families_of_rings_leave_no_strip_between_them() {
    // Family 1 goes in from the outer edge. Family 2 goes out from a hole.
    // The generator emits them in turn. Ring k starts 15k vertices round:
    // half of the old sample stride (31 of 481 moves).
    let runs: Vec<Vec<P3>> = (0..RINGS)
        .map(|k| {
            let number = if k % 2 == 0 { k / 2 } else { RINGS - 1 - k / 2 };
            ring(0.0, radius_of(number), 480, 15 * k)
        })
        .collect();
    let out = visit(&runs, &[FragmentKind::ClosedLoop; RINGS]);

    let order: Vec<usize> = out.iter().map(|run| ring_number(run)).collect();
    assert_eq!(
        order,
        (0..RINGS).collect::<Vec<_>>(),
        "the radii must fall from each ring to the next"
    );
}

#[test]
fn c_an_open_run_is_measured_at_its_entry_only() {
    // The middle of run 1 passes 1.4 mm from the exit of run 0, but the
    // tool must enter run 1 at (30, 1). Ring 2 is 5 mm away.
    let runs = [
        vec![P3::new(-5.0, 0.0, 0.0), P3::new(0.0, 0.0, 0.0)],
        vec![
            P3::new(30.0, 1.0, 0.0),
            P3::new(1.0, 1.0, 0.0),
            P3::new(-30.0, 1.0, 0.0),
        ],
        ring(8.0, 3.0, 48, 0),
    ];
    let kinds = [
        FragmentKind::OpenRun,
        FragmentKind::OpenRun,
        FragmentKind::ClosedLoop,
    ];
    let out = visit(&runs, &kinds);

    // The three runs have different move counts: 2, 3 and 49.
    let order: Vec<usize> = out
        .iter()
        .map(|run| runs.iter().position(|r| r.len() == run.len()).unwrap())
        .collect();
    assert_eq!(order, [0, 2, 1], "an open run cannot start in its middle");
}
