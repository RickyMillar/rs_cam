//! G-MAXDEPTH B2a (2026-12-08): the depth-step kernel on a slope and on a
//! real relief, and the pruned layer query.
//!
//! The fixtures:
//!
//! - the slope: a fresh block, top at Z 0; the finish is straight sloped
//!   lines (zigzag, so both up and down the slope) under the top;
//! - the relief: a 20 x 20 mm window of `tests/fixtures/terrain.stl`. A
//!   ball of 6 mm makes a drop-cutter raster (step 1 mm) 0.4 mm over the
//!   surface; the R1 tapered ball then finishes the inner 14 x 14 mm with a
//!   drop-cutter raster (step 0.3 mm). The finish stays 3 mm inside the
//!   window, so no move drops off the edge of the mesh.
//!
//! The rule check cuts the plan run by run on a stock copy. Before each run
//! and before the finish, it reads the layer at every point of a lattice of
//! finish parameters: four points per stock cell along each finish move.
//! Every fourth lattice point is a sample point of the kernel. The check
//! cuts in one of two ways:
//!
//! - `Points`: a point stamp at each lattice point of each run. Each stamp
//!   is exact at its point, and the stamps of level `k + 1` stand at the XY
//!   of the checks of level `k`. The stamps are a subset of the true swept
//!   volume, so this cut leaves at least the material that the machine
//!   leaves.
//! - `Swept`: the simulation (`simulate_toolpath`). Since G-SWEPTSLOPE
//!   (e038bb5d2) its stamp cuts the swept envelope of each move
//!   (`stamping::SegmentSurface`), so a slope needs no allowance.
//!
//! The claims:
//!
//! - P-SAME: `LayerProbe::layer_mm` (pruned) gives the same bits as
//!   `TriDexelStock::standing_layer_mm` (unpruned).
//! - S-SLOPE: on slopes of 0.25, 0.577 and 1.0 (14, 30 and 45 deg), for a
//!   ball of 3 mm and the R1 tapered ball: the `Points` cut and the `Swept`
//!   cut each meet at most `d + eps` at each kernel sample point and at
//!   each run start, and at most `d + eps + G` at the lattice points between
//!   two samples (`G` = `depth_steps::between_sample_gap_mm`, the chord gap
//!   of the tool profile over one sample spacing). Slope 1.0 goes under the stock bottom,
//!   the case that needs the ray TOP in the query (a material length reads
//!   at most 12 mm there, under a top that is 20 mm higher).
//! - S-RELIEF: on the relief with the R1 tapered ball, the `Points` cut
//!   meets at most `d + eps` at each sample point and at each run start,
//!   and at most `d + eps + G` between two samples.
//!
//! Instrument `instrument_extra_cut_hops_on_the_relief`: the extra-cut hops, finish order against place order;
//! task 4: the retracts and plunges of the link stage before and after (the cap, the live read).
//!
//! `cargo test -p rs_cam_core -q --test a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use rs_cam_core::dexel_stock::{LayerProbe, StockCutDirection, TriDexelStock, unread_rim_mm};
use rs_cam_core::finish::depth_steps::{
    DepthStepParams, DepthStepPlan, between_sample_gap_mm, extra_cut_count, extra_cuts_toolpath,
    finish_point_at, full_coverage_radius_mm, level_epsilon_mm, plan_depth_steps, push_run,
};
use rs_cam_core::finish::surface_link::{
    FinishingLinkStage, LinkGeometry, LinkStockRead, relink_fragments_reading,
};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::surface::dropcutter::batch_drop_cutter;
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill};
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath, raster_toolpath_from_grid};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_core::trace::transform_provenance::ReconcileSet;

const SAFE_Z: f64 = 20.0;
/// The max depth `d`, mm.
const D_MM: f64 = 0.5;
/// The stock cell of the sentries, mm. The instruments use 0.1 mm; the
/// sentries use 0.2 mm to keep the debug run under about 45 s (B2b).
const SENTRY_CELL: f64 = 0.2;

fn lut(cutter: &dyn MillingCutter) -> RadialProfileLUT {
    rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES)
}

/// The R1 tapered ball of the wanaka job (2.0 mm tip, 5.7106 deg, 6 mm
/// shaft).
fn tapered_ball() -> TaperedBallEndmill {
    TaperedBallEndmill::new(2.0, 5.7106, 6.0, 20.0).expect("a valid tapered ball")
}

fn params(join: f64) -> DepthStepParams {
    DepthStepParams {
        max_depth_mm: D_MM,
        area_join_mm: join,
        safe_z: SAFE_Z,
        feed_rate: 1000.0,
        plunge_rate: 300.0,
    }
}

fn plan(finish: &Toolpath, prior: &TriDexelStock, tool: &dyn MillingCutter) -> DepthStepPlan {
    plan_depth_steps(finish, prior, tool, &params(tool.diameter() + 0.3), &|| {
        false
    })
    .expect("not cancelled")
}

// ── The relief fixture ──────────────────────────────────────────────────

/// The relief window (X and Y, mm) and the stock top.
const WINDOW: (f64, f64) = (35.0, 55.0);
const RELIEF_TOP: f64 = 8.5;
/// The stock left by the coarse pass, mm.
const COARSE_LEAVE: f64 = 0.4;
/// The finish stays this far inside the window, mm.
const FINISH_INSET: f64 = 3.0;

fn terrain_window() -> TriangleMesh {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/terrain.stl");
    assert!(path.exists(), "fixture {} is missing", path.display());
    let mesh = TriangleMesh::from_stl_scaled(&path, 1.0).expect("stl loads");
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

struct Relief {
    prior: TriDexelStock,
    finish: Toolpath,
    /// The relief surface; the link instrument links over it.
    mesh: TriangleMesh,
    index: SpatialIndex,
}

fn relief(cell: f64) -> Relief {
    let mesh = terrain_window();
    let index = SpatialIndex::build_auto(&mesh);
    let bbox = BoundingBox3 {
        min: P3::new(WINDOW.0, WINDOW.0, 0.0),
        max: P3::new(WINDOW.1, WINDOW.1, RELIEF_TOP),
    };
    let mut prior = TriDexelStock::from_bounds(&bbox, cell);

    // The coarse pass: a ball of 6 mm, 0.4 mm over the surface.
    let coarse_ball = BallEndmill::new(6.0, 30.0);
    let grid = batch_drop_cutter(&mesh, &index, &coarse_ball, 1.0, 0.0, 0.0);
    let mut coarse = raster_toolpath_from_grid(&grid, 1000.0, 300.0, SAFE_Z, None, None);
    for mv in &mut coarse.moves {
        if mv.target.z < SAFE_Z - 1.0 {
            mv.target.z += COARSE_LEAVE;
        }
    }
    prior.simulate_toolpath(&coarse, &coarse_ball, StockCutDirection::FromTop);

    // The finish: the R1 tapered ball, rows along X, inside the inset.
    let grid = batch_drop_cutter(&mesh, &index, &tapered_ball(), 0.3, 0.0, 0.0);
    let (lo, hi) = (WINDOW.0 + FINISH_INSET, WINDOW.1 - FINISH_INSET);
    let mut finish = Toolpath::new();
    for row in 0..grid.rows {
        let pts: Vec<P3> = (0..grid.cols)
            .map(|col| grid.get(row, col))
            .filter(|c| c.contacted)
            .map(|c| P3::new(c.x, c.y, c.z))
            .filter(|p| (lo..=hi).contains(&p.x) && (lo..=hi).contains(&p.y))
            .collect();
        if pts.len() < 2 {
            continue;
        }
        let first = pts[0];
        let last = pts[pts.len() - 1];
        finish.rapid_to_with_intent(P3::new(first.x, first.y, SAFE_Z), MoveIntent::Linking);
        finish.feed_to_with_intent(first, 300.0, MoveIntent::EntryPlunge);
        for p in &pts[1..] {
            finish.feed_to_with_intent(*p, 1000.0, MoveIntent::FinishingCut);
        }
        finish.rapid_to_with_intent(P3::new(last.x, last.y, SAFE_Z), MoveIntent::Retract);
    }
    Relief {
        prior,
        finish,
        mesh,
        index,
    }
}

// ── The slope fixture ───────────────────────────────────────────────────

/// A fresh block of `cell` cells, X 0..30, Y 0..20, Z -12..0.
fn block(cell: f64) -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -12.0),
        max: P3::new(30.0, 20.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, cell)
}

/// Straight sloped finish lines along X at `slope` (dZ / dX), Y 4..6 at a
/// stepover of 1 mm, zigzag (three lines keep the debug run short). Z is -0.2 at X 2 and falls toward X 22.
fn slope_finish(slope: f64) -> Toolpath {
    let z = |x: f64| -0.2 - slope * (x - 2.0);
    let mut tp = Toolpath::new();
    let mut y = 4.0;
    let mut forward = true;
    while y <= 6.0 + 1e-9 {
        let (a, b) = if forward { (2.0, 22.0) } else { (22.0, 2.0) };
        tp.rapid_to_with_intent(P3::new(a, y, SAFE_Z), MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(a, y, z(a)), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(P3::new(b, y, z(b)), 1000.0, MoveIntent::FinishingCut);
        tp.rapid_to_with_intent(P3::new(b, y, SAFE_Z), MoveIntent::Retract);
        forward = !forward;
        y += 1.0;
    }
    tp
}

// ── The rule check ──────────────────────────────────────────────────────

/// The lattice size of a finish move of length `len`: four points per
/// stock cell, on the sample points of the kernel (`ceil(len / cell)`).
fn lattice(len: f64, cell: f64) -> usize {
    4 * ((len / cell).ceil().max(1.0) as usize)
}

fn move_len(finish: &Toolpath, index: usize) -> f64 {
    let a = finish_point_at(finish, index, 0.0).expect("on the finish");
    let b = finish_point_at(finish, index, 1.0).expect("on the finish");
    (b - a).norm()
}

/// The lattice points of finish move `index` in `[t0, t1]`, lifted by
/// `lift`: `(point, finish parameter, at a kernel sample point)`.
fn lattice_points(
    finish: &Toolpath,
    index: usize,
    t0: f64,
    t1: f64,
    lift: f64,
    cell: f64,
) -> Vec<(P3, f64, bool)> {
    let m = lattice(move_len(finish, index), cell);
    let j0 = (t0 * m as f64 - 1e-9).ceil().max(0.0) as usize;
    let j1 = ((t1 * m as f64 + 1e-9).floor().max(0.0) as usize).min(m);
    (j0..=j1)
        .map(|j| {
            let t = j as f64 / m as f64;
            let p = finish_point_at(finish, index, t).expect("on the finish");
            (P3::new(p.x, p.y, p.z + lift), t, j % 4 == 0)
        })
        .collect()
}

/// The fed lines of the finish (the moves that the kernel reads).
fn fed_moves(finish: &Toolpath) -> Vec<usize> {
    (1..finish.moves.len())
        .filter(|&i| {
            let mv = &finish.moves[i];
            matches!(mv.move_type, MoveType::Linear { .. })
                && matches!(
                    mv.intent,
                    MoveIntent::FinishingCut | MoveIntent::ClearingCut
                )
        })
        .collect()
}

/// How the extra cuts are cut in the rule check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cut {
    Swept,
    Points,
}

/// `G`, the bound of the layer between two kernel samples over the
/// larger sample reading, for `cutter` on cells of `cell` mm
/// (`depth_steps::between_sample_gap_mm`).
fn between_gap(cutter: &dyn MillingCutter, cell: f64) -> f64 {
    between_sample_gap_mm(
        &lut(cutter),
        cell,
        full_coverage_radius_mm(cutter.radius(), cell),
    )
}

/// The worst readings of a rule check, as `layer - d`, mm.
#[derive(Debug, Clone, Copy)]
struct Worst {
    /// The largest reading over `d` at a kernel sample point.
    at_sample: f64,
    /// The largest reading over `d` between two kernel sample points.
    between: f64,
    /// Where the larger of the two is: the point and the run level (0 =
    /// the finish).
    at: Option<(P3, u32)>,
    /// The largest layer at a run start (the entry), mm.
    entry: f64,
    runs: usize,
}

impl Worst {
    fn note(&mut self, layer: f64, p: P3, level: u32, sample: bool) {
        let e = layer - D_MM;
        let top = self.at_sample.max(self.between);
        if sample {
            self.at_sample = self.at_sample.max(e);
        } else {
            self.between = self.between.max(e);
        }
        if e > top {
            self.at = Some((p, level));
        }
    }
}

fn rule_check(
    prior: &TriDexelStock,
    finish: &Toolpath,
    plan: &DepthStepPlan,
    cutter: &dyn MillingCutter,
    cut: Cut,
) -> Worst {
    let table = lut(cutter);
    let cell = prior.z_grid.cell_size;
    let radius = cutter.radius();
    let mut stock = prior.clone();
    let mut worst = Worst {
        at_sample: f64::NEG_INFINITY,
        between: f64::NEG_INFINITY,
        at: None,
        entry: 0.0,
        runs: 0,
    };
    for run in &plan.runs {
        let points: Vec<(P3, f64, bool)> = run
            .moves
            .iter()
            .flat_map(|m| {
                lattice_points(finish, m.finish_move, m.t_start, m.t_end, run.lift_mm, cell)
            })
            .collect();
        {
            let probe = LayerProbe::new(&stock, &table);
            if let Some(first) = run.moves.first() {
                worst.entry = worst.entry.max(probe.layer_mm(first.start));
            }
            for &(p, _, sample) in &points {
                worst.note(probe.layer_mm(p), p, run.level, sample);
            }
        }
        match cut {
            Cut::Swept => {
                let mut tp = Toolpath::new();
                push_run(&mut tp, run, &params(0.0));
                stock.simulate_toolpath(&tp, cutter, StockCutDirection::FromTop);
            }
            Cut::Points => {
                for &(p, _, _) in &points {
                    stock.stamp_tool_at(&table, radius, p.x, p.y, p.z, StockCutDirection::FromTop);
                }
            }
        }
        worst.runs += 1;
    }
    let probe = LayerProbe::new(&stock, &table);
    for index in fed_moves(finish) {
        for (p, _, sample) in lattice_points(finish, index, 0.0, 1.0, 0.0, cell) {
            worst.note(probe.layer_mm(p), p, 0, sample);
        }
    }
    worst
}

// ── Instruments ─────────────────────────────────────────────────────────

#[test]
#[ignore = "instrument: prints the rule check on the slope and the relief (B2a)"]
#[expect(
    clippy::print_stderr,
    reason = "instrument: the numbers are the output"
)]
fn instrument_rule_on_slope_and_relief() {
    let taper = tapered_ball();
    let ball = BallEndmill::new(3.0, 20.0);
    for cell in [SENTRY_CELL, 0.1] {
        for slope in [0.25_f64, 0.577, 1.0] {
            for (name, tool) in [
                ("ball 3", &ball as &dyn MillingCutter),
                ("tapered R1", &taper),
            ] {
                let prior = block(cell);
                let finish = slope_finish(slope);
                let p = plan(&finish, &prior, tool);
                eprintln!(
                    "cell {cell} slope {slope} {name}: highest {} runs {} fed {:.1} eps {:.2e} G {:.4}",
                    p.report.highest_level,
                    p.report.runs,
                    p.report.fed_length_mm,
                    level_epsilon_mm(&prior),
                    between_gap(tool, cell)
                );
                for cut in [Cut::Swept, Cut::Points] {
                    let w = rule_check(&prior, &finish, &p, tool, cut);
                    eprintln!("    {cut:?}: {w:?}");
                }
            }
        }
        let t0 = std::time::Instant::now();
        let r = relief(cell);
        eprintln!(
            "cell {cell} relief built in {:.1} s, {} finish moves",
            t0.elapsed().as_secs_f64(),
            fed_moves(&r.finish).len()
        );
        let t0 = std::time::Instant::now();
        let p = plan(&r.finish, &r.prior, &taper);
        eprintln!(
            "relief plan in {:.1} s: eps {:.2e} G {:.4} {:?}",
            t0.elapsed().as_secs_f64(),
            level_epsilon_mm(&r.prior),
            between_gap(&taper, cell),
            p.report
        );
        for cut in [Cut::Swept, Cut::Points] {
            let t0 = std::time::Instant::now();
            let w = rule_check(&r.prior, &r.finish, &p, &taper, cut);
            eprintln!(
                "relief {cut:?} ({:.1} s): {w:?}",
                t0.elapsed().as_secs_f64()
            );
        }
    }
}

/// The largest height of a ray top over the cutter surface in the ring
/// that the query does not read (centre distance from `R - rim` to `R`),
/// read at the cell centre with the cutter profile.
fn rim_layer(stock: &TriDexelStock, cutter: &dyn MillingCutter, p: P3) -> f64 {
    let grid = &stock.z_grid;
    let cs = grid.cell_size;
    let r = cutter.radius();
    let inner = r - unread_rim_mm(cs);
    let mut best = 0.0_f64;
    let c0 = ((p.x - r - grid.origin_u) / cs).floor().max(0.0) as usize;
    let c1 = (((p.x + r - grid.origin_u) / cs).ceil().max(0.0) as usize).min(grid.cols - 1);
    let r0 = ((p.y - r - grid.origin_v) / cs).floor().max(0.0) as usize;
    let r1 = (((p.y + r - grid.origin_v) / cs).ceil().max(0.0) as usize).min(grid.rows - 1);
    for row in r0..=r1 {
        for col in c0..=c1 {
            let (x, y) = grid.cell_to_world(row, col);
            let dist = (x - p.x).hypot(y - p.y);
            if dist < inner || dist > r {
                continue;
            }
            let (Some(top), Some(h)) = (grid.top_z_at(row, col), cutter.height_at_radius(dist))
            else {
                continue;
            };
            best = best.max(f64::from(top) - (p.z + h));
        }
    }
    best
}

#[test]
#[ignore = "instrument: prints the between-sample bound G per tool and cell"]
#[expect(
    clippy::print_stderr,
    reason = "instrument: the numbers are the output"
)]
fn instrument_between_gap_table() {
    let taper = tapered_ball();
    let ball6 = BallEndmill::new(6.0, 20.0);
    let ball3 = BallEndmill::new(3.0, 20.0);
    for (name, tool) in [
        ("tapered R1", &taper as &dyn MillingCutter),
        ("ball 6", &ball6),
        ("ball 3", &ball3),
    ] {
        for cell in [0.1, 0.2, 0.4] {
            let g = between_gap(tool, cell);
            eprintln!(
                "{name} cell {cell}: G {g:.5} mm = {:.2} % of d {D_MM}",
                100.0 * g / D_MM
            );
        }
    }
    // Where the gap of the tapered ball comes from: G over a smaller
    // covered radius (the sphere ends at 0.995 mm, the cone then rises 10 mm
    // per mm up to the cutting length).
    let table = lut(&taper);
    for rc in [0.5, 0.9, 0.99, 1.1, 1.5, 2.0, 2.5, 2.8, 2.9, 2.95] {
        let g = between_sample_gap_mm(&table, 0.2, rc);
        eprintln!("tapered R1 spacing 0.2, covered radius {rc}: G {g:.5} mm");
    }
    for rho in [0.9, 0.99, 1.0, 1.5, 2.0, 2.5, 2.8, 2.85, 2.9, 2.95, 3.0] {
        eprintln!(
            "tapered R1 h({rho}) = {:?}",
            table.height_at_dist_sq(rho * rho)
        );
    }
}

#[test]
#[ignore = "instrument: prints the between-sample and the rim exposure on the relief (B2a)"]
#[expect(
    clippy::print_stderr,
    reason = "instrument: the numbers are the output"
)]
fn instrument_between_samples_and_rim() {
    let taper = tapered_ball();
    let ball = BallEndmill::new(3.0, 20.0);
    let r = relief(0.1);
    let cell = r.prior.z_grid.cell_size;
    let eps = level_epsilon_mm(&r.prior);
    for (name, tool) in [
        ("tapered R1", &taper as &dyn MillingCutter),
        ("ball 3", &ball),
    ] {
        let table = lut(tool);
        let probe = LayerProbe::new(&r.prior, &table);
        let p = plan(&r.finish, &r.prior, tool);
        // The level that the plan gives each part of each finish move.
        let mut cover: BTreeMap<usize, Vec<(f64, f64, u32)>> = BTreeMap::new();
        for run in &p.runs {
            for m in &run.moves {
                cover
                    .entry(m.finish_move)
                    .or_default()
                    .push((m.t_start, m.t_end, run.level));
            }
        }
        let (mut points, mut under, mut worst_under) = (0_usize, 0_usize, 0.0_f64);
        let (mut rim_more, mut rim_worst, mut rim_max) = (0_usize, 0.0_f64, 0.0_f64);
        for index in fed_moves(&r.finish) {
            for (q, t, _) in lattice_points(&r.finish, index, 0.0, 1.0, 0.0, cell) {
                points += 1;
                let layer = probe.layer_mm(q);
                let need = extra_cut_count(layer, D_MM, eps);
                let have = cover.get(&index).map_or(0, |v| {
                    v.iter()
                        .filter(|(a, b, _)| *a - 1e-12 <= t && t <= *b + 1e-12)
                        .map(|(_, _, k)| *k)
                        .max()
                        .unwrap_or(0)
                });
                if need > have {
                    under += 1;
                    worst_under = worst_under.max(layer - f64::from(have + 1) * D_MM);
                }
                let rim = rim_layer(&r.prior, tool, q);
                rim_max = rim_max.max(rim);
                if extra_cut_count(rim, D_MM, eps) > have {
                    rim_more += 1;
                    rim_worst = rim_worst.max(rim - f64::from(have + 1) * D_MM);
                }
            }
        }
        eprintln!(
            "{name}: {points} lattice points; under-planned between samples {under} (worst {worst_under:.4} mm over the cover, G {:.4} mm); rim max {rim_max:.4} mm, rim needs more {rim_more} (worst {rim_worst:.4} mm over the cover); plan fed {:.1} mm, flagged {}, highest {}",
            between_gap(tool, cell),
            p.report.fed_length_mm,
            p.report.flagged_points,
            p.report.highest_level
        );
    }
}

#[test]
#[ignore = "instrument: prints the cells and the time of the layer query, unpruned and pruned (B2a)"]
#[expect(
    clippy::print_stderr,
    reason = "instrument: the numbers are the output"
)]
fn instrument_layer_query_cost() {
    let taper = tapered_ball();
    let table = lut(&taper);
    let r = relief(0.2);
    let cell = r.prior.z_grid.cell_size;
    let all: Vec<P3> = fed_moves(&r.finish)
        .into_iter()
        .flat_map(|i| lattice_points(&r.finish, i, 0.0, 1.0, 0.0, cell))
        .map(|(p, _, _)| p)
        .collect();
    let points: Vec<P3> = all.iter().cycle().take(100_000).copied().collect();
    let probe = LayerProbe::new(&r.prior, &table);
    let (mut pruned, mut full) = (0_usize, 0_usize);
    for &p in &points {
        let (a, b) = probe.scan_cells(p);
        pruned += a;
        full += b;
    }
    let t0 = std::time::Instant::now();
    let mut s0 = 0.0;
    for &p in &points {
        s0 += r.prior.standing_layer_mm(p, &table);
    }
    let unpruned_s = t0.elapsed().as_secs_f64();
    let t0 = std::time::Instant::now();
    let mut s1 = 0.0;
    for &p in &points {
        s1 += probe.layer_mm(p);
    }
    let pruned_s = t0.elapsed().as_secs_f64();
    eprintln!(
        "100000 points, R1 tapered, cell 0.2: cells/point unpruned {:.0}, pruned {:.0}; time unpruned {unpruned_s:.3} s, pruned {pruned_s:.3} s; sums {s0} {s1}",
        full as f64 / points.len() as f64,
        pruned as f64 / points.len() as f64
    );
}

/// The hop statistics of one run order: the XY distance from the end of
/// each run to the start of the next.
struct Hops {
    count: usize,
    sum_mm: f64,
    median_mm: f64,
    under_join: usize,
    /// The hops from one area to the next, and their sum.
    area_changes: usize,
    area_change_sum_mm: f64,
}

impl std::fmt::Display for Hops {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} hops, sum {:.1} mm, median {:.2} mm, {} at or under the join; \
             {} area changes, sum {:.1} mm",
            self.count,
            self.sum_mm,
            self.median_mm,
            self.under_join,
            self.area_changes,
            self.area_change_sum_mm
        )
    }
}

fn hops(runs: &[&rs_cam_core::finish::depth_steps::ExtraRun], join_mm: f64) -> Hops {
    let mut all: Vec<f64> = Vec::new();
    let (mut area_changes, mut area_change_sum_mm) = (0, 0.0);
    for w in runs.windows(2) {
        let a = w[0].moves.last().expect("a run has a move").end;
        let b = w[1].moves.first().expect("a run has a move").start;
        let d = (b.x - a.x).hypot(b.y - a.y);
        if w[0].area != w[1].area {
            area_changes += 1;
            area_change_sum_mm += d;
        }
        all.push(d);
    }
    let sum_mm = all.iter().sum();
    let under_join = all.iter().filter(|&&d| d <= join_mm).count();
    all.sort_by(f64::total_cmp);
    let median_mm = all.get(all.len() / 2).copied().unwrap_or(0.0);
    Hops {
        count: all.len(),
        sum_mm,
        median_mm,
        under_join,
        area_changes,
        area_change_sum_mm,
    }
}

/// The order of the extra cuts on the relief: the XY hops between the runs
/// in the old order (areas as the finish first meets them, level, finish
/// order, each run forward), in the plan order with each run forward, and
/// in the plan order (`depth_steps::cut_order`: the nearest area, level,
/// place, and a run may go reversed).
#[test]
#[ignore = "instrument: prints the hops of the extra cuts on the relief, finish order against place order"]
#[expect(
    clippy::print_stderr,
    reason = "instrument: the numbers are the output"
)]
fn instrument_extra_cut_hops_on_the_relief() {
    let cell = 0.2;
    let r = relief(cell);
    let tool = tapered_ball();
    // The join of the stage (the tool diameter plus the stepover), the
    // tip diameter plus the stepover, and 0.5 mm, which gives more areas
    // (11 at d = 1 mm) and so shows the area order.
    let joins = [tool.diameter() + 0.3, 2.0 + 0.3, 0.5];
    for (d, join) in [0.5, 1.0].into_iter().flat_map(|d| joins.map(|j| (d, j))) {
        let params = DepthStepParams {
            max_depth_mm: d,
            area_join_mm: join,
            safe_z: SAFE_Z,
            feed_rate: 1000.0,
            plunge_rate: 300.0,
        };
        let t = std::time::Instant::now();
        let plan = plan_depth_steps(&r.finish, &r.prior, &tool, &params, &|| false)
            .expect("not cancelled");
        let secs = t.elapsed().as_secs_f64();
        let placed: Vec<_> = plan.runs.iter().collect();
        // Each run in the finish direction: a reversed run reversed again.
        let forward: Vec<_> = plan
            .runs
            .iter()
            .map(|run| {
                let mut run = run.clone();
                if run.moves[0].reversed {
                    run.reverse();
                }
                run
            })
            .collect();
        let placed_forward: Vec<_> = forward.iter().collect();
        // The old order: the areas in the order the finish first meets
        // them, then level (highest first), then finish order. A stable
        // sort of the plan order by that key.
        let mut first_meet: BTreeMap<u32, (usize, f64)> = BTreeMap::new();
        for run in &forward {
            let meet = (run.moves[0].finish_move, run.moves[0].t_start);
            let slot = first_meet.entry(run.area).or_insert(meet);
            if meet.0 < slot.0 || (meet.0 == slot.0 && meet.1 < slot.1) {
                *slot = meet;
            }
        }
        let meet_of = |area: u32| first_meet[&area];
        let mut old: Vec<_> = forward.iter().collect();
        old.sort_by(|a, b| {
            let (ma, mb) = (&a.moves[0], &b.moves[0]);
            let (fa, fb) = (meet_of(a.area), meet_of(b.area));
            fa.0.cmp(&fb.0)
                .then(fa.1.total_cmp(&fb.1))
                .then(b.level.cmp(&a.level))
                .then(ma.finish_move.cmp(&mb.finish_move))
                .then(ma.t_start.total_cmp(&mb.t_start))
        });
        eprintln!(
            "d {d} mm, cell {cell} mm, join {join:.2} mm: {} runs, {} areas, top level {}, \
             fed {:.1} mm, plan {secs:.2} s",
            plan.report.runs,
            plan.report.areas,
            plan.report.highest_level,
            plan.report.fed_length_mm
        );
        eprintln!("  finish order:   {}", hops(&old, join));
        eprintln!("  place, forward: {}", hops(&placed_forward, join));
        eprintln!("  place, zigzag:  {}", hops(&placed, join));
        // Task 4: the link stage of the session on the plan, before (the
        // cap is the area join, the snapshot read) and after (the cap is
        // the larger of the dial and the join, the live read). A raster
        // states its dial at 0 by default, so its cap stays the join; the
        // last row takes the 40 mm dial of a per-island Scallop tier.
        let extra = extra_cuts_toolpath(&plan, &params);
        for (name, cap, read) in [
            ("before (join, snapshot)", join, LinkStockRead::Snapshot),
            ("after (join, live)", join, LinkStockRead::LiveChain),
            (
                "after (40 mm, live)",
                join.max(40.0),
                LinkStockRead::LiveChain,
            ),
        ] {
            eprintln!(
                "  links {name:<24} {}",
                link_counts(&r, &tool, &extra, cap, read)
            );
        }
    }
}

/// The counts of the link stage of the session (`link_extra_cuts`) on the
/// extra cuts `extra` of the relief, with the cap `cap_mm` and the stock
/// read `read`. No kinematics: every link under the ceiling is kept.
fn link_counts(
    r: &Relief,
    tool: &TaperedBallEndmill,
    extra: &Toolpath,
    cap_mm: f64,
    read: LinkStockRead,
) -> String {
    let ceiling = rs_cam_core::compute::execute::link_ceiling_for(
        rs_cam_core::compute::catalog::OperationType::DropCutter,
        Some(&r.prior),
        tool,
        RELIEF_TOP,
        RELIEF_TOP,
        None,
    );
    let stage = FinishingLinkStage {
        hookup_distance: cap_mm,
        link_ceiling: ceiling,
        boundary: None,
        link_kinematics: None,
    };
    let mut relink = stage.params(&LinkGeometry {
        stock_to_leave: 0.0,
        sampling: r.prior.z_grid.cell_size,
        feed_rate: 1000.0,
        plunge_rate: 300.0,
        safe_z: SAFE_Z,
        link_tolerance: None,
    });
    relink.reorder = false;
    let t = std::time::Instant::now();
    let (linked, report) = relink_fragments_reading(
        AnnotatedToolpath::new(extra.clone()),
        &r.mesh,
        &r.index,
        tool,
        &relink,
        None,
        read,
    );
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let moves = linked
        .reconcile(&mut ReconcileSet::empty())
        .into_inner()
        .toolpath
        .moves;
    let retracts = moves
        .iter()
        .filter(|m| m.move_type == MoveType::Rapid && m.intent == MoveIntent::Retract)
        .count();
    let (mut plunges, mut link_plunges, mut plunge_mm) = (0_usize, 0_usize, 0.0_f64);
    for (i, m) in moves.iter().enumerate().skip(1) {
        if m.intent != MoveIntent::EntryPlunge || m.move_type == MoveType::Rapid {
            continue;
        }
        plunges += 1;
        plunge_mm += (moves[i - 1].target - m.target).norm();
        if moves[i - 1].intent == MoveIntent::Linking && moves[i - 1].move_type != MoveType::Rapid {
            link_plunges += 1;
        }
    }
    format!(
        "{retracts} retracts, {plunges} plunges ({link_plunges} link landings, {plunge_mm:.1} mm), \
         {} links, {} too far, link {ms:.0} ms",
        report.surface_links, report.too_far
    )
}

// ── Sentries ────────────────────────────────────────────────────────────

/// P-SAME: the pruned query gives the same bits as the unpruned one, for
/// the flat end mill, the ball and the R1 tapered ball, at every kernel
/// sample point of the relief finish and 2 mm over and under it, at a
/// point in air, a point deep in the stock, a point off the grid and a
/// point in part on the grid.
#[test]
fn p_same_the_pruned_query_gives_the_same_bits() {
    let r = relief(0.2);
    let flat = FlatEndmill::new(6.0, 20.0);
    let ball = BallEndmill::new(3.0, 20.0);
    let taper = tapered_ball();
    let cell = r.prior.z_grid.cell_size;
    let mut points: Vec<P3> = Vec::new();
    for index in fed_moves(&r.finish) {
        for (p, _, sample) in lattice_points(&r.finish, index, 0.0, 1.0, 0.0, cell) {
            if !sample {
                continue;
            }
            for dz in [-2.0, 0.0, 2.0] {
                points.push(P3::new(p.x, p.y, p.z + dz));
            }
        }
    }
    points.push(P3::new(45.0, 45.0, 30.0)); // in air
    points.push(P3::new(45.0, 45.0, 1.0)); // deep in the stock
    points.push(P3::new(-40.0, 45.0, 4.0)); // off the grid
    points.push(P3::new(WINDOW.0 - 1.0, 45.0, 4.0)); // in part on the grid
    let mut nonzero = 0_usize;
    let (mut pruned_cells, mut full_cells) = (0_usize, 0_usize);
    for (name, tool) in [
        ("flat 6", &flat as &dyn MillingCutter),
        ("ball 3", &ball),
        ("tapered R1", &taper),
    ] {
        let table = lut(tool);
        let probe = LayerProbe::new(&r.prior, &table);
        for &p in &points {
            let a = r.prior.standing_layer_mm(p, &table);
            let b = probe.layer_mm(p);
            assert_eq!(a.to_bits(), b.to_bits(), "{name} at {p:?}: {a} against {b}");
            if a > 0.0 {
                nonzero += 1;
            }
            let (pc, fc) = probe.scan_cells(p);
            pruned_cells += pc;
            full_cells += fc;
        }
    }
    assert!(nonzero > points.len(), "the set must hold real readings");
    assert!(
        pruned_cells < full_cells,
        "the prune must remove work: {pruned_cells} of {full_cells} cells"
    );
}

/// S-SLOPE: see the module docs.
#[test]
fn s_slope_the_rule_holds_on_a_slope() {
    let taper = tapered_ball();
    let ball = BallEndmill::new(3.0, 20.0);
    for slope in [0.25_f64, 0.577, 1.0] {
        for (name, tool) in [
            ("ball 3", &ball as &dyn MillingCutter),
            ("tapered R1", &taper),
        ] {
            let prior = block(SENTRY_CELL);
            let eps = level_epsilon_mm(&prior);
            let finish = slope_finish(slope);
            let p = plan(&finish, &prior, tool);
            assert!(
                p.report.highest_level >= 1,
                "{name} slope {slope}: no extra cut"
            );
            let gap = between_gap(tool, SENTRY_CELL);
            for cut in [Cut::Points, Cut::Swept] {
                let w = rule_check(&prior, &finish, &p, tool, cut);
                assert!(
                    w.at_sample <= eps && w.between <= eps + gap && w.entry <= D_MM + eps,
                    "{name} slope {slope}, {cut:?} (G {gap}): {w:?}"
                );
            }
        }
    }
}

/// S-RELIEF: see the module docs. The lifted run ends stay on the finish.
#[test]
fn s_relief_the_rule_holds_on_a_real_relief() {
    let r = relief(SENTRY_CELL);
    let taper = tapered_ball();
    let eps = level_epsilon_mm(&r.prior);
    let p = plan(&r.finish, &r.prior, &taper);
    assert!(
        p.report.highest_level >= 2,
        "the relief must need levels: {:?}",
        p.report
    );
    for run in &p.runs {
        for m in &run.moves {
            for (t, lifted) in [(m.t_at_start(), m.start), (m.t_at_end(), m.end)] {
                let q = finish_point_at(&r.finish, m.finish_move, t).expect("on the finish");
                assert_eq!((lifted.x, lifted.y), (q.x, q.y));
                assert!((lifted.z - (q.z + run.lift_mm)).abs() < 1e-9);
            }
        }
    }
    let gap = between_gap(&taper, SENTRY_CELL);
    let w = rule_check(&r.prior, &r.finish, &p, &taper, Cut::Points);
    assert!(
        w.at_sample <= eps && w.between <= eps + gap && w.entry <= D_MM + eps,
        "the relief, point stamps (G {gap}): {w:?}"
    );
}
