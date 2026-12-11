//! G-SWEPTSLOPE (2026-12-08): sentries. A sloped move cuts each cell down
//! to the lowest cutter surface over the cell along the move, on every
//! route of the simulation; a level move writes the bits it wrote before
//! the fix.
//!
//! The instruments, with the tables and the derivation of the envelopes,
//! are in `a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope.rs`.
//! Before the fix, each stamp kernel read the tip depth at the XY
//! projection of the cell on the move (`t_center`). On one long move that
//! leaves `r (sec theta - 1)` for a ball and `slope r` for a flat end mill
//! (0.0308 mm and more on every row here), and on 0.2 mm moves it leaves
//! about `sec^3(theta) L^2 / (8 r)` (0.0103 mm and more at 45 deg).
//!
//! The tolerance `TOL` is 0.001 mm for a round tip. The f32 ray step at
//! `|z| <= 16` is 2e-6 mm, and the LUT error of these tools is under
//! 1e-4 mm (`stock::radial_profile::LUT_SAMPLES`). A flat end mill gets one
//! cell of the slope more: it sets each cell with the rim of its disc, so
//! the cell holds an area mean. The old rule fails every long-move row by
//! 30 times the tolerance or more.
//!
//! The rule is `dexel_stock::stamping::SegmentSurface`. Injection (2026-12-08):
//! with the rule returning the `t_center` value, 36 envelope rows and 16
//! reference rows go red, and the level pin stays green.
//!
//! Run: `cargo test -p rs_cam_core -q --test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::stock::radial_profile::LUT_SAMPLES;
use rs_cam_core::tool::{
    BallEndmill, BullNoseEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill, VBitEndmill,
};
use rs_cam_core::toolpath::MoveType;
use rs_cam_core::toolpath::Toolpath;

const SAFE_Z: f64 = 30.0;
/// The largest accepted distance from the analytic envelope, mm (module doc).
const TOL: f64 = 0.001;
/// The cell, mm: 1/10 of the smallest tip radius (1 mm).
const CELL: f64 = 0.1;
/// The line: its start in XY and its length in XY.
const START: (f64, f64) = (3.0, 3.0);
const LEN: f64 = 10.0;
/// The steady window stays this far from both ends of the line: the largest
/// body radius (3 mm) plus 0.5 mm. No end cap and no plunge reaches it.
const END_CLEAR: f64 = 3.5;

/// The routes of the simulation that build a stock.
#[derive(Clone, Copy, Debug)]
enum Route {
    /// `simulate_toolpath`: the playback route (the global stock).
    Playback,
    /// The metric route with `StampDispatch::Auto` (resolves to `Swept`).
    MetricAuto,
    /// The metric route with one stamp per Z subsegment.
    MetricPerStamp,
    /// The metric route with the whole-path batch dispatcher.
    MetricWholePath,
}

const ROUTES: [Route; 4] = [
    Route::Playback,
    Route::MetricAuto,
    Route::MetricPerStamp,
    Route::MetricWholePath,
];

fn simulate(stock: &mut TriDexelStock, tp: &Toolpath, cutter: &dyn MillingCutter, route: Route) {
    let dispatch = match route {
        Route::Playback => {
            stock.simulate_toolpath(tp, cutter, StockCutDirection::FromTop);
            return;
        }
        Route::MetricAuto => StampDispatch::Auto,
        Route::MetricPerStamp => StampDispatch::PerStamp,
        Route::MetricWholePath => StampDispatch::WholeToolpath,
    };
    stock.stamp_dispatch = dispatch;
    let step = rs_cam_core::budget::estimate::trace_sample_step_mm(stock.z_grid.cell_size);
    let never_cancel = || false;
    let _samples = stock
        .simulate_toolpath_with_metrics_with_cancel(
            tp,
            cutter,
            StockCutDirection::FromTop,
            ToolpathId::from_raw(0),
            18_000,
            2,
            5000.0,
            step,
            None,
            &[],
            &[],
            true,
            &never_cancel,
        )
        .expect("not cancelled");
}

/// The R1 tapered ball of the wanaka job (2.0 mm tip, 5.7106 deg, 6 mm
/// shaft). At these slopes the contact stays on its sphere.
fn tapered_ball() -> TaperedBallEndmill {
    TaperedBallEndmill::new(2.0, 5.7106, 6.0, 20.0).expect("a valid tapered ball")
}

/// The shape of the cutting end that meets the slope.
#[derive(Clone, Copy)]
enum Tip {
    Ball,
    Flat,
}

/// One straight sloped line in a direction of the XY plane.
#[derive(Clone, Copy)]
struct Line {
    /// The unit direction of travel in XY.
    dir: (f64, f64),
    /// dZ per mm of XY travel along `dir` (negative: a descent).
    dz: f64,
    /// The tip Z at START. A climb starts deep, so that it stays in the
    /// block (the block top is Z 0).
    z0: f64,
}

impl Line {
    /// The tip Z at the along-line coordinate `s` (0 at START).
    fn z_tip(&self, s: f64) -> f64 {
        self.z0 + self.dz * s
    }

    /// The analytic envelope at `(s, dy)` (the derivation is in the
    /// instrument file): the swept volume does not depend on the direction
    /// of travel, so a climb and a descent of the same slope give one
    /// envelope.
    fn envelope(&self, tip: Tip, r: f64, s: f64, dy: f64) -> f64 {
        let slope = self.dz.abs();
        let c = (r * r - dy * dy).sqrt();
        match tip {
            Tip::Ball => self.z_tip(s) + r - c * slope.hypot(1.0),
            Tip::Flat => self.z_tip(s) - slope * c,
        }
    }

    /// The line as moves of length `seg` in XY.
    fn path(&self, seg: f64) -> Toolpath {
        let at = |s: f64| {
            P3::new(
                START.0 + self.dir.0 * s,
                START.1 + self.dir.1 * s,
                self.z_tip(s),
            )
        };
        let mut tp = Toolpath::new();
        let first = at(0.0);
        tp.rapid_to(P3::new(first.x, first.y, SAFE_Z));
        tp.feed_to(first, 300.0);
        let n = (LEN / seg).round().max(1.0) as usize;
        for k in 1..=n {
            tp.feed_to(at(LEN * k as f64 / n as f64), 1000.0);
        }
        let last = at(LEN);
        tp.rapid_to(P3::new(last.x, last.y, SAFE_Z));
        tp
    }
}

/// The block holds every line: X and Y 0..16, Z down to -16.
fn block() -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -16.0),
        max: P3::new(16.0, 16.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, CELL)
}

/// (lowest, highest) of stock top minus envelope over the steady window:
/// the cells with `|dy| <= r / 2` and at least `END_CLEAR` from both ends.
/// Positive: stock that the real tool removes (phantom stock). Negative:
/// an over-cut.
fn excess(stock: &TriDexelStock, line: &Line, tip: Tip, r: f64) -> (f64, f64, usize) {
    let g = &stock.z_grid;
    let (mut lo, mut hi, mut n) = (f64::INFINITY, f64::NEG_INFINITY, 0);
    for row in 0..g.rows {
        for col in 0..g.cols {
            let (x, y) = g.cell_to_world(row, col);
            let (px, py) = (x - START.0, y - START.1);
            let s = px * line.dir.0 + py * line.dir.1;
            let dy = -px * line.dir.1 + py * line.dir.0;
            if dy.abs() > r / 2.0 || s < END_CLEAR || s > LEN - END_CLEAR {
                continue;
            }
            let top = f64::from(g.top_z_at(row, col).expect("the block is deep"));
            let e = top - line.envelope(tip, r, s, dy);
            lo = lo.min(e);
            hi = hi.max(e);
            n += 1;
        }
    }
    (lo, hi, n)
}

/// Every route cuts a sloped line to its analytic envelope: on one long
/// move and on 0.2 mm moves, for a ball, a tapered ball and a flat end
/// mill, on a descent and a climb, along X and at 30 deg to X.
#[test]
fn a_sloped_move_cuts_to_its_swept_envelope_on_every_route() {
    let ball = BallEndmill::new(3.0, 20.0);
    let taper = tapered_ball();
    let flat = FlatEndmill::new(6.0, 25.0);
    let tools: [(&str, &dyn MillingCutter, Tip, f64); 3] = [
        ("ball D3", &ball, Tip::Ball, 1.5),
        ("taper R1", &taper, Tip::Ball, 1.0),
        ("flat D6", &flat, Tip::Flat, 3.0),
    ];
    let (c30, s30) = (30.0_f64.to_radians().cos(), 30.0_f64.to_radians().sin());
    let lines = [
        (
            "descent along X, slope 1.0",
            Line {
                dir: (1.0, 0.0),
                dz: -1.0,
                z0: -0.5,
            },
        ),
        (
            "descent along X, slope 0.25",
            Line {
                dir: (1.0, 0.0),
                dz: -0.25,
                z0: -0.5,
            },
        ),
        (
            "climb at 30 deg, slope 1.0",
            Line {
                dir: (c30, s30),
                dz: 1.0,
                z0: -10.5,
            },
        ),
    ];
    let mut failures = Vec::new();
    for (name, cutter, tip, r) in tools {
        for (what, line) in &lines {
            for seg in [LEN, 0.2] {
                let tp = line.path(seg);
                for route in ROUTES {
                    let mut stock = block();
                    simulate(&mut stock, &tp, cutter, route);
                    let (lo, hi, n) = excess(&stock, line, tip, r);
                    assert!(n > 100, "{name} {what}: the window holds {n} cells");
                    // A flat cuts its envelope with the rim of its disc, so
                    // the stamp that sets a cell covers it only in part, and
                    // the cell holds an area mean: up to one cell of the
                    // slope from the centre value.
                    let tol = match tip {
                        Tip::Ball => TOL,
                        Tip::Flat => TOL + line.dz.abs() * CELL,
                    };
                    if hi > tol || lo < -tol {
                        failures.push(format!(
                            "{name}, {what}, {seg} mm moves, {route:?}: excess {lo:+.5} .. {hi:+.5} mm"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} rows leave the envelope by more than the tolerance:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ── The level pin ───────────────────────────────────────────────────────

/// Level moves only: raster rows at two depths, a level arc and vertical
/// plunges. No move here has a Z change and an XY change at once.
fn level_pass() -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(2.0, 2.0, SAFE_Z));
    tp.feed_to(P3::new(2.0, 2.0, -1.0), 300.0);
    for i in 0..6 {
        let y = 2.0 + 1.7 * i as f64;
        let (x0, x1) = if i % 2 == 0 { (2.0, 14.0) } else { (14.0, 2.0) };
        tp.feed_to(P3::new(x0, y, -1.0), 900.0);
        tp.feed_to(P3::new(x1, y, -1.0), 1200.0);
    }
    tp.feed_to(P3::new(2.0, 12.0, -1.0), 900.0);
    tp.feed_to(P3::new(2.0, 12.0, -2.5), 300.0);
    tp.feed_to(P3::new(13.0, 4.5, -2.5), 900.0);
    tp.arc_cw_to(P3::new(8.0, 9.5, -2.5), 5.0, 0.0, 900.0);
    tp.feed_to(P3::new(8.0, 9.5, -4.0), 300.0);
    tp.final_retract(SAFE_Z);
    tp
}

/// FNV-1a over the bits of every Z ray segment and the conservative tops.
fn stock_bits(stock: &TriDexelStock) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |w: u32| {
        for b in w.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let g = &stock.z_grid;
    for ray in g.rays() {
        eat(ray.len() as u32);
        for seg in ray.iter() {
            eat(seg.enter.to_bits());
            eat(seg.exit.to_bits());
        }
    }
    for c in &g.conservative_top {
        eat(c.to_bits());
    }
    h
}

/// The bits of the level pass on every route.
///
/// - Taken at `92553bd5d` (before the G-SWEPTSLOPE fix). That fix changes
///   only moves with a Z change and an XY change at once, and these bits
///   held through it.
/// - Re-pinned 2026-12-08 for G-SIMSCAN F4 (operator ruling: a pin that
///   moves because the old stamp was wrong is re-blessed with the fix). The
///   rim cells of the pass are no longer blended again by each stamp. The
///   taper does not move. Before F4 the four routes wrote different bits for
///   the ball and the flat, because they slice the pass into a different
///   number of stamps; now each tool writes one value on every route.
const LEVEL_PINS: [(&str, &str, u64); 12] = [
    ("ball D3", "Playback", 0x62f1_702c_d5a6_229d),
    ("ball D3", "MetricAuto", 0x62f1_702c_d5a6_229d),
    ("ball D3", "MetricPerStamp", 0x62f1_702c_d5a6_229d),
    ("ball D3", "MetricWholePath", 0x62f1_702c_d5a6_229d),
    ("taper R1", "Playback", 0x7eaf_dc62_aa4e_4be2),
    ("taper R1", "MetricAuto", 0x7eaf_dc62_aa4e_4be2),
    ("taper R1", "MetricPerStamp", 0x7eaf_dc62_aa4e_4be2),
    ("taper R1", "MetricWholePath", 0x7eaf_dc62_aa4e_4be2),
    ("flat D6", "Playback", 0x062a_d029_17fb_bd42),
    ("flat D6", "MetricAuto", 0x062a_d029_17fb_bd42),
    ("flat D6", "MetricPerStamp", 0x062a_d029_17fb_bd42),
    ("flat D6", "MetricWholePath", 0x062a_d029_17fb_bd42),
];

#[test]
#[expect(
    clippy::print_stderr,
    reason = "the pin table is printed when it moves"
)]
fn a_level_pass_keeps_its_pinned_bits_on_every_route() {
    let ball = BallEndmill::new(3.0, 20.0);
    let taper = tapered_ball();
    let flat = FlatEndmill::new(6.0, 25.0);
    let tools: [(&str, &dyn MillingCutter); 3] =
        [("ball D3", &ball), ("taper R1", &taper), ("flat D6", &flat)];
    let tp = level_pass();
    let mut got = Vec::new();
    for (name, cutter) in tools {
        for route in ROUTES {
            let mut stock = block();
            simulate(&mut stock, &tp, cutter, route);
            got.push((name, format!("{route:?}"), stock_bits(&stock)));
        }
    }
    let table: Vec<String> = got
        .iter()
        .map(|(t, r, h)| format!("    (\"{t}\", \"{r}\", 0x{h:016x}),"))
        .collect();
    let pinned: Vec<(&str, String, u64)> = LEVEL_PINS
        .iter()
        .map(|(t, r, h)| (*t, (*r).to_owned(), *h))
        .collect();
    if pinned != got {
        eprintln!("level pins now:\n{}", table.join("\n"));
    }
    assert_eq!(pinned, got, "a level pass moved its bits");
    // Non-vacuity: the pass cuts, and the tools give different stocks.
    let mut distinct: Vec<u64> = got.iter().map(|g| g.2).collect();
    distinct.sort_unstable();
    distinct.dedup();
    assert!(distinct.len() >= 3, "the tools must give different stocks");
}

// ── Against fine point stamps: other shapes, the path end, a near-vertical move ──

/// The reference: point stamps every `REF_STEP` mm along every feed move
/// (G-SIMSCAN "centre truth"). A round tip leaves at most
/// `REF_STEP^2 / (8 r)` between two stamps: 1.3e-5 mm at `r = 1`.
const REF_STEP: f64 = 0.01;
/// The tolerance against the reference for a round tip, mm: the reference
/// step and the f32 ray. A cone row has its own tolerance (see
/// `every_route_meets_fine_point_stamps_at_the_interior_cells`).
const REF_TOL: f64 = 0.003;

/// The feed moves of `tp` as (from, to) pairs.
fn feed_moves(tp: &Toolpath) -> Vec<(P3, P3)> {
    let mut out = Vec::new();
    let mut prev: Option<P3> = None;
    for mv in &tp.moves {
        let feed = match mv.move_type {
            MoveType::Rapid => false,
            MoveType::Linear { .. } | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => true,
        };
        if let (true, Some(from)) = (feed, prev) {
            out.push((from, mv.target));
        }
        prev = Some(mv.target);
    }
    out
}

fn reference(tp: &Toolpath, cutter: &dyn MillingCutter) -> TriDexelStock {
    let table = rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES);
    let mut stock = block();
    for (from, to) in feed_moves(tp) {
        let n = ((to - from).norm() / REF_STEP).ceil().max(1.0) as usize;
        for k in 0..=n {
            let p = from + (to - from) * (k as f64 / n as f64);
            stock.stamp_tool_at(
                &table,
                cutter.radius(),
                p.x,
                p.y,
                p.z,
                StockCutDirection::FromTop,
            );
        }
    }
    stock
}

/// The XY distance from `(x, y)` to the nearest feed move.
fn distance_to_path(moves: &[(P3, P3)], x: f64, y: f64) -> f64 {
    let mut best = f64::INFINITY;
    for (a, b) in moves {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len_sq = dx * dx + dy * dy;
        let t = if len_sq > 0.0 {
            (((x - a.x) * dx + (y - a.y) * dy) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (qx, qy) = (a.x + t * dx - x, a.y + t * dy - y);
        best = best.min(qx.hypot(qy));
    }
    best
}

/// (lowest, highest) of route top minus reference top over the cells within
/// `r / 2` of the path in XY, and where the highest is.
///
/// Why `r / 2` and not the whole footprint: farther out, the lowest cutter
/// surface over a cell can come from a tool position whose disc reaches the
/// cell centre only at its rim (a cone steeper than the slope beyond
/// `p = R sqrt(1 - k^2 / m^2)`: 2.45 mm for the V-bit here). That stamp
/// covers the cell in part, and the point reference compounds its rim
/// blends (G-SIMSCAN F6), so the reference itself is wrong there.
fn error_to_reference(
    stock: &TriDexelStock,
    reference: &TriDexelStock,
    moves: &[(P3, P3)],
    r: f64,
) -> (f64, f64, usize, (f64, f64)) {
    let (g, h) = (&stock.z_grid, &reference.z_grid);
    let reach = r / 2.0;
    let (mut lo, mut hi, mut n) = (f64::INFINITY, f64::NEG_INFINITY, 0);
    let mut at = (f64::NAN, f64::NAN);
    for row in 0..g.rows {
        for col in 0..g.cols {
            let (x, y) = g.cell_to_world(row, col);
            if distance_to_path(moves, x, y) > reach {
                continue;
            }
            let a = f64::from(g.top_z_at(row, col).expect("the block is deep"));
            let b = f64::from(h.top_z_at(row, col).expect("the block is deep"));
            lo = lo.min(a - b);
            if a - b > hi {
                hi = a - b;
                at = (x, y);
            }
            n += 1;
        }
    }
    (lo, hi, n, at)
}

/// A bull nose and a V-bit on a slope, the end of a descent in short moves
/// (G-SIMSCAN F3), and a near-vertical move (F1: XY 0.02 mm, 2 mm down)
/// cut every interior cell to the fine point-stamp reference on every
/// route.
///
/// VBIT_TABLE: the table reads the exact cone. Near `p = 0` the exact
/// surface along the move, `-k u + c |u|`, has a kink with the slopes
/// `c - k` and `-(c + k)`. A point grid of step `s` that misses the kink
/// reads up to `s (c^2 - k^2) / (2 c)` above it, so the route lies under the
/// reference by up to that value (an error of the reference). The V-bit row
/// gets that value plus `TOL` (the f32 ray and the route): 3.33e-3 + 1e-3 =
/// 4.33e-3 mm. The old table rounded the kink off, so `REF_TOL` held then.
#[test]
fn every_route_meets_fine_point_stamps_at_the_interior_cells() {
    let ball = BallEndmill::new(3.0, 20.0);
    let bull = BullNoseEndmill::new(6.0, 1.0, 25.0).expect("a valid bull nose");
    let vbit = VBitEndmill::new(6.0, 90.0, 0.0, 25.0).expect("a valid V-bit");
    let slope = Line {
        dir: (1.0, 0.0),
        dz: -1.0 / 3.0_f64.sqrt(),
        z0: -0.5,
    };
    let mut near_vertical = Toolpath::new();
    near_vertical.rapid_to(P3::new(8.0, 8.0, SAFE_Z));
    near_vertical.feed_to(P3::new(8.0, 8.0, -0.5), 300.0);
    near_vertical.feed_to(P3::new(8.02, 8.0, -2.5), 300.0);
    near_vertical.rapid_to(P3::new(8.02, 8.0, SAFE_Z));
    // The kink alias of the point reference for the V-bit row: `c` of the
    // V90 cone and `k` of the slope.
    let c = 1.0 / 45.0_f64.to_radians().tan();
    let k = slope.dz.abs();
    let vbit_tol = REF_STEP * (c * c - k * k) / (2.0 * c) + TOL;
    let cases: [(&str, &dyn MillingCutter, f64, Toolpath, f64); 4] = [
        (
            "bull D6 r1, one move at slope 0.577",
            &bull,
            3.0,
            slope.path(LEN),
            REF_TOL,
        ),
        (
            "V-bit 90, one move at slope 0.577",
            &vbit,
            3.0,
            slope.path(LEN),
            vbit_tol,
        ),
        (
            "ball D3, 0.2 mm moves to the path end",
            &ball,
            1.5,
            slope.path(0.2),
            REF_TOL,
        ),
        (
            "ball D3, near-vertical 0.02 x 2 mm",
            &ball,
            1.5,
            near_vertical,
            REF_TOL,
        ),
    ];
    let mut failures = Vec::new();
    for (what, cutter, r, tp, tol) in &cases {
        let truth = reference(tp, *cutter);
        let moves = feed_moves(tp);
        for route in ROUTES {
            let mut stock = block();
            simulate(&mut stock, tp, *cutter, route);
            let (lo, hi, n, at) = error_to_reference(&stock, &truth, &moves, *r);
            assert!(n > 100, "{what}: {n} interior cells");
            if hi > *tol || lo < -*tol {
                failures.push(format!(
                    "{what}, {route:?}: {lo:+.5} .. {hi:+.5} mm over {tol:.5} mm \
                     (max at {:.2}, {:.2})",
                    at.0, at.1
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} rows leave the point-stamp reference by more than their tolerance:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
