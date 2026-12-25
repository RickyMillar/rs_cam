//! G-COREDESCENT (cut safety rows 16a, 16b, 16c, 16e and 16f, 2026-12-25): a tool that is
//! stated not to cut at its centre goes down only where the wood under its
//! core gets cut, or the toolpath carries the warning
//! `safety.non_centre_cutting_plunge`.
//!
//! # The defects
//!
//! 1. The ramp emitter folded its legs over the first cuts until their
//!    LENGTH held the ramp. On a small circle the length is there, but the
//!    core never leaves the wood under it: the legs go round a post. The
//!    program pressed the core 3 mm into wood with no warning.
//! 2. 2D Adaptive starts with a small spiral. A ramp along it has the same
//!    post, 10 mm deep on this fixture.
//! 3. Drill and Pin Drill plunge at each hole. No stage told it.
//! 4. 2D Adaptive with a STATED helix (the style of a new toolpath) entered
//!    only where the helix has room. A narrow arm stayed uncut and a narrow
//!    strip gave no program, with no warning (row 16f).
//! 5. Trace plunged onto its line, 3 mm deep, with a warning only (row 16c).
//! 6. The ramp of each later pass started at the stock top, in the air of the
//!    pass before (row 16e).
//! 7. The ramp of a Pocket or a Profile could end with a leg shorter than the
//!    core. It pressed the core up to 2.8 mm into wood (row 16c).
//!
//! # The rules
//!
//! 1. The ramp needs cuts that reach at least one core diameter away. With
//!    less, the entry is the plunge, with its warning.
//! 2. 2D Adaptive takes the helix, whatever style is stated, and cuts the
//!    wood that a helix cannot reach with more plans.
//! 3. A drill op gives one warning for each toolpath: the deepest hole and
//!    the count of the holes. A peck is not a hole.
//! 4. Trace ramps along its line where the plunge goes deeper than the blade
//!    protrusion. A line with less extent than the core keeps the plunge,
//!    with one warning. Every other plunge of a Trace stays.
//! 5. A ramp starts at the entry clearance above the highest wood that the
//!    tool can meet along the run of the ramp. A tab in the run and the post
//!    that a plunge left under the core are wood.
//! 6. Each fold with a core holds the dwell rule of the core.
//!
//! A tool that cuts at its centre keeps its moves.
//!
//! The tool is tool 6 of nz-wanaka-21 (18 mm, core 8 mm, protrusion 1 mm),
//! as in the K5 sentry.
//!
//! Red: the length in place of the extent (`dressup::entry_descent`), no
//! `drill_refusal` record (`session::compute`), and
//! `EntryContract::dressup_style` that does not read the core, and
//! `PlannerHelix::plans_the_rest` that reads the stated style. Row 16c: no
//! `CoreRamp::OnOwnCut` in `dressup_style`, `EntryScope::EachSite` for each
//! op, a count of the kept plunge in both lists of
//! `feasibility::centre_cut`, and `emit_ramp` with `fold_at` in place of
//! `fold_that_holds_the_dwell` (the 12 mm line: the last leg of the fold is
//! 4 mm, shorter than the core; and the Pocket of one pass).
//! Row 16e (`OwnStockReplay::core_contact_top`): a read of `None`; a read of
//! the entry column only (the tab); and a read with no core disc on a replay
//! that stamps a kept plunge as a full disc (the post).

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::session::{
    generate, polygon_model, polygon_model_with_points, single_op_session_with, stock_under,
    toolpath_config,
};
use rs_cam_core::compute::alignment_pins::AlignmentPin;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{
    ArcFitParams, BoundaryConfig, BoundaryContainment, BoundarySource, DressupConfig,
    DressupEntryStyle, StockSource,
};
use rs_cam_core::compute::feasibility::PhysicalRule;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::{
    AdaptiveConfig, AlignmentPinDrillConfig, DrillConfig, DrillCycleType, PocketConfig,
    ProfileConfig, TraceConfig,
};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::geo::P2;
use rs_cam_core::ops::profile::ProfileSide;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    LoadedModel, ProjectSession, ProjectSessionBuilder, SimulationOptions, SimulationResolution,
};
use rs_cam_core::toolpath::{Move, MoveIntent};

/// Half the stock width (mm).
const HALF: f64 = 60.0;
/// The stock thickness (mm). Its top is at Z 0.
const STOCK_Z: f64 = 25.0;
/// The arc tolerance (mm) of the case with arcs.
const ARC_TOLERANCE: f64 = 0.01;
/// The blade protrusion of the tool (mm): a plunge of this depth is fine.
const PROTRUSION: f64 = 1.0;

/// Tool 6 of nz-wanaka-21 (the K5 sentry cites its lines).
fn bulk_18(centre: bool) -> ToolConfig {
    let basis = "bare number before K3 (2026-11)";
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.name = "18 mm 2F".to_owned();
    tool.diameter = 18.0;
    tool.set_cutting_length(ToolFact::estimated(20.0, basis));
    tool.set_shank_diameter(ToolFact::estimated(6.0, basis));
    tool.set_stickout(ToolFact::estimated(25.0, basis));
    tool.set_flute_count(ToolFact::estimated(2, basis));
    tool.set_centre_cutting(ToolFact::Stated(if centre {
        CentreCutting::Yes
    } else {
        CentreCutting::No(NonCentreCuttingGeometry {
            centre_core_diameter_mm: 8.0,
            blade_protrusion_mm: PROTRUSION,
        })
    }));
    tool
}

/// Add the tool to `builder`, and give its id.
fn add_bulk_18(builder: &mut ProjectSessionBuilder, centre: bool) -> ToolId {
    let index = builder.add_tool(bulk_18(centre));
    let added = builder.tools().get(index).expect("the added tool");
    added.id
}

fn stock() -> StockConfig {
    stock_under(HALF, STOCK_Z)
}

/// One generated op with the entry style `style`.
fn cut(
    model: LoadedModel,
    centre: bool,
    op: OperationConfig,
    style: DressupEntryStyle,
) -> ProjectSession {
    let mut session = single_op_session_with(stock(), bulk_18(centre), model, "op", op, |tc| {
        tc.dressups.entry_style = style;
        tc.dressups.arc_fitting = None;
    });
    generate(&mut session, 0);
    session
}

fn moves(session: &ProjectSession) -> &[Move] {
    &session.result_at(0).expect("a result").toolpath().moves
}

fn count(session: &ProjectSession, intent: MoveIntent) -> usize {
    moves(session).iter().filter(|m| m.intent == intent).count()
}

/// The rows of the finding on toolpath `index`: in the export and in the
/// diagnostics. Both surfaces give the same count.
fn rows(session: &ProjectSession, index: usize) -> Vec<String> {
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone());
    let shown: Vec<String> = session
        .diagnose_toolpath_with_trace(index, trace.as_deref())
        .expect("the diagnostics")
        .into_iter()
        .filter(|d| d.id.0 == ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE)
        .map(|d| d.message)
        .collect();
    let exported = session
        .export_gcode_checked(trace.as_deref())
        .expect("the export writes the program (Q6)")
        .warnings
        .iter()
        .filter(|w| w.id == ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE)
        .count();
    if session.toolpath_count() == 1 {
        assert_eq!(exported, shown.len(), "the export and the diagnostics");
    }
    shown
}

fn simulate(session: &mut ProjectSession) {
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation runs");
}

// ── Row 16b, the ramp along a small cut ─────────────────────────────────

/// A closed ring that looks like a circle of `diameter` about the origin.
fn circle(diameter: f64) -> Polygon2 {
    let n = 72_u32;
    Polygon2::new(
        (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                P2::new(diameter / 2.0 * a.cos(), diameter / 2.0 * a.sin())
            })
            .collect(),
    )
}

/// Profile On, 3 mm deep in one pass, on `line`, with the entry Ramp.
fn profile_on(line: Polygon2, centre: bool) -> ProjectSession {
    let op = OperationConfig::Profile(ProfileConfig {
        side: ProfileSide::On,
        floor: Floor::top(3.0),
        depth_per_pass: Some(3.0),
        ..ProfileConfig::default()
    });
    cut(
        polygon_model(vec![line], "line"),
        centre,
        op,
        DressupEntryStyle::Ramp,
    )
}

#[test]
fn a_circle_smaller_than_the_core_plunges_with_its_warning() {
    let session = profile_on(circle(6.0), false);
    assert_eq!(count(&session, MoveIntent::EntryRamp), 0, "no ramp");
    let rows = rows(&session, 0);
    assert_eq!(rows.len(), 1, "one warning: {rows:?}");
    assert!(rows.iter().all(|r| r.contains("3.00 mm")), "{rows:?}");
}

#[test]
fn a_cut_wider_than_the_core_still_ramps() {
    for (name, line) in [
        ("circle 10 mm", circle(10.0)),
        (
            "line 12 mm",
            Polygon2::open_path(vec![P2::new(-6.0, 0.0), P2::new(6.0, 0.0)]),
        ),
    ] {
        let session = profile_on(line, false);
        assert!(count(&session, MoveIntent::EntryRamp) > 0, "{name} ramps");
        assert!(rows(&session, 0).is_empty(), "{name}: no warning");
    }
}

#[test]
fn a_centre_cutting_tool_ramps_on_the_small_circle() {
    let session = profile_on(circle(6.0), true);
    assert!(count(&session, MoveIntent::EntryRamp) > 0, "it ramps");
    assert!(rows(&session, 0).is_empty(), "no warning");
}

// ── Row 16c, Trace ──────────────────────────────────────────────────────

fn open(points: &[(f64, f64)]) -> Polygon2 {
    Polygon2::open_path(points.iter().map(|&(x, y)| P2::new(x, y)).collect())
}

/// The trace of `line`, `depth` deep in passes of `pass`.
fn trace(line: &Polygon2, depth: f64, pass: f64, centre: bool) -> ProjectSession {
    let op = OperationConfig::Trace(TraceConfig {
        depth: Some(depth),
        depth_per_pass: Some(pass),
        ..TraceConfig::default()
    });
    let model = polygon_model(vec![line.clone()], "line");
    cut(model, centre, op, DressupEntryStyle::None)
}

/// The distance (mm) from `(x, y)` to `line`.
fn distance_to(line: &Polygon2, x: f64, y: f64) -> f64 {
    let points = &line.exterior;
    let next = points.iter().skip(1).chain(points.first());
    let segments = if line.closed {
        points.len()
    } else {
        points.len() - 1
    };
    points
        .iter()
        .zip(next)
        .take(segments)
        .map(|(a, b)| {
            let (ux, uy) = (b.x - a.x, b.y - a.y);
            let t = ((x - a.x) * ux + (y - a.y) * uy) / (ux * ux + uy * uy).max(1e-12);
            let t = t.clamp(0.0, 1.0);
            (a.x + t * ux - x).hypot(a.y + t * uy - y)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The fed descents to more than the protrusion under the stock top that are
/// steeper than the straight-line limit of the core: 1 mm of protrusion over
/// the core diameter of 8 mm.
fn steep_descents(session: &ProjectSession) -> usize {
    moves(session)
        .windows(2)
        .filter(|pair| {
            let [a, b] = pair else { return false };
            let run = (b.target.x - a.target.x).hypot(b.target.y - a.target.y);
            b.move_type.is_cutting()
                && b.target.z < -PROTRUSION - 1e-6
                && a.target.z - b.target.z > run * PROTRUSION / 8.0 + 1e-6
        })
        .count()
}

/// The two programs have the same path. The feeds are not compared: the feed
/// plan reads the load of the blades, and that load differs between a tool
/// with a core and a tool with none.
fn assert_same_path(a: &ProjectSession, b: &ProjectSession, case: &str) {
    assert_eq!(moves(a).len(), moves(b).len(), "{case}: the count of moves");
    let first = moves(a).iter().zip(moves(b)).position(|(a, b)| {
        a.target != b.target
            || a.move_type.is_cutting() != b.move_type.is_cutting()
            || a.intent != b.intent
    });
    assert_eq!(first, None, "{case}: this move differs");
}

#[test]
fn a_trace_ramps_along_its_line() {
    for (name, line, arcs) in [
        ("square 60 mm", square(), false),
        ("circle 20 mm", circle(20.0), false),
        ("circle 20 mm, arcs", circle(20.0), true),
        ("line 40 mm", open(&[(-20.0, 0.0), (20.0, 0.0)]), false),
        // The ramp laps this line more often than `RAMP_FOLD_MAX_LAPS`.
        ("line 12 mm", open(&[(-6.0, 0.0), (6.0, 0.0)]), false),
        (
            "corner",
            open(&[(-15.0, 0.0), (0.0, 0.0), (0.0, 15.0)]),
            false,
        ),
    ] {
        let op = OperationConfig::Trace(TraceConfig {
            depth: Some(3.0),
            depth_per_pass: Some(3.0),
            ..TraceConfig::default()
        });
        let model = polygon_model(vec![line.clone()], "line");
        let mut session =
            single_op_session_with(stock(), bulk_18(false), model, "trace", op, |tc| {
                tc.dressups.arc_fitting = arcs.then_some(ArcFitParams {
                    tolerance: ARC_TOLERANCE,
                });
            });
        generate(&mut session, 0);
        let ramps: Vec<_> = moves(&session)
            .iter()
            .filter(|m| m.intent == MoveIntent::EntryRamp)
            .collect();
        assert!(!ramps.is_empty(), "{name}: the entry is a ramp");
        for ramp in ramps {
            let off = distance_to(&line, ramp.target.x, ramp.target.y);
            assert!(off < 1e-6, "{name}: a ramp point is {off} mm off the line");
        }
        assert_eq!(count(&session, MoveIntent::EntryPlunge), 0, "{name}");
        assert_eq!(steep_descents(&session), 0, "{name}: steep descents");
        assert!(rows(&session, 0).is_empty(), "{name}: no warning");
        simulate(&mut session);
        let sim = session.simulation_result().expect("a simulation");
        assert!(
            sim.non_centre_cutting_descents.is_empty(),
            "{name}: {} moves press the core into wood",
            sim.non_centre_cutting_descents.len()
        );
    }
}

/// The air lead of the second ramp ends in the groove of the first pass, below
/// the stock top. It is not a plunge into wood.
#[test]
fn each_deep_pass_of_a_trace_ramps_and_gives_no_warning() {
    let session = trace(&square(), 6.0, 3.0, false);
    assert!(count(&session, MoveIntent::EntryRamp) > 0, "it ramps");
    assert_eq!(count(&session, MoveIntent::EntryPlunge), 0, "no plunge");
    let rows = rows(&session, 0);
    assert!(rows.is_empty(), "no warning: {rows:?}");
}

/// No leg on a 5 mm line leaves the 8 mm core.
#[test]
fn a_trace_line_shorter_than_the_core_keeps_its_plunge_with_one_warning() {
    for (name, line) in [
        ("line 5 mm", open(&[(-2.5, 0.0), (2.5, 0.0)])),
        ("circle 6 mm", circle(6.0)),
    ] {
        let session = trace(&line, 3.0, 3.0, false);
        assert_same_path(&session, &trace(&line, 3.0, 3.0, true), name);
        assert_eq!(count(&session, MoveIntent::EntryPlunge), 1, "{name}");
        let rows = rows(&session, 0);
        assert_eq!(rows.len(), 1, "{name}: one warning: {rows:?}");
        assert!(rows.iter().all(|r| r.contains("3.00 mm")), "{rows:?}");
        let result = session.result_at(0).expect("a result");
        let row = result
            .lineage
            .rules
            .iter()
            .find(|r| r.rule() == PhysicalRule::CentreCut)
            .expect("the CentreCut row in the lineage");
        assert!(
            row.text().contains(": 1 descent(s)"),
            "{name}: the plunge counts once: {}",
            row.text()
        );
    }
}

#[test]
fn a_trace_no_deeper_than_the_blades_keeps_its_plunge() {
    let session = trace(&square(), PROTRUSION, PROTRUSION, false);
    let twin = trace(&square(), PROTRUSION, PROTRUSION, true);
    assert_same_path(&session, &twin, "1 mm");
    assert_eq!(count(&session, MoveIntent::EntryPlunge), 1, "the plunge");
    assert!(rows(&session, 0).is_empty(), "no warning");
}

#[test]
fn a_centre_cutting_trace_plunges() {
    let session = trace(&square(), 3.0, 3.0, true);
    assert_eq!(count(&session, MoveIntent::EntryRamp), 0, "no ramp");
    assert_eq!(count(&session, MoveIntent::EntryPlunge), 1, "one plunge");
    assert!(rows(&session, 0).is_empty(), "no warning");
}

// ── Row 16e, the start of a later pass ──────────────────────────────────

/// The depth (mm) of one pass of the ops below.
const PASS: f64 = 3.0;

/// The ops of three passes, on a square or a rectangle. The Profile cuts on
/// `side` of it.
fn three_pass_ops(side: ProfileSide) -> [(&'static str, OperationConfig, DressupEntryStyle); 3] {
    [
        (
            "profile",
            profile_op(3.0 * PASS, side, 0, Vec::new()),
            DressupEntryStyle::Ramp,
        ),
        ("pocket", pocket_op(3.0 * PASS), DressupEntryStyle::Ramp),
        (
            "trace",
            OperationConfig::Trace(TraceConfig {
                depth: Some(3.0 * PASS),
                depth_per_pass: Some(PASS),
                ..TraceConfig::default()
            }),
            DressupEntryStyle::None,
        ),
    ]
}

fn profile_op(
    depth: f64,
    side: ProfileSide,
    tab_count: usize,
    tab_points: Vec<[f64; 2]>,
) -> OperationConfig {
    OperationConfig::Profile(ProfileConfig {
        side,
        floor: Floor::top(depth),
        depth_per_pass: Some(PASS),
        tab_count,
        tab_height: TAB_HEIGHT,
        tab_points,
        ..ProfileConfig::default()
    })
}

fn pocket_op(depth: f64) -> OperationConfig {
    OperationConfig::Pocket(PocketConfig {
        stepover: Some(8.0),
        floor: Floor::top(depth),
        depth_per_pass: Some(PASS),
        ..PocketConfig::default()
    })
}

/// The start Z and the end Z of each ramp of the program.
fn ramps(session: &ProjectSession) -> Vec<(f64, f64)> {
    let moves = moves(session);
    let ramp = |m: Option<&Move>| m.is_some_and(|m| m.intent == MoveIntent::EntryRamp);
    let mut found = Vec::new();
    let mut start = None;
    for (i, pair) in moves.windows(2).enumerate() {
        let [a, b] = pair else { continue };
        if !ramp(Some(a)) && ramp(Some(b)) {
            start = Some(a.target.z);
        }
        if ramp(Some(b))
            && !ramp(moves.get(i + 2))
            && let Some(start) = start.take()
        {
            found.push((start, b.target.z));
        }
    }
    found
}

/// Each ramp to the floor of a pass starts at the entry clearance above the
/// floor of the pass before. Three passes have a ramp.
fn assert_each_ramp_starts_at_the_last_floor(session: &ProjectSession, case: &str) {
    let clearance = DressupConfig::default().entry_clearance_mm;
    let ramps = ramps(session);
    for pass in 1..=3_u32 {
        let floor = -PASS * f64::from(pass);
        let starts: Vec<f64> = ramps
            .iter()
            .filter(|(_, end)| (end - floor).abs() < 1e-6)
            .map(|(start, _)| *start)
            .collect();
        assert!(!starts.is_empty(), "{case}: pass {pass} ramps: {ramps:?}");
        for start in starts {
            assert!(
                start <= floor + PASS + clearance + 1e-6,
                "{case}: the ramp to Z {floor} starts at Z {start}"
            );
        }
    }
}

/// No move presses the core into wood.
fn assert_no_core_contact(session: &mut ProjectSession, case: &str) {
    assert!(rows(session, 0).is_empty(), "{case}: no warning");
    simulate(session);
    let sim = session.simulation_result().expect("a simulation");
    assert!(
        sim.non_centre_cutting_descents.is_empty(),
        "{case}: {} moves press the core into wood",
        sim.non_centre_cutting_descents.len()
    );
}

#[test]
fn each_later_pass_ramps_from_the_floor_of_the_pass_before() {
    for (name, op, style) in three_pass_ops(ProfileSide::Outside) {
        let model = polygon_model(vec![square()], "square");
        let mut session = cut(model, false, op, style);
        assert_each_ramp_starts_at_the_last_floor(&session, name);
        assert_no_core_contact(&mut session, name);
    }
}

/// A rectangle from X -20 to X 40. The boundary below ends at X [`EDGE`].
fn rectangle() -> Polygon2 {
    Polygon2::new(
        [(-20.0, -20.0), (40.0, -20.0), (40.0, 20.0), (-20.0, 20.0)]
            .into_iter()
            .map(|(x, y)| P2::new(x, y))
            .collect(),
    )
}

/// The boundary of the clipped programs: the square of half width `EDGE`
/// about the origin (mm).
const EDGE: f64 = 25.0;

/// The largest X of the cuts.
fn reach_x(session: &ProjectSession) -> f64 {
    moves(session)
        .iter()
        .filter(|m| m.move_type.is_cutting())
        .map(|m| m.target.x)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// The clip cuts the right side of the rectangle off, and it adds entries.
/// The entry step after the clip reads the clipped path.
#[test]
fn each_later_pass_of_a_clipped_path_ramps_from_the_floor_before() {
    for (name, op, style) in three_pass_ops(ProfileSide::Inside) {
        let make = |clip: bool| {
            let model = polygon_model(vec![rectangle()], "rectangle");
            let mut session =
                single_op_session_with(stock(), bulk_18(false), model, "op", op.clone(), |tc| {
                    tc.dressups.entry_style = style;
                    tc.dressups.arc_fitting = None;
                    // `stock_under` puts the stock edge 2 mm outside `HALF`.
                    tc.boundary = BoundaryConfig {
                        enabled: clip,
                        source: BoundarySource::Stock,
                        containment: BoundaryContainment::Center,
                        offset: EDGE - (HALF + 2.0),
                    };
                });
            generate(&mut session, 0);
            session
        };
        let whole = make(false);
        let mut clipped = make(true);
        assert!(
            reach_x(&whole) > EDGE + 1.0,
            "{name}: the path goes out of the boundary: X {}",
            reach_x(&whole)
        );
        assert!(
            (reach_x(&clipped) - EDGE).abs() < 0.01,
            "{name}: the clip cuts the path at the boundary: X {}",
            reach_x(&clipped)
        );
        assert_each_ramp_starts_at_the_last_floor(&clipped, name);
        assert_no_core_contact(&mut clipped, name);
    }
}

/// The height (mm) of a tab above the floor of the cut.
const TAB_HEIGHT: f64 = 5.0;

/// The distance (mm) of the tab from the entry column. The tool lifts over
/// the tab (6 mm wide) from 12 mm before its centre: half the width and the
/// tool radius. So the column at 22 mm is open, and the tool meets the tab
/// from 10 mm on. The run of a ramp of 3 degrees is 19 mm.
const TAB_FROM_ENTRY: f64 = 22.0;

/// The tabs of the op itself. Each pass below the tab top lifts over the tab
/// and ramps down behind it, beside the wood of the tab.
#[test]
fn each_later_pass_of_a_tabbed_profile_ramps_from_the_floor_before() {
    let mut session = cut(
        polygon_model(vec![square()], "square"),
        false,
        profile_op(3.0 * PASS, ProfileSide::Outside, 4, Vec::new()),
        DressupEntryStyle::Ramp,
    );
    let tab_top = -3.0 * PASS + TAB_HEIGHT;
    let over = moves(&session)
        .iter()
        .filter(|m| m.move_type.is_cutting() && (m.target.z - tab_top).abs() < 1e-6)
        .count();
    assert!(over >= 8, "two passes lift over four tabs: {over} moves");
    assert_each_ramp_starts_at_the_last_floor(&session, "tabs");
    assert_no_core_contact(&mut session, "tabs");
}

/// An earlier Profile cut the same line 6 mm deep and left one tab, 5 mm
/// high. The entry column of this Profile is open to Z -6, and the tab stands
/// to Z -1 in the run of the first ramp. So the ramp starts above the tab.
#[test]
fn a_ramp_starts_above_a_tab_that_stands_in_its_run() {
    // The path starts at the first corner of the square and goes along its
    // first side, or back along its last side.
    let clearance = DressupConfig::default().entry_clearance_mm;
    let depth = 2.0 * PASS;
    let plain = cut(
        polygon_model(vec![square()], "square"),
        false,
        profile_op(depth, ProfileSide::On, 0, Vec::new()),
        DressupEntryStyle::Ramp,
    );
    let ramp: Vec<_> = moves(&plain)
        .iter()
        .filter(|m| m.intent == MoveIntent::EntryRamp)
        .map(|m| m.target)
        .collect();
    let [out, ..] = ramp.as_slice() else {
        unreachable!("a ramp")
    };
    let column = moves(&plain)
        .iter()
        .take_while(|m| m.intent != MoveIntent::EntryRamp)
        .last()
        .expect("a move before the ramp")
        .target;
    let run = (out.x - column.x).hypot(out.y - column.y);
    let tab = [
        column.x + (out.x - column.x) / run * TAB_FROM_ENTRY,
        column.y + (out.y - column.y) / run * TAB_FROM_ENTRY,
    ];

    let mut builder = ProjectSessionBuilder::new().stock(stock());
    let tool = add_bulk_18(&mut builder, false);
    let model = builder.add_model(polygon_model(vec![square()], "square"));
    for (name, op, source) in [
        (
            "tabbed",
            profile_op(depth, ProfileSide::On, 0, vec![tab]),
            StockSource::Fresh,
        ),
        (
            "deeper",
            profile_op(3.0 * PASS, ProfileSide::On, 0, Vec::new()),
            StockSource::FromRemainingStock,
        ),
    ] {
        let mut config = toolpath_config(name, op, tool, model);
        config.dressups.entry_style = DressupEntryStyle::Ramp;
        config.dressups.arc_fitting = None;
        config.stock_source = source;
        let _ = builder.add_toolpath(0, config).expect("add the profile");
    }
    let mut session = builder.build();
    generate(&mut session, 0);
    simulate(&mut session);
    generate(&mut session, 1);
    let later = &session.result_at(1).expect("a result").toolpath().moves;
    let first = later
        .iter()
        .position(|m| m.intent == MoveIntent::EntryRamp)
        .expect("a ramp");
    let start = later
        .get(first.wrapping_sub(1))
        .expect("the move before the ramp")
        .target;
    assert!(
        (start.x - column.x).hypot(start.y - column.y) < 1e-6,
        "the entry column is not at the tab"
    );
    let tab_top = -depth + TAB_HEIGHT;
    assert!(
        (start.z - (tab_top + clearance)).abs() < 1e-6,
        "the tab stands to Z {tab_top}, and the ramp starts at Z {}",
        start.z
    );
    simulate(&mut session);
    let sim = session.simulation_result().expect("a simulation");
    assert!(
        sim.non_centre_cutting_descents.is_empty(),
        "{} moves press the core into wood",
        sim.non_centre_cutting_descents.len()
    );
}

/// The first pass keeps its plunge: the ring is smaller than the core. The
/// core stands no less than [`PROTRUSION`] above the floor of that pass, and
/// so does the wood under it. (The replay keeps all the wood under the core.)
/// The straight feed of the next pass stops above that wood.
#[test]
fn a_straight_feed_stops_above_the_post_of_a_kept_plunge() {
    let clearance = DressupConfig::default().entry_clearance_mm;
    let session = cut(
        polygon_model(vec![circle(2.0)], "ring"),
        false,
        profile_op(2.0 * PASS, ProfileSide::On, 0, Vec::new()),
        DressupEntryStyle::Ramp,
    );
    let plunges: Vec<f64> = moves(&session)
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] if b.intent == MoveIntent::EntryPlunge => Some(a.target.z),
            _ => None,
        })
        .collect();
    let [_, second] = plunges.as_slice() else {
        unreachable!("two plunges: {plunges:?}")
    };
    let post = -PASS + PROTRUSION;
    assert!(
        *second >= post + clearance - 1e-6,
        "the post stands to Z {post} or more, and the feed stops at Z {second}"
    );
}

/// A Pocket of one pass, 3 mm deep. A fold that ended with a leg shorter than
/// the core pressed the core 1.57 mm into wood.
#[test]
fn a_pocket_of_one_pass_holds_the_dwell_rule() {
    let mut session = cut(
        polygon_model(vec![square()], "square"),
        false,
        pocket_op(PASS),
        DressupEntryStyle::Ramp,
    );
    assert!(count(&session, MoveIntent::EntryRamp) > 0, "it ramps");
    assert_no_core_contact(&mut session, "pocket");
}

// ── Row 16b, 2D Adaptive ────────────────────────────────────────────────

/// 2D Adaptive, 10 mm deep in one level, on `region`.
fn adaptive(region: Polygon2, centre: bool, style: DressupEntryStyle) -> ProjectSession {
    let op = OperationConfig::Adaptive(AdaptiveConfig {
        stepover: Some(5.5),
        floor: Floor::top(10.0),
        depth_per_pass: Some(10.0),
        ..AdaptiveConfig::default()
    });
    cut(polygon_model(vec![region], "region"), centre, op, style)
}

fn square() -> Polygon2 {
    common::session::square_polygon(30.0)
}

/// A body of 29 mm by 58 mm with an arm of 20 mm by 29 mm: the centre of
/// the 18 mm tool has 2 mm of room across the arm, so no helix fits there.
fn keyhole() -> Polygon2 {
    keyhole_with_arm(10.0)
}

/// [`keyhole`] with an arm of half width `half`.
fn keyhole_with_arm(half: f64) -> Polygon2 {
    Polygon2::new(
        [
            (-29.0, -29.0),
            (0.0, -29.0),
            (0.0, -half),
            (29.0, -half),
            (29.0, half),
            (0.0, half),
            (0.0, 29.0),
            (-29.0, 29.0),
        ]
        .into_iter()
        .map(|(x, y)| P2::new(x, y))
        .collect(),
    )
}

#[test]
fn an_adaptive_entry_keeps_wood_off_the_core() {
    for style in [DressupEntryStyle::None, DressupEntryStyle::Ramp] {
        let mut session = adaptive(square(), false, style);
        assert!(
            count(&session, MoveIntent::EntryHelix) > 0,
            "{style:?}: the entry is a helix"
        );
        assert!(rows(&session, 0).is_empty(), "{style:?}: no warning");
        simulate(&mut session);
        let sim = session.simulation_result().expect("a simulation");
        assert!(
            sim.non_centre_cutting_descents.is_empty(),
            "{style:?}: {} moves press the core into wood",
            sim.non_centre_cutting_descents.len()
        );
    }
}

/// A strip of 24 mm by 60 mm: the centre of the tool has 6 mm of room
/// across it, so no helix fits anywhere.
fn strip() -> Polygon2 {
    Polygon2::new(
        [(-30.0, -12.0), (30.0, -12.0), (30.0, 12.0), (-30.0, 12.0)]
            .into_iter()
            .map(|(x, y)| P2::new(x, y))
            .collect(),
    )
}

/// 2D Adaptive cuts `region` to the end at X `reach`, with equal moves for
/// each stated style: the style is not a part of the plan of a core tool.
fn assert_each_style_cuts_to(region: &Polygon2, reach: f64) {
    let none = adaptive(region.clone(), false, DressupEntryStyle::None);
    for style in [DressupEntryStyle::Helix, DressupEntryStyle::Ramp] {
        let stated = adaptive(region.clone(), false, style);
        let end = moves(&stated)
            .iter()
            .filter(|m| m.move_type.is_cutting() && m.target.z < -9.9)
            .map(|m| m.target.x)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(end > reach - 1.0, "{style:?}: the cut ends at X {end}");
        assert_eq!(
            moves(&stated).len(),
            moves(&none).len(),
            "{style:?}: the count of moves against the entry None"
        );
        let first = moves(&stated).iter().zip(moves(&none)).position(|(a, b)| {
            a.target != b.target || a.move_type != b.move_type || a.intent != b.intent
        });
        assert_eq!(first, None, "{style:?}: this move differs");
    }
}

/// The helix plan alone leaves the arm. The later plans cut it. The tool
/// centre reaches X 20 there (29 less the radius).
#[test]
fn each_stated_style_leaves_no_arm_uncut() {
    assert_each_style_cuts_to(&keyhole(), 20.0);
}

/// The helix plan alone gives no program here. The tool centre reaches X 21
/// (30 less the radius).
#[test]
fn each_stated_style_cuts_a_strip_with_no_room_for_a_helix() {
    assert_each_style_cuts_to(&strip(), 21.0);
}

#[test]
fn a_centre_cutting_tool_keeps_the_stated_adaptive_entry() {
    let plunge = adaptive(square(), true, DressupEntryStyle::None);
    assert_eq!(count(&plunge, MoveIntent::EntryHelix), 0, "None: no helix");
    assert_eq!(count(&plunge, MoveIntent::EntryRamp), 0, "None: no ramp");
    let ramp = adaptive(square(), true, DressupEntryStyle::Ramp);
    assert_eq!(count(&ramp, MoveIntent::EntryHelix), 0, "Ramp: no helix");
    assert!(count(&ramp, MoveIntent::EntryRamp) > 0, "Ramp: it ramps");
}

/// Row 16f: the later plans run for a tool with a core only. The arm here is
/// 19 mm wide, and the helix plan of a tool that cuts at its centre leaves
/// it. So a cut in the arm (X more than 0) is a cut of a later plan.
#[test]
fn a_centre_cutting_tool_gets_no_later_plan() {
    let region = keyhole_with_arm(9.5);
    let end = |centre: bool| {
        let session = adaptive(region.clone(), centre, DressupEntryStyle::Helix);
        moves(&session)
            .iter()
            .filter(|m| m.move_type.is_cutting() && m.target.z < -9.9)
            .map(|m| m.target.x)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let core = end(false);
    assert!(core > 19.0, "a core tool cuts the arm: X {core}");
    let centre = end(true);
    assert!(centre < 0.0, "no later plan cuts the arm: X {centre}");
}

// ── Row 16a, the drill ops ──────────────────────────────────────────────

/// A hole each, 40 mm apart.
const HOLES: [[f64; 2]; 2] = [[-20.0, 0.0], [20.0, 0.0]];

fn drill_op(depth: f64, cycle: DrillCycleType) -> OperationConfig {
    OperationConfig::Drill(DrillConfig {
        floor: Floor::top(depth),
        cycle,
        peck_depth: Some(2.0),
        ..DrillConfig::default()
    })
}

fn holes_model() -> LoadedModel {
    polygon_model_with_points(vec![square()], &HOLES, "holes")
}

fn drill(depth: f64, cycle: DrillCycleType, centre: bool) -> ProjectSession {
    cut(
        holes_model(),
        centre,
        drill_op(depth, cycle),
        DressupEntryStyle::None,
    )
}

fn assert_one_drill_row(rows: &[String], holes: usize, depth: &str) {
    assert_eq!(rows.len(), 1, "one row for the toolpath: {rows:?}");
    assert!(
        rows.iter().all(|r| r.starts_with("Drill plunge")
            && r.contains(&format!("{holes} drill hole(s)"))
            && r.contains(depth)),
        "{holes} holes, {depth}: {rows:?}"
    );
}

#[test]
fn a_drill_gives_one_warning_and_counts_each_hole_once() {
    for cycle in [DrillCycleType::Simple, DrillCycleType::Peck] {
        let mut session = drill(10.0, cycle, false);
        assert_one_drill_row(&rows(&session, 0), 2, "10.00 mm");
        // The simulation measures no core on a drill hole, so it does not
        // take the row away.
        simulate(&mut session);
        assert_one_drill_row(&rows(&session, 0), 2, "10.00 mm");
    }
}

#[test]
fn a_shallow_drill_and_a_centre_cutting_drill_give_no_warning() {
    let shallow = drill(PROTRUSION, DrillCycleType::Simple, false);
    assert!(rows(&shallow, 0).is_empty(), "no deeper than the blades");
    let centre = drill(10.0, DrillCycleType::Simple, true);
    assert!(rows(&centre, 0).is_empty(), "the tool cuts at its centre");
}

/// A hole that an earlier op opened has no wood under the core.
#[test]
fn a_drill_into_an_open_hole_gives_no_warning() {
    let mut builder = ProjectSessionBuilder::new().stock(stock());
    let opener = add_bulk_18(&mut builder, true);
    let core = add_bulk_18(&mut builder, false);
    let model = builder.add_model(holes_model());
    let first = toolpath_config(
        "open",
        drill_op(10.0, DrillCycleType::Simple),
        opener,
        model,
    );
    let _ = builder.add_toolpath(0, first).expect("add the first drill");
    let mut again = toolpath_config("again", drill_op(10.0, DrillCycleType::Simple), core, model);
    again.stock_source = StockSource::FromRemainingStock;
    let _ = builder
        .add_toolpath(0, again)
        .expect("add the second drill");
    let mut session = builder.build();
    generate(&mut session, 0);
    simulate(&mut session);
    generate(&mut session, 1);
    assert!(
        rows(&session, 1).is_empty(),
        "the hole is open: {:?}",
        rows(&session, 1)
    );
}

#[test]
fn a_pin_drill_gives_the_same_warning() {
    for centre in [false, true] {
        // A pin position counts from the stock corner.
        let pins = [20.0, 100.0].map(|x| AlignmentPin::new(x, 60.0, 18.0));
        let mut builder = ProjectSessionBuilder::new().stock(StockConfig {
            alignment_pins: pins.to_vec(),
            ..stock()
        });
        let tool = add_bulk_18(&mut builder, centre);
        let op = OperationConfig::AlignmentPinDrill(AlignmentPinDrillConfig {
            diameter: 18.0,
            cycle: DrillCycleType::Simple,
            spoilboard_penetration: 2.0,
            ..AlignmentPinDrillConfig::default()
        });
        let model = builder.add_model(polygon_model(vec![square()], "plate"));
        let _ = builder
            .add_toolpath(0, toolpath_config("pins", op, tool, model))
            .expect("add the pin drill");
        let mut session = builder.build();
        generate(&mut session, 0);
        let rows = rows(&session, 0);
        if centre {
            assert!(rows.is_empty(), "the tool cuts at its centre: {rows:?}");
        } else {
            // The pin hole goes through the stock and 2 mm into the
            // spoilboard.
            assert_one_drill_row(&rows, 2, "27.00 mm");
        }
    }
}
