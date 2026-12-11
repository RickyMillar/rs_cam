//! G-VBITCONE (VBIT_TABLE, 2026-12-10): a V-bit cuts the exact cone.
//!
//! Design: `planning/sim_perf_2026-12-09/VBIT_TABLE_DESIGN.md` (4.1 c, d,
//! e). The old table sampled the cone `h(q) = c sqrt(q)` at uniform
//! `q = r^2`. That curve is concave in `q`, so each chord read under the
//! cone, by up to `c R / 256` in bin 0 (60.9 um for the V20 Ø5.5 here, at
//! `r = R / 128`). The table now reads the cone exactly
//! (`MillingCutter::radial_form`, `RadialForm::Cone`).
//!
//! The tool is the V20 Ø5.5 (rivmap100 tools id 11), built twice: the bare
//! shape and the shipped wrapper `compute::cutter::build_cutter`. Each test
//! runs both.
//!
//! - c. One point stamp (plunge). Each fully covered cell reads
//!   `Z_TIP + d / t`.
//! - d. A level groove at `x = xc + R / 128`, on every route. Each fully
//!   covered cell more than `R` from both ends reads `Z_TIP + p / t`.
//! - e. The same groove at the slope `k = 1`, on every route. Each fully
//!   covered cell whose lowest point lies inside the move, at least `R`
//!   from each end, reads `z(y_c) + p sqrt(c^2 - k^2)`.
//!
//! The reference is the cell centre: one stamp writes one surface for each
//! cell, from the cell centre (`dexel_stock::stamping::SegmentSurface::at`),
//! to each covered sub-sample. A fully covered cell is the mean of 16 equal
//! values, so the top is the centre value in f32. "Fully covered" means
//! that all 16 sub-samples (at `±1/8` and `±3/8` of a cell) lie inside the
//! disc: `d + CS * 3/8 * sqrt(2) <= R`. For e the disc is the one at the
//! lowest point: `sqrt(q*) + CS * 3/8 * sqrt(2) <= R`, with
//! `q* = p^2 c^2 / (c^2 - k^2)`.
//!
//! `TOL = Z_MAX * f32::EPSILON` with `Z_MAX = 32`, the power of two above
//! the largest `|z|` of the test (the stock bottom, -32): 3.8e-6 mm.
//!
//! Injections (VBIT_REPORT.md; each must go red):
//! - I1 `VBitEndmill::radial_form` returns `Sampled`: c, d, e at
//!   `p = R / 128` (60.9 um, 16 000 x TOL).
//! - I2 the cone arm of `lowest_surface_dist_sq` uses `k_sq * t`: e.
//! - I3 the cone arm returns `q_lo`: e (1.9e-3 mm at `p = R / 128`, about
//!   500 x TOL).
//! - I6 `ToolDefinition::radial_form` returns `Sampled`: c, d, e on the
//!   `build_cutter` runs (60.9 um).
//! - I4 and I5 are held by the lib sentries (`--lib -- surface_skip`,
//!   `radial_profile`).
//!
//! Run: `cargo test -p rs_cam_core -q --test a_vbit_cut_meets_the_exact_cone_g_vbitcone`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::stock::radial_profile::LUT_SAMPLES;
use rs_cam_core::tool::{MillingCutter, ToolDefinition, VBitEndmill};
use rs_cam_core::toolpath::Toolpath;

const SAFE_Z: f64 = 30.0;
/// The cell, mm.
const CS: f64 = 0.1;
/// The tip Z of the plunge and the level groove, and the start of the
/// sloped groove.
const Z_TIP: f64 = -16.0;
/// The power of two above the largest `|z|` of the test (module doc).
const Z_MAX: f64 = 32.0;
/// The length of each groove in XY, mm.
const LEN: f64 = 10.0;
/// The slope of the sloped groove (mm of Z per mm of XY): `c > k`.
const K: f64 = 1.0;
/// The V20 Ø5.5 (rivmap100 tools id 11).
const DIAMETER: f64 = 5.5;
const INCLUDED_ANGLE: f64 = 20.0;

fn tol() -> f64 {
    Z_MAX * f64::from(f32::EPSILON)
}

/// The tangent of the half angle, with the expression of
/// `VBitEndmill::new`.
fn tan_half_angle() -> f64 {
    (INCLUDED_ANGLE / 2.0).to_radians().tan()
}

/// The distance from a cell centre to its farthest sub-sample.
fn ext_diag() -> f64 {
    CS * 3.0 / 8.0 * std::f64::consts::SQRT_2
}

/// The two builds of the tool: the bare shape and the shipped wrapper.
fn builds() -> (VBitEndmill, ToolDefinition) {
    let bare = VBitEndmill::new(DIAMETER, INCLUDED_ANGLE, 0.0, 20.0).expect("a valid V-bit");
    let mut cfg = ToolConfig::test_default(ToolId::from_raw(0), ToolType::VBit);
    cfg.diameter = DIAMETER;
    cfg.included_angle = INCLUDED_ANGLE;
    let wrapped = build_cutter(&cfg).expect("a valid V-bit record");
    (bare, wrapped)
}

/// XY 0..20, Z -32..0. The rim of the cone at the tip Z -16 is at
/// `-16 + R / t = -0.40` mm, under the stock top, so no cell of the disc
/// keeps the stock top.
fn block() -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -Z_MAX),
        max: P3::new(20.0, 20.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, CS)
}

/// The routes of the simulation that build a stock (as in
/// `a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope.rs`).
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

/// The centre of the cell (100, 100), from the grid.
fn centre(stock: &TriDexelStock) -> (f64, f64) {
    stock.z_grid.cell_to_world(100, 100)
}

/// The groove: a plunge at `(x, y0)` to `Z_TIP`, one feed move of `LEN`
/// along +Y that descends `k` per mm, and a lift.
fn groove(x: f64, y0: f64, k: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x, y0, SAFE_Z));
    tp.feed_to(P3::new(x, y0, Z_TIP), 300.0);
    tp.feed_to(P3::new(x, y0 + LEN, Z_TIP - k * LEN), 300.0);
    tp.rapid_to(P3::new(x, y0 + LEN, SAFE_Z));
    tp
}

/// One cell that misses the analytic top.
fn miss(what: &str, x: f64, y: f64, got: f64, want: f64) -> String {
    format!(
        "{what}: cell ({x:.3}, {y:.3}): top {got:.7} want {want:.7} ({:+.3e} mm)",
        got - want
    )
}

/// c. One point stamp. Each fully covered cell reads `Z_TIP + d / t`.
#[test]
fn a_vbit_plunge_cuts_the_exact_cone() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let t = tan_half_angle();
    let radius = DIAMETER / 2.0;
    // floor(pi (R - CS)^2 / CS^2): the disc of radius `R - CS` holds at
    // least this many cell centres that pass the coverage test.
    let floor = (std::f64::consts::PI * (radius - CS) * (radius - CS) / (CS * CS)).floor() as usize;
    let mut failures = Vec::new();
    for (what, cutter) in cutters {
        let mut stock = block();
        let (xc, yc) = centre(&stock);
        // The tip sits off the cell centre by `R / 128`, the peak of the
        // bin-0 error of the old table.
        let (tx, ty) = (xc + radius / 128.0, yc);
        let table = rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES);
        stock.stamp_tool_at(
            &table,
            cutter.radius(),
            tx,
            ty,
            Z_TIP,
            StockCutDirection::FromTop,
        );
        let g = &stock.z_grid;
        let mut n = 0_usize;
        for row in 0..g.rows {
            for col in 0..g.cols {
                let (x, y) = g.cell_to_world(row, col);
                let d = (x - tx).hypot(y - ty);
                if d + ext_diag() > radius {
                    continue;
                }
                n += 1;
                let got = f64::from(g.top_z_at(row, col).expect("the block is deep"));
                let want = Z_TIP + d / t;
                if (got - want).abs() > tol() {
                    failures.push(miss(what, x, y, got, want));
                }
            }
        }
        assert!(n >= floor, "{what}: only {n} covered cells, floor {floor}");
    }
    assert!(
        failures.is_empty(),
        "{} cells leave the exact cone by more than {:e} mm:\n{}",
        failures.len(),
        tol(),
        failures.join("\n")
    );
}

/// d. A level groove. Each fully covered cell more than `R` from both ends
/// reads `Z_TIP + p / t`.
#[test]
fn a_level_vbit_groove_cuts_the_exact_cone() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let t = tan_half_angle();
    let radius = DIAMETER / 2.0;
    // Columns: `p <= R - ext` on both sides of the line; rows: more than `R`
    // from both ends. Each count drops one cell for the edges.
    let cols = (2.0 * (radius - ext_diag()) / CS - 1.0).floor();
    let rows = ((LEN - 2.0 * radius) / CS - 1.0).floor();
    let floor = (cols * rows) as usize;
    let mut failures = Vec::new();
    for (what, cutter) in cutters {
        for route in ROUTES {
            let mut stock = block();
            let (xc, yc) = centre(&stock);
            let x_line = xc + radius / 128.0;
            let y0 = yc - LEN / 2.0;
            let tp = groove(x_line, y0, 0.0);
            simulate(&mut stock, &tp, cutter, route);
            let g = &stock.z_grid;
            let mut n = 0_usize;
            for row in 0..g.rows {
                for col in 0..g.cols {
                    let (x, y) = g.cell_to_world(row, col);
                    let p = (x - x_line).abs();
                    let inside = y - y0 > radius && y0 + LEN - y > radius;
                    if p + ext_diag() > radius || !inside {
                        continue;
                    }
                    n += 1;
                    let got = f64::from(g.top_z_at(row, col).expect("the block is deep"));
                    let want = Z_TIP + p / t;
                    if (got - want).abs() > tol() {
                        failures.push(miss(&format!("{what}, {route:?}"), x, y, got, want));
                    }
                }
            }
            assert!(
                n >= floor,
                "{what}, {route:?}: only {n} covered cells, floor {floor}"
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} cells leave the exact cone by more than {:e} mm:\n{}",
        failures.len(),
        tol(),
        failures.join("\n")
    );
}

/// e. A sloped groove at `k = 1`. Each fully covered cell whose lowest
/// point lies inside the move, at least `R` from each end, reads
/// `z(y_c) + p sqrt(c^2 - k^2)`.
#[test]
fn a_sloped_vbit_groove_cuts_the_exact_cone() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let c = 1.0 / tan_half_angle();
    let root = (c * c - K * K).sqrt();
    let radius = DIAMETER / 2.0;
    // `sqrt(q*) = p c / root <= R - ext` gives the largest `p`.
    let p_max = (radius - ext_diag()) * root / c;
    let cols = (2.0 * p_max / CS - 1.0).floor();
    let rows = ((LEN - 2.0 * radius) / CS - 1.0).floor();
    let floor = (cols * rows) as usize;
    let mut failures = Vec::new();
    for (what, cutter) in cutters {
        for route in ROUTES {
            let mut stock = block();
            let (xc, yc) = centre(&stock);
            let x_line = xc + radius / 128.0;
            let y0 = yc - LEN / 2.0;
            let tp = groove(x_line, y0, K);
            simulate(&mut stock, &tp, cutter, route);
            let g = &stock.z_grid;
            let mut n = 0_usize;
            for row in 0..g.rows {
                for col in 0..g.cols {
                    let (x, y) = g.cell_to_world(row, col);
                    let p = (x - x_line).abs();
                    // The lowest point is `u*` ahead of the cell, in the
                    // direction of the descent.
                    let u_star = K * p / root;
                    let q_star = p * p + u_star * u_star;
                    let y_low = y + u_star;
                    let inside = y_low - y0 >= radius && y0 + LEN - y_low >= radius;
                    if q_star.sqrt() + ext_diag() > radius || !inside {
                        continue;
                    }
                    n += 1;
                    let got = f64::from(g.top_z_at(row, col).expect("the block is deep"));
                    let want = Z_TIP - K * (y - y0) + p * root;
                    if (got - want).abs() > tol() {
                        failures.push(miss(&format!("{what}, {route:?}"), x, y, got, want));
                    }
                }
            }
            assert!(
                n >= floor,
                "{what}, {route:?}: only {n} covered cells, floor {floor}"
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} cells leave the exact cone by more than {:e} mm:\n{}",
        failures.len(),
        tol(),
        failures.join("\n")
    );
}
