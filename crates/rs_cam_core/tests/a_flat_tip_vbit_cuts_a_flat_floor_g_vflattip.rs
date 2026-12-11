//! G-VFLATTIP (VBIT_FLAT_TIP, 2026-12-11): a V-bit with a flat tip face
//! cuts a flat floor at its programmed Z.
//!
//! Design: `planning/sim_perf_2026-12-09/VBIT_FLAT_TIP_DESIGN.md` (section
//! 4). Operator ruling 2026-12-11: the programmed Z of a V-bit is the flat
//! tip face. The height of the shape at the cone radius `r` is
//! `H(r) = max(r - r_tip, 0) / t`, with `t` the tangent of the half angle.
//! The width at the height `h` is `r_tip + h t`, capped at `R`.
//!
//! The tool is D 6.35, 60 deg, tip 1.0 mm (`r_tip = 0.5`). The cell is
//! 0.05 mm, smaller than `tip / 4`.
//!
//! - S1. A level groove at the tip Z -1.5. Each fully covered cell reads
//!   `Z_TIP + H(p)`; the cells with `p < r_tip` read a flat floor at
//!   `Z_TIP`.
//! - S2. A ramp with `k t = 0.5`. Each fully covered cell with `p < r_tip`
//!   reads the minimum over the pass of `z(s) + H(sqrt(p^2 + u(s)^2))`. A
//!   ternary search finds that minimum; the test does not copy a closed
//!   form.
//! - S3. The drop cutter: (a) a level plane, (b) a plane of slope
//!   `s < 1 / t`, (c) a plane of slope `s > 1 / t`, (d) a sloped edge that
//!   crosses the tip face.
//! - S4. The V-carve of a strip: each cut point reads `top - H(dist)`; a
//!   strip narrower than the tip face gives no cut below the top.
//! - S6. The width `r_tip + h t` (capped at `R`) and one pinned
//!   `ToolGeometryHint::engaged_diameter_at_doc` value.
//!
//! S5 (tip 0 does not move) is the V3 gate: the vbit60 hashes of
//! `the_six_cell_loops` and `a_vbit_cut_meets_the_exact_cone_g_vbitcone`.
//!
//! The reference of S1 and S2 is the cell centre, as in g_vbitcone: one
//! stamp writes one surface for each cell, from the cell centre, to each
//! covered sub-sample. "Fully covered" means that all 16 sub-samples (at
//! `±1/8` and `±3/8` of a cell) lie inside the swept disc.
//!
//! `TOL = 32 * f32::EPSILON` (g_vbitcone: the power of two above the largest
//! `|z|` of the test, the stock bottom -16 here, is 16; 32 keeps the
//! g_vbitcone value).
//!
//! Injections (`VBIT_FLAT_TIP_REPORT.md`; each must go red):
//! - J1 the cone arm of `height_at_dist_sq` reads `sqrt(q) / t`: S1.
//! - J2 `lowest_surface_dist_sq` loses the `r_tip_sq` clamp: S2.
//! - J3 `vbit_cone_radius_at_height` drops `+ tip_radius`: S6.
//! - J4 `facet_drop` candidate A uses `(cl.x, cl.y)`: S3 (b).
//! - J5 `edge_drop` loses the disc clamp: S3 (d).
//!
//! Run: `cargo test -p rs_cam_core -q --test a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::compute::tool_config::ToolFact;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::feeds::ToolGeometryHint;
use rs_cam_core::geo::{BoundingBox3, P3, Triangle};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::ops::vcarve::{VCarveParams, vcarve_toolpath};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::{CLPoint, MillingCutter, ToolDefinition, VBitEndmill};
use rs_cam_core::toolpath::{MoveType, Toolpath};

const SAFE_Z: f64 = 30.0;
/// The cell, mm.
const CS: f64 = 0.05;
/// The stock bottom is `-Z_MAX`.
const Z_MAX: f64 = 16.0;
/// The tool: D 6.35, 60 deg, tip 1.0 mm (design section 4).
const DIAMETER: f64 = 6.35;
const INCLUDED_ANGLE: f64 = 60.0;
const TIP: f64 = 1.0;
const CUTTING_LENGTH: f64 = 20.0;
/// The tip Z of the level groove (depth 1.5 mm under the stock top 0).
const Z_TIP: f64 = -1.5;
/// The length of the level groove in XY, mm.
const LEN: f64 = 10.0;
/// The start Z and the length of the ramp. `LEN_RAMP > 2 R + r_tip` keeps
/// an interior band of cells.
const Z_RAMP: f64 = -1.0;
const LEN_RAMP: f64 = 8.0;

fn tol() -> f64 {
    32.0 * f64::from(f32::EPSILON)
}

/// The tangent of the half angle, with the expression of
/// `VBitEndmill::new`.
fn t() -> f64 {
    (INCLUDED_ANGLE / 2.0).to_radians().tan()
}

fn r_tip() -> f64 {
    TIP / 2.0
}

fn radius() -> f64 {
    DIAMETER / 2.0
}

/// The height of the shape at the cone radius `r`, written here from the
/// design formula, not read from the owner.
fn height(r: f64) -> f64 {
    (r - r_tip()).max(0.0) / t()
}

/// The distance from a cell centre to its farthest sub-sample.
fn ext_diag() -> f64 {
    CS * 3.0 / 8.0 * std::f64::consts::SQRT_2
}

fn bare() -> VBitEndmill {
    VBitEndmill::new(DIAMETER, INCLUDED_ANGLE, TIP, CUTTING_LENGTH).expect("a valid V-bit")
}

/// The two builds of the tool: the bare shape and the shipped wrapper.
fn builds() -> (VBitEndmill, ToolDefinition) {
    let mut cfg = ToolConfig::test_default(ToolId::from_raw(0), ToolType::VBit);
    cfg.diameter = DIAMETER;
    cfg.included_angle = INCLUDED_ANGLE;
    cfg.set_v_tip_diameter(ToolFact::Stated(TIP));
    let wrapped = build_cutter(&cfg).expect("a valid V-bit record");
    (bare(), wrapped)
}

/// XY 0..20, Z -16..0.
fn block() -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -Z_MAX),
        max: P3::new(20.0, 20.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, CS)
}

/// The routes of the simulation that build a stock (as in g_vbitcone).
#[derive(Clone, Copy, Debug)]
enum Route {
    Playback,
    MetricAuto,
    MetricPerStamp,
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

/// The groove: a plunge at `(x, y0)` to `z0`, one feed move of `len` along
/// +Y that descends `k` per mm, and a lift.
fn groove(x: f64, y0: f64, z0: f64, len: f64, k: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x, y0, SAFE_Z));
    tp.feed_to(P3::new(x, y0, z0), 300.0);
    tp.feed_to(P3::new(x, y0 + len, z0 - k * len), 300.0);
    tp.rapid_to(P3::new(x, y0 + len, SAFE_Z));
    tp
}

fn miss(what: &str, x: f64, y: f64, got: f64, want: f64) -> String {
    format!(
        "{what}: cell ({x:.3}, {y:.3}): top {got:.7} want {want:.7} ({:+.3e} mm)",
        got - want
    )
}

fn report(failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{} cells leave the truncated cone by more than {:e} mm:\n{}",
        failures.len(),
        tol(),
        failures.join("\n")
    );
}

/// S1. A level groove. Each fully covered cell more than `R` from both
/// ends, with the cone under the stock top, reads `Z_TIP + H(p)`. The cells
/// with `p < r_tip` read `Z_TIP`: a flat floor.
#[test]
fn s1_a_level_groove_has_a_flat_floor_under_the_tip_face() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let mut failures = Vec::new();
    for (what, cutter) in cutters {
        for route in ROUTES {
            let mut stock = block();
            let (xc, yc) = stock.z_grid.cell_to_world(200, 200);
            let x_line = xc + radius() / 128.0;
            let y0 = yc - LEN / 2.0;
            simulate(
                &mut stock,
                &groove(x_line, y0, Z_TIP, LEN, 0.0),
                cutter,
                route,
            );
            let g = &stock.z_grid;
            let (mut n, mut n_floor) = (0_usize, 0_usize);
            for row in 0..g.rows {
                for col in 0..g.cols {
                    let (x, y) = g.cell_to_world(row, col);
                    let p = (x - x_line).abs();
                    let inside = y - y0 > radius() && y0 + LEN - y > radius();
                    let want = Z_TIP + height(p);
                    // The cell is fully covered and the cone stays 0.1 mm
                    // under the stock top.
                    if p + ext_diag() > radius() || !inside || want > -0.1 {
                        continue;
                    }
                    n += 1;
                    if p + ext_diag() < r_tip() {
                        n_floor += 1;
                    }
                    let got = f64::from(g.top_z_at(row, col).expect("the block is deep"));
                    if (got - want).abs() > tol() {
                        failures.push(miss(&format!("{what}, {route:?}"), x, y, got, want));
                    }
                }
            }
            // Non-vacuity: the floor is 2 r_tip / CS = 20 cells wide, less
            // the edges, on every row of the interior.
            assert!(
                n_floor >= 18 * 50 && n > n_floor,
                "{what}, {route:?}: {n} cells, {n_floor} floor cells"
            );
        }
    }
    report(&failures);
}

/// The minimum over the pass of `z(s) + H(sqrt(p^2 + u(s)^2))`, with
/// `u(s) = y - (y0 + s)` and `z(s) = z0 - k s`, for `s` in `0..=len`. The
/// function is convex in `s`: a ternary search to `1e-12`.
fn ramp_floor(p: f64, y: f64, y0: f64, z0: f64, len: f64, k: f64) -> (f64, f64) {
    let f = |s: f64| z0 - k * s + height(p.hypot(y - (y0 + s)));
    let (mut lo, mut hi) = (0.0_f64, len);
    while hi - lo > 1e-12 {
        let m1 = lo + (hi - lo) / 3.0;
        let m2 = hi - (hi - lo) / 3.0;
        if f(m1) <= f(m2) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let s = 0.5 * (lo + hi);
    (f(s), s)
}

/// S2. A ramp with `k t = 0.5`. Each fully covered cell with `p < r_tip`,
/// whose lowest point lies at least `R` from each end of the pass, reads
/// the minimum over the pass.
#[test]
fn s2_a_ramp_cuts_the_floor_of_the_tip_face() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let k = 0.5 / t();
    let mut failures = Vec::new();
    for (what, cutter) in cutters {
        for route in ROUTES {
            let mut stock = block();
            let (xc, yc) = stock.z_grid.cell_to_world(200, 200);
            let x_line = xc + radius() / 128.0;
            let y0 = yc - LEN_RAMP / 2.0;
            simulate(
                &mut stock,
                &groove(x_line, y0, Z_RAMP, LEN_RAMP, k),
                cutter,
                route,
            );
            let g = &stock.z_grid;
            let mut n = 0_usize;
            for row in 0..g.rows {
                for col in 0..g.cols {
                    let (x, y) = g.cell_to_world(row, col);
                    let p = (x - x_line).abs();
                    if p + ext_diag() >= r_tip() {
                        continue;
                    }
                    let (want, s) = ramp_floor(p, y, y0, Z_RAMP, LEN_RAMP, k);
                    if s < radius() || LEN_RAMP - s < radius() {
                        continue;
                    }
                    n += 1;
                    let got = f64::from(g.top_z_at(row, col).expect("the block is deep"));
                    if (got - want).abs() > tol() {
                        failures.push(miss(&format!("{what}, {route:?}"), x, y, got, want));
                    }
                }
            }
            // Non-vacuity: the interior band of the lowest points is
            // `LEN_RAMP - 2 R` = 1.65 mm long, about 30 rows, by 18 columns.
            assert!(n >= 18 * 25, "{what}, {route:?}: only {n} cells");
        }
    }
    report(&failures);
}

/// One plane `z = z_cl + s x` around the CL point `(0, 0)`, as two
/// triangles with an upward normal, larger than the tool disc.
fn plane(z_cl: f64, s: f64) -> [Triangle; 2] {
    let p = |x: f64, y: f64| P3::new(x, y, z_cl + s * x);
    [
        Triangle::new(p(-20.0, -20.0), p(20.0, -20.0), p(20.0, 20.0)),
        Triangle::new(p(-20.0, -20.0), p(20.0, 20.0), p(-20.0, 20.0)),
    ]
}

fn drop_on(cutter: &dyn MillingCutter, tris: &[Triangle]) -> f64 {
    let mut cl = CLPoint::new(0.0, 0.0);
    for tri in tris {
        cutter.drop_cutter(&mut cl, tri);
    }
    assert!(cl.contacted, "the plane is under the tool");
    cl.z
}

/// S3. The drop cutter on planes and on a sloped edge.
#[test]
fn s3_the_drop_cutter_rests_the_tip_face_on_the_model() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let z_cl = 2.0;
    let mut failures = Vec::new();
    let mut check = |what: String, got: f64, want: f64| {
        if (got - want).abs() > 1e-9 {
            failures.push(format!(
                "{what}: tip z {got:.9} want {want:.9} ({:+.3e})",
                got - want
            ));
        }
    };
    for (what, cutter) in cutters {
        // (a) A level plane.
        check(
            format!("{what} (a)"),
            drop_on(cutter, &plane(z_cl, 0.0)),
            z_cl,
        );
        // (b) `s < 1 / t`: the uphill rim of the tip face rests on the plane.
        let s_b = 0.5;
        check(
            format!("{what} (b)"),
            drop_on(cutter, &plane(z_cl, s_b)),
            z_cl + s_b * r_tip(),
        );
        // (c) `s > 1 / t`: the rim at R rests on the plane.
        let s_c = 3.0;
        check(
            format!("{what} (c)"),
            drop_on(cutter, &plane(z_cl, s_c)),
            z_cl + s_c * radius() - (radius() - r_tip()) / t(),
        );
        // (d) An edge at the distance `d = 0.3` from the axis, slope
        // `m = 0.2`, long past `u = ±1`. Inside the tip face the edge rises
        // with `m u`; the contact is at the disc rim,
        // `u = sqrt(r_tip^2 - d^2) = 0.4`.
        let (d, m, z0) = (0.3, 0.2, 1.0);
        let p1 = P3::new(-5.0, d, z0 - 5.0 * m);
        let p2 = P3::new(5.0, d, z0 + 5.0 * m);
        let mut cl = CLPoint::new(0.0, 0.0);
        cutter.edge_drop(&mut cl, &p1, &p2);
        check(
            format!("{what} (d)"),
            cl.z,
            z0 + m * (r_tip() * r_tip() - d * d).sqrt(),
        );
    }
    assert!(
        failures.is_empty(),
        "the drop cutter misses the truncated cone:\n{}",
        failures.join("\n")
    );
}

/// The exact distance from a point inside the rectangle to its boundary.
fn strip_distance(x: f64, y: f64, x_max: f64, w: f64) -> f64 {
    x.min(x_max - x).min(w - y).min(y + w)
}

fn vcarve_strip(w: f64) -> Toolpath {
    let poly = Polygon2::rectangle(0.0, -w, 20.0, w);
    let params = VCarveParams {
        half_angle: (INCLUDED_ANGLE / 2.0).to_radians(),
        tip_radius: r_tip(),
        max_depth: 0.0,
        stepover: 0.1,
        feed_rate: 800.0,
        plunge_rate: 400.0,
        safe_z: 10.0,
        tolerance: 0.05,
        top_z: 0.0,
    };
    vcarve_toolpath(&poly, &params)
}

/// The feed targets at or under the top.
fn cut_points(tp: &Toolpath) -> Vec<P3> {
    tp.moves
        .iter()
        .filter(|m| !matches!(m.move_type, MoveType::Rapid) && m.target.z <= 1e-9)
        .map(|m| m.target)
        .collect()
}

/// S4. A strip wider than the tip face cuts `top - H(dist)` at each point;
/// a strip narrower than the tip face cuts nothing under the top.
#[test]
fn s4_a_vcarve_strip_reads_the_tip_face() {
    let w = 1.5;
    let points = cut_points(&vcarve_strip(w));
    let deepest = (w - r_tip()) / t();
    let mut failures = Vec::new();
    for p in &points {
        let want = -height(strip_distance(p.x, p.y, 20.0, w));
        if (p.z - want).abs() > 1e-9 {
            failures.push(format!(
                "({:.3}, {:.3}): z {:.9} want {want:.9}",
                p.x, p.y, p.z
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} V-carve points leave `top - H(dist)`:\n{}",
        failures.len(),
        failures.join("\n")
    );
    let z_min = points.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    assert!(
        z_min < -0.9 * deepest && z_min >= -deepest - 1e-9,
        "the deepest point {z_min:.6} is not near -(w - r_tip) / t = {:.6}",
        -deepest
    );

    let narrow = cut_points(&vcarve_strip(0.4));
    assert!(
        narrow.iter().all(|p| p.z >= -1e-9),
        "a strip narrower than the tip face cuts under the top"
    );
}

/// S6. The width at the height `h` is `r_tip + h t`, capped at `R`. The
/// feeds hint reads the same width (tip 1.0, depth 1.0: `2 (0.5 + t)`).
#[test]
fn s6_the_width_starts_at_the_tip_face() {
    let (bare, wrapped) = builds();
    let cutters: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("build_cutter", &wrapped)];
    let mut failures = Vec::new();
    for (what, cutter) in cutters {
        for h in [0.0, 0.5, 1.0, 2.5, 10.0] {
            let got = cutter.width_at_height(h);
            let want = (r_tip() + h * t()).min(radius());
            if (got - want).abs() > 1e-12 {
                failures.push(format!("{what}: width at {h}: {got:.12} want {want:.12}"));
            }
        }
    }
    let hint = ToolGeometryHint::VBit {
        included_angle: INCLUDED_ANGLE,
        tip_diameter: TIP,
    };
    let got = hint.engaged_diameter_at_doc(1.0, DIAMETER, DIAMETER);
    let want = 2.0 * (r_tip() + 1.0 * t());
    if (got - want).abs() > 1e-12 {
        failures.push(format!(
            "engaged_diameter_at_doc(1.0): {got:.12} want {want:.12}"
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
