//! G-LIVELINK — a finishing link reads the stock as it is when the link
//! runs, and a lifted link over machined ground lifts by the machined-ground clearance (0.5 mm, at least one cell).
//!
//! # The two rules
//!
//! 1. `LinkStockRead::LiveChain`: the link kernel stamps the fed moves it
//!    emits into a copy of the remaining stock. A ceiling read sees the
//!    cuts of the chain the link is in (the fed moves since the last
//!    rapid). The cuts of an earlier chain are not read: a later stage can
//!    run that chain after this one.
//! 2. The clearance of a lifted link sample over its ceiling is one cell of
//!    the stock grid when every column under the tool is machined
//!    (`DexelGrid::machined`: a stamp lowered the column, and no stock
//!    change added material after it). In every other case it is
//!    `PLUNGE_CLEARANCE_MM`.
//!
//! The decision to ride flush does not change. Only the stock it reads and
//! the lift height change.
//!
//! # The fixture
//!
//! A flat plate at Z 0, a 6 mm flat endmill, a remaining stock on a
//! 0.25 mm grid. Every case calls the kernel with the finishing stage
//! parameters (`flush_ride`, a ceiling on the stock).
//!
//! ```text
//! cargo test -p rs_cam_core -q --test a_link_reads_the_live_stock_g_livelink
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::finish::surface_link::{
    LinkCeiling, LinkStockRead, RelinkParams, RelinkReport, relink_fragments,
    relink_fragments_reading,
};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::stock::material_slot::MaterialSlot;
use rs_cam_core::stock::radial_profile::LUT_SAMPLES;
use rs_cam_core::tool::{FlatEndmill, MillingCutter};
use rs_cam_core::toolpath::{MoveIntent, MoveType, PLUNGE_CLEARANCE_MM, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_core::trace::transform_provenance::ReconcileSet;

const CELL_MM: f64 = 0.25;
/// The lift over machined ground: the operator's 0.5 mm (2026-11-27), at
/// least one cell.
const LIFT_MM: f64 = rs_cam_core::toolpath::MACHINED_GROUND_CLEARANCE_MM;
/// The stock stands 1 mm above the plate everywhere.
const STOCK_TOP_Z: f64 = 1.0;
const SAFE_Z: f64 = 20.0;
const FEED: f64 = 1000.0;
const PLUNGE: f64 = 300.0;
const TOOL_DIAMETER_MM: f64 = 6.0;
const EPS: f64 = 1e-6;

fn plate() -> TriangleMesh {
    common::meshes::height_field(30.0, 5.0, |_, _| 0.0)
}

fn tool() -> FlatEndmill {
    FlatEndmill::new(TOOL_DIAMETER_MM, 25.0)
}

fn stock() -> TriDexelStock {
    TriDexelStock::from_stock(-25.0, -25.0, 25.0, 25.0, -5.0, STOCK_TOP_Z, CELL_MM)
}

/// One fragment for each polyline: a rapid over its start, a plunge, the
/// feeds, a retract.
fn fragments(runs: &[&[(f64, f64)]]) -> Toolpath {
    let mut tp = Toolpath::new();
    for run in runs {
        let (x0, y0) = run[0];
        tp.rapid_to(P3::new(x0, y0, SAFE_Z));
        tp.feed_to(P3::new(x0, y0, 0.0), PLUNGE);
        for &(x, y) in &run[1..] {
            tp.feed_to(P3::new(x, y, 0.0), FEED);
        }
        let (x1, y1) = run[run.len() - 1];
        tp.rapid_to(P3::new(x1, y1, SAFE_Z));
    }
    tp
}

fn relink(
    tp: Toolpath,
    stock: Option<&TriDexelStock>,
    hookup_mm: f64,
    read: LinkStockRead,
) -> (Toolpath, RelinkReport) {
    relink_with(tp, stock, hookup_mm, read, &tool(), 1.0)
}

/// [`relink`] with a stated cutter and link sample spacing.
fn relink_with(
    tp: Toolpath,
    stock: Option<&TriDexelStock>,
    hookup_mm: f64,
    read: LinkStockRead,
    cutter: &FlatEndmill,
    sampling: f64,
) -> (Toolpath, RelinkReport) {
    let mesh = plate();
    let index = SpatialIndex::build(&mesh, TOOL_DIAMETER_MM);
    let params = RelinkParams {
        hookup_distance: hookup_mm,
        stock_to_leave: 0.0,
        sampling,
        feed_rate: FEED,
        plunge_rate: PLUNGE,
        safe_z: SAFE_Z,
        link_tolerance: None,
        link_kinematics: None,
        reorder: false,
        boundary: None,
        link_ceiling: stock.map(|stock| LinkCeiling {
            stock: Some(stock),
            tool_radius: cutter.radius(),
            fallback_top_z: STOCK_TOP_Z,
            obstacles: None,
        }),
        flush_ride: true,
        airborne_links_may_leave_territory: true,
    };
    let (linked, report) = relink_fragments_reading(
        AnnotatedToolpath::new(tp),
        &mesh,
        &index,
        cutter,
        &params,
        None,
        read,
    );
    (
        linked
            .reconcile(&mut ReconcileSet::empty())
            .into_inner()
            .toolpath,
        report,
    )
}

/// The `Linking` targets of the junction that ends on `entry`, with the
/// point the junction starts from.
fn junction_onto(tp: &Toolpath, entry: (f64, f64)) -> Vec<P3> {
    let end = tp
        .moves
        .iter()
        .enumerate()
        .position(|(i, m)| {
            i > 0
                && (m.target.x - entry.0).abs() < EPS
                && (m.target.y - entry.1).abs() < EPS
                && m.target.z.abs() < EPS
                && matches!(m.intent, MoveIntent::Linking | MoveIntent::EntryPlunge)
        })
        .expect("the junction onto the entry");
    let mut start = end;
    while start > 0 && tp.moves[start - 1].intent == MoveIntent::Linking {
        start -= 1;
    }
    tp.moves[start..end].iter().map(|m| m.target).collect()
}

/// The zigzag of the live-stock cases. Rows A (Y -2) and B (Y +2) and the
/// row C (Y 0) cut a 10 mm wide band; D starts inside it, on C's line.
fn band_runs() -> [&'static [(f64, f64)]; 4] {
    [
        &[(-10.0, -2.0), (10.0, -2.0)],
        &[(10.0, 2.0), (-10.0, 2.0)],
        &[(-5.0, 0.0), (5.0, 0.0)],
        &[(2.0, 0.0), (-2.0, 0.0)],
    ]
}

/// Test 1. The link from C to D runs over ground that the rows of its own
/// chain cut down to the plate. With the live stock it rides flush. With
/// the snapshot it is a hop over the 1 mm of stock the snapshot holds.
#[test]
fn a_link_over_ground_its_own_chain_cut_rides_flush() {
    let stock = stock();
    let (live, live_report) = relink(
        fragments(&band_runs()),
        Some(&stock),
        10.0,
        LinkStockRead::LiveChain,
    );
    let (snap, snap_report) = relink(
        fragments(&band_runs()),
        Some(&stock),
        10.0,
        LinkStockRead::Snapshot,
    );
    assert_eq!(live_report.retract_links, 0, "one chain: {live_report:?}");

    let live_link = junction_onto(&live, (2.0, 0.0));
    assert!(!live_link.is_empty(), "the live link has interior points");
    for p in &live_link {
        assert!(p.z.abs() < EPS, "the live link rides the plate: {p:?}");
    }
    assert_eq!(live_report.at_depth_links, 1, "{live_report:?}");

    let snap_link = junction_onto(&snap, (2.0, 0.0));
    let snap_top = snap_link.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!(
        (snap_top - (STOCK_TOP_Z + PLUNGE_CLEARANCE_MM)).abs() < EPS,
        "the snapshot link hops over the old stock top: {snap_top}"
    );
    assert_eq!(snap_report.at_depth_links, 0, "{snap_report:?}");
}

/// Test 2. A link over ground that no tool cut keeps `PLUNGE_CLEARANCE_MM`
/// over the built top, with the live stock too. The link from A to B goes
/// past the end of row A, where the stock stands at its built top.
#[test]
fn a_link_over_uncut_ground_keeps_the_full_clearance() {
    let stock = stock();
    for read in [LinkStockRead::LiveChain, LinkStockRead::Snapshot] {
        let (tp, report) = relink(fragments(&band_runs()), Some(&stock), 10.0, read);
        let link = junction_onto(&tp, (10.0, 2.0));
        assert!(link.len() >= 2, "{read:?}: a lifted link: {report:?}");
        for p in &link {
            assert!(
                (p.z - (STOCK_TOP_Z + PLUNGE_CLEARANCE_MM)).abs() < EPS,
                "{read:?}: built top plus the full clearance: {p:?}"
            );
        }
    }
}

/// The reorder rule. A rapid ends the chain, and a later stage can run an
/// earlier chain after this one. So the link from C to D does not read the
/// cuts of A and B once a retract stands between them.
#[test]
fn a_link_does_not_read_the_cuts_of_an_earlier_chain() {
    let stock = stock();
    // 4.5 mm: A links to B (4 mm), B retracts to C (5.4 mm), C links to D.
    let (tp, report) = relink(
        fragments(&band_runs()),
        Some(&stock),
        4.5,
        LinkStockRead::LiveChain,
    );
    assert_eq!(report.retract_links, 1, "{report:?}");
    let link = junction_onto(&tp, (2.0, 0.0));
    let top = link.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!(
        (top - (STOCK_TOP_Z + PLUNGE_CLEARANCE_MM)).abs() < EPS,
        "C alone leaves its band edge at the built top: {top}"
    );
}

/// An earlier tool: a 12 mm flat endmill that cut the whole stock, to
/// Z 0.5 where X is under 0 and to Z 0.9 elsewhere. Every column is
/// machined, and material stands 0.5 to 0.9 mm over the plate.
fn machined_stock() -> TriDexelStock {
    let mut stock = stock();
    let earlier = FlatEndmill::new(12.0, 25.0);
    let lut = rs_cam_core::tool::body::cut_table(&earlier, LUT_SAMPLES);
    let mut y = -30.0;
    while y <= 30.0 {
        for (x0, x1, z) in [(-36.0, -5.0, 0.5), (5.0, 36.0, 0.9)] {
            stock.stamp_linear_segment(
                &lut,
                earlier.radius(),
                P3::new(x0, y, z),
                P3::new(x1, y, z),
                StockCutDirection::FromTop,
            );
        }
        y += 4.0;
    }
    stock
}

/// Two rows on the plate. The link between them crosses the step of the
/// machined stock at X 0.
fn step_runs() -> [&'static [(f64, f64)]; 2] {
    [&[(-12.0, 0.0), (-7.0, 0.0)], &[(7.0, 1.0), (12.0, 1.0)]]
}

/// The no-plough property: replay the emitted moves on a copy of `prior`
/// and check each `Linking` move that travels in XY, at its end and its
/// midpoint, against the
/// profile-aware ceiling of the stock as it is when the move runs. Returns
/// the least height of a link point over that ceiling.
fn least_link_height_over_the_live_ceiling(
    tp: &Toolpath,
    prior: &TriDexelStock,
    cutter: &FlatEndmill,
) -> f64 {
    let lut = rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES);
    let mut live = prior.clone();
    let mut least = f64::INFINITY;
    for pair in tp.moves.windows(2) {
        let (from, m) = (pair[0].target, &pair[1]);
        if !matches!(m.move_type, MoveType::Linear { .. }) {
            continue;
        }
        // The exit leg is vertical: the tool rises in the column it stands
        // in, so it is not a traverse over the ceiling.
        let travels = (m.target.x - from.x).hypot(m.target.y - from.y) > EPS;
        if m.intent == MoveIntent::Linking && travels {
            let mid = P3::new(
                (from.x + m.target.x) / 2.0,
                (from.y + m.target.y) / 2.0,
                (from.z + m.target.z) / 2.0,
            );
            for p in [mid, m.target] {
                let need = live
                    .max_clearance_tip_z_for_profile(p.x, p.y, cutter.radius(), cutter)
                    .expect("the point is over the stock");
                assert!(
                    p.z >= need - EPS,
                    "a link point is under the ceiling of the live stock: {p:?} < {need}"
                );
                least = least.min(p.z - need);
            }
        }
        live.stamp_linear_segment(
            &lut,
            cutter.radius(),
            from,
            m.target,
            StockCutDirection::FromTop,
        );
    }
    least
}

/// Test 3. Over ground an earlier tool cut, where material still stands
/// over the plate, a link lifts by one cell over the profile-aware
/// ceiling, and no point of it is under that ceiling.
#[test]
fn a_link_over_machined_ground_lifts_by_one_cell() {
    let stock = machined_stock();
    assert!(stock.machined_under_disc(0.0, 0.5, tool().radius()));
    for read in [LinkStockRead::LiveChain, LinkStockRead::Snapshot] {
        let (tp, report) = relink(fragments(&step_runs()), Some(&stock), 20.0, read);
        assert_eq!(report.clearance_hops, 1, "{read:?}: {report:?}");
        let link = junction_onto(&tp, (7.0, 1.0));
        assert!(link.len() >= 3, "{read:?}: a lifted link");
        let top = link.iter().map(|p| p.z).fold(f64::MIN, f64::max);
        // The highest ceiling under the link is the 0.9 mm side.
        assert!(
            (top - (0.9 + LIFT_MM)).abs() < 1e-4,
            "{read:?}: one cell over the 0.9 mm ground, not 2 mm: {top}"
        );
        let low = link.iter().map(|p| p.z).fold(f64::MAX, f64::min);
        assert!(
            (low - (0.5 + LIFT_MM)).abs() < 1e-4,
            "{read:?}: one cell over the 0.5 mm ground: {low}"
        );
        let least = least_link_height_over_the_live_ceiling(&tp, &stock, &tool());
        assert!(
            least >= LIFT_MM - 1e-4,
            "{read:?}: each link point holds one cell over the ceiling: {least}"
        );
    }
}

/// The plain raster case, measured. Rows 0.45 mm apart on ground that an
/// earlier tool left 0.5 mm over the plate. The tool at the entry of row
/// N+1 reaches past row N onto ground this op did not cut, so the flush
/// test (which does not change) fails with either read. The link is a hop
/// of one cell over the ceiling, not a 2 mm hop and not an at-depth link.
#[test]
fn a_raster_row_link_over_machined_ground_is_a_one_cell_hop() {
    let stock = machined_stock();
    let rows: Vec<Vec<(f64, f64)>> = (0..6)
        .map(|n| {
            let y = -20.0 + 0.45 * f64::from(n);
            if n % 2 == 0 {
                vec![(-20.0, y), (-12.0, y)]
            } else {
                vec![(-12.0, y), (-20.0, y)]
            }
        })
        .collect();
    let runs: Vec<&[(f64, f64)]> = rows.iter().map(Vec::as_slice).collect();
    for read in [LinkStockRead::LiveChain, LinkStockRead::Snapshot] {
        let (tp, report) = relink(fragments(&runs), Some(&stock), 2.0, read);
        assert_eq!(report.retract_links, 0, "{read:?}: {report:?}");
        assert_eq!(report.at_depth_links, 0, "{read:?}: {report:?}");
        assert_eq!(report.clearance_hops, 5, "{read:?}: {report:?}");
        let top = tp
            .moves
            .iter()
            .filter(|m| {
                m.intent == MoveIntent::Linking && matches!(m.move_type, MoveType::Linear { .. })
            })
            .map(|m| m.target.z)
            .fold(f64::MIN, f64::max);
        assert!(
            (top - (0.5 + LIFT_MM)).abs() < 1e-4,
            "{read:?}: the hop is one cell over the 0.5 mm ground: {top}"
        );
        least_link_height_over_the_live_ceiling(&tp, &stock, &tool());
    }
}

/// The ceiling can rise between two link samples. A 2 mm tool with a link
/// sample each 5 mm reads 0.5 mm ground at one sample and 0.9 mm ground at
/// the next; the step is between them. Each chord of the link still holds
/// one cell over the ceiling along its whole length.
#[test]
fn a_chord_between_two_samples_holds_one_cell_over_the_ceiling() {
    let stock = machined_stock();
    let narrow = FlatEndmill::new(2.0, 25.0);
    for read in [LinkStockRead::LiveChain, LinkStockRead::Snapshot] {
        let (tp, report) = relink_with(
            fragments(&step_runs()),
            Some(&stock),
            20.0,
            read,
            &narrow,
            5.0,
        );
        assert_eq!(report.clearance_hops, 1, "{read:?}: {report:?}");
        let least = least_link_height_over_the_live_ceiling(&tp, &stock, &narrow);
        assert!(
            least >= LIFT_MM - 1e-4,
            "{read:?}: each link point holds one cell over the ceiling: {least}"
        );
        let top = junction_onto(&tp, (7.0, 1.0))
            .iter()
            .map(|p| p.z)
            .fold(f64::MIN, f64::max);
        assert!(
            top < 0.9 + PLUNGE_CLEARANCE_MM - 1.0,
            "{read:?}: no 2 mm lift: {top}"
        );
    }
}

/// Test 4. A stock change adds material over machined columns. Those
/// columns are not machined any more, and a link over them keeps
/// `PLUNGE_CLEARANCE_MM`.
#[test]
fn added_material_over_a_cut_column_is_not_machined() {
    let mut stock = machined_stock();
    // A 2 mm square of added material at X -3, up to Z 0.7.
    let (lo, hi) = (
        stock.z_grid.world_to_cell(-4.0, -1.0).expect("on the grid"),
        stock.z_grid.world_to_cell(-2.0, 1.0).expect("on the grid"),
    );
    for row in lo.0..=hi.0 {
        for col in lo.1..=hi.1 {
            let idx = row * stock.z_grid.cols + col;
            stock
                .z_grid
                .union_interval_at(idx, 0.5, 0.7, MaterialSlot(1));
        }
    }
    assert!(!stock.machined_under_disc(-3.0, 0.0, tool().radius()));
    assert!(stock.machined_under_disc(8.0, 0.0, tool().radius()));

    let (tp, _) = relink(
        fragments(&step_runs()),
        Some(&stock),
        20.0,
        LinkStockRead::LiveChain,
    );
    let link = junction_onto(&tp, (7.0, 1.0));
    let over_patch = link
        .iter()
        .filter(|p| (p.x + 3.0).abs() < 1.5)
        .map(|p| p.z)
        .fold(f64::MAX, f64::min);
    assert!(
        over_patch >= 0.7 + PLUNGE_CLEARANCE_MM - 1e-4,
        "the full clearance over the added material: {over_patch}"
    );
    least_link_height_over_the_live_ceiling(&tp, &stock, &tool());
}

/// Test 5. With no ceiling stock the read changes nothing: the live read
/// gives the moves of the plain kernel.
#[test]
fn fresh_stock_is_the_same_with_either_read() {
    let mesh = plate();
    let index = SpatialIndex::build(&mesh, TOOL_DIAMETER_MM);
    let cutter = tool();
    let (live, _) = relink(
        fragments(&band_runs()),
        None,
        10.0,
        LinkStockRead::LiveChain,
    );
    let params = RelinkParams {
        hookup_distance: 10.0,
        stock_to_leave: 0.0,
        sampling: 1.0,
        feed_rate: FEED,
        plunge_rate: PLUNGE,
        safe_z: SAFE_Z,
        link_tolerance: None,
        link_kinematics: None,
        reorder: false,
        boundary: None,
        link_ceiling: None,
        flush_ride: true,
        airborne_links_may_leave_territory: true,
    };
    let (plain, report) = relink_fragments(
        AnnotatedToolpath::new(fragments(&band_runs())),
        &mesh,
        &index,
        &cutter,
        &params,
    );
    let plain = plain
        .reconcile(&mut ReconcileSet::empty())
        .into_inner()
        .toolpath;
    assert_eq!(report.at_depth_links, 3, "{report:?}");
    assert_eq!(live.moves.len(), plain.moves.len());
    for (a, b) in live.moves.iter().zip(&plain.moves) {
        assert_eq!(a.target, b.target);
        assert_eq!(a.move_type, b.move_type);
        assert_eq!(a.intent, b.intent);
    }
}

// ── The taut string ─────────────────────────────────────────────────────

/// A stock that an earlier 2 mm tool cut in strips along Y, to the height
/// `top_of(x)` of each strip centre. Every column is machined.
fn strip_stock(top_of: impl Fn(f64) -> f64) -> TriDexelStock {
    let mut stock = stock();
    let earlier = FlatEndmill::new(2.0, 25.0);
    let lut = rs_cam_core::tool::body::cut_table(&earlier, LUT_SAMPLES);
    for n in 0..50 {
        let x = -24.5 + f64::from(n);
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

/// Two rises of different height with a dip between them: 0.9 mm ground
/// near X -4.5, 0.7 mm ground near X 3.5, 0.3 mm ground elsewhere.
fn two_rises(x: f64) -> f64 {
    if (-5.6..=-3.4).contains(&x) {
        0.9
    } else if (2.4..=4.6).contains(&x) {
        0.7
    } else {
        0.3
    }
}

/// The two rows of the taut-string cases, on the line Y 0. The link
/// between them is 24 mm long.
fn far_runs() -> [&'static [(f64, f64)]; 2] {
    [&[(-15.0, 0.0), (-12.0, 0.0)], &[(12.0, 0.0), (15.0, 0.0)]]
}

/// The link between the two rows of [`far_runs`], for a 2 mm tool with a
/// link sample each 0.5 mm: its points from the one over the exit to the
/// one over the entry.
fn far_link(stock: &TriDexelStock) -> Vec<P3> {
    let narrow = FlatEndmill::new(2.0, 25.0);
    let (tp, report) = relink_with(
        fragments(&far_runs()),
        Some(stock),
        30.0,
        LinkStockRead::Snapshot,
        &narrow,
        0.5,
    );
    assert_eq!(report.clearance_hops, 1, "{report:?}");
    junction_onto(&tp, (12.0, 0.0))
}

/// The required height of the 2 mm tool at `(x, 0)`: the plate or the
/// profile-aware ceiling of `stock`, plus the machined-ground clearance.
fn required_height(stock: &TriDexelStock, x: f64) -> f64 {
    let narrow = FlatEndmill::new(2.0, 25.0);
    stock
        .max_clearance_tip_z_for_profile(x, 0.0, narrow.radius(), &narrow)
        .expect("the point is over the stock")
        .max(0.0)
        + LIFT_MM.max(CELL_MM)
}

/// A lifted link over two rises and a dip is a string pulled tight over
/// the required heights: never under them, concave, with fewer points
/// than samples, and level or falling over the dip, never down into it.
#[test]
fn a_lifted_link_over_two_rises_is_a_taut_string() {
    let stock = strip_stock(two_rises);
    assert!(stock.machined_under_disc(0.0, 0.0, 1.0));
    let link = far_link(&stock);

    // (c) fewer points than the 49 samples of the hop, and more than a
    // level line: the two rises make vertices.
    assert!(
        (4..49).contains(&link.len()),
        "the link keeps only the hull vertices: {} points",
        link.len()
    );
    // The ends stand over the exit and the entry.
    assert!((link[0].x + 12.0).abs() < EPS && (link[link.len() - 1].x - 12.0).abs() < EPS);

    let mut last_slope = f64::INFINITY;
    for pair in link.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        // (a) no point of a chord is under the required height.
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (x, z) = (a.x + (b.x - a.x) * t, a.z + (b.z - a.z) * t);
            let need = required_height(&stock, x);
            assert!(
                z >= need - EPS,
                "the link is under the required height at X {x}: {z} < {need}"
            );
        }
        // (b) the slope never increases along the hop.
        let slope = (b.z - a.z) / (b.x - a.x);
        assert!(
            slope <= last_slope + 1e-9,
            "the link is not concave at X {}: {slope} after {last_slope}",
            a.x
        );
        last_slope = slope;
        // (d) between the rises the link stays at or above the lower rise.
        for x in [-2.0, -0.5, 1.0] {
            if a.x <= x && x <= b.x {
                let z = a.z + (b.z - a.z) * (x - a.x) / (b.x - a.x);
                assert!(
                    z >= 0.7 + LIFT_MM - EPS,
                    "the link goes down into the dip at X {x}: {z}"
                );
            }
        }
    }
    // The string touches the higher rise: it is not a level line at the top.
    let top = link.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!((top - (0.9 + LIFT_MM)).abs() < 1e-4, "the top: {top}");
    assert!(
        (link[0].z - (0.3 + LIFT_MM)).abs() < 1e-4,
        "the exit end starts at its own required height: {}",
        link[0].z
    );
}

/// A hop over flat machined ground is a straight level traverse: the point
/// over the exit and the point over the entry, and nothing between.
#[test]
fn a_lifted_link_over_flat_ground_is_two_points() {
    let stock = strip_stock(|_| 0.3);
    let link = far_link(&stock);
    assert_eq!(link.len(), 2, "a level traverse: {link:?}");
    for p in &link {
        assert!((p.z - (0.3 + LIFT_MM)).abs() < 1e-4, "{p:?}");
    }
}
