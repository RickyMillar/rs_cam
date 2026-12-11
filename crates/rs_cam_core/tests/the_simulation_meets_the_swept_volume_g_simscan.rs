//! G-SIMSCAN (2026-12-08): instruments. An accuracy scan of the stamping
//! kernels before the G-SWEPTSLOPE fix.
//!
//! Each instrument builds a small cut, runs it through the simulation
//! routes, and compares the stock with a reference that does not use the
//! stamping kernels:
//!
//! - **The centre truth.** The true swept envelope at each cell centre:
//!   the lowest cutter surface over the centre, `min over p of z(p) +
//!   h(|c - p|)`, over points `p` every `SPACING` mm along the TRUE path
//!   (a true arc for G2/G3, a true helix for a helical arc). `h` is the
//!   cut table of the product (`tool::body::cut_table`, 4096 samples; its
//!   own error is under 0.1 um, `tapered_tip_lut_error_bounded`). Between
//!   two points a round tip leaves at most `SPACING^2 / (8 r)`: 5e-5 mm at
//!   `r = 1`. A flat leaves `r - sqrt(r^2 - (SPACING/2)^2)` at its rim:
//!   1.7e-5 mm at `r = 3`.
//! - **The cell classes.** A cell is INTERIOR when its whole square lies
//!   inside the XY footprint of the path: the XY distance from the centre
//!   to the path is at most `r - cs/sqrt 2`. There the stock top must equal
//!   `min(top0, truth)`. A cell is OUTSIDE when the distance is over `r +
//!   cs/sqrt 2`; there the stock must keep `top0`. The other cells are the
//!   RIM: a stamp covers them in part and blends them (`ray_blend_above`),
//!   so their top is an area mean, not a centre value.
//! - **The area truth** (rim and volume): the same envelope on a sub-grid
//!   of 4 x 4 points per cell (the sub-sample positions of the coverage
//!   kernel), averaged per cell. The volume truth is its sum.
//! - **A level cut** has an exact cross-section: `A(d) = integral over y of
//!   max(0, d - h(|y|))`, which the instruments integrate from the cut
//!   table (20 000 steps).
//!
//! Errors are `stock - truth`, mm. A positive value is stock that the
//! simulation leaves and the tool removes (phantom stock); a negative value
//! is a cut that the tool does not make.
//!
//! `cargo test -p rs_cam_core -q --test the_simulation_meets_the_swept_volume_g_simscan -- --ignored --nocapture`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;

use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::stock::simulation_cut::SimulationCutSample;
use rs_cam_core::surface::dropcutter::batch_drop_cutter;
use rs_cam_core::tool::{
    BallEndmill, BullNoseEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill, VBitEndmill,
};
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath, raster_toolpath_from_grid};

const SAFE_Z: f64 = 30.0;
/// The point spacing of the truth along the path, mm.
const SPACING: f64 = 0.02;
/// Sub-samples per cell axis of the area truth: the 4 x 4 fan of the
/// coverage kernel (`stamping.rs`, `point_cell_coverage`).
const SUB: usize = 4;

fn lut(cutter: &dyn MillingCutter) -> RadialProfileLUT {
    rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES)
}

// ── Tools ───────────────────────────────────────────────────────────────

fn flat6() -> FlatEndmill {
    FlatEndmill::new(6.0, 25.0)
}
fn ball6() -> BallEndmill {
    BallEndmill::new(6.0, 25.0)
}
fn ball3() -> BallEndmill {
    BallEndmill::new(3.0, 25.0)
}
fn bull6() -> BullNoseEndmill {
    BullNoseEndmill::new(6.0, 1.0, 25.0).expect("a valid bull nose")
}
fn vbit90() -> VBitEndmill {
    VBitEndmill::new(6.0, 90.0, 0.0, 25.0).expect("a valid V-bit")
}
/// The R1 tapered ball of the wanaka job.
fn taper_r1() -> TaperedBallEndmill {
    TaperedBallEndmill::new(2.0, 5.7106, 6.0, 20.0).expect("a valid tapered ball")
}

// ── Routes ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Playback,
    MetricAuto,
    MetricPerStamp,
    MetricWholePath,
}

const PRODUCT: [Route; 2] = [Route::Playback, Route::MetricAuto];
const ALL: [Route; 4] = [
    Route::Playback,
    Route::MetricAuto,
    Route::MetricPerStamp,
    Route::MetricWholePath,
];

/// Run one route. The metric routes return their samples.
fn simulate(
    stock: &mut TriDexelStock,
    tp: &Toolpath,
    cutter: &dyn MillingCutter,
    dir: StockCutDirection,
    route: Route,
) -> Vec<SimulationCutSample> {
    let dispatch = match route {
        Route::Playback => {
            stock.simulate_toolpath(tp, cutter, dir);
            return Vec::new();
        }
        Route::MetricAuto => StampDispatch::Auto,
        Route::MetricPerStamp => StampDispatch::PerStamp,
        Route::MetricWholePath => StampDispatch::WholeToolpath,
    };
    stock.stamp_dispatch = dispatch;
    // The product sample step (`budget::estimate::trace_sample_step_mm`).
    let step = rs_cam_core::budget::estimate::trace_sample_step_mm(stock.z_grid.cell_size);
    let never_cancel = || false;
    stock
        .simulate_toolpath_with_metrics_with_cancel(
            tp,
            cutter,
            dir,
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
        .expect("not cancelled")
}

// ── The truth ───────────────────────────────────────────────────────────

/// Points every `SPACING` mm along the cutting moves of `tp`, on the TRUE
/// path. A vertical move gives its lower end only (FromTop) or its upper
/// end (FromBottom): that tool position covers every other one of the
/// move.
fn path_points(tp: &Toolpath, from_top: bool) -> Vec<P3> {
    let mut out = Vec::new();
    let mut prev: Option<P3> = None;
    for mv in &tp.moves {
        let to = mv.target;
        let Some(from) = prev else {
            prev = Some(to);
            continue;
        };
        prev = Some(to);
        match mv.move_type {
            MoveType::Rapid => {}
            MoveType::Linear { .. } => {
                let xy = (to.x - from.x).hypot(to.y - from.y);
                if xy < 1e-12 {
                    let low = if (to.z < from.z) == from_top {
                        to
                    } else {
                        from
                    };
                    out.push(low);
                    continue;
                }
                let n = ((to - from).norm() / SPACING).ceil().max(1.0) as usize;
                for k in 0..=n {
                    out.push(from + (to - from) * (k as f64 / n as f64));
                }
            }
            MoveType::ArcCW { i, j, .. } | MoveType::ArcCCW { i, j, .. } => {
                let cw = matches!(mv.move_type, MoveType::ArcCW { .. });
                let (cx, cy) = (from.x + i, from.y + j);
                let r = i.hypot(j);
                let a0 = (from.y - cy).atan2(from.x - cx);
                let a1 = (to.y - cy).atan2(to.x - cx);
                let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
                if sweep <= 1e-12 {
                    sweep += std::f64::consts::TAU;
                }
                let len = (r * sweep).hypot(to.z - from.z);
                let n = (len / SPACING).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let a = if cw { a0 - t * sweep } else { a0 + t * sweep };
                    out.push(P3::new(
                        cx + r * a.cos(),
                        cy + r * a.sin(),
                        from.z + t * (to.z - from.z),
                    ));
                }
            }
        }
    }
    out
}

/// The truth on the Z grid of `stock`, at `sub x sub` points per cell
/// (sub = 1: the cell centres). FromTop: the lowest cutter surface; the
/// value is `+inf` where no cutter surface reaches. FromBottom: the highest
/// (mirror), `-inf` where none reaches. `dmin` is the XY distance from each
/// point to the nearest path point.
struct Truth {
    sub: usize,
    cols: usize,
    surface: Vec<f64>,
    dmin: Vec<f64>,
}

fn truth(
    stock: &TriDexelStock,
    points: &[P3],
    cutter: &dyn MillingCutter,
    sub: usize,
    from_top: bool,
) -> Truth {
    let table = lut(cutter);
    let r = cutter.radius();
    let g = &stock.z_grid;
    let f = g.cell_size / sub as f64;
    let (rows, cols) = (g.rows * sub, g.cols * sub);
    // Sub-point (row, col) lies at origin + (k + 0.5) f - cs / 2; for sub = 1
    // that is the cell centre `origin + k cs` (`DexelGrid::cell_to_world`).
    let off = -g.cell_size / 2.0 + f / 2.0;
    let (ou, ov) = (g.origin_u + off, g.origin_v + off);
    let init = if from_top {
        f64::INFINITY
    } else {
        f64::NEG_INFINITY
    };
    let mut surface = vec![init; rows * cols];
    let mut dmin = vec![f64::INFINITY; rows * cols];
    let r_sq = r * r;
    for p in points {
        let c_lo = (((p.x - r - ou) / f).floor().max(0.0)) as usize;
        let c_hi = ((((p.x + r - ou) / f).ceil()) as usize).min(cols.saturating_sub(1));
        let r_lo = (((p.y - r - ov) / f).floor().max(0.0)) as usize;
        let r_hi = ((((p.y + r - ov) / f).ceil()) as usize).min(rows.saturating_sub(1));
        if p.x + r < ou || p.y + r < ov {
            continue;
        }
        for row in r_lo..=r_hi {
            let y = ov + row as f64 * f;
            for col in c_lo..=c_hi {
                let x = ou + col as f64 * f;
                let d_sq = (x - p.x).powi(2) + (y - p.y).powi(2);
                let idx = row * cols + col;
                let d = d_sq.sqrt();
                if d < dmin[idx] {
                    dmin[idx] = d;
                }
                if d_sq > r_sq {
                    continue;
                }
                let Some(h) = table.height_at_dist_sq(d_sq) else {
                    continue;
                };
                if from_top {
                    surface[idx] = surface[idx].min(p.z + h);
                } else {
                    surface[idx] = surface[idx].max(p.z - h);
                }
            }
        }
    }
    Truth {
        sub,
        cols,
        surface,
        dmin,
    }
}

/// The material top (FromTop) or bottom (FromBottom) of a cell.
fn stock_face(stock: &TriDexelStock, row: usize, col: usize, from_top: bool) -> f64 {
    let g = &stock.z_grid;
    let ray = g.ray(row, col);
    if from_top {
        ray.last()
            .map_or(stock.stock_bbox.min.z, |s| f64::from(s.exit))
    } else {
        ray.first()
            .map_or(stock.stock_bbox.max.z, |s| f64::from(s.enter))
    }
}

struct Stats {
    n: usize,
    min: f64,
    p50: f64,
    p99: f64,
    max: f64,
    /// The (x, y) of the minimum and of the maximum.
    at_min: (f64, f64),
    at_max: (f64, f64),
}

/// Statistics of `(value, x, y)` triples.
fn stats(mut v: Vec<(f64, f64, f64)>) -> Stats {
    if v.is_empty() {
        return Stats {
            n: 0,
            min: 0.0,
            p50: 0.0,
            p99: 0.0,
            max: 0.0,
            at_min: (0.0, 0.0),
            at_max: (0.0, 0.0),
        };
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = v.len();
    let q = |f: f64| v[((n - 1) as f64 * f).round() as usize].0;
    Stats {
        n,
        min: v[0].0,
        p50: q(0.5),
        p99: q(0.99),
        max: v[n - 1].0,
        at_min: (v[0].1, v[0].2),
        at_max: (v[n - 1].1, v[n - 1].2),
    }
}

impl std::fmt::Display for Stats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "n {:6} min {:+.4} p50 {:+.4} p99 {:+.4} max {:+.4}  (min at {:.2},{:.2}; max at {:.2},{:.2})",
            self.n,
            self.min,
            self.p50,
            self.p99,
            self.max,
            self.at_min.0,
            self.at_min.1,
            self.at_max.0,
            self.at_max.1
        )
    }
}

/// The comparison of one stock with the truth.
struct Compare {
    interior: Stats,
    rim: Stats,
    outside: Stats,
    /// Stock volume removed minus area-truth volume removed, mm^3 (only
    /// with an area truth).
    d_volume: Option<(f64, f64)>,
}

fn compare(
    stock: &TriDexelStock,
    face0: f64,
    centre: &Truth,
    area: Option<&Truth>,
    r: f64,
    from_top: bool,
) -> Compare {
    let g = &stock.z_grid;
    let half_diag = g.cell_size * std::f64::consts::SQRT_2 / 2.0;
    let cut = |t: f64| if from_top { face0.min(t) } else { face0.max(t) };
    let sign = if from_top { 1.0 } else { -1.0 };
    let (mut interior, mut rim, mut outside) = (Vec::new(), Vec::new(), Vec::new());
    let mut v_stock = 0.0;
    let mut v_true = 0.0;
    let cs2 = g.cell_size * g.cell_size;
    for row in 0..g.rows {
        for col in 0..g.cols {
            let idx = row * centre.cols + col;
            let (cx, cy) = g.cell_to_world(row, col);
            let face = stock_face(stock, row, col, from_top);
            let d = centre.dmin[idx];
            // Positive = stock left over the truth, for both directions.
            let err_centre = sign * (face - cut(centre.surface[idx]));
            if d <= r - half_diag {
                interior.push((err_centre, cx, cy));
            } else if d > r + half_diag {
                outside.push((sign * (face - face0), cx, cy));
            }
            if let Some(a) = area {
                let mut mean = 0.0;
                for sr in 0..a.sub {
                    for sc in 0..a.sub {
                        let k = (row * a.sub + sr) * a.cols + col * a.sub + sc;
                        mean += cut(a.surface[k]);
                    }
                }
                mean /= (a.sub * a.sub) as f64;
                if d > r - half_diag && d <= r + half_diag {
                    rim.push((sign * (face - mean), cx, cy));
                }
                v_stock += sign * (face0 - face) * cs2;
                v_true += sign * (face0 - mean) * cs2;
            }
        }
    }
    Compare {
        interior: stats(interior),
        rim: stats(rim),
        outside: stats(outside),
        d_volume: area.map(|_| (v_stock - v_true, v_true)),
    }
}

/// One table row: run `route` on a fresh copy of `block`, compare with the
/// truth, print.
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn row(
    label: &str,
    block: &TriDexelStock,
    tp: &Toolpath,
    cutter: &dyn MillingCutter,
    dir: StockCutDirection,
    routes: &[Route],
    with_area: bool,
) -> Vec<(Route, Compare)> {
    let from_top = matches!(dir, StockCutDirection::FromTop);
    let face0 = if from_top {
        block.stock_bbox.max.z
    } else {
        block.stock_bbox.min.z
    };
    let pts = path_points(tp, from_top);
    let centre = truth(block, &pts, cutter, 1, from_top);
    let area = with_area.then(|| truth(block, &pts, cutter, SUB, from_top));
    let mut out = Vec::new();
    for &route in routes {
        let mut stock = block.clone();
        let _ = simulate(&mut stock, tp, cutter, dir, route);
        let c = compare(
            &stock,
            face0,
            &centre,
            area.as_ref(),
            cutter.radius(),
            from_top,
        );
        eprintln!("{label} | {route:?}");
        eprintln!("    interior {}", c.interior);
        if with_area {
            eprintln!("    rim      {}", c.rim);
        }
        eprintln!("    outside  {}", c.outside);
        if let Some((dv, v)) = c.d_volume {
            eprintln!(
                "    volume   stock-truth {dv:+.4} mm3 of {v:.3} mm3 ({:+.3} %)",
                100.0 * dv / v
            );
        }
        out.push((route, c));
    }
    out
}

fn block(x: (f64, f64), y: (f64, f64), z: (f64, f64), cell: f64) -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(x.0, y.0, z.0),
        max: P3::new(x.1, y.1, z.1),
    };
    TriDexelStock::from_bounds(&bbox, cell)
}

/// A straight cut: rapid over the start, plunge, then the line as moves of
/// at most `seg` mm in XY.
fn line(from: P3, to: P3, seg: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(from.x, from.y, SAFE_Z));
    tp.feed_to(from, 300.0);
    let xy = (to.x - from.x).hypot(to.y - from.y);
    let n = (xy / seg).ceil().max(1.0) as usize;
    for k in 1..=n {
        tp.feed_to(from + (to - from) * (k as f64 / n as f64), 1000.0);
    }
    tp.rapid_to(P3::new(to.x, to.y, SAFE_Z));
    tp
}

// ── Case 1: ascent, descent, diagonal ───────────────────────────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 1, ascent against descent and a diagonal move"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case1_ascent_descent_diagonal() {
    // Ball D3 at slope tan 30 deg; the bound of one long move is
    // 1.5 (sec 30 - 1) = 0.2321 mm.
    let ball = ball3();
    let s = 1.0 / 3.0_f64.sqrt();
    let cell = 0.05;
    let b = block((0.0, 16.0), (0.0, 16.0), (-12.0, 0.0), cell);
    eprintln!("CASE 1 (ball D3, slope 0.577, cell {cell})");
    for seg in [10.0, 0.2] {
        let descent = line(
            P3::new(3.0, 4.0, -0.5),
            P3::new(13.0, 4.0, -0.5 - 10.0 * s),
            seg,
        );
        let ascent = line(
            P3::new(3.0, 4.0, -0.5 - 10.0 * s),
            P3::new(13.0, 4.0, -0.5),
            seg,
        );
        // A diagonal in XY: 10 mm at 45 deg, the same slope along the path.
        let d = 10.0 / 2.0_f64.sqrt();
        let diagonal = line(
            P3::new(3.0, 6.0, -0.5),
            P3::new(3.0 + d, 6.0 + d, -0.5 - 10.0 * s),
            seg,
        );
        row(
            &format!("descent seg {seg}"),
            &b,
            &descent,
            &ball,
            StockCutDirection::FromTop,
            &ALL,
            false,
        );
        row(
            &format!("ascent seg {seg}"),
            &b,
            &ascent,
            &ball,
            StockCutDirection::FromTop,
            &ALL,
            false,
        );
        row(
            &format!("diagonal seg {seg}"),
            &b,
            &diagonal,
            &ball,
            StockCutDirection::FromTop,
            &ALL,
            false,
        );
        // The descent with a 1 mm level tail after its end: does the error
        // at the end of the descent (X 12.25..13) go away when the descent
        // is not the last move before the retract?
        let mut tail = descent.clone();
        let retract = tail.moves.pop().expect("the retract");
        let end = tail.moves.last().expect("the descent end").target;
        tail.feed_to(P3::new(end.x + 1.0, end.y, end.z), 1000.0);
        tail.moves.push(retract);
        row(
            &format!("descent + level tail seg {seg}"),
            &b,
            &tail,
            &ball,
            StockCutDirection::FromTop,
            &ALL,
            false,
        );
    }
}

// ── Case 2: arcs and helices ────────────────────────────────────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 2, level arcs and helical arcs against the true torus and helix"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case2_arcs_and_helices() {
    let cell = 0.1;
    let b = block((0.0, 24.0), (0.0, 24.0), (-12.0, 0.0), cell);
    let (flat, ball) = (flat6(), ball6());
    let tools: [(&str, &dyn MillingCutter); 2] = [("flat D6", &flat), ("ball D6", &ball)];
    eprintln!("CASE 2 (cell {cell})");
    for (name, tool) in tools {
        // A level half circle, radius 6 round (12, 12), depth 1, G2.
        let mut level = Toolpath::new();
        level.rapid_to(P3::new(18.0, 12.0, SAFE_Z));
        level.feed_to(P3::new(18.0, 12.0, -1.0), 300.0);
        level.arc_cw_to(P3::new(6.0, 12.0, -1.0), -6.0, 0.0, 1000.0);
        level.rapid_to(P3::new(6.0, 12.0, SAFE_Z));
        row(
            &format!("{name} level G2 R6 180 deg"),
            &b,
            &level,
            tool,
            StockCutDirection::FromTop,
            &ALL,
            true,
        );

        // A helix entry: radius 2 round (12, 12), two full turns of G3,
        // 1 mm per turn, from Z 0 to Z -2.
        let mut helix = Toolpath::new();
        helix.rapid_to(P3::new(14.0, 12.0, SAFE_Z));
        helix.feed_to(P3::new(14.0, 12.0, 0.0), 300.0);
        helix.arc_ccw_to(P3::new(10.0, 12.0, -0.5), -2.0, 0.0, 1000.0);
        helix.arc_ccw_to(P3::new(14.0, 12.0, -1.0), 2.0, 0.0, 1000.0);
        helix.arc_ccw_to(P3::new(10.0, 12.0, -1.5), -2.0, 0.0, 1000.0);
        helix.arc_ccw_to(P3::new(14.0, 12.0, -2.0), 2.0, 0.0, 1000.0);
        helix.rapid_to(P3::new(14.0, 12.0, SAFE_Z));
        row(
            &format!("{name} helix R2 pitch 1 x2"),
            &b,
            &helix,
            tool,
            StockCutDirection::FromTop,
            &ALL,
            true,
        );
    }
}

// ── Case 3: tool shapes ─────────────────────────────────────────────────

/// The exact cross-section area of a level cut at depth `d`:
/// `integral over y of max(0, d - h(|y|))`, from the cut table.
fn cross_section(cutter: &dyn MillingCutter, d: f64) -> f64 {
    let table = lut(cutter);
    let r = cutter.radius();
    let n = 20_000;
    let dy = 2.0 * r / n as f64;
    let mut a = 0.0;
    for k in 0..n {
        let y = -r + (k as f64 + 0.5) * dy;
        if let Some(h) = table.height_at_dist_sq(y * y) {
            a += (d - h).max(0.0) * dy;
        }
    }
    a
}

/// The mean removed cross-section of a level cut along X at `y0`, over the
/// columns with X in `xw`.
fn removed_section(stock: &TriDexelStock, top0: f64, xw: (f64, f64)) -> f64 {
    let g = &stock.z_grid;
    let mut sum = 0.0;
    let mut cols = 0;
    for col in 0..g.cols {
        let (x, _) = g.cell_to_world(0, col);
        if x < xw.0 || x > xw.1 {
            continue;
        }
        cols += 1;
        for row in 0..g.rows {
            sum += (top0 - stock_face(stock, row, col, true)) * g.cell_size;
        }
    }
    sum / f64::from(cols)
}

#[test]
#[ignore = "instrument: G-SIMSCAN case 3, tool shapes on a level move and on a slope"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case3_tool_shapes() {
    let cell = 0.05;
    let b = block((0.0, 20.0), (0.0, 10.0), (-12.0, 0.0), cell);
    let (flat, ball, bull, vbit, taper) = (flat6(), ball6(), bull6(), vbit90(), taper_r1());
    let tools: [(&str, &dyn MillingCutter); 5] = [
        ("flat D6", &flat),
        ("ball D6", &ball),
        ("bull D6 r1", &bull),
        ("vbit 90 D6", &vbit),
        ("taper R1", &taper),
    ];
    eprintln!("CASE 3 (cell {cell}); level: depth 1, X 3..17 at Y 5; slope: tan 30 deg");
    let s = 1.0 / 3.0_f64.sqrt();
    for (name, tool) in tools {
        for seg in [14.0, 0.2] {
            let level = line(P3::new(3.0, 5.0, -1.0), P3::new(17.0, 5.0, -1.0), seg);
            let rows = row(
                &format!("{name} level seg {seg}"),
                &b,
                &level,
                tool,
                StockCutDirection::FromTop,
                &PRODUCT,
                // The area truth costs about 160 M LUT reads at this cell;
                // the flat (the rim question) gets it, the others use the
                // exact cross-section below.
                name.starts_with("flat"),
            );
            let a_true = cross_section(tool, 1.0);
            for &route in &PRODUCT {
                let mut stock = b.clone();
                let _ = simulate(&mut stock, &level, tool, StockCutDirection::FromTop, route);
                let a = removed_section(&stock, 0.0, (7.0, 13.0));
                eprintln!(
                    "    {route:?} section: stock {a:.5} true {a_true:.5} mm2, diff {:+.5} mm2 (wall shift {:+.4} mm per wall at depth 1)",
                    a - a_true,
                    (a - a_true) / 2.0
                );
            }
            drop(rows);
        }
        let slope = line(
            P3::new(3.0, 5.0, -0.5),
            P3::new(17.0, 5.0, -0.5 - 14.0 * s),
            14.0,
        );
        row(
            &format!("{name} slope one move"),
            &b,
            &slope,
            tool,
            StockCutDirection::FromTop,
            &[Route::MetricAuto, Route::MetricPerStamp],
            false,
        );
    }
}

// ── Case 4: plunges, short and zero-length moves ────────────────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 4, plunge, near-vertical, sub-cell and zero-length moves"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case4_degenerate_moves() {
    let cell = 0.05;
    let b = block((0.0, 8.0), (0.0, 8.0), (-12.0, 0.0), cell);
    let ball = ball3();
    eprintln!("CASE 4 (ball D3, cell {cell})");
    let c = P3::new(4.0, 4.0, -2.0);
    let mut plunge = Toolpath::new();
    plunge.rapid_to(P3::new(c.x, c.y, SAFE_Z));
    plunge.feed_to(c, 300.0);
    plunge.rapid_to(P3::new(c.x, c.y, SAFE_Z));

    // Near-vertical: 0.02 mm in X (under one cell) over a 2 mm descent.
    let mut near = Toolpath::new();
    near.rapid_to(P3::new(c.x, c.y, SAFE_Z));
    near.feed_to(P3::new(c.x, c.y, 0.0), 300.0);
    near.feed_to(P3::new(c.x + 0.02, c.y, -2.0), 300.0);
    near.rapid_to(P3::new(c.x + 0.02, c.y, SAFE_Z));

    // Sub-cell level move: the plunge, then 0.03 mm along X.
    let mut short = Toolpath::new();
    short.rapid_to(P3::new(c.x, c.y, SAFE_Z));
    short.feed_to(c, 300.0);
    short.feed_to(P3::new(c.x + 0.03, c.y, c.z), 1000.0);
    short.rapid_to(P3::new(c.x + 0.03, c.y, SAFE_Z));

    // Zero-length move after the plunge.
    let mut zero = Toolpath::new();
    zero.rapid_to(P3::new(c.x, c.y, SAFE_Z));
    zero.feed_to(c, 300.0);
    zero.feed_to(c, 1000.0);
    zero.rapid_to(P3::new(c.x, c.y, SAFE_Z));

    for (label, tp) in [
        ("plunge", &plunge),
        ("near-vertical 0.02 x 2", &near),
        ("sub-cell 0.03", &short),
        ("zero-length", &zero),
    ] {
        row(label, &b, tp, &ball, StockCutDirection::FromTop, &ALL, true);
    }
}

// ── Case 5: the cell size ───────────────────────────────────────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 5, the same cut at the product cell sizes"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case5_cell_size() {
    // The product cells: radius / 5 clamped to [0.02, 0.5]
    // (`session/rest_stock.rs`, `auto_tool_rule_for_radius`): 0.2 for R1,
    // 0.3 for D3 ... 0.5 for D6 and up; wanaka runs at 0.4
    // (`DELTA_sim_w5_s1_DECISION.md:483`).
    let (flat, ball) = (flat6(), ball6());
    let tools: [(&str, &dyn MillingCutter); 2] = [("flat D6", &flat), ("ball D6", &ball)];
    eprintln!("CASE 5: level slot depth 1, X 3..21 at Y 6.0 + 0.37 cell (off the grid)");
    for (name, tool) in tools {
        let a_true = cross_section(tool, 1.0);
        for cell in [0.05, 0.1, 0.2, 0.25, 0.4, 0.5] {
            let b = block((0.0, 24.0), (0.0, 12.0), (-6.0, 0.0), cell);
            // The line sits 0.37 cell off a cell row, so the walls do not
            // fall on a cell edge by chance.
            let y = 6.0 + 0.37 * cell;
            for seg in [18.0, 0.2] {
                let tp = line(P3::new(3.0, y, -1.0), P3::new(21.0, y, -1.0), seg);
                for &route in &PRODUCT {
                    let mut stock = b.clone();
                    let _ = simulate(&mut stock, &tp, tool, StockCutDirection::FromTop, route);
                    let a = removed_section(&stock, 0.0, (8.0, 16.0));
                    eprintln!(
                        "{name} cell {cell:.2} seg {seg:5.1} {route:?}: section {a:.4} true {a_true:.4} diff {:+.4} mm2 ({:+.2} %), wall shift {:+.4} mm",
                        a - a_true,
                        100.0 * (a - a_true) / a_true,
                        (a - a_true) / 2.0
                    );
                }
            }
        }
    }
    // The slope at the coarse cells: ball D6, tan 30 deg, one move.
    let ball = ball6();
    let s = 1.0 / 3.0_f64.sqrt();
    for cell in [0.1, 0.25, 0.5] {
        let b = block((0.0, 24.0), (0.0, 12.0), (-14.0, 0.0), cell);
        for seg in [18.0, 0.2] {
            let tp = line(
                P3::new(3.0, 6.0, -0.5),
                P3::new(21.0, 6.0, -0.5 - 18.0 * s),
                seg,
            );
            row(
                &format!("ball D6 slope 0.577 cell {cell} seg {seg}"),
                &b,
                &tp,
                &ball,
                StockCutDirection::FromTop,
                &[Route::MetricAuto, Route::MetricPerStamp],
                false,
            );
        }
    }
}

// ── Case 6: FromBottom ──────────────────────────────────────────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 6, FromBottom against FromTop"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case6_from_bottom() {
    let cell = 0.05;
    let ball = ball3();
    let s = 1.0 / 3.0_f64.sqrt();
    eprintln!("CASE 6 (ball D3, cell {cell}): the same cuts mirrored in Z");
    let top = block((0.0, 16.0), (0.0, 8.0), (-12.0, 0.0), cell);
    let bottom = block((0.0, 16.0), (0.0, 8.0), (0.0, 12.0), cell);
    for seg in [10.0, 0.2] {
        let down = line(P3::new(3.0, 4.0, -1.0), P3::new(13.0, 4.0, -1.0), seg);
        row(
            &format!("FromTop level seg {seg}"),
            &top,
            &down,
            &ball,
            StockCutDirection::FromTop,
            &ALL,
            true,
        );
        // Mirror: the tip at Z +1 cuts 1 mm into the bottom face Z 0. The
        // approach comes from below.
        let mut up = Toolpath::new();
        up.rapid_to(P3::new(3.0, 4.0, -SAFE_Z));
        up.feed_to(P3::new(3.0, 4.0, 1.0), 300.0);
        let n = (10.0 / seg).ceil() as usize;
        for k in 1..=n {
            up.feed_to(P3::new(3.0 + 10.0 * k as f64 / n as f64, 4.0, 1.0), 1000.0);
        }
        up.rapid_to(P3::new(13.0, 4.0, -SAFE_Z));
        row(
            &format!("FromBottom level seg {seg}"),
            &bottom,
            &up,
            &ball,
            StockCutDirection::FromBottom,
            &ALL,
            true,
        );

        let slope = line(
            P3::new(3.0, 4.0, -0.5),
            P3::new(13.0, 4.0, -0.5 - 10.0 * s),
            seg,
        );
        row(
            &format!("FromTop slope seg {seg}"),
            &top,
            &slope,
            &ball,
            StockCutDirection::FromTop,
            &PRODUCT,
            false,
        );
        let mut rise = Toolpath::new();
        rise.rapid_to(P3::new(3.0, 4.0, -SAFE_Z));
        rise.feed_to(P3::new(3.0, 4.0, 0.5), 300.0);
        for k in 1..=n {
            let x = 10.0 * k as f64 / n as f64;
            rise.feed_to(P3::new(3.0 + x, 4.0, 0.5 + x * s), 1000.0);
        }
        rise.rapid_to(P3::new(13.0, 4.0, -SAFE_Z));
        row(
            &format!("FromBottom slope seg {seg}"),
            &bottom,
            &rise,
            &ball,
            StockCutDirection::FromBottom,
            &PRODUCT,
            false,
        );
    }
}

// ── Case 7: seams ───────────────────────────────────────────────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 7, band and tile seams and a move that enters from outside the stock"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case7_seams() {
    // A band is 8 rows (`band.rs` BAND_ROWS); a mip tile is 16 cells
    // (`tile_mip.rs`). At cell 0.05 a row band is 0.4 mm and a tile 0.8 mm,
    // so a D3 footprint crosses about 8 bands and 4 tiles: every cut here
    // crosses seams. The rows show whether the error is larger at a seam.
    let cell = 0.05;
    let b = block((0.0, 16.0), (0.0, 8.0), (-12.0, 0.0), cell);
    let ball = ball3();
    eprintln!("CASE 7 (ball D3, cell {cell})");
    // A level line exactly on a band seam row (row 80 = Y 4.0 is a band
    // start: 80 = 10 x 8) and one 3.5 rows off it.
    for y in [4.0, 4.0 + 3.5 * cell] {
        let tp = line(P3::new(3.0, y, -1.0), P3::new(13.0, y, -1.0), 0.2);
        row(
            &format!("level on Y {y:.3}"),
            &b,
            &tp,
            &ball,
            StockCutDirection::FromTop,
            &ALL,
            true,
        );
    }
    // Enter from outside: start at X -5 (off the grid), cut to X 10.
    let tp = line(P3::new(-5.0, 4.0, -1.0), P3::new(10.0, 4.0, -1.0), 0.2);
    row(
        "enter from X -5",
        &b,
        &tp,
        &ball,
        StockCutDirection::FromTop,
        &ALL,
        true,
    );
    // The same, one move.
    let tp = line(P3::new(-5.0, 4.0, -1.0), P3::new(10.0, 4.0, -1.0), 15.0);
    row(
        "enter from X -5, one move",
        &b,
        &tp,
        &ball,
        StockCutDirection::FromTop,
        &ALL,
        true,
    );
}

// ── Case 8: conservation and the three swept approximations ─────────────

#[test]
#[ignore = "instrument: G-SIMSCAN case 8, sample volume against stock volume and the swept doc items"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case8_conservation() {
    let cell = 0.1;
    let b = block((0.0, 30.0), (0.0, 20.0), (-12.0, 0.0), cell);
    let (flat, ball) = (flat6(), ball6());
    let s = 1.0 / 3.0_f64.sqrt();
    eprintln!("CASE 8 (cell {cell})");
    // A zigzag of three level rows at 3 mm stepover (a slot then two side
    // bites of 3 mm, radial 0.5), depth 1, and one sloped row.
    let mut zig = Toolpath::new();
    zig.rapid_to(P3::new(4.0, 6.0, SAFE_Z));
    zig.feed_to(P3::new(4.0, 6.0, -1.0), 300.0);
    zig.feed_to(P3::new(26.0, 6.0, -1.0), 1000.0);
    zig.feed_to(P3::new(26.0, 9.0, -1.0), 1000.0);
    zig.feed_to(P3::new(4.0, 9.0, -1.0), 1000.0);
    zig.feed_to(P3::new(4.0, 12.0, -1.0), 1000.0);
    zig.feed_to(P3::new(26.0, 12.0, -1.0), 1000.0);
    zig.feed_to(P3::new(26.0, 15.0, -1.0), 1000.0);
    zig.feed_to(P3::new(4.0, 15.0, -1.0 - 22.0 * s), 1000.0);
    zig.rapid_to(P3::new(4.0, 15.0, SAFE_Z));
    let tools: [(&str, &dyn MillingCutter); 2] = [("flat D6", &flat), ("ball D6", &ball)];
    for (name, tool) in tools {
        for route in [Route::MetricAuto, Route::MetricPerStamp] {
            let mut stock = b.clone();
            let samples = simulate(&mut stock, &zig, tool, StockCutDirection::FromTop, route);
            let g = &stock.z_grid;
            let mut v_stock = 0.0;
            for row in 0..g.rows {
                for col in 0..g.cols {
                    v_stock += (0.0 - stock_face(&stock, row, col, true)) * cell * cell;
                }
            }
            let v_samples: f64 = samples.iter().map(|x| x.removed_volume_est_mm3).sum();
            eprintln!(
                "{name} {route:?}: samples {} sum removed_volume_est {v_samples:.3} mm3, stock lost {v_stock:.3} mm3, diff {:+.3} ({:+.3} %)",
                samples.len(),
                v_samples - v_stock,
                100.0 * (v_samples - v_stock) / v_stock
            );
            // Item 1: the radial reading on the two side-bite rows (true
            // radial fraction 3 / 6 = 0.5) and on the slot row (1.0). The
            // middle of each row, X 10..20.
            let pick = |y: f64| {
                let mut v: Vec<f64> = samples
                    .iter()
                    .filter(|x| x.is_cutting && (x.position[1] - y).abs() < 1e-6)
                    .filter(|x| (10.0..=20.0).contains(&x.position[0]))
                    .map(|x| x.engagement.radial_woc_fraction)
                    .collect();
                v.sort_by(f64::total_cmp);
                let n = v.len();
                if n == 0 { (0, f64::NAN) } else { (n, v[n / 2]) }
            };
            let (n6, r6) = pick(6.0);
            let (n9, r9) = pick(9.0);
            let (n12, r12) = pick(12.0);
            eprintln!(
                "    item 1 radial median: slot row {r6:.4} (n {n6}, true 1.0); side rows {r9:.4} (n {n9}) and {r12:.4} (n {n12}), true 0.5 for the flat"
            );
            // Item 2 (attribution lag): the first sample of the side-bite row
            // Y 9 (from X 26 toward X 4) that removes material.
            let first = samples
                .iter()
                .filter(|x| {
                    x.is_cutting
                        && (x.position[1] - 9.0).abs() < 1e-6
                        && x.removed_volume_est_mm3 > 0.0
                })
                .map(|x| x.position[0])
                .fold(f64::NEG_INFINITY, f64::max);
            eprintln!(
                "    item 2: the Y 9 row first removes at X {first:.3} (the tool starts at X 26)"
            );
        }
    }
}

// ── Case 9: playback against metric on a two-op relief ──────────────────

const WINDOW: (f64, f64) = (35.0, 55.0);

fn terrain_window() -> TriangleMesh {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/terrain.stl");
    assert!(path.exists(), "fixture {} is missing", path.display());
    let mesh = TriangleMesh::from_stl_scaled(&path, 1.0).expect("stl");
    let inside =
        |p: &P3| (WINDOW.0..=WINDOW.1).contains(&p.x) && (WINDOW.0..=WINDOW.1).contains(&p.y);
    let mut remap = vec![u32::MAX; mesh.vertices.len()];
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for tri in &mesh.triangles {
        if !tri.iter().all(|&v| inside(&mesh.vertices[v as usize])) {
            continue;
        }
        let mut out = [0_u32; 3];
        for (k, &v) in tri.iter().enumerate() {
            if remap[v as usize] == u32::MAX {
                remap[v as usize] = vertices.len() as u32;
                vertices.push(mesh.vertices[v as usize]);
            }
            out[k] = remap[v as usize];
        }
        triangles.push(out);
    }
    TriangleMesh::from_raw(vertices, triangles)
}

#[test]
#[ignore = "instrument: G-SIMSCAN case 9, playback stock against metric stock after two ops"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn case9_playback_against_metric() {
    let mesh = terrain_window();
    let index = SpatialIndex::build_auto(&mesh);
    let b = block(WINDOW, WINDOW, (0.0, 8.5), 0.1);
    let coarse_ball = BallEndmill::new(6.0, 30.0);
    let grid = batch_drop_cutter(&mesh, &index, &coarse_ball, 1.0, 0.0, 0.0);
    let mut coarse = raster_toolpath_from_grid(&grid, 1000.0, 300.0, SAFE_Z, None, None);
    for mv in &mut coarse.moves {
        if mv.target.z < SAFE_Z - 1.0 {
            mv.target.z += 0.4;
        }
    }
    let taper = taper_r1();
    let grid = batch_drop_cutter(&mesh, &index, &taper, 0.3, 0.0, 0.0);
    let (lo, hi) = (WINDOW.0 + 3.0, WINDOW.1 - 3.0);
    let mut finish = Toolpath::new();
    for r in 0..grid.rows {
        let pts: Vec<P3> = (0..grid.cols)
            .map(|c| grid.get(r, c))
            .filter(|c| c.contacted)
            .map(|c| P3::new(c.x, c.y, c.z))
            .filter(|p| (lo..=hi).contains(&p.x) && (lo..=hi).contains(&p.y))
            .collect();
        if pts.len() < 2 {
            continue;
        }
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        finish.rapid_to_with_intent(P3::new(first.x, first.y, SAFE_Z), MoveIntent::Linking);
        finish.feed_to_with_intent(first, 300.0, MoveIntent::EntryPlunge);
        for p in &pts[1..] {
            finish.feed_to_with_intent(*p, 1000.0, MoveIntent::FinishingCut);
        }
        // A sloped LINEAR retract through the stock, tagged Retract: the
        // metric route does not stamp it, the playback route does
        // (`DELTA_sim_w5b_landing.md` W5B-F5). The other rows retract
        // straight up.
        if r % 2 == 0 {
            finish.feed_to_with_intent(
                P3::new(last.x - 2.0, last.y, last.z + 2.0),
                1000.0,
                MoveIntent::Retract,
            );
        }
        finish.rapid_to_with_intent(P3::new(last.x, last.y, SAFE_Z), MoveIntent::Retract);
    }
    let mut play = b.clone();
    let _ = simulate(
        &mut play,
        &coarse,
        &coarse_ball,
        StockCutDirection::FromTop,
        Route::Playback,
    );
    let _ = simulate(
        &mut play,
        &finish,
        &taper,
        StockCutDirection::FromTop,
        Route::Playback,
    );
    let mut metric = b.clone();
    let _ = simulate(
        &mut metric,
        &coarse,
        &coarse_ball,
        StockCutDirection::FromTop,
        Route::MetricAuto,
    );
    let after_coarse = metric.clone();
    let _ = simulate(
        &mut metric,
        &finish,
        &taper,
        StockCutDirection::FromTop,
        Route::MetricAuto,
    );
    let mut play_coarse = b;
    let _ = simulate(
        &mut play_coarse,
        &coarse,
        &coarse_ball,
        StockCutDirection::FromTop,
        Route::Playback,
    );

    let diff = |a: &TriDexelStock, c: &TriDexelStock| {
        let g = &a.z_grid;
        let mut v = Vec::new();
        let mut differ = 0;
        let mut seg_differ = 0;
        for row in 0..g.rows {
            for col in 0..g.cols {
                let x = stock_face(a, row, col, true);
                let y = stock_face(c, row, col, true);
                if x.to_bits() != y.to_bits() {
                    differ += 1;
                }
                if g.ray(row, col) != c.z_grid.ray(row, col) {
                    seg_differ += 1;
                }
                let (cx, cy) = g.cell_to_world(row, col);
                v.push((x - y, cx, cy));
            }
        }
        (stats(v), differ, seg_differ, g.rows * g.cols)
    };
    let (s, n, rays, all) = diff(&play_coarse, &after_coarse);
    eprintln!(
        "CASE 9 after the coarse op: playback - metric: {s}; tops differ at {n} of {all}; rays differ at {rays}"
    );
    let (s, n, rays, all) = diff(&play, &metric);
    eprintln!(
        "CASE 9 after the finish op: playback - metric: {s}; tops differ at {n} of {all}; rays differ at {rays}"
    );
}
