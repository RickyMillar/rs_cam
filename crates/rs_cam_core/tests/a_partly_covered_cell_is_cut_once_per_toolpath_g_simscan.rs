//! G-SIMSCAN F4 / F5 (2026-12-08): sentries. A cell that many stamps of one
//! toolpath cover in part is cut once, to the area-mean height of the union
//! of the sub-samples they cover, from the cell top at the start of the
//! toolpath (`stamping::cut_cell`), and not once per stamp.
//!
//! Before the fix each stamp blended the cell again (`ray_blend_above`), so
//! `n` stamps left `(1 - f)^n` of the slice: a flat slot cut in 0.2 mm moves
//! at a 0.4 mm cell moved each wall out by 0.185 mm (G-SIMSCAN F4), and the
//! playback stock and the metric stock differed by up to 2.6 mm (F5),
//! because the two routes slice a move into a different number of stamps.
//!
//! Run: `cargo test -p rs_cam_core -q --test a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter};
use rs_cam_core::toolpath::Toolpath;

const SAFE_Z: f64 = 30.0;
/// The Y of the level line.
const LINE_Y: f64 = 10.1;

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

/// A block X 0..30, Y 0..20, Z -10..0.
fn block(cell: f64) -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -10.0),
        max: P3::new(30.0, 20.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, cell)
}

/// A level line along X at Y 10.1, Z `z`, from X 5 to X 25, in moves of
/// `seg` mm; `passes` times, back and forth. Y 10.1, not 10: a D6 wall then
/// lies inside a 0.4 mm cell (75 % covered), not on a cell edge, so the
/// rim cells are partly covered.
fn level_line(z: f64, seg: f64, passes: usize) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(5.0, LINE_Y, SAFE_Z));
    tp.feed_to(P3::new(5.0, LINE_Y, z), 300.0);
    let n = (20.0 / seg).round().max(1.0) as usize;
    for p in 0..passes {
        for k in 1..=n {
            let f = k as f64 / n as f64;
            let x = if p % 2 == 0 {
                5.0 + 20.0 * f
            } else {
                25.0 - 20.0 * f
            };
            tp.feed_to(P3::new(x, LINE_Y, z), 1000.0);
        }
    }
    tp.final_retract(SAFE_Z);
    tp
}

/// The bits of every Z ray.
fn ray_bits(stock: &TriDexelStock) -> Vec<Vec<(u32, u32)>> {
    stock
        .z_grid
        .rays()
        .map(|r| {
            r.iter()
                .map(|s| (s.enter.to_bits(), s.exit.to_bits()))
                .collect()
        })
        .collect()
}

/// The count of cells whose rays differ, and the largest top difference.
fn compare(a: &TriDexelStock, b: &TriDexelStock) -> (usize, f64) {
    let (ga, gb) = (&a.z_grid, &b.z_grid);
    let mut cells = 0;
    let mut worst = 0.0_f64;
    for row in 0..ga.rows {
        for col in 0..ga.cols {
            let ta = ga.top_z_at(row, col).map_or(f64::NAN, f64::from);
            let tb = gb.top_z_at(row, col).map_or(f64::NAN, f64::from);
            if ta.to_bits() != tb.to_bits() {
                cells += 1;
                worst = worst.max((ta - tb).abs());
            }
        }
    }
    (cells, worst)
}

/// One toolpath that runs the same level line twice writes the bits of one
/// run, on every route, for a flat and a ball end mill (F4: idempotence).
#[test]
fn a_second_pass_over_the_same_line_changes_no_bit() {
    let flat = FlatEndmill::new(6.0, 25.0);
    let ball = BallEndmill::new(6.0, 25.0);
    let tools: [(&str, &dyn MillingCutter); 2] = [("flat D6", &flat), ("ball D6", &ball)];
    let mut failures = Vec::new();
    for (name, cutter) in tools {
        for route in ROUTES {
            let mut once = block(0.4);
            simulate(&mut once, &level_line(-1.0, 1.0, 1), cutter, route);
            let mut twice = block(0.4);
            simulate(&mut twice, &level_line(-1.0, 1.0, 2), cutter, route);
            if ray_bits(&once) != ray_bits(&twice) {
                let (cells, worst) = compare(&once, &twice);
                failures.push(format!(
                    "{name}, {route:?}: {cells} cells differ, worst {worst:.4} mm"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Two level lines in one toolpath, at Y 10.2 and 16.2 (a 5.9 mm stepover
/// of a D6 flat end mill), each cover half of the rim cell at Y 13.2 (cell
/// 0.4: the sub-sample rows 13.05 and 13.15 from the first line, 13.25 and
/// 13.35 from the second). Their union covers the cell, so the cell is cut
/// to the floor, on every route (F4: union, not the largest single cover).
/// The largest single cover leaves half the slice: -0.5 mm.
#[test]
fn two_stamps_that_cover_two_halves_of_a_cell_clear_it() {
    let flat = FlatEndmill::new(6.0, 25.0);
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(5.0, 10.2, SAFE_Z));
    tp.feed_to(P3::new(5.0, 10.2, -1.0), 300.0);
    tp.feed_to(P3::new(25.0, 10.2, -1.0), 1000.0);
    tp.feed_to(P3::new(25.0, 16.2, -1.0), 1000.0);
    tp.feed_to(P3::new(5.0, 16.2, -1.0), 1000.0);
    tp.final_retract(SAFE_Z);
    let mut failures = Vec::new();
    for route in ROUTES {
        let mut stock = block(0.4);
        simulate(&mut stock, &tp, &flat, route);
        let g = &stock.z_grid;
        let mut worst = f64::NEG_INFINITY;
        let mut cells = 0;
        for row in 0..g.rows {
            for col in 0..g.cols {
                let (x, y) = g.cell_to_world(row, col);
                if (y - 13.2).abs() > 1e-6 || !(9.0..=21.0).contains(&x) {
                    continue;
                }
                cells += 1;
                worst = worst.max(g.top_z_at(row, col).map_or(-10.0, f64::from));
            }
        }
        assert!(cells > 10, "{route:?}: the window holds {cells} cells");
        if worst > -1.0 + 1e-4 {
            failures.push(format!(
                "{route:?}: the cell row at Y 13.2 stands at {worst:.4} mm"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The removed cross-section of a level slot, mm^2: the mean over the steady
/// columns (X 9..21) of the sum over Y of the depth below the block top.
fn slot_section(stock: &TriDexelStock) -> f64 {
    let g = &stock.z_grid;
    let mut sum = 0.0;
    let mut columns = 0;
    for col in 0..g.cols {
        let (x, _) = g.cell_to_world(0, col);
        if !(9.0..=21.0).contains(&x) {
            continue;
        }
        let mut s = 0.0;
        for row in 0..g.rows {
            let top = g.top_z_at(row, col).map_or(-10.0, f64::from);
            s += (0.0 - top).max(0.0) * g.cell_size;
        }
        sum += s;
        columns += 1;
    }
    assert!(columns > 10, "the steady window holds {columns} columns");
    sum / f64::from(columns)
}

/// A flat D6 slot 1 mm deep at a 0.4 mm cell, as one move and as 0.2 mm
/// moves: the two sections agree, and both are the true 6 mm^2 within the
/// cell quantisation of the rims (F4: wall position).
///
/// Tolerances. Two cuts of one line agree to 0.01 mm^2 (G-SIMSCAN sentry 5;
/// it was 0.37 mm^2). The true section is `D * depth = 6 mm^2`; each rim
/// cell holds an area mean measured by a 4 x 4 sub-sample fan, so each wall
/// is off by at most half a sub-sample width (`cell / 8`) times the depth:
/// `2 * 0.4 / 8 * 1 = 0.1 mm^2`.
#[test]
fn a_slot_in_short_moves_keeps_its_walls() {
    let flat = FlatEndmill::new(6.0, 25.0);
    let mut failures = Vec::new();
    for route in ROUTES {
        let mut one = block(0.4);
        simulate(&mut one, &level_line(-1.0, 20.0, 1), &flat, route);
        let mut short = block(0.4);
        simulate(&mut short, &level_line(-1.0, 0.2, 1), &flat, route);
        let (a, b) = (slot_section(&one), slot_section(&short));
        if (a - b).abs() > 0.01 || (a - 6.0).abs() > 0.1 || (b - 6.0).abs() > 0.1 {
            failures.push(format!(
                "{route:?}: one move {a:.4} mm^2, 0.2 mm moves {b:.4} mm^2 (true 6)"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A mixed pass (level rows, a ramp, a plunge sliced by Z, short moves):
/// the playback stock and the metric stock agree (F5).
///
/// - Playback and `MetricAuto` (the two stocks of the product: the global
///   stock and `prior_stocks`) are bit-identical.
/// - `PerStamp` and `WholeToolpath` slice a ramp into short Z subsegments,
///   and each subsegment reads its own cutter surface over a cell, so the
///   sub-sample levels can differ a little from those of the whole move.
///   Measured 2026-12-08: 1181 cells, worst 0.038 mm. The bound, one
///   sub-sample (1/16) of the deepest cut (5 mm here, 0.3125 mm), is not an
///   accuracy claim: it catches the F5 class (2.6 mm before the fix) and
///   leaves room for the slicing.
#[test]
#[expect(clippy::print_stderr, reason = "the agreement table is the output")]
fn the_playback_stock_and_the_metric_stock_agree() {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(4.0, 4.0, SAFE_Z));
    tp.feed_to(P3::new(4.0, 4.0, -1.5), 300.0);
    for i in 0..5 {
        let y = 4.0 + 2.5 * i as f64;
        let (x0, x1) = if i % 2 == 0 { (4.0, 26.0) } else { (26.0, 4.0) };
        tp.feed_to(P3::new(x0, y, -1.5), 900.0);
        let n = 60;
        for k in 1..=n {
            let x = x0 + (x1 - x0) * k as f64 / n as f64;
            tp.feed_to(P3::new(x, y, -1.5), 1200.0);
        }
    }
    tp.feed_to(P3::new(8.0, 16.0, -1.0), 600.0);
    tp.feed_to(P3::new(22.0, 16.0, -3.0), 600.0);
    tp.feed_to(P3::new(22.0, 16.0, -5.0), 200.0);
    tp.final_retract(SAFE_Z);
    let flat = FlatEndmill::new(6.0, 25.0);
    let mut playback = block(0.25);
    simulate(&mut playback, &tp, &flat, Route::Playback);
    let mut failures = Vec::new();
    for route in [
        Route::MetricAuto,
        Route::MetricPerStamp,
        Route::MetricWholePath,
    ] {
        let mut metric = block(0.25);
        simulate(&mut metric, &tp, &flat, route);
        let (cells, worst) = compare(&playback, &metric);
        eprintln!("Playback against {route:?}: {cells} cells differ, worst {worst:.5} mm");
        let allowed = match route {
            Route::MetricAuto => ray_bits(&playback) == ray_bits(&metric),
            Route::Playback | Route::MetricPerStamp | Route::MetricWholePath => worst <= 5.0 / 16.0,
        };
        if !allowed {
            failures.push(format!(
                "{route:?}: {cells} cells differ, worst {worst:.5} mm"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The raster of the replay-record test: the first `passes` passes, 1 mm
/// apart, along X from 5 to 25 at Z -1, back and forth.
fn raster(passes: u32) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(5.0, 4.0, SAFE_Z));
    tp.feed_to(P3::new(5.0, 4.0, -1.0), 300.0);
    for pass in 0..passes {
        let y = 4.0 + f64::from(pass);
        let (from, to) = if pass % 2 == 0 {
            (5.0, 25.0)
        } else {
            (25.0, 5.0)
        };
        tp.feed_to(P3::new(from, y, -1.0), 1000.0);
        tp.feed_to(P3::new(to, y, -1.0), 1000.0);
    }
    tp.final_retract(SAFE_Z);
    tp
}

/// The slots in use over all level pools of a playback stock.
fn live_slots(stock: &TriDexelStock) -> usize {
    stock.z_grid.toolpath_pools.iter().map(|p| p.live()).sum()
}

/// G-SIMSCAN F4, the memory of the replay record (2026-12-09). A raster cuts
/// a patch in passes 1 mm apart with a D6 end mill at a 0.4 mm cell. The
/// edge of each pass cuts a row of cells in part, and the next pass cuts
/// them in full. A cell whose 16 levels become equal gives its slot back
/// (`stock::dexel::LevelPool`), so the pool holds the cells at the edge of
/// the cut, not each cell that an edge touched. Without the release, about
/// every cut cell keeps a 64 B slot to the end of the toolpath. The metric
/// walk releases its whole record when it ends; only the playback stock
/// keeps one, for the scrub.
///
/// Item T (2026-12-10): the peak is the largest live slot count at the end
/// of each prefix of the raster (1 to 13 passes, each on a fresh stock). A
/// live count is a property of the cut: it does not depend on the band
/// partition. The sum of the per-pool `high_water()` peaks does: with one
/// row per band it reaches the count of cells ever cut in part, release or
/// no release. It stays in the message only.
#[test]
#[expect(
    clippy::print_stderr,
    reason = "the live count per prefix is the output"
)]
fn the_replay_record_holds_only_the_edge_of_the_cut() {
    const PASSES: u32 = 13;
    let tp = raster(PASSES);
    let flat = FlatEndmill::new(6.0, 25.0);

    let mut playback = block(0.4);
    simulate(&mut playback, &tp, &flat, Route::Playback);
    let grid = &playback.z_grid;
    let cut_cells = (0..grid.rows)
        .flat_map(|row| (0..grid.cols).map(move |col| (row, col)))
        .filter(|&(row, col)| grid.top_z_at(row, col).is_some_and(|z| z < -1e-3))
        .count();
    let pool_peak_sum: usize = grid.toolpath_pools.iter().map(|p| p.high_water()).sum();
    let live = live_slots(&playback);
    let prefix_live: Vec<usize> = (1..=PASSES)
        .map(|passes| {
            let mut stock = block(0.4);
            simulate(&mut stock, &raster(passes), &flat, Route::Playback);
            live_slots(&stock)
        })
        .collect();
    let peak_live = prefix_live.iter().copied().max().unwrap_or(0);
    eprintln!(
        "cut cells {cut_cells}; live per prefix {prefix_live:?}; live at the end {live}; \
         sum of per-pool peaks {pool_peak_sum} (depends on BAND_ROWS)"
    );
    // Measured 2026-12-10 on 2926 cut cells, equal at BAND_ROWS 4 and 8:
    // live per prefix 38, 100, 48, 110, 58, 120, 68, 130, 78, 140, 88, 150,
    // 98 (peak 150, 98 at the end). The sum of per-pool peaks was 435 at 4
    // rows and 319 at 8. Without the release: 57 .. 669 per prefix, peak 669
    // and 669 at the end; both bounds then fail.
    assert!(
        cut_cells > 2000 && peak_live * 7 <= cut_cells && live * 20 <= cut_cells,
        "peak live {peak_live} (per prefix {prefix_live:?}), {live} live at the end, \
         for {cut_cells} cut cells (sum of per-pool peaks {pool_peak_sum}: depends on BAND_ROWS)"
    );

    for route in [
        Route::MetricAuto,
        Route::MetricPerStamp,
        Route::MetricWholePath,
    ] {
        let mut metric = block(0.4);
        simulate(&mut metric, &tp, &flat, route);
        assert!(
            metric.z_grid.toolpath_cells.is_empty() && metric.z_grid.toolpath_pools.is_empty(),
            "{route:?}: the metric walk keeps its replay record"
        );
    }
}
