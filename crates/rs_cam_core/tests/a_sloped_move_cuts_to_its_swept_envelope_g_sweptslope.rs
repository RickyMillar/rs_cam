//! G-SWEPTSLOPE (2026-12-08): instruments. Does the simulation cut a sloped
//! move down to the true swept envelope of the tool?
//!
//! The claim under test (G-MAXDEPTH B2a, `2c7cec918`): one swept stamp of a
//! straight sloped move cuts each cell at the tip depth of the point of the
//! move that is nearest to the cell in XY (`t_center`), plus the tool
//! profile at the perpendicular distance. The true envelope is lower: the
//! lowest cutter surface over the cell sits ahead of that point on a
//! descent. For a ball of radius `r` on a slope of angle `theta` the
//! difference under the centre line is `r (sec theta - 1)`.
//!
//! The analytic envelope of a ball on a straight sloped line: the swept
//! volume is a cylinder of radius `r` round the line of ball centres. At a
//! lateral offset `dy` from the line, the lower surface of that cylinder
//! lies `sqrt(r^2 - dy^2) sec theta` under the centre line, so
//! `z_env = z_tip(x) + r - sqrt(r^2 - dy^2) sec theta`. The tip lies `r`
//! under the centre. Proof of the sec: the vertical through a point cuts
//! the cylinder axis plane at angle `theta`, so a perpendicular distance
//! `R` is a vertical distance `R / cos theta`.
//!
//! The instruments print tables; they assert only the facts that make the
//! tables meaningful (the fine point-stamp reference meets the analytic
//! envelope). Run them by name:
//!
//! `cargo test -p rs_cam_core -q --test a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope -- --ignored --nocapture`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::path::PathBuf;

use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::surface::dropcutter::batch_drop_cutter;
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill};
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath, raster_toolpath_from_grid};

const SAFE_Z: f64 = 30.0;

fn lut(cutter: &dyn MillingCutter) -> RadialProfileLUT {
    // The same table the product simulation builds (`simulation.rs`).
    rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES)
}

/// The R1 tapered ball of the wanaka job (2.0 mm tip, 5.7106 deg, 6 mm
/// shaft), as in the G-MAXDEPTH sentry.
fn tapered_ball() -> TaperedBallEndmill {
    TaperedBallEndmill::new(2.0, 5.7106, 6.0, 20.0).expect("a valid tapered ball")
}

/// The routes of the simulation that build a stock.
#[derive(Clone, Copy, Debug)]
enum Route {
    /// `simulate_toolpath`: the non-metric playback route (the product's
    /// global stock, `compute/simulate.rs` `stamp_playback_stock`).
    Playback,
    /// The metric route with `StampDispatch::Auto` (resolves to `Swept`):
    /// the per-toolpath stock of the product.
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
    // The product sample step: `budget::estimate::trace_sample_step_mm` of
    // the simulation cell.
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

/// The reference: point stamps along every feed move at `spacing`. A
/// vertical move stamps its lower end only (the lowest tool position of a
/// plunge covers every higher one). Between two stamps a ball leaves at
/// most `spacing^2 / (8 r)` (the sagitta of a chord `spacing` on a circle
/// of radius `r`).
fn stamp_points(
    stock: &mut TriDexelStock,
    tp: &Toolpath,
    cutter: &dyn MillingCutter,
    spacing: f64,
) -> usize {
    let table = lut(cutter);
    let mut prev: Option<P3> = None;
    let mut stamps = 0;
    for mv in &tp.moves {
        let to = mv.target;
        let cuts = match mv.move_type {
            MoveType::Rapid => false,
            MoveType::Linear { .. } => true,
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                panic!("the fixtures hold no arcs")
            }
        };
        if let (true, Some(from)) = (cuts, prev) {
            let xy = (to.x - from.x).hypot(to.y - from.y);
            if xy < 1e-9 {
                let low = if to.z < from.z { to } else { from };
                stock.stamp_tool_at(
                    &table,
                    cutter.radius(),
                    low.x,
                    low.y,
                    low.z,
                    StockCutDirection::FromTop,
                );
                stamps += 1;
            } else {
                let n = ((to - from).norm() / spacing).ceil().max(1.0) as usize;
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
                    stamps += 1;
                }
            }
        }
        prev = Some(to);
    }
    stamps
}

struct Stats {
    n: usize,
    min: f64,
    p50: f64,
    p99: f64,
    max: f64,
    /// The (x, y) of the maximum.
    at: (f64, f64),
}

fn stats(mut values: Vec<(f64, f64, f64)>) -> Stats {
    assert!(!values.is_empty(), "no cell in the window");
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = values.len();
    let q = |f: f64| values[((n - 1) as f64 * f).round() as usize].0;
    let last = values[n - 1];
    Stats {
        n,
        min: values[0].0,
        p50: q(0.5),
        p99: q(0.99),
        max: last.0,
        at: (last.1, last.2),
    }
}

// ── The slope: one straight sloped line ─────────────────────────────────

/// The line runs along X at Y = `LINE_Y`, from X = `X0` to X = `X0 + LEN`.
const X0: f64 = 5.0;
const LEN: f64 = 20.0;
const LINE_Y: f64 = 4.0;
/// The tip Z at X0 (the block top is Z 0).
const Z0: f64 = -0.5;
/// The slope cell, mm. It is 1/20 of the smallest tip radius (1 mm).
const SLOPE_CELL: f64 = 0.05;

fn slope_block() -> TriDexelStock {
    // X 0..30, Y 0..8, Z -25..0. The deepest tip is Z0 - LEN * 1.0 = -20.5;
    // the block is deeper. The widest body (the 6 mm shaft of the taper)
    // spans Y 1..7 round the line.
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -25.0),
        max: P3::new(30.0, 8.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, SLOPE_CELL)
}

fn z_tip(x: f64, slope: f64) -> f64 {
    Z0 - slope * (x - X0)
}

/// The line as moves of length `seg` in XY (the last move is shorter if
/// `seg` does not divide LEN).
fn slope_path(slope: f64, seg: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(X0, LINE_Y, SAFE_Z));
    tp.feed_to(P3::new(X0, LINE_Y, Z0), 300.0);
    let n = (LEN / seg).round().max(1.0) as usize;
    for k in 1..=n {
        let x = X0 + LEN * k as f64 / n as f64;
        tp.feed_to(P3::new(x, LINE_Y, z_tip(x, slope)), 1000.0);
    }
    tp.rapid_to(P3::new(X0 + LEN, LINE_Y, SAFE_Z));
    tp
}

/// The shape of the cutting end that meets the slope.
#[derive(Clone, Copy)]
enum Tip {
    /// A sphere of radius `r` (the ball, and the tip of the tapered ball
    /// while the contact stays on its sphere: the sphere meets the cone at
    /// 5.71 deg from the horizontal, far under every slope here).
    Ball,
    /// A flat disc of radius `r`.
    Flat,
}

/// The analytic envelope at `(x, dy)` of the line.
///
/// - Ball: `z_tip(x) + r - sqrt(r^2 - dy^2) sec theta` (module doc).
/// - Flat: the disc meets the cell at every tool position within `r` in XY.
///   On a descent the lowest is the one farthest downhill, at
///   `a = sqrt(r^2 - dy^2)` ahead, so `z_env = z_tip(x) - slope a`.
fn envelope(tip: Tip, r: f64, slope: f64, x: f64, dy: f64) -> f64 {
    let c = (r * r - dy * dy).sqrt();
    match tip {
        Tip::Ball => z_tip(x, slope) + r - c * slope.hypot(1.0),
        Tip::Flat => z_tip(x, slope) - slope * c,
    }
}

/// The stock top minus the analytic envelope, for the cells with
/// `|dy| <= r / 2` and X in the steady middle of the line. The window
/// stays 3.5 mm (the largest body radius plus 0.5 mm) from both ends, so no
/// end cap and no plunge reaches it.
fn excess_over_envelope(stock: &TriDexelStock, tip: Tip, slope: f64, r: f64) -> Stats {
    let g = &stock.z_grid;
    let mut values = Vec::new();
    for row in 0..g.rows {
        for col in 0..g.cols {
            let (x, y) = g.cell_to_world(row, col);
            let dy = y - LINE_Y;
            if dy.abs() > r / 2.0 || x < X0 + 3.5 || x > X0 + LEN - 3.5 {
                continue;
            }
            let env = envelope(tip, r, slope, x, dy);
            let top = f64::from(g.top_z_at(row, col).expect("the block is deep"));
            values.push((top - env, x, y));
        }
    }
    stats(values)
}

/// The excess of one swept stamp under the centre line: the stamp cuts
/// `z_tip(x)` there (`t_center` is `x`, the profile is 0 at distance 0).
/// Ball: `r (sec theta - 1)` (the bound of the G-MAXDEPTH sentry). Flat:
/// `slope r`.
fn swept_excess_bound(tip: Tip, r: f64, slope: f64) -> f64 {
    match tip {
        Tip::Ball => r * (slope.hypot(1.0) - 1.0),
        Tip::Flat => slope * r,
    }
}

#[test]
#[ignore = "instrument: slope excess of each simulation route against the analytic swept envelope"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn a_sloped_line_against_its_analytic_envelope() {
    // Slopes dZ/dX: tan 14.04 deg, tan 30 deg (1/sqrt 3), tan 45 deg.
    let slopes = [0.25, 1.0 / 3.0_f64.sqrt(), 1.0];
    // The move lengths in XY, mm. 0.2 mm is near the 0.18 mm moves of a
    // real finish.
    let segs = [20.0, 1.0, 0.2];
    let ball = BallEndmill::new(3.0, 20.0);
    let taper = tapered_ball();
    let flat = FlatEndmill::new(6.0, 25.0);
    // The tip radii: half the ball diameter; half the 2 mm tip of the taper;
    // half the flat diameter.
    let tools: [(&str, &dyn MillingCutter, Tip, f64); 3] = [
        ("ball D3", &ball, Tip::Ball, 1.5),
        ("taper R1", &taper, Tip::Ball, 1.0),
        ("flat D6", &flat, Tip::Flat, 3.0),
    ];
    // Point spacing of the reference. Its sagitta on r = 1 is
    // 0.01^2 / 8 = 1.25e-5 mm.
    let spacing = 0.01;

    eprintln!(
        "tool      slope  bound   route            seg_mm  n_cells  min      p50      p99      max"
    );
    for (name, cutter, tip, r) in tools {
        for slope in slopes {
            let bound = swept_excess_bound(tip, r, slope);
            let mut reference = slope_block();
            stamp_points(&mut reference, &slope_path(slope, 0.2), cutter, spacing);
            let s = excess_over_envelope(&reference, tip, slope, r);
            eprintln!(
                "{name:9} {slope:.3}  {bound:.4}  points@{spacing}      -      {:7}  {:+.5} {:+.5} {:+.5} {:+.5}",
                s.n, s.min, s.p50, s.p99, s.max
            );
            // The tables mean something only if the reference meets the
            // analytic envelope. The tolerance: the f32 ray (about 2e-6 at
            // |z| 20), the LUT step, and the sagitta. 0.01 mm is far under
            // every ball bound in the table (the smallest is 0.031 mm). A flat
            // cuts the envelope with the rim of its disc, where the stamp
            // covers the cell only in part and blends it; the stamp that
            // covers the whole cell sits up to one cell back, so `slope *
            // SLOPE_CELL` more is the flat's tolerance (0.75 mm is its
            // smallest bound).
            let tol = match tip {
                Tip::Ball => 0.01,
                Tip::Flat => 0.01 + slope * SLOPE_CELL,
            };
            assert!(
                s.max.abs() < tol && s.min.abs() < tol,
                "the point reference must meet the envelope: {name} slope {slope}: min {} max {}",
                s.min,
                s.max
            );
            for seg in segs {
                let tp = slope_path(slope, seg);
                for route in ROUTES {
                    let mut stock = slope_block();
                    simulate(&mut stock, &tp, cutter, route);
                    let s = excess_over_envelope(&stock, tip, slope, r);
                    eprintln!(
                        "{name:9} {slope:.3}  {bound:.4}  {:16} {seg:5.2}  {:7}  {:+.5} {:+.5} {:+.5} {:+.5}",
                        format!("{route:?}"),
                        s.n,
                        s.min,
                        s.p50,
                        s.p99,
                        s.max
                    );
                }
            }
        }
    }
}

// ── The relief: a drop-cutter finish on terrain.stl ─────────────────────

/// The relief window (X and Y, mm) and the stock top, as in the G-MAXDEPTH
/// sentry (`a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth`).
const WINDOW: (f64, f64) = (35.0, 55.0);
const RELIEF_TOP: f64 = 8.5;
const COARSE_LEAVE: f64 = 0.4;
const FINISH_INSET: f64 = 3.0;
const RELIEF_CELL: f64 = 0.1;

fn terrain_window() -> TriangleMesh {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/terrain.stl");
    let mesh = TriangleMesh::from_stl_scaled(common::require_fixture(&path), 1.0).expect("stl");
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

/// The prior stock (the 6 mm ball coarse pass, 0.4 mm over the surface)
/// and the R1 finish rows along X; `keep_every` keeps every n-th finish
/// point of a row (1 = the drop-cutter points at 0.3 mm), so the moves get
/// longer without a change of the line they follow at the kept points.
fn relief(keep_every: usize) -> (TriDexelStock, Toolpath) {
    let mesh = terrain_window();
    let index = SpatialIndex::build_auto(&mesh);
    let bbox = BoundingBox3 {
        min: P3::new(WINDOW.0, WINDOW.0, 0.0),
        max: P3::new(WINDOW.1, WINDOW.1, RELIEF_TOP),
    };
    let mut prior = TriDexelStock::from_bounds(&bbox, RELIEF_CELL);
    let coarse_ball = BallEndmill::new(6.0, 30.0);
    let grid = batch_drop_cutter(&mesh, &index, &coarse_ball, 1.0, 0.0, 0.0);
    let mut coarse = raster_toolpath_from_grid(&grid, 1000.0, 300.0, SAFE_Z, None, None);
    for mv in &mut coarse.moves {
        if mv.target.z < SAFE_Z - 1.0 {
            mv.target.z += COARSE_LEAVE;
        }
    }
    prior.simulate_toolpath(&coarse, &coarse_ball, StockCutDirection::FromTop);

    let grid = batch_drop_cutter(&mesh, &index, &tapered_ball(), 0.3, 0.0, 0.0);
    let (lo, hi) = (WINDOW.0 + FINISH_INSET, WINDOW.1 - FINISH_INSET);
    let mut finish = Toolpath::new();
    for row in 0..grid.rows {
        let all: Vec<P3> = (0..grid.cols)
            .map(|col| grid.get(row, col))
            .filter(|c| c.contacted)
            .map(|c| P3::new(c.x, c.y, c.z))
            .filter(|p| (lo..=hi).contains(&p.x) && (lo..=hi).contains(&p.y))
            .collect();
        if all.len() < 2 {
            continue;
        }
        let mut pts: Vec<P3> = all.iter().step_by(keep_every).copied().collect();
        let last = all[all.len() - 1];
        if pts.last() != Some(&last) {
            pts.push(last);
        }
        let first = pts[0];
        finish.rapid_to_with_intent(P3::new(first.x, first.y, SAFE_Z), MoveIntent::Linking);
        finish.feed_to_with_intent(first, 300.0, MoveIntent::EntryPlunge);
        for p in &pts[1..] {
            finish.feed_to_with_intent(*p, 1000.0, MoveIntent::FinishingCut);
        }
        finish.rapid_to_with_intent(P3::new(last.x, last.y, SAFE_Z), MoveIntent::Retract);
    }
    (prior, finish)
}

/// The route stock top minus the reference stock top per cell, for the
/// cells inside the finish area less 1 mm. A positive value is stock that
/// the route leaves and the fine point stamps cut.
fn diff_to_reference(stock: &TriDexelStock, reference: &TriDexelStock) -> Vec<(f64, f64, f64)> {
    let (lo, hi) = (WINDOW.0 + FINISH_INSET + 1.0, WINDOW.1 - FINISH_INSET - 1.0);
    let g = &stock.z_grid;
    let floor = stock.stock_bbox.min.z;
    let mut out = Vec::new();
    for row in 0..g.rows {
        for col in 0..g.cols {
            let (x, y) = g.cell_to_world(row, col);
            if !(lo..=hi).contains(&x) || !(lo..=hi).contains(&y) {
                continue;
            }
            let a = g.top_z_at(row, col).map_or(floor, f64::from);
            let b = reference.z_grid.top_z_at(row, col).map_or(floor, f64::from);
            out.push((a - b, x, y));
        }
    }
    out
}

/// The slope magnitude of the reference top at a cell (central
/// differences over two cells).
fn slope_at(reference: &TriDexelStock, x: f64, y: f64) -> f64 {
    let g = &reference.z_grid;
    let c = g.cell_size;
    let top = |u: f64, v: f64| {
        let (r, k) = g.world_to_cell(u, v).expect("inside");
        f64::from(g.top_z_at(r, k).expect("material"))
    };
    let dx = (top(x + 2.0 * c, y) - top(x - 2.0 * c, y)) / (4.0 * c);
    let dy = (top(x, y + 2.0 * c) - top(x, y - 2.0 * c)) / (4.0 * c);
    dx.hypot(dy)
}

#[test]
#[ignore = "instrument: relief stock of each simulation route against fine point stamps"]
#[expect(clippy::print_stderr, reason = "instrument: the table is the output")]
fn a_relief_finish_against_fine_point_stamps() {
    let taper = tapered_ball();
    // 0.02 mm spacing: the sagitta on r = 1 is 0.02^2 / 8 = 5e-5 mm.
    let spacing = 0.02;
    // 1: the drop-cutter moves (0.3 mm); 10: moves of about 3 mm.
    for keep_every in [1_usize, 10] {
        let (prior, finish) = relief(keep_every);
        let feed_moves = finish
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::FinishingCut)
            .count();
        let mut reference = prior.clone();
        let stamps = stamp_points(&mut reference, &finish, &taper, spacing);
        eprintln!(
            "relief keep_every {keep_every}: {feed_moves} finishing moves, {stamps} reference stamps"
        );
        eprintln!(
            "  route            n_cells  min      p50      p99      max      max_at          slope_at_max  cells>0.05  cells>0.10"
        );
        for route in ROUTES {
            let mut stock = prior.clone();
            simulate(&mut stock, &finish, &taper, route);
            let d = diff_to_reference(&stock, &reference);
            let over_005 = d.iter().filter(|v| v.0 > 0.05).count();
            let over_010 = d.iter().filter(|v| v.0 > 0.10).count();
            let mut worst = d.clone();
            worst.sort_by(|a, b| b.0.total_cmp(&a.0));
            let s = stats(d);
            eprintln!(
                "  {:16} {:7}  {:+.5} {:+.5} {:+.5} {:+.5} ({:.2},{:.2})  {:.3}         {over_005:6}      {over_010:6}",
                format!("{route:?}"),
                s.n,
                s.min,
                s.p50,
                s.p99,
                s.max,
                s.at.0,
                s.at.1,
                slope_at(&reference, s.at.0, s.at.1)
            );
            // The five largest, at least 0.5 mm apart, with the local slope.
            let mut shown: Vec<(f64, f64)> = Vec::new();
            for &(v, x, y) in &worst {
                if shown.len() == 5 {
                    break;
                }
                if shown.iter().any(|&(a, b)| (a - x).hypot(b - y) < 0.5) {
                    continue;
                }
                shown.push((x, y));
                eprintln!(
                    "      {v:+.4} at ({x:.2},{y:.2}) slope {:.3}",
                    slope_at(&reference, x, y)
                );
            }
        }
    }
}
