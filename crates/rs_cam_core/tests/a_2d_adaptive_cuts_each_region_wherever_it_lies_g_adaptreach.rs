//! G-ADAPTREACH — 2D Adaptive cuts each region, at each place on the bed.
//!
//! # The defect this file pins (A-3)
//!
//! The planner starts its first search for material at XY zero. The search
//! stopped at 1.5 x the size of the region grid. A region that lies farther
//! from XY zero than that gave no move at all. Beside a region that was cut,
//! the operation said "Done" and nothing named the loss. Alone, the
//! operation refused (`GeneratedEmpty`)
//! (`planning/cut_safety_review_2026-12-23/design_7_8_clearing_2d.md`, S1).
//!
//! # The claims
//!
//! They read the EMITTED program: the `G1` moves at the floor and the area
//! that the cutter sweeps along them.
//!
//! 1. An 18 x 17 mm pocket at X 0, 30, 100 and -80, and the same in Y: the
//!    program cuts all of the area that the cutter can reach.
//! 2. A 40 x 40 mm and an 18 x 17 mm region in one operation: it cuts both.
//! 3. A program that leaves a region says so. When a region of claims 1 and
//!    2 stays, `geom.standing_material` states its area, and the program
//!    holds the WARNING line. When no region stays, there is no such line.
//!    With the limit back in the search, this arm is green while the finding
//!    is there and red without it.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(clippy::print_stderr, reason = "The measured numbers ARE the record.")]

mod common;

use std::sync::atomic::AtomicBool;

use common::k5_cases::{export, export_names};
use common::session::{polygon_model, single_op_session_with};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::AdaptiveConfig;
use rs_cam_core::diagnostics::ids;
use rs_cam_core::geo::P2;
use rs_cam_core::polygon::{Polygon2, offset_polygon};
use rs_cam_core::session::ProjectSession;

/// The values of the fault job (`q50.toml` of the design): the cutter, the
/// stepover, and one pass to the floor (mm).
const TOOL_D: f64 = 5.0;
const TOOL_R: f64 = TOOL_D / 2.0;
const STEPOVER: f64 = 2.0;
const DEPTH: f64 = 2.0;

/// The small region and the large region of the fault job (mm).
const SMALL: (f64, f64) = (18.0, 17.0);
const LARGE: (f64, f64) = (40.0, 40.0);

/// The X (then the Y) of the small region alone (mm). XY zero is outside
/// each one but the first.
const PLACES: [f64; 4] = [0.0, 30.0, 100.0, -80.0];

/// The X of the small region beside the large one (mm).
const BESIDE: f64 = 50.0;

/// Stock margin around the regions, and stock height (mm).
const MARGIN: f64 = 10.0;
const STOCK_Z: f64 = 12.0;

/// Side of a cell that the swept area is read on (mm).
const CELL: f64 = 0.25;

/// The path tolerance of the operation (mm): the cutter leaves a skin of
/// this order at the wall, at each place.
const TOLERANCE: f64 = 0.1;

/// The program prints three decimals.
const PRINT: f64 = 1e-3;

fn region(x: f64, y: f64, (w, h): (f64, f64)) -> Polygon2 {
    Polygon2::rectangle(x, y, x + w, y + h)
}

/// The jobs of claim 1: a name, and the one region.
fn alone() -> Vec<(String, Vec<Polygon2>)> {
    PLACES
        .iter()
        .flat_map(|&at| {
            [
                (format!("small at X{at}"), vec![region(at, 0.0, SMALL)]),
                (format!("small at Y{at}"), vec![region(0.0, at, SMALL)]),
            ]
        })
        .collect()
}

/// The job of claim 2.
fn both() -> (String, Vec<Polygon2>) {
    (
        "large and small".to_owned(),
        vec![region(0.0, 0.0, LARGE), region(BESIDE, 0.0, SMALL)],
    )
}

/// One generated job. `corner` is the stock corner: the program states XY
/// from it.
struct Job {
    session: ProjectSession,
    corner: P2,
}

/// `Err` is the refusal of the generator: no program, and a loud text.
fn planned(regions: &[Polygon2]) -> Result<Job, String> {
    let corners = || regions.iter().flat_map(|r| r.exterior.iter());
    let low = |f: fn(&P2) -> f64| corners().map(f).fold(f64::INFINITY, f64::min) - MARGIN;
    let high = |f: fn(&P2) -> f64| corners().map(f).fold(f64::NEG_INFINITY, f64::max) + MARGIN;
    let (x0, y0) = (low(|p| p.x), low(|p| p.y));
    let stock = StockConfig {
        x: high(|p| p.x) - x0,
        y: high(|p| p.y) - y0,
        z: Some(STOCK_Z),
        origin_x: x0,
        origin_y: y0,
        origin_z: -STOCK_Z,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let op = OperationConfig::Adaptive(AdaptiveConfig {
        floor: Floor::top(DEPTH),
        stepover: Some(STEPOVER),
        depth_per_pass: Some(DEPTH),
        tolerance: TOLERANCE,
        ..AdaptiveConfig::default()
    });
    let mut session = single_op_session_with(
        stock,
        endmill_tool_config(TOOL_D),
        polygon_model(regions.to_vec(), "regions"),
        "adaptive",
        op,
        |cfg| {
            cfg.dressups.entry_style = DressupEntryStyle::None;
            cfg.dressups.arc_fitting = None;
        },
    );
    let _ = session
        .generate_toolpath(0, &AtomicBool::new(false))
        .map_err(|refusal| refusal.to_string())?;
    Ok(Job {
        session,
        corner: P2::new(x0, y0),
    })
}

/// The segments of the `G1` moves of `gcode` that run at the floor, in the
/// frame of the regions. A plunge that ends at the floor is a segment of no
/// length: the cutter clears the disc below it.
fn floor_cuts(gcode: &str, corner: &P2) -> Vec<(P2, P2)> {
    let mut at = [f64::NAN; 3];
    let mut cuts = Vec::new();
    for line in gcode.lines() {
        let mut words = line.split_whitespace();
        let feed = match words.next() {
            Some("G0") => false,
            Some("G1") => true,
            Some("G2" | "G3") => panic!("the fixture has no arc move: {line}"),
            _ => continue,
        };
        let from = at;
        for word in words {
            for (value, axis) in at.iter_mut().zip(['X', 'Y', 'Z']) {
                if let Some(number) = word.strip_prefix(axis) {
                    *value = number.parse().expect("a number");
                }
            }
        }
        let ([x0, y0, z0], [x1, y1, z1]) = (from, at);
        let at_floor = |z: f64| z <= PRINT - DEPTH;
        if feed && at_floor(z1) {
            let world = |x: f64, y: f64| P2::new(x + corner.x, y + corner.y);
            let end = world(x1, y1);
            let start = if at_floor(z0) { world(x0, y0) } else { end };
            cuts.push((start, end));
        }
    }
    cuts
}

fn distance(p: &P2, (a, b): &(P2, P2)) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

/// The area (mm²) of `region` that the cutter can reach, and the part of it
/// that no floor cut sweeps. The reach is the inset by R, grown again by R
/// less one cell: the corner radius and the wall sliver are not in it.
fn reach_and_uncut(region: &Polygon2, cuts: &[(P2, P2)]) -> (f64, f64) {
    let reach: Vec<Polygon2> = offset_polygon(region, TOOL_R)
        .iter()
        .flat_map(|piece| offset_polygon(piece, CELL - TOOL_R))
        .collect();
    let low = region
        .exterior
        .iter()
        .fold(P2::new(f64::INFINITY, f64::INFINITY), |m, p| {
            P2::new(m.x.min(p.x), m.y.min(p.y))
        });
    let side = LARGE.0.max(LARGE.1);
    let count = (side / CELL).ceil() as usize;
    let (mut reached, mut uncut) = (0_usize, 0_usize);
    for row in 0..count {
        for col in 0..count {
            let p = P2::new(
                low.x + (col as f64 + 0.5) * CELL,
                low.y + (row as f64 + 0.5) * CELL,
            );
            if !reach.iter().any(|r| r.contains_point(&p)) {
                continue;
            }
            reached += 1;
            if !cuts
                .iter()
                .any(|cut| distance(&p, cut) <= TOOL_R + TOLERANCE)
            {
                uncut += 1;
            }
        }
    }
    let cell = CELL * CELL;
    (reached as f64 * cell, uncut as f64 * cell)
}

/// The regions of the program that keep wood, one text for each.
fn regions_that_stay(name: &str, regions: &[Polygon2], cuts: &[(P2, P2)]) -> Vec<String> {
    let mut stay = Vec::new();
    for (i, region) in regions.iter().enumerate() {
        let (reach, uncut) = reach_and_uncut(region, cuts);
        assert!(reach > 0.0, "{name}, region {i}: the cutter fits");
        let text = format!("{name}, region {i}: {uncut:.2} of {reach:.2} mm² stays");
        eprintln!("{text}");
        if uncut > 0.0 {
            stay.push(text);
        }
    }
    stay
}

#[track_caller]
fn assert_all_cut(jobs: &[(String, Vec<Polygon2>)]) {
    let stay: Vec<String> = jobs
        .iter()
        .flat_map(|(name, regions)| match planned(regions) {
            Ok(job) => {
                let cuts = floor_cuts(&export(&job.session).gcode, &job.corner);
                regions_that_stay(name, regions, &cuts)
            }
            Err(refusal) => vec![format!("{name}: no program: {refusal:.60}")],
        })
        .collect();
    assert!(stay.is_empty(), "wood stays:\n{}", stay.join("\n"));
}

/// Claim 1.
#[test]
fn a_small_pocket_is_cut_at_each_place() {
    assert_all_cut(&alone());
}

/// Claim 2.
#[test]
fn two_regions_of_one_operation_are_both_cut() {
    assert_all_cut(&[both()]);
}

/// Claim 3.
#[test]
fn a_program_that_leaves_a_region_says_so() {
    let mut wrong = Vec::new();
    for (name, regions) in alone().into_iter().chain([both()]) {
        let Ok(job) = planned(&regions) else {
            continue; // The refusal is loud, and there is no program.
        };
        let exported = export(&job.session);
        let cuts = floor_cuts(&exported.gcode, &job.corner);
        let stay = regions_that_stay(&name, &regions, &cuts);
        let result = job.session.result_at(0).expect("a result");
        let area = result.stats.truncated_core_mm2;
        let named = export_names(&exported, ids::GEOM_STANDING_MATERIAL);
        eprintln!("{name}: the finding is {area:?}, in the program: {named}");
        if (area.is_some(), named) != (!stay.is_empty(), !stay.is_empty()) {
            wrong.push(format!("{name}: finding {area:?}, named {named}, {stay:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "the finding and the cut disagree:\n{}",
        wrong.join("\n")
    );
}
