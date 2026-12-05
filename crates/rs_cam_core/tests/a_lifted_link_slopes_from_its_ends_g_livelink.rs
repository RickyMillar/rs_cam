//! G-LIVELINK Parts B and C — a lifted link of a finishing op slopes from
//! its ends, and its landing reads the tool's real profile.
//!
//! # Part B: the sloped ends ("fade-in clearance")
//!
//! A lifted link had a vertical leg at each end, so the machine stopped
//! four times per hop and the leg ran at the plunge rate. Now the
//! clearance fades in from each end over one envelope radius `b`:
//! `h(s) = r(s) + link_clearance(s) * min(1, d(s) / b)`, with `r` the
//! no-touch height (`max(surface, required_tip_z)`). An end point at or
//! above `r` is a point of the taut string, so that end has no vertical
//! leg. An end point under `r` keeps its leg.
//!
//! # Part C: the landing
//!
//! A lifted link plunges onto its entry only when the stock that the
//! cutter's real profile would cut there is more than the flush skim
//! (`required_tip_z(entry) - entry.z > 0.15 mm`). The flat-disc read made a
//! plunge on a slope with no stock over it, and under a 0.05 mm cusp.
//!
//! # The fixtures
//!
//! A flat plate at Z 0 (or a plane at slope 0.3) and a stock on a 0.25 mm
//! grid that an earlier tool cut, so every column is machined. Each case
//! calls the kernel with the finishing stage parameters (`flush_ride`, a
//! ceiling on the stock, the snapshot read).
//!
//! Red proof, measured 2026-11-27 before Parts B and C: the sloped-end case
//! had a vertical exit leg and a vertical landing, the slope and the cusp
//! cases landed as plunges.
//!
//! ```text
//! cargo test -p rs_cam_core -q --test a_lifted_link_slopes_from_its_ends_g_livelink
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::finish::surface_link::{
    LinkCeiling, LinkStockRead, RelinkParams, RelinkReport, relink_fragments_reading,
};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::stock::radial_profile::LUT_SAMPLES;
use rs_cam_core::surface::dropcutter::point_drop_cutter;
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter};
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_core::trace::transform_provenance::ReconcileSet;

const CELL_MM: f64 = 0.25;
/// The lift over machined ground: 0.5 mm, at least one cell.
const LIFT_MM: f64 = rs_cam_core::toolpath::MACHINED_GROUND_CLEARANCE_MM;
const SAFE_Z: f64 = 20.0;
const FEED: f64 = 1000.0;
const PLUNGE: f64 = 300.0;
const EPS: f64 = 1e-6;
/// The slope of the plane of the Part C slope case.
const SLOPE: f64 = 0.3;
/// The exit and the entry of every hop, on the line Y 0.
const EXIT_X: f64 = -10.0;
const ENTRY_X: f64 = 10.0;

fn plate() -> TriangleMesh {
    common::meshes::height_field(30.0, 5.0, |_, _| 0.0)
}

fn slope() -> TriangleMesh {
    common::meshes::height_field(30.0, 5.0, |x, _| SLOPE * x)
}

fn flat6() -> FlatEndmill {
    FlatEndmill::new(6.0, 25.0)
}

/// A stock that an earlier tool cut column by column along Y, each
/// column to `top_of(x)` at its centre. Every column is machined.
fn column_stock(top_of: impl Fn(f64) -> f64) -> TriDexelStock {
    let mut stock = TriDexelStock::from_stock(-25.0, -25.0, 25.0, 25.0, -12.0, 12.0, CELL_MM);
    // Narrower than one cell: each pass lowers one column of cells.
    let earlier = FlatEndmill::new(0.2, 25.0);
    let lut = rs_cam_core::tool::body::cut_table(&earlier, LUT_SAMPLES);
    // One pass over each column of grid nodes (`origin + n * cell`).
    for n in 0..=200 {
        let x = -25.0 + CELL_MM * f64::from(n);
        stock.stamp_linear_segment(
            &lut,
            earlier.radius(),
            P3::new(x, -27.0, top_of(x)),
            P3::new(x, 27.0, top_of(x)),
            StockCutDirection::FromTop,
        );
    }
    stock
}

/// Two runs on the line Y 0, at the drop-cutter height of `cutter` on
/// `mesh`: one that ends at [`EXIT_X`], one that starts at [`ENTRY_X`].
fn two_runs(mesh: &TriangleMesh, cutter: &dyn MillingCutter) -> Toolpath {
    let index = SpatialIndex::build(mesh, 6.0);
    let z = |x: f64| point_drop_cutter(x, 0.0, mesh, &index, cutter).z;
    let mut tp = Toolpath::new();
    for (x0, x1) in [(EXIT_X - 5.0, EXIT_X), (ENTRY_X, ENTRY_X + 5.0)] {
        tp.rapid_to(P3::new(x0, 0.0, SAFE_Z));
        tp.feed_to(P3::new(x0, 0.0, z(x0)), PLUNGE);
        tp.feed_to(P3::new(x1, 0.0, z(x1)), FEED);
        tp.rapid_to(P3::new(x1, 0.0, SAFE_Z));
    }
    tp
}

fn relink(
    mesh: &TriangleMesh,
    stock: &TriDexelStock,
    cutter: &dyn MillingCutter,
) -> (Toolpath, RelinkReport) {
    let index = SpatialIndex::build(mesh, 6.0);
    let params = RelinkParams {
        hookup_distance: 30.0,
        stock_to_leave: 0.0,
        sampling: 0.5,
        feed_rate: FEED,
        plunge_rate: PLUNGE,
        safe_z: SAFE_Z,
        link_tolerance: None,
        link_kinematics: None,
        reorder: false,
        boundary: None,
        link_ceiling: Some(LinkCeiling {
            stock: Some(stock),
            tool_radius: cutter.radius(),
            fallback_top_z: 12.0,
            obstacles: None,
        }),
        flush_ride: true,
        airborne_links_may_leave_territory: true,
    };
    let (linked, report) = relink_fragments_reading(
        AnnotatedToolpath::new(two_runs(mesh, cutter)),
        mesh,
        &index,
        cutter,
        &params,
        None,
        LinkStockRead::Snapshot,
    );
    (
        linked
            .reconcile(&mut ReconcileSet::empty())
            .into_inner()
            .toolpath,
        report,
    )
}

/// The junction: the exit point, then each move of the link up to and
/// including the landing onto the entry.
fn junction(tp: &Toolpath) -> (P3, Vec<rs_cam_core::toolpath::Move>) {
    let exit_i = tp
        .moves
        .iter()
        .position(|m| (m.target.x - EXIT_X).abs() < EPS && m.move_type != MoveType::Rapid)
        .expect("the exit");
    // The landing is the move before the cut of the second run.
    let landing_i = tp
        .moves
        .iter()
        .position(|m| (m.target.x - (ENTRY_X + 5.0)).abs() < EPS)
        .expect("the cut of the second run")
        - 1;
    assert!(landing_i > exit_i);
    (
        tp.moves[exit_i].target,
        tp.moves[exit_i + 1..=landing_i].to_vec(),
    )
}

/// The ridge of the Part B cases: 0.6 mm stock over |X| <= 1, machined to
/// the plate elsewhere.
fn ridge(x: f64) -> f64 {
    if x.abs() <= 1.0 { 0.6 } else { 0.0 }
}

/// The no-touch height `r` of the flat tool at `(x, 0)` over the plate.
fn r_flat(stock: &TriDexelStock, x: f64) -> f64 {
    let tool = flat6();
    stock
        .max_clearance_tip_z_for_profile(x, 0.0, tool.radius(), &tool)
        .expect("over the stock")
        .max(0.0)
}

#[test]
fn a_lifted_link_over_a_ridge_slopes_from_both_ends() {
    let stock = column_stock(ridge);
    assert!(stock.machined_under_disc(0.0, 0.0, flat6().radius()));
    let (tp, report) = relink(&plate(), &stock, &flat6());
    assert_eq!(report.clearance_hops, 1, "{report:?}");
    let (exit, moves) = junction(&tp);

    // No vertical move: each move of the link travels in XY.
    let mut prev = exit;
    for m in &moves {
        assert!(
            (m.target.x - prev.x).hypot(m.target.y - prev.y) > EPS,
            "a vertical move in the link: {prev:?} -> {:?}; link {moves:?}",
            m.target
        );
        prev = m.target;
    }
    assert_eq!(
        moves.last().map(|m| m.intent),
        Some(MoveIntent::Linking),
        "a true entry lands as a ride"
    );

    // Each point and each chord quarter point: at or above `r`; past one
    // tool radius from both ends, at or above `r + link_clearance`.
    let b = flat6().radius();
    let full = LIFT_MM.max(CELL_MM);
    let mut prev = exit;
    for m in &moves {
        let (a, c) = (prev, m.target);
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (x, z) = (a.x + (c.x - a.x) * t, a.z + (c.z - a.z) * t);
            let r = r_flat(&stock, x);
            assert!(z >= r - EPS, "under r at X {x}: {z} < {r}");
            if x > EXIT_X + b && x < ENTRY_X - b {
                assert!(
                    z >= r + full - EPS,
                    "under r + clearance at X {x}: {z} < {}",
                    r + full
                );
            }
        }
        prev = c;
    }
}

#[test]
fn stock_standing_over_the_exit_keeps_the_exit_leg() {
    // The ridge, and 0.6 mm of stock standing over the exit.
    let stock = column_stock(|x| {
        if (x - EXIT_X).abs() <= 1.0 {
            0.6
        } else {
            ridge(x)
        }
    });
    let (tp, report) = relink(&plate(), &stock, &flat6());
    assert_eq!(report.clearance_hops, 1, "{report:?}");
    let (exit, moves) = junction(&tp);
    let first = moves.first().expect("a link move").target;
    assert!(
        (first.x - exit.x).abs() < EPS && (first.y - exit.y).abs() < EPS && first.z > exit.z,
        "the exit keeps its vertical leg: {exit:?} -> {first:?}"
    );
    assert!(
        first.z >= r_flat(&stock, EXIT_X) + LIFT_MM.max(CELL_MM) - EPS,
        "the leg rises to r + the full clearance: {first:?}"
    );
}

/// The landing of the hop between the two runs.
fn landing(mesh: &TriangleMesh, stock: &TriDexelStock, cutter: &dyn MillingCutter) -> MoveIntent {
    let (tp, report) = relink(mesh, stock, cutter);
    assert_eq!(report.clearance_hops, 1, "{report:?}");
    let (_, moves) = junction(&tp);
    moves.last().expect("the landing").intent
}

#[test]
fn an_entry_on_a_slope_with_no_stock_over_it_lands_as_a_ride() {
    // A ball on the plane, the stock cut to the plane in every column.
    let ball = BallEndmill::new(6.0, 25.0);
    let stock = column_stock(|x| SLOPE * x);
    assert_eq!(landing(&slope(), &stock, &ball), MoveIntent::Linking);
}

#[test]
fn an_entry_under_a_small_cusp_lands_as_a_ride() {
    // 0.05 mm of stock around the entry, the ridge between the ends.
    let stock = column_stock(|x| if x >= ENTRY_X - 4.0 { 0.05 } else { ridge(x) });
    assert_eq!(landing(&plate(), &stock, &flat6()), MoveIntent::Linking);
}

#[test]
fn an_entry_under_standing_stock_lands_as_a_plunge() {
    // 0.5 mm of stock around the entry, the ridge between the ends.
    let stock = column_stock(|x| if x >= ENTRY_X - 4.0 { 0.5 } else { ridge(x) });
    assert_eq!(landing(&plate(), &stock, &flat6()), MoveIntent::EntryPlunge);
}
