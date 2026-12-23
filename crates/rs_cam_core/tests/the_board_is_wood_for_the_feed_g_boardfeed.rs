//! G-BOARDFEED (repair 4b of `planning/cut_safety_review_2026-12-23/`): a cut
//! in the board beside the block is a cut in wood for the feed optimisation
//! (`dressup::feedopt`).
//!
//! The law: the space below the stock bottom is unknown until THIS op cuts
//! it. The spoilboard can stand there. The pass reads unknown space as wood,
//! and a lift needs a proof of air.
//!
//! Before the repair the stock of the pass held the block only. A place with
//! no column of the grid read as air, so a Profile that leaves the block cut
//! a full slot in the board at the feed ceiling, three times its feed.
//!
//! The cases:
//!
//! 1. a Profile in the full chain leaves the block, with its floor below the
//!    bottom. An independent replay ([`Replay`]) holds the peak chip law of
//!    each cut in the block and in the board, and a level that ends ON the
//!    bottom keeps the ceiling beside the block;
//! 2. a second pass in the board slot of the op gets its true lift, on each
//!    side of the block and with no part of the block under the path;
//! 3. a cut that does not go below the bottom has the feeds of a block that
//!    has no bottom, and a board cut changes no feed over the block.
//!
//! Red: the board columns at the block top (1, the level on the bottom); no
//! board columns (1, 2); the grid not extended to the side (1, 2); the cells
//! of the block moved by the board (3).
//!
//! ```text
//! cargo test -p rs_cam_core --test the_board_is_wood_for_the_feed_g_boardfeed
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::f64::consts::TAU;

use common::session::{generate, polygon_model, single_op_session_with};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::ProfileConfig;
use rs_cam_core::dressup::feedopt::{FeedOptParams, optimize_feed_rates};
use rs_cam_core::feeds::ToolGeometryHint;
use rs_cam_core::feeds::engagement::EngagedDiameter;
use rs_cam_core::feeds::geometry::{RadialThinning, UnliftedFeed};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

/// The tool radius (mm).
const R: f64 = 3.0;
/// The block (mm): `0..W`, `0..D`, `-H..0`. The job grid of the review.
const W: f64 = 70.0;
const D: f64 = 50.0;
const H: f64 = 24.0;
/// The level step (mm). `H` and [`BELOW`] are whole numbers of it, so one
/// level ends on the stock bottom.
const DPP: f64 = 3.0;
/// The depth (mm) of the floor below the stock bottom.
const BELOW: f64 = 3.0;
const EPS: f64 = 1e-6;

// ---- 1. the full chain ----

/// The cell of the replay (mm).
const CELL: f64 = 0.25;
/// The replay holds this much board (mm) beside the block.
const BOARD: f64 = 45.0;

/// The height grid of the replay: the block, and the board beside it.
struct Replay {
    nx: usize,
    ny: usize,
    top: Vec<f64>,
}

impl Replay {
    fn new() -> Self {
        let count = |mm: f64| ((mm + 2.0 * BOARD) / CELL).round() as usize;
        let (nx, ny) = (count(W), count(D));
        let mut top = vec![-H; nx * ny];
        for (i, top) in top.iter_mut().enumerate() {
            let (x, y) = (Self::at(i % nx), Self::at(i / nx));
            if x > 0.0 && x < W && y > 0.0 && y < D {
                *top = 0.0;
            }
        }
        Self { nx, ny, top }
    }

    /// The place (mm) of the centre of the cell `i`.
    fn at(i: usize) -> f64 {
        (i as f64 + 0.5) * CELL - BOARD
    }

    /// Cut `a -> b` and give the largest `cos` of the wood on the front half
    /// of the tool. The wood is read at cell centres, so the value is never
    /// above the true one and the limit is never below the law.
    fn cut(&mut self, a: P3, b: P3) -> f64 {
        let run = (b.x - a.x).hypot(b.y - a.y);
        let steps = (run / CELL).ceil().max(1.0) as usize;
        let mut front = 0.0_f64;
        for k in 0..=steps {
            let p = a + (b - a) * (k as f64 / steps as f64);
            let span = |c: f64, n: usize| {
                let lo = ((c - R + BOARD) / CELL).floor().max(0.0) as usize;
                let hi = ((c + R + BOARD) / CELL).ceil().max(0.0) as usize;
                lo..hi.min(n)
            };
            for j in span(p.y, self.ny) {
                for i in span(p.x, self.nx) {
                    let (dx, dy) = (Self::at(i) - p.x, Self::at(j) - p.y);
                    let top = &mut self.top[j * self.nx + i];
                    if dx.hypot(dy) >= R || *top <= p.z + EPS {
                        continue;
                    }
                    if run > EPS {
                        let ahead = (dx * (b.x - a.x) + dy * (b.y - a.y)) / run;
                        let y = (dy * (b.x - a.x) - dx * (b.y - a.y)) / run;
                        if ahead > 0.0 {
                            front = front.max((1.0 - (y / R).powi(2)).sqrt());
                        }
                    }
                    *top = p.z;
                }
            }
        }
        front
    }
}

/// The points of the move `a -> m`: a line as it is, an arc in chords of at
/// most one degree.
fn chords(a: P3, m: &Move) -> Vec<P3> {
    let b = m.target;
    let (i, j, sign) = match m.move_type {
        MoveType::Rapid | MoveType::Linear { .. } => return vec![a, b],
        MoveType::ArcCW { i, j, .. } => (i, j, -1.0),
        MoveType::ArcCCW { i, j, .. } => (i, j, 1.0),
    };
    let (cx, cy) = (a.x + i, a.y + j);
    let from = (a.y - cy).atan2(a.x - cx);
    let to = (b.y - cy).atan2(b.x - cx);
    let turn = (sign * (to - from)).rem_euclid(TAU);
    let n = turn.to_degrees().ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let (sin, cos) = (from + sign * turn * t).sin_cos();
            let r = i.hypot(j);
            P3::new(cx + r * cos, cy + r * sin, a.z + (b.z - a.z) * t)
        })
        .collect()
}

fn is_cut(m: &Move) -> bool {
    matches!(m.intent, MoveIntent::ClearingCut | MoveIntent::FinishingCut)
}

/// The whole tool stands beside the block along `a -> b`.
fn beside(a: P3, b: P3) -> bool {
    a.x.min(b.x) > W + R || a.x.max(b.x) < -R || a.y.min(b.y) > D + R || a.y.max(b.y) < -R
}

/// A Profile round a bar that leaves the block through its +X side.
#[test]
fn a_profile_that_leaves_the_block_feeds_the_board_as_wood_g_boardfeed() {
    let op = OperationConfig::Profile(ProfileConfig {
        floor: Floor::StockBottom { depth: BELOW },
        depth_per_pass: Some(DPP),
        ..ProfileConfig::default()
    });
    let mut session = single_op_session_with(
        StockConfig {
            x: W,
            y: D,
            z: Some(H),
            origin_x: 0.0,
            origin_y: 0.0,
            origin_z: -H,
            auto_from_model: false,
            ..StockConfig::default()
        },
        endmill_tool_config(2.0 * R),
        polygon_model(
            vec![Polygon2::rectangle(30.0, 15.0, W + 30.0, 35.0)],
            "a bar",
        ),
        "Profile",
        op,
        |cfg| {
            assert!(cfg.dressups.feed_optimization, "the stage must be on");
            cfg.dressups.entry_style = DressupEntryStyle::None;
        },
    );
    generate(&mut session, 0);
    let config = &session.toolpath_configs()[0];
    let op_feed = config.operation.feed_rate().expect("a stated feed");
    let ceiling = config.dressups.feed_max_rate.expect("a stated ceiling");
    assert!(
        ceiling > 1.5 * op_feed,
        "non-vacuity: {ceiling} over {op_feed}"
    );
    let moves = &session.result_at(0).expect("a result").toolpath().moves;

    let mut wood = Replay::new();
    let (mut in_board, mut on_the_bottom, mut over) = (0.0, 0.0_f64, Vec::new());
    for w in moves.windows(2) {
        let (a, b) = (w[0].target, w[1].target);
        let Some(feed) = w[1].move_type.feed_rate() else {
            continue;
        };
        let points = chords(a, &w[1]);
        let mut front = 0.0_f64;
        let mut run = 0.0;
        for c in points.windows(2) {
            front = front.max(wood.cut(c[0], c[1]));
            run += (c[1].x - c[0].x).hypot(c[1].y - c[0].y);
        }
        if !is_cut(&w[1]) {
            continue;
        }
        if front > 0.0 {
            if beside(a, b) {
                in_board += run;
            }
            let limit = (op_feed / front).min(ceiling);
            if feed > limit + EPS {
                over.push(format!("{a:?} to {b:?}: F{feed:.0}, limit {limit:.0}"));
            }
        } else if beside(a, b) && (b.z + H).abs() < EPS {
            on_the_bottom = on_the_bottom.max(feed);
        }
    }
    // The end of the bar is 20 mm wide.
    assert!(in_board > 20.0, "non-vacuity: {in_board} mm in the board");
    assert!(
        over.is_empty(),
        "{} cuts are above the law:\n{}",
        over.len(),
        over.join("\n")
    );
    assert_eq!(
        on_the_bottom, ceiling,
        "the level on the bottom meets no board: it runs at the ceiling"
    );
}

// ---- 2 and 3. the pass alone ----

const NOMINAL: f64 = 1500.0;
const CEILING: f64 = 4000.0;
const SAFE_Z: f64 = 5.0;
/// The most that the grid of the pass may widen a cut (mm): `sqrt(2)` cells
/// of `D / 24` (sentry `a_lift_reads_the_wood_along_the_move_g_feedpath`).
const WIDEST_ERROR: f64 = std::f64::consts::SQRT_2 * 2.0 * R / 24.0;

/// The law at the wood that starts `y` mm beside the path.
fn law(y: f64) -> f64 {
    (NOMINAL / (1.0 - (y / R).powi(2)).max(0.0).sqrt()).min(CEILING)
}

/// Straight cuts, each with its own plunge.
fn path(cuts: &[(P3, P3)]) -> Toolpath {
    let mut tp = Toolpath::new();
    for &(a, b) in cuts {
        if let Some(last) = tp.moves.last().map(|m| m.target) {
            tp.rapid_to(P3::new(last.x, last.y, SAFE_Z));
        }
        tp.rapid_to(P3::new(a.x, a.y, SAFE_Z));
        tp.feed_to_with_intent(a, NOMINAL, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(b, NOMINAL, MoveIntent::ClearingCut);
    }
    tp
}

/// The feeds that the pass gives to the cuts of `cuts`, for a block that
/// ends at `bottom`. The change of feed per mm is so high that the smoothing
/// holds no move.
fn feeds(cuts: &[(P3, P3)], bottom: f64) -> Vec<f64> {
    let block = BoundingBox3 {
        min: P3::new(0.0, 0.0, bottom),
        max: P3::new(W, D, 0.0),
    };
    let params = FeedOptParams {
        nominal_feed_rate: NOMINAL,
        unlifted_feed: UnliftedFeed::at_cut(
            NOMINAL,
            RadialThinning::Applied,
            2.0 * R,
            EngagedDiameter::of_hint(ToolGeometryHint::Flat, 2.0 * R, 2.0 * R, DPP),
        ),
        max_feed_rate: CEILING,
        ramp_rate: 1e9,
        entry_feed: None,
    };
    optimize_feed_rates(
        AnnotatedToolpath::new(path(cuts)),
        &FlatEndmill::new(2.0 * R, 40.0),
        &block,
        &params,
        &[],
    )
    .toolpath
    .moves
    .iter()
    .filter(|m| is_cut(m))
    .map(|m| m.move_type.feed_rate().expect("a fed move"))
    .collect()
}

/// A line beside each side of the block, `off` mm from it, at the height `z`.
/// It starts and ends `short` mm inside the corners of the block.
fn side_lines(off: f64, short: f64, z: f64) -> [(P3, P3); 4] {
    let p = |x, y| P3::new(x, y, z);
    [
        (p(-off, short), p(-off, D - short)),
        (p(W + off, short), p(W + off, D - short)),
        (p(short, -off), p(W - short, -off)),
        (p(short, D + off), p(W - short, D + off)),
    ]
}

/// Case 2: a slot in the board, the same slot again, and a cut beside it.
#[test]
fn a_second_pass_in_the_board_slot_gets_its_lift_g_boardfeed() {
    let z = -H - BELOW;
    // At 12 mm the lines stand off the block. At 1 mm the slot takes the
    // edge of the block and the board.
    for off in [12.0, 1.0] {
        // The later cuts end before the slot does: no wood stands ahead.
        let first = side_lines(off, 5.0, z);
        let (again, beside) = (side_lines(off, 10.0, z), side_lines(off + 1.2, 10.0, z));
        for side in 0..4 {
            let got = feeds(&[first[side], again[side], beside[side]], -H);
            let what = format!("side {side}, {off} mm from the block: {got:?}");
            assert_eq!(got[0], NOMINAL, "the board is wood; {what}");
            assert_eq!(got[1], CEILING, "the own slot is air; {what}");
            let (most, least) = (law(R - 1.2), law(R - 1.2 - WIDEST_ERROR));
            assert!(
                got[2] <= most + EPS && got[2] >= least - EPS,
                "a cut of 1.2 mm beside the own slot has {least} to {most}; {what}"
            );
        }
    }
}

/// Case 3: rows from edge to edge and lines beside the block.
#[test]
fn a_cut_above_the_bottom_keeps_its_feed_g_boardfeed() {
    let row = |y: f64, z: f64| (P3::new(-9.0, y, z), P3::new(W + 9.0, y, z));
    let mut cuts = vec![
        row(-2.0, -H),
        row(10.0, -H),
        row(11.3, -H),
        row(13.1, -H + 5.0),
        row(D + 2.5, -H),
    ];
    cuts.extend(side_lines(12.0, 5.0, -H));
    let on_the_bottom = feeds(&cuts, -H);
    assert_eq!(
        on_the_bottom,
        feeds(&cuts, -4.0 * H),
        "a cut that ends on the bottom meets no board"
    );
    assert_eq!(on_the_bottom[5..], [CEILING; 4], "air beside the block");
    // The board cut comes last: it adds board to the grid, and it changes no
    // feed of the cuts before it.
    // It lies no whole number of cells from the block, on two sides.
    let corner = |x, y| P3::new(x, y, -H - BELOW);
    cuts.push((corner(-13.1, -13.1), corner(-13.1, 40.0)));
    let with_a_board_cut = feeds(&cuts, -H);
    assert_eq!(with_a_board_cut[..9], on_the_bottom[..]);
    assert_eq!(with_a_board_cut[9], NOMINAL);
}
