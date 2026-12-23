//! G-FEEDCLIP and G-FEEDLIFT (repairs 3e and 3f of
//! `planning/cut_safety_review_2026-12-23/`): the feed optimisation is a feed
//! stage after the clips, and it starts from the unlifted feed of the op.
//!
//! The law. A cut whose foremost wood is `y` mm beside the path has the peak
//! chip `fz F`, with `F = sqrt(1 - (y / R)^2)`. The feed of the cut is at
//! most `max(op feed, unlifted feed / F)`: the unlifted feed is the op feed
//! over the chip thinning lift that it holds for the width of the op
//! (`UnliftedFeed`, operator ruling P23d).
//!
//! Before 3e the optimisation was the last dressup, and the boundary clip and
//! the obstacle clip ran after it. A cut beside a clipped cut left at the
//! feed ceiling through a full slot. Before 3f the pass lifted the op feed,
//! so at a stepover of 0.1 D the lift counted two times.
//!
//! The oracle of this file replays the generated path on its own height grid.
//! It cuts a cell when its centre is under the tool, and it reads the wood at
//! cell centres, so its `y` is never below the true `y` and its limit is
//! never below the law.
//!
//! The cases:
//!
//! 1. an obstacle takes away a part of the trace beside a second trace;
//! 2. the boundary clip takes away one side of the rings of a contour Pocket
//!    whose last ring cuts air;
//! 3. a stepover of 0.1 D;
//! 4. the trace of the stage states the op feed, not a feed of the path;
//! 5. a cut after a clip re-entry runs at the feed of its wood, not at a
//!    climb from the feed of the plunge.
//!
//! Red: run `optimize_feeds` before `clip_and_split_entries` (1 and 2); give
//! the pass the op feed as the unlifted feed (3); give the pass no clip
//! re-entries (5).

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::f64::consts::TAU;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, DressupConfig, DressupEntryStyle,
};
use rs_cam_core::compute::fixture_values::fixture_op;
use rs_cam_core::geo::{P2, P3};
use rs_cam_core::ids::ObstacleId;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddObstacleArgs, Command, GenObserver, GenerateToolpathArgs, Job, JobHandle, Obstacle,
    ObstacleGeometry, ProjectSession, ToolpathConfig, execute_job,
};
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;
use rs_cam_core::trace::semantic_trace::SemanticKey;

mod common;
use common::session::{generate, polygon_model, single_op_session_with};
use common::tools::endmill_tool_config;

const TOOL_D: f64 = 6.0;
const R: f64 = TOOL_D / 2.0;
/// The half sides of the pocket. With the stepover 2 the ring centres run at
/// the half heights 17, 15, .., 3, 1, so the last ring cuts air.
const HALF_X: f64 = 30.0;
const HALF_Y: f64 = 20.0;
const STOCK_Z: f64 = 6.0;
/// The cell of the oracle (mm).
const CELL: f64 = 0.25;

/// Garr's lift at the width `ae` on the tool.
fn garr_lift(ae: f64) -> f64 {
    if ae >= R {
        1.0
    } else {
        1.0 / (1.0 - (1.0 - ae / R).powi(2)).sqrt()
    }
}

/// The stock `x0..x1` by `y0..y1`, its top at Z 0.
fn stock(x0: f64, x1: f64, y0: f64, y1: f64) -> StockConfig {
    StockConfig {
        x: x1 - x0,
        y: y1 - y0,
        z: Some(STOCK_Z),
        origin_x: x0,
        origin_y: y0,
        origin_z: -STOCK_Z,
        auto_from_model: false,
        ..StockConfig::default()
    }
}

fn whole_stock() -> StockConfig {
    stock(-HALF_X - 2.0, HALF_X + 2.0, -HALF_Y - 2.0, HALF_Y + 2.0)
}

fn pocket(
    stock: StockConfig,
    stepover: f64,
    tweak: impl FnOnce(&mut ToolpathConfig),
) -> ProjectSession {
    let mut op = fixture_op(OperationType::Pocket);
    assert!(op.set_stepover(stepover));
    let rectangle = Polygon2::new(vec![
        P2::new(-HALF_X, -HALF_Y),
        P2::new(HALF_X, -HALF_Y),
        P2::new(HALF_X, HALF_Y),
        P2::new(-HALF_X, HALF_Y),
    ]);
    single_op_session_with(
        stock,
        endmill_tool_config(TOOL_D),
        polygon_model(vec![rectangle], "rectangle"),
        "Pocket",
        op,
        |cfg| {
            assert!(cfg.dressups.feed_optimization, "the stage must be on");
            tweak(cfg);
        },
    )
}

/// A cut of a pass: no entry, no lead, no link.
fn is_cut(m: &Move) -> bool {
    matches!(m.intent, MoveIntent::ClearingCut | MoveIntent::FinishingCut)
}

/// The height grid of the oracle.
struct Grid {
    x0: f64,
    y0: f64,
    nx: usize,
    top: Vec<f64>,
}

impl Grid {
    fn new(s: &StockConfig) -> Self {
        let count = |mm: f64| (mm / CELL).round() as usize;
        Self {
            x0: s.origin_x,
            y0: s.origin_y,
            nx: count(s.x),
            top: vec![0.0; count(s.x) * count(s.y)],
        }
    }

    /// The cells whose centre is under the tool at `p`, as
    /// `(index, dx, dy)`.
    fn under(&self, p: P3) -> Vec<(usize, f64, f64)> {
        let ny = self.top.len() / self.nx;
        let axis = |c: f64, origin: f64, n: usize| {
            (0..n)
                .map(move |i| (i, origin + (i as f64 + 0.5) * CELL - c))
                .filter(|(_, d)| d.abs() < R)
                .collect::<Vec<_>>()
        };
        let xs = axis(p.x, self.x0, self.nx);
        axis(p.y, self.y0, ny)
            .iter()
            .flat_map(|&(j, dy)| xs.iter().map(move |&(i, dx)| (j * self.nx + i, dx, dy)))
            .filter(|(_, dx, dy)| dx.hypot(*dy) < R)
            .collect()
    }

    /// Cut along the arc from `a` to `b` about `a + centre`.
    fn cut_arc(&mut self, a: P3, b: P3, centre: (f64, f64), ccw: bool) {
        let (cx, cy) = (a.x + centre.0, a.y + centre.1);
        let r = centre.0.hypot(centre.1);
        let from = (a.y - cy).atan2(a.x - cx);
        let to = (b.y - cy).atan2(b.x - cx);
        let turn = if ccw { to - from } else { from - to }.rem_euclid(TAU);
        let turn = if turn <= 1e-9 { TAU } else { turn };
        let steps = (r * turn / CELL).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let at = if ccw {
                from + turn * t
            } else {
                from - turn * t
            };
            let p = P3::new(cx + r * at.cos(), cy + r * at.sin(), a.z + (b.z - a.z) * t);
            for (i, _, _) in self.under(p) {
                self.top[i] = self.top[i].min(p.z);
            }
        }
    }
}

/// The replay of a path: the cuts in wood, the greatest `F` of each, and the
/// cuts above `max(op_feed, unlifted / F)`.
#[derive(Debug, Default)]
struct Replay {
    in_wood: usize,
    over: Vec<String>,
}

fn replay(moves: &[Move], s: &StockConfig, op_feed: f64, unlifted: f64) -> Replay {
    let mut grid = Grid::new(s);
    let mut out = Replay::default();
    for w in moves.windows(2) {
        let (a, b) = (w[0].target, w[1].target);
        let feed = match w[1].move_type {
            MoveType::Rapid => continue,
            MoveType::Linear { feed_rate } => feed_rate,
            // A helix entry: it opens ground, and it is no cut of the law.
            MoveType::ArcCW { i, j, .. } | MoveType::ArcCCW { i, j, .. } => {
                assert!(
                    !is_cut(&w[1]),
                    "the cuts are straight: {a:?} {:?} of {}",
                    w[1],
                    moves.len()
                );
                grid.cut_arc(
                    a,
                    b,
                    (i, j),
                    matches!(w[1].move_type, MoveType::ArcCCW { .. }),
                );
                continue;
            }
        };
        let run = (b.x - a.x).hypot(b.y - a.y);
        let steps = (run / CELL).ceil().max(1.0) as usize;
        let mut front = 0.0_f64;
        for k in 0..=steps {
            let p = a + (b - a) * (k as f64 / steps as f64);
            for (i, dx, dy) in grid.under(p) {
                if grid.top[i] <= p.z + 1e-6 {
                    continue;
                }
                if run > 1e-6 {
                    let ahead = (dx * (b.x - a.x) + dy * (b.y - a.y)) / run;
                    let y = (dy * (b.x - a.x) - dx * (b.y - a.y)) / run;
                    if ahead > 0.0 {
                        front = front.max((1.0 - (y / R).powi(2)).sqrt());
                    }
                }
                grid.top[i] = p.z;
            }
        }
        if front <= 0.0 || !is_cut(&w[1]) {
            continue;
        }
        out.in_wood += 1;
        let limit = op_feed.max(unlifted / front);
        if feed > limit * (1.0 + 1e-9) {
            out.over.push(format!(
                "({:.2}, {:.2}, {:.2}) to ({:.2}, {:.2}): F{feed:.0}, limit {limit:.0}",
                a.x, a.y, b.z, b.x, b.y
            ));
        }
    }
    out
}

/// Generate, then hold the law. It returns the moves.
fn assert_law(session: &mut ProjectSession, s: &StockConfig, stepover: f64) -> Vec<Move> {
    generate(session, 0);
    let op = session.toolpath_configs()[0].operation.clone();
    let op_feed = op.feed_rate().expect("the fixture states a feed");
    let plunge = op.plunge_rate().expect("the fixture states a plunge");
    let moves = session
        .result_at(0)
        .expect("a result")
        .toolpath()
        .moves
        .clone();
    let unlifted = op_feed / garr_lift(stepover);
    assert!(unlifted < op_feed * 0.99, "non-vacuity: the op has a lift");
    let seen = replay(&moves, s, op_feed, unlifted);
    assert!(seen.in_wood >= 10, "non-vacuity: {} cuts", seen.in_wood);
    assert!(
        seen.over.is_empty(),
        "{} of {} cuts are above the law:\n{}",
        seen.over.len(),
        seen.in_wood,
        seen.over.join("\n")
    );
    for m in &moves {
        if m.intent == MoveIntent::EntryPlunge {
            let feed = m.move_type.feed_rate().unwrap_or(0.0);
            assert!(
                feed <= plunge + 1e-9,
                "a plunge at F{feed}, above {plunge}: {m:?}"
            );
        }
    }
    moves
}

/// The greatest cutting feed of a path.
fn top_feed(moves: &[Move]) -> f64 {
    moves
        .iter()
        .filter(|m| is_cut(m))
        .filter_map(|m| m.move_type.feed_rate())
        .fold(0.0, f64::max)
}

/// The cuts that run along X on the row `y`. The last ring has the rows 1
/// and -1.
fn last_ring_cuts(moves: &[Move], y: f64) -> usize {
    moves
        .windows(2)
        .filter(|w| {
            is_cut(&w[1]) && (w[1].target.y - y).abs() < 0.05 && (w[0].target.y - y).abs() < 0.05
        })
        .count()
}

/// The fixture without a clip: the last ring cuts air and leaves at a lifted
/// feed. Case 2 stands on it.
#[test]
fn the_last_ring_of_the_fixture_cuts_air_g_feedclip() {
    let s = whole_stock();
    let mut session = pocket(s.clone(), 2.0, |_| {});
    let op_feed = session.toolpath_configs()[0]
        .operation
        .feed_rate()
        .expect("a feed");
    let moves = assert_law(&mut session, &s, 2.0);
    assert!(last_ring_cuts(&moves, 1.0) > 0, "the row at y 1 exists");
    assert!(last_ring_cuts(&moves, -1.0) > 0, "the row at y -1 exists");
    assert!(top_feed(&moves) > 1.2 * op_feed, "{}", top_feed(&moves));
}

/// Case 1: a Trace of two nested rectangles, 1 mm apart. The outer one cuts
/// first, so the inner one meets a strip of 1 mm. An obstacle takes away a
/// part of the outer trace, so the inner one meets a full slot there. An area
/// op routes round the cutter band of an obstacle before it plans (K3); a
/// Trace does not, so the obstacle clip alone changes its path.
#[test]
fn a_cut_beside_an_obstacle_reads_the_wood_that_stays_g_feedclip() {
    let (outer_y, inner_y) = (15.0, 14.0);
    let s = whole_stock();
    let run = |obstacle: bool| {
        let op = fixture_op(OperationType::Trace);
        let mut session = single_op_session_with(
            s.clone(),
            endmill_tool_config(TOOL_D),
            polygon_model(
                vec![
                    Polygon2::rectangle(-20.0, -outer_y, 20.0, outer_y),
                    Polygon2::rectangle(-19.0, -inner_y, 19.0, inner_y),
                ],
                "two rectangles",
            ),
            "Trace",
            op,
            |cfg| assert!(cfg.dressups.feed_optimization, "the stage must be on"),
        );
        if obstacle {
            let _ = session
                .apply(Command::AddObstacle(AddObstacleArgs {
                    setup_index: 0,
                    obstacle: Box::new(Obstacle {
                        id: ObstacleId::from_raw(0),
                        name: "Clamp".to_owned(),
                        enabled: true,
                        clearance: 0.0,
                        // Between the reach of the inner trace (y 17) and
                        // of the outer trace (y 18).
                        geometry: ObstacleGeometry::Box {
                            min: [-8.0, inner_y + R + 0.5, -STOCK_Z],
                            max: [8.0, 22.0, 5.0],
                        },
                    }),
                }))
                .expect("a valid obstacle");
        }
        generate(&mut session, 0);
        let op_feed = session.toolpath_configs()[0]
            .operation
            .feed_rate()
            .expect("the fixture states a feed");
        let moves = session
            .result_at(0)
            .expect("a result")
            .toolpath()
            .moves
            .clone();
        // The op declares no lift width, so its unlifted feed is its feed.
        let seen = replay(&moves, &s, op_feed, op_feed);
        assert!(seen.in_wood >= 6, "non-vacuity: {} cuts", seen.in_wood);
        assert!(
            seen.over.is_empty(),
            "{} of {} cuts are above the law:\n{}",
            seen.over.len(),
            seen.in_wood,
            seen.over.join("\n")
        );
        // The feed of the inner cut past x 0 on the side of the obstacle.
        let inner = moves
            .windows(2)
            .filter(|w| {
                let (a, b) = (w[0].target, w[1].target);
                is_cut(&w[1])
                    && (a.y - inner_y).abs() < 0.05
                    && (b.y - inner_y).abs() < 0.05
                    && a.x * b.x < 0.0
            })
            .filter_map(|w| w[1].move_type.feed_rate())
            .fold(0.0, f64::max);
        (op_feed, inner)
    };
    let (op_feed, free) = run(false);
    assert!(free > 1.2 * op_feed, "the strip of 1 mm lifts: {free}");
    let (_, beside) = run(true);
    assert!(beside > 0.0, "the inner trace stays");
    assert!(beside <= op_feed, "a full slot at {beside}");
}

/// Case 2: the stock boundary with an inward offset of 10 mm ends at y -2, so
/// the clip takes away the rings at y -3 and below. The row at y -1 of the
/// last ring ran beside them in cleared stock. After the clip it meets the
/// wood that stays.
#[test]
fn a_cut_beside_the_boundary_reads_the_wood_that_stays_g_feedclip() {
    let s = stock(-HALF_X - 12.0, HALF_X + 12.0, -12.0, HALF_Y + 12.0);
    let mut session = pocket(s.clone(), 2.0, |cfg| {
        cfg.boundary_inherit = false;
        cfg.boundary = BoundaryConfig {
            enabled: true,
            source: BoundarySource::Stock,
            containment: BoundaryContainment::Center,
            offset: -10.0,
        };
    });
    let moves = assert_law(&mut session, &s, 2.0);
    assert!(last_ring_cuts(&moves, -1.0) > 0, "the row at y -1 exists");
    assert!(
        moves
            .iter()
            .filter(|m| is_cut(m))
            .all(|m| m.target.y >= -2.0 - 0.05),
        "the clip ran"
    );
}

/// Case 3: at 0.1 D the op feed holds the lift 1.667. The rings run at the op
/// feed, so the peak chip is the chip of a full cut at the unlifted feed.
#[test]
fn a_narrow_ring_takes_its_lift_one_time_g_feedlift() {
    let stepover = 0.1 * TOOL_D;
    let s = whole_stock();
    let mut session = pocket(s.clone(), stepover, |_| {});
    let op_feed = session.toolpath_configs()[0]
        .operation
        .feed_rate()
        .expect("a feed");
    let moves = assert_law(&mut session, &s, stepover);
    let at_op_feed = moves
        .iter()
        .filter(|m| is_cut(m))
        .filter_map(|m| m.move_type.feed_rate())
        .filter(|f| (f - op_feed).abs() < 0.02 * op_feed)
        .count();
    assert!(
        at_op_feed >= 10,
        "the rings run at the op feed: {at_op_feed}"
    );
}

/// Case 4: the stage reads the op feed, not the feed of the first fed move
/// (an entry), and its trace item states it.
#[test]
fn the_trace_of_the_stage_states_the_op_feed_g_feedclip() {
    let session = pocket(whole_stock(), 2.0, |_| {});
    let op: OperationConfig = session.toolpath_configs()[0].operation.clone();
    let op_feed = op.feed_rate().expect("a feed");
    assert_ne!(op.plunge_rate(), Some(op_feed), "non-vacuity");
    let cancel = AtomicBool::new(false);
    let mut session = session;
    let JobHandle::GenerateToolpath(handle) = session
        .start(
            Job::GenerateToolpath(GenerateToolpathArgs { index: 0 }),
            &cancel,
        )
        .expect("the inputs are captured")
    else {
        panic!("the generate_toolpath row answers its own handle variant");
    };
    let observer = GenObserver::none().with_debug_options(ToolpathDebugOptions { enabled: true });
    let result = execute_job(&handle, &observer, &cancel).expect("the job runs");
    let trace = result.semantic_trace.as_ref().expect("a trace");
    let items: Vec<_> = trace
        .items
        .iter()
        .filter(|item| item.label == "Feed optimization")
        .collect();
    assert_eq!(items.len(), 1, "one stage, one trace item");
    let nominal = items[0]
        .params
        .get(SemanticKey::NominalFeedRate)
        .and_then(serde_json::Value::as_f64);
    assert_eq!(nominal, Some(op_feed));
}

/// Case 5: the boundary clip cuts the rings of a round Pocket at `x = CLIP_X`.
/// Each ring then enters the wood again with a short chord. Without a clip
/// that chord ran at the feed of its wood, and the re-entry is no reason to
/// lower it. The reference is the same path with a ramp rate that holds
/// nothing. A slower cut after the chord may hold it, at the ramp rate over
/// its length; the entry may not. A ramp entry replaces the plunge with more
/// moves; the rule holds there too.
#[test]
fn a_clip_reentry_does_not_hold_the_cut_after_it_g_feedclip() {
    const CLIP_X: f64 = 0.0;
    let s = stock(-HALF_X, CLIP_X, -HALF_Y, HALF_Y);
    let sides = 60;
    let circle: Vec<P2> = (0..sides)
        .map(|k| {
            let a = TAU * (f64::from(k) + 0.5) / f64::from(sides);
            P2::new(18.0 * a.cos(), 18.0 * a.sin())
        })
        .collect();
    for style in [DressupEntryStyle::None, DressupEntryStyle::Ramp] {
        let run = |ramp_rate: Option<f64>| {
            let mut session = single_op_session_with(
                s.clone(),
                endmill_tool_config(TOOL_D),
                polygon_model(vec![Polygon2::new(circle.clone())], "circle"),
                "Pocket",
                fixture_op(OperationType::Pocket),
                |cfg| {
                    assert!(cfg.dressups.feed_optimization, "the stage must be on");
                    cfg.dressups.entry_style = style;
                    cfg.dressups.arc_fitting = None;
                    if let Some(rate) = ramp_rate {
                        cfg.dressups.feed_ramp_rate = rate;
                    }
                    cfg.boundary_inherit = false;
                    cfg.boundary = BoundaryConfig {
                        enabled: true,
                        source: BoundarySource::Stock,
                        containment: BoundaryContainment::Center,
                        offset: 0.0,
                    };
                },
            );
            generate(&mut session, 0);
            session
                .result_at(0)
                .expect("a result")
                .toolpath()
                .moves
                .clone()
        };
        let moves = run(None);
        let free = run(Some(1e9));
        assert_eq!(moves.len(), free.len(), "the ramp rate moves nothing");
        let feed = |m: &Move| m.move_type.feed_rate().unwrap_or(0.0);
        let is_entry =
            |m: &Move| matches!(m.intent, MoveIntent::EntryPlunge | MoveIntent::EntryRamp);
        let mut seen = 0;
        for (w, free) in moves.windows(3).zip(free.iter().skip(1)) {
            let at_the_clip = (w[0].target.x - CLIP_X).abs() < 0.05;
            if !(is_entry(&w[0]) && is_cut(&w[1]) && at_the_clip) {
                continue;
            }
            seen += 1;
            assert!(
                feed(&w[0]) < feed(free) - 200.0,
                "{style:?}, non-vacuity: the entry is slow, F{:.0}",
                feed(&w[0])
            );
            let next = &w[2];
            let held_by_next = if is_cut(next) {
                let run = (next.target - w[1].target).norm();
                feed(next) + DressupConfig::default().feed_ramp_rate * run
            } else {
                f64::INFINITY
            };
            let limit = feed(free).min(held_by_next);
            assert!(
                feed(&w[1]) >= limit - 1e-6,
                "{style:?}: the cut after the re-entry at ({:.2}, {:.2}) runs at \
                 F{:.0}, the wood and the next cut allow F{limit:.0}",
                w[0].target.x,
                w[0].target.y,
                feed(&w[1])
            );
        }
        assert!(seen >= 3, "{style:?}, non-vacuity: {seen} re-entries");
    }
}
