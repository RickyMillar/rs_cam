//! G-ARCFEED (repair 3b of `planning/cut_safety_review_2026-12-23/`): the
//! smoothing of the feed optimisation (`dressup::feedopt::smooth_feed_rates`)
//! reads the length that the tool travels on a move, not the chord.
//!
//! The rule of the smoothing: the feed at the end of a move is at most
//! `ramp_rate` mm/min per mm of path away from the feed at its start. Before
//! the repair the path was the chord. An almost full circle has a chord of
//! 0.5 mm and a path of 100 mm, so a circle after a plunge ran near the
//! plunge feed.
//!
//! The claims:
//!
//! 1. forward: an almost full circle, a full circle and a helix turn after a
//!    slow move reach the feed that the first pass gives them; a line with
//!    the same chord keeps the old limit;
//! 2. backward: a cut before a slow arc keeps its feed when the slow arc is
//!    long; a cut before a slow line of the same chord keeps the old limit;
//! 3. a limit still binds: no move runs above the feed ceiling, its entry
//!    limit, the commanded feed of a drill move or its own cap, and only the
//!    feeds change;
//! 4. end to end: in a round contour Pocket with a plunge entry, each cut
//!    runs at its stated feed or on the climb over its true path.
//!
//! Red: give `smooth_feed_rates` the chord in the forward pass (claims 1 and
//! 4) or in the backward pass (claim 2).

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::f64::consts::TAU;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::fixture_values::fixture_op;
use rs_cam_core::compute::operation_configs::PocketPattern;
use rs_cam_core::dressup::feedopt::{FeedOptParams, optimize_feed_rates};
use rs_cam_core::feeds::ToolGeometryHint;
use rs_cam_core::feeds::engagement::EngagedDiameter;
use rs_cam_core::feeds::entry_rule::EntryFeedRule;
use rs_cam_core::feeds::geometry::{RadialThinning, UnliftedFeed};
use rs_cam_core::geo::{BoundingBox3, P2, P3};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

mod common;
use common::session::{generate, polygon_model, single_op_session_with, stock_under};
use common::tools::endmill_tool_config;

/// The feed ceiling, the slow feed and the ramp rate of the hand-made paths.
const CEILING: f64 = 3000.0;
const SLOW: f64 = 400.0;
const RAMP: f64 = 200.0;
/// The chord of the almost full circles and of the short lines (mm).
const CHORD: f64 = 0.5;
/// The radius of the hand-made circles (mm): the path of one turn is 62.8 mm,
/// so the climb `RAMP * path` is above `CEILING - SLOW`.
const R: f64 = 10.0;

fn feed_of(m: &Move) -> Option<f64> {
    m.move_type.feed_rate()
}

/// The path length (mm) of a move, by the definition of the arc: the start
/// radius times the angle it turns. The oracle of this file.
fn path_mm(from: P3, m: &Move) -> f64 {
    let (i, j, ccw) = match m.move_type {
        MoveType::Rapid | MoveType::Linear { .. } => return (m.target - from).norm(),
        MoveType::ArcCW { i, j, .. } => (i, j, false),
        MoveType::ArcCCW { i, j, .. } => (i, j, true),
    };
    let (cx, cy) = (from.x + i, from.y + j);
    let a0 = (from.y - cy).atan2(from.x - cx);
    let a1 = (m.target.y - cy).atan2(m.target.x - cx);
    let turn = if ccw { a1 - a0 } else { a0 - a1 }.rem_euclid(TAU);
    let turn = if turn <= 1e-9 { TAU } else { turn };
    (i.hypot(j) * turn).hypot(m.target.z - from.z)
}

/// The end of a counter-clockwise circle of radius `R` about `(0, 0)` that
/// starts at `(R, 0)` and stops `CHORD` before the full turn.
fn almost_full_end(z: f64) -> P3 {
    let gap = 2.0 * (CHORD / (2.0 * R)).asin();
    P3::new(R * gap.cos(), -R * gap.sin(), z)
}

/// The pass over a stock that lies below every move: the first pass gives
/// each move the ceiling, and only a limit or the smoothing lowers it. A
/// `Drilling` move keeps its commanded feed, so it is the slow move.
fn optimised(tp: Toolpath, entry_feed: Option<EntryFeedRule>) -> Toolpath {
    let block = BoundingBox3 {
        min: P3::new(-40.0, -40.0, -20.0),
        max: P3::new(40.0, 40.0, -10.0),
    };
    let params = FeedOptParams {
        nominal_feed_rate: 1500.0,
        unlifted_feed: UnliftedFeed::at_cut(
            1500.0,
            RadialThinning::Applied,
            6.0,
            EngagedDiameter::of_hint(ToolGeometryHint::Flat, 6.0, 6.0, 3.0),
        ),
        max_feed_rate: CEILING,
        ramp_rate: RAMP,
        entry_feed,
    };
    optimize_feed_rates(
        AnnotatedToolpath::new(tp),
        &FlatEndmill::new(6.0, 25.0),
        &block,
        &params,
        &[],
    )
    .toolpath
}

/// A rapid, a slow move of 1 mm down to `(R, 0, 0)`, then nothing.
fn after_a_slow_move() -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(R, 0.0, 1.0));
    tp.feed_to_with_intent(P3::new(R, 0.0, 0.0), SLOW, MoveIntent::Drilling);
    tp
}

/// Claim 1.
#[test]
fn an_arc_after_a_slow_move_climbs_over_its_path_g_arcfeed() {
    let cut = MoveIntent::ClearingCut;
    let last = |tp: Toolpath| {
        let out = optimised(tp, None);
        assert_eq!(feed_of(&out.moves[1]), Some(SLOW), "the slow move is slow");
        feed_of(out.moves.last().expect("a move")).expect("a fed move")
    };

    let mut circle = after_a_slow_move();
    circle.arc_ccw_to_with_intent(almost_full_end(0.0), -R, 0.0, 1500.0, cut);
    assert_eq!(last(circle), CEILING, "an almost full circle");

    let mut full = after_a_slow_move();
    full.arc_cw_to_with_intent(P3::new(R, 0.0, 0.0), -R, 0.0, 1500.0, cut);
    assert_eq!(last(full), CEILING, "a full circle: chord 0");

    let mut helix = after_a_slow_move();
    helix.arc_ccw_to_with_intent(almost_full_end(-1.0), -R, 0.0, 1500.0, cut);
    assert_eq!(last(helix), CEILING, "a helix turn");

    // A short arc still climbs, over its own path.
    let mut quarter = after_a_slow_move();
    quarter.arc_ccw_to_with_intent(P3::new(R - 2.0, 2.0, 0.0), -2.0, 0.0, 1500.0, cut);
    let want = SLOW + RAMP * 2.0 * TAU / 4.0;
    let got = last(quarter);
    assert!(
        (got - want).abs() < 1e-6,
        "a quarter arc: {got}, not {want}"
    );

    // The control: a line with the chord of the circle keeps the limit.
    let mut line = after_a_slow_move();
    line.feed_to_with_intent(almost_full_end(0.0), 1500.0, cut);
    let got = last(line);
    let want = SLOW + RAMP * CHORD;
    assert!((got - want).abs() < 1e-6, "a short line: {got}, not {want}");
}

/// Claim 2. The feed changes from the cut feed to the slow feed on the slow
/// move, so the path of the slow move is the length that limits the change.
#[test]
fn a_cut_before_a_slow_arc_reads_the_path_of_the_arc_g_arcfeed() {
    let before = |slow_arc: bool| {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(R, -30.0, 0.0));
        tp.feed_to_with_intent(P3::new(R, 0.0, 0.0), 1500.0, MoveIntent::ClearingCut);
        let end = almost_full_end(0.0);
        if slow_arc {
            tp.arc_ccw_to_with_intent(end, -R, 0.0, SLOW, MoveIntent::Drilling);
        } else {
            tp.feed_to_with_intent(end, SLOW, MoveIntent::Drilling);
        }
        let out = optimised(tp, None);
        assert_eq!(feed_of(&out.moves[2]), Some(SLOW), "the slow move is slow");
        feed_of(&out.moves[1]).expect("a fed move")
    };
    assert_eq!(before(true), CEILING, "before a long slow arc");
    let got = before(false);
    let want = SLOW + RAMP * CHORD;
    assert!(
        (got - want).abs() < 1e-6,
        "before a short slow line: {got}, not {want}"
    );
}

/// Claim 3. The path holds every limit of the pass next to long arcs, so the
/// smoothing alone holds no move down.
#[test]
fn a_long_arc_lifts_no_move_above_its_limit_g_arcfeed() {
    let op = fixture_op(OperationType::Pocket);
    let rule = EntryFeedRule::of_op_for_tests(&op).expect("the fixture states a plunge");
    let ramp_feed = rule.ramp_mm_min();
    let plunge = rule.plunge().mm_min();
    assert!(ramp_feed < CEILING && plunge < CEILING, "non-vacuity");
    let cap = 900.0;

    let mut tp = Toolpath::new();
    let turn = |tp: &mut Toolpath, dz: f64, feed: f64, intent: MoveIntent| {
        let from = tp.moves.last().expect("a move").target;
        // A full turn, so the start of each arc is the end of the last.
        tp.arc_ccw_to_with_intent(P3::new(R, 0.0, from.z - dz), -R, 0.0, feed, intent);
    };
    tp.rapid_to(P3::new(R, 0.0, 9.0));
    tp.feed_to_with_intent(P3::new(R, 0.0, 8.0), 5000.0, MoveIntent::EntryPlunge);
    turn(&mut tp, 0.0, 5000.0, MoveIntent::ClearingCut);
    turn(&mut tp, 1.0, 5000.0, MoveIntent::EntryHelix);
    turn(&mut tp, 0.0, 5000.0, MoveIntent::ClearingCut);
    turn(&mut tp, 0.0, 5000.0, MoveIntent::ClearingCut);
    tp.moves.last_mut().expect("a move").feed_cap = Some(cap);
    turn(&mut tp, 0.0, 5000.0, MoveIntent::ClearingCut);
    turn(&mut tp, 1.0, SLOW, MoveIntent::Drilling);
    turn(&mut tp, 0.0, 5000.0, MoveIntent::ClearingCut);

    let out = optimised(tp.clone(), Some(rule));
    assert_eq!(out.moves.len(), tp.moves.len());
    for (k, (a, b)) in tp.moves.iter().zip(&out.moves).enumerate() {
        let feed = feed_of(b).unwrap_or(0.0);
        assert!(feed <= CEILING, "move {k}: {feed} is above the ceiling");
        if let Some(cap) = b.feed_cap {
            assert!(feed <= cap, "move {k}: {feed} is above its cap {cap}");
        }
        if k > 0 {
            let d = b.target - out.moves[k - 1].target;
            if let Some((limit, _)) = rule.limit(b.move_type, b.intent, [d.x, d.y, d.z]) {
                assert!(feed <= limit, "move {k}: {feed} is above {limit}");
            }
        }
        // Only the feed differs.
        assert_eq!(a.target, b.target);
        assert_eq!(a.intent, b.intent);
        assert_eq!(
            a.move_type.with_feed_rate(1.0),
            b.move_type.with_feed_rate(1.0)
        );
    }
    let feeds: Vec<f64> = out.moves.iter().filter_map(feed_of).collect();
    assert_eq!(feeds[0], plunge, "the plunge keeps its entry feed");
    assert!(feeds[2] <= ramp_feed, "the helix keeps its entry feed");
    assert_eq!(feeds[1], CEILING, "non-vacuity: a free circle is free");
    assert_eq!(feeds[4], cap, "the cap binds after the smoothing");
    assert_eq!(feeds[6], SLOW, "a drill move keeps its commanded feed");
}

/// Claim 4.
#[test]
fn a_round_pocket_cuts_its_circles_at_the_stated_feed_g_arcfeed() {
    const HALF: f64 = 20.0;
    let mut op = fixture_op(OperationType::Pocket);
    assert!(op.set_stepover(2.0));
    let OperationConfig::Pocket(cfg) = &mut op else {
        panic!("the fixture is a Pocket");
    };
    cfg.pattern = PocketPattern::Contour;
    let op_feed = op.feed_rate().expect("the fixture states a feed");
    let plunge = EntryFeedRule::of_op_for_tests(&op)
        .expect("the fixture states a plunge")
        .plunge()
        .mm_min();
    let circle = Polygon2::new(
        (0..180)
            .map(|k| TAU * f64::from(k) / 180.0)
            .map(|a| P2::new(HALF * a.cos(), HALF * a.sin()))
            .collect(),
    );
    let mut session = single_op_session_with(
        stock_under(HALF, 6.0),
        endmill_tool_config(6.0),
        polygon_model(vec![circle], "circle"),
        "Pocket",
        op,
        |tc| tc.dressups.entry_style = DressupEntryStyle::None,
    );
    generate(&mut session, 0);
    let rate = session.toolpath_configs()[0].dressups.feed_ramp_rate;
    let moves = &session.result_at(0).expect("a result").toolpath().moves;

    // The path (mm) since the last plunge, while the tool is down.
    let mut since_plunge: Option<f64> = None;
    let mut long_arcs_after_a_plunge = 0;
    for pair in moves.windows(2) {
        let (from, m) = (pair[0].target, &pair[1]);
        let Some(feed) = feed_of(m) else {
            since_plunge = None;
            continue;
        };
        if m.intent == MoveIntent::EntryPlunge {
            assert!(feed <= plunge, "a plunge runs at {feed}, above {plunge}");
            since_plunge = Some(0.0);
            continue;
        }
        let Some(path) = since_plunge.as_mut() else {
            continue;
        };
        let first = *path == 0.0;
        *path += path_mm(from, m);
        if m.intent != MoveIntent::ClearingCut {
            continue;
        }
        let stated = m.feed_cap.unwrap_or(op_feed);
        let want = stated.min(plunge + rate * *path);
        assert!(
            feed >= want - 1.0,
            "a cut {path} mm after the plunge runs at {feed}, not {want}"
        );
        assert!(m.feed_cap.is_none_or(|cap| feed <= cap));
        if first && (m.target - from).norm() < 1.0 && *path > 10.0 {
            long_arcs_after_a_plunge += 1;
        }
    }
    assert!(
        long_arcs_after_a_plunge > 0,
        "non-vacuity: an almost full circle follows a plunge"
    );
}
