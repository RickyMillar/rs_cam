//! G-ADAPTWALLDOTS — 2D Adaptive feeds along a wall. It does not drill the
//! wall point by point.
//!
//! # The defect this file pins (row 29)
//!
//! The residue mop tries a keep-down feed link to each wood cell at a wall.
//! Two f64 roundings refused the link. The planner read the end of the link
//! on the lattice, where the line of a LOW wall fell into the column
//! outside the region. At other places the cell on the wall lay 4e-16 mm
//! farther than R from each place where the cutter can stand. The mop then
//! made a retract, a rapid and a plunge for each cell, or gave the cell up
//! (`planning/cut_safety_review_2026-12-23/design_29_wall_dots.md`).
//!
//! # The claims
//!
//! They read the EMITTED program. A **dot** is a plunge to the floor and a
//! retract with no XY feed between them.
//!
//! 1. An 18 x 17 mm pocket has at each place no more dots than at (5, 5).
//!    The lattice starts at the corner of the region, so only the f64
//!    rounding differs between the places.
//!    A 30 x 25 mm pocket with an 8 mm bit is read at a place where the
//!    lattice puts the line of the low wall one ulp OUTSIDE the region: a
//!    link along that wall touches the ring and does not cross it.
//! 2. The same with a wall at X 0, at Y 0 and at both.
//! 3. No place keeps more wood than (5, 5), in the area that the cutter can
//!    reach and the planner lattice can see. A strip narrower than one cell
//!    at a HIGH wall holds no lattice point: that skin is not this defect,
//!    and the test prints it but does not count it. An L pocket and a
//!    6.35 mm cutter, at a place with the fault: no wood stays on a low
//!    wall ([`Wood::low_wall`]), and the pocket keeps no more wood than the
//!    planner of the base commit kept. The slivers in the corners differ
//!    between two plans, so the test does not compare two places here.
//! 4. Each keep-down link of these programs holds the pass load. The oracle
//!    is the session simulation of the emitted path, not the planner.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(clippy::print_stderr, reason = "The measured numbers ARE the record.")]

mod common;

use std::sync::atomic::AtomicBool;

use common::k5_cases::export;
use common::session::{polygon_model, single_op_session_with};
use common::tools::endmill_tool_config;
use rs_cam_core::adaptive::pass_engagement_limit;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::AdaptiveConfig;
use rs_cam_core::geo::{P2, point_to_segment_distance};
use rs_cam_core::ops::adaptive_shared::radial_woc_fraction_from_leading_arc;
use rs_cam_core::polygon::{Polygon2, offset_polygon};
use rs_cam_core::session::{ProjectSession, SimulationOptions, SimulationResolution};
use rs_cam_core::toolpath::MoveIntent;

/// A cutter and its stepover (mm). The first is the fault job `q50.toml` of
/// the design, the second is `six635.toml`.
#[derive(Clone, Copy)]
struct Cutter {
    diameter: f64,
    stepover: f64,
}

const BIT_5: Cutter = Cutter {
    diameter: 5.0,
    stepover: 2.0,
};
const BIT_8: Cutter = Cutter {
    diameter: 8.0,
    stepover: 3.2,
};
const BIT_635: Cutter = Cutter {
    diameter: 6.35,
    stepover: 1.2,
};

/// One pass to the floor (mm).
const DEPTH: f64 = 2.0;

/// The place that each other place is read against.
const GOOD: (f64, f64) = (5.0, 5.0);

/// Claim 1: places with a low wall that f64 rounds outside for a 5 mm bit.
const PLACES: [(f64, f64); 3] = [(12.0, 12.0), (50.0, 50.0), (60.0, 60.0)];

/// Claim 1 with [`BIT_8`]: the lattice line of the low wall is one ulp
/// outside the region.
const ULP_OUTSIDE: [(f64, f64); 2] = [(0.5, 0.5), (5.4, 5.4)];

/// Claim 2: a wall at zero, where the reach is 4e-16 mm short.
const AT_ZERO: [(f64, f64); 3] = [(0.0, 5.0), (5.0, 0.0), (0.0, 0.0)];

/// The low corner of the L pocket of the design (`six5.dxf`, pocket 3).
const L_FAULT: (f64, f64) = (140.0, 120.0);

/// The wood that the planner of the base commit `659e0e609` left in the L
/// pocket at [`L_FAULT`], in the cells of [`Wood::seen`]: 5.56 mm².
const L_BASE_WOOD: usize = 556;

/// Stock margin around the region, and stock height (mm).
const MARGIN: f64 = 10.0;
const STOCK_Z: f64 = 12.0;

/// Side of a cell that the swept area is read on (mm).
const CELL: f64 = 0.1;

/// The path tolerance of the operation (mm).
const TOLERANCE: f64 = 0.1;

/// The cell of the simulation of claim 4 (mm).
const SIM_CELL: f64 = 0.25;

/// The program prints three decimals.
const PRINT: f64 = 1e-3;

fn small((x, y): (f64, f64)) -> Polygon2 {
    Polygon2::rectangle(x, y, x + 18.0, y + 17.0)
}

fn l_pocket((x, y): (f64, f64)) -> Polygon2 {
    Polygon2::new(
        [
            (0.0, 0.0),
            (35.0, 0.0),
            (35.0, 12.0),
            (12.0, 12.0),
            (12.0, 30.0),
            (0.0, 30.0),
        ]
        .iter()
        .map(|&(dx, dy)| P2::new(x + dx, y + dy))
        .collect(),
    )
}

/// The least X and Y, and the most X and Y, of the exterior of `region`.
fn bounds(region: &Polygon2) -> (P2, P2) {
    let ring = &region.exterior;
    let fold =
        |f: fn(&P2) -> f64, g: fn(f64, f64) -> f64, from: f64| ring.iter().map(f).fold(from, g);
    (
        P2::new(
            fold(|p| p.x, f64::min, f64::INFINITY),
            fold(|p| p.y, f64::min, f64::INFINITY),
        ),
        P2::new(
            fold(|p| p.x, f64::max, f64::NEG_INFINITY),
            fold(|p| p.y, f64::max, f64::NEG_INFINITY),
        ),
    )
}

/// The generated job of one region. `corner` is the stock corner: the
/// program states XY from it.
struct Job {
    session: ProjectSession,
    corner: P2,
}

fn planned(region: &Polygon2, bit: Cutter) -> Job {
    let (low, high) = bounds(region);
    let corner = P2::new(low.x - MARGIN, low.y - MARGIN);
    let stock = StockConfig {
        x: high.x + MARGIN - corner.x,
        y: high.y + MARGIN - corner.y,
        z: Some(STOCK_Z),
        origin_x: corner.x,
        origin_y: corner.y,
        origin_z: -STOCK_Z,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let op = OperationConfig::Adaptive(AdaptiveConfig {
        floor: Floor::top(DEPTH),
        stepover: Some(bit.stepover),
        depth_per_pass: Some(DEPTH),
        tolerance: TOLERANCE,
        ..AdaptiveConfig::default()
    });
    let mut session = single_op_session_with(
        stock,
        endmill_tool_config(bit.diameter),
        polygon_model(vec![region.clone()], "region"),
        "adaptive",
        op,
        |cfg| {
            cfg.dressups.entry_style = DressupEntryStyle::None;
            cfg.dressups.arc_fitting = None;
        },
    );
    session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the plan of the region");
    Job { session, corner }
}

/// The cuts of a program at the floor, and its cycles.
#[derive(Default)]
struct Program {
    /// The `G1` moves that end at the floor, in the frame of the region. A
    /// plunge is a segment of no length: the cutter clears the disc.
    cuts: Vec<(P2, P2)>,
    /// Plunges to the floor.
    cycles: usize,
    /// Plunges to the floor that a retract follows with no XY feed between.
    dots: usize,
}

fn read_program(job: &Job) -> Program {
    let gcode = export(&job.session).gcode;
    let mut at = [f64::NAN; 3];
    let mut out = Program::default();
    // The XY feed at the floor since the last plunge, while the cutter is down.
    let mut down: Option<f64> = None;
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
        if !at_floor(z1) {
            if down.take() == Some(0.0) {
                out.dots += 1;
            }
            continue;
        }
        assert!(feed, "a rapid runs at the floor: {line}");
        let world = |x: f64, y: f64| P2::new(x + job.corner.x, y + job.corner.y);
        let end = world(x1, y1);
        let start = if at_floor(z0) { world(x0, y0) } else { end };
        match down.as_mut() {
            Some(run) => *run += (x1 - x0).hypot(y1 - y0),
            None => {
                out.cycles += 1;
                down = Some(0.0);
            }
        }
        out.cuts.push((start, end));
    }
    out
}

/// Reachable cells that no cut sweeps ([`wood`]).
#[derive(Clone, Copy, Default)]
struct Wood {
    /// Cells with a lattice point of the planner at or above them.
    seen: usize,
    /// Cells between the last lattice line and a high wall.
    skin: usize,
    /// The cells of `seen` less than one planner cell from the low X wall or
    /// the low Y wall, and more than R from each corner of the region. The
    /// cutter can sweep each of them: only a corner holds a sliver.
    low_wall: usize,
}

/// The cells ([`CELL`] x [`CELL`]) of `region` that a cutter of `radius` can reach and that
/// no floor cut sweeps. The raster starts at the corner of the region, so it
/// reads the same points at each place. A point is in the reach when it is
/// inside the region inset by R, or at most R from it. The reach gives up
/// [`PRINT`], so the last printed digit does not count as wood.
fn wood(region: &Polygon2, radius: f64, cuts: &[(P2, P2)]) -> Wood {
    let centres = offset_polygon(region, radius);
    let (low, high) = bounds(region);
    let count = |span: f64| (span / CELL).round() as usize;
    // The planner cell, and the first lattice coordinate at or above `v`.
    let cell = planner_cell(radius);
    let next = |v: f64, from: f64| from + ((v - from) / cell).ceil() * cell;
    let mut wood = Wood::default();
    for row in 0..count(high.y - low.y) {
        for col in 0..count(high.x - low.x) {
            let p = P2::new(
                low.x + (col as f64 + 0.5) * CELL,
                low.y + (row as f64 + 0.5) * CELL,
            );
            if !region.contains_point(&p) {
                continue;
            }
            let reached = centres
                .iter()
                .any(|c| c.contains_point(&p) || c.distance_to_boundary(&p) <= radius - PRINT);
            if !reached
                || cuts
                    .iter()
                    .any(|(a, b)| point_to_segment_distance(&p, a, b) <= radius)
            {
                continue;
            }
            if region.contains_point(&P2::new(next(p.x, low.x), next(p.y, low.y))) {
                wood.seen += 1;
                let at_low_wall = (p.x - low.x).min(p.y - low.y) < cell;
                if at_low_wall
                    && region
                        .exterior
                        .iter()
                        .all(|c| (c.x - p.x).hypot(c.y - p.y) > radius)
                {
                    wood.low_wall += 1;
                }
            } else {
                wood.skin += 1;
            }
        }
    }
    wood
}

/// The planner cell of a cutter: `max(R / 6, tolerance)`
/// (`adaptive::path::planner_cell_size`).
fn planner_cell(radius: f64) -> f64 {
    (radius / 6.0).max(TOLERANCE)
}

/// The area of `cells` cells of [`wood`] (mm²).
fn mm2(cells: usize) -> f64 {
    cells as f64 * CELL * CELL
}

/// What the program of one place does.
struct Reading {
    dots: usize,
    /// [`Wood::seen`].
    wood: usize,
    /// [`Wood::low_wall`].
    low_wall: usize,
}

fn read(name: &str, region: &Polygon2, bit: Cutter) -> Reading {
    let program = read_program(&planned(region, bit));
    let left = wood(region, bit.diameter / 2.0, &program.cuts);
    eprintln!(
        "{name}: {} cycles, {} dots, {:.2} mm² of wood stays ({:.2} on a low wall), and {:.2} mm² of skin",
        program.cycles,
        program.dots,
        mm2(left.seen),
        mm2(left.low_wall),
        mm2(left.skin)
    );
    Reading {
        dots: program.dots,
        wood: left.seen,
        low_wall: left.low_wall,
    }
}

/// The small pocket at each place of `places`, and at [`GOOD`].
fn at_places(places: &[(f64, f64)]) -> (Reading, Vec<(String, Reading)>) {
    let one = |at: (f64, f64)| read(&format!("small at {at:?}"), &small(at), BIT_5);
    (
        one(GOOD),
        places
            .iter()
            .map(|&at| (format!("{at:?}"), one(at)))
            .collect(),
    )
}

#[track_caller]
fn assert_no_more_dots(places: &[(f64, f64)]) {
    let (good, others) = at_places(places);
    let more: Vec<String> = others
        .iter()
        .filter(|(_, r)| r.dots > good.dots)
        .map(|(at, r)| format!("{at}: {} dots", r.dots))
        .collect();
    assert!(
        more.is_empty(),
        "at {GOOD:?} the program drills {} dots, and more at:\n{}",
        good.dots,
        more.join("\n")
    );
}

/// Claim 1.
#[test]
fn a_wall_is_not_drilled_at_any_place() {
    assert_no_more_dots(&PLACES);
}

/// Claim 1, the wall line one ulp outside the region.
#[test]
fn a_wall_line_one_ulp_outside_is_not_drilled() {
    let one = |at: (f64, f64)| {
        let region = Polygon2::rectangle(at.0, at.1, at.0 + 30.0, at.1 + 25.0);
        read(&format!("30 x 25 at {at:?}"), &region, BIT_8)
    };
    let good = one(GOOD);
    let radius = BIT_8.diameter / 2.0;
    let cell = planner_cell(radius);
    for at in ULP_OUTSIDE {
        // The lattice starts one cell before the corner: the line of the
        // low wall is column 7.
        let line = (at.0 - cell) + 7.0 * cell;
        assert!(line < at.0 + radius, "the fixture must hold the rounding");
        let place = one(at);
        assert!(
            place.dots <= good.dots && place.wood <= good.wood,
            "at {at:?} {} dots and {:.2} mm² of wood, at {GOOD:?} {} and {:.2}",
            place.dots,
            mm2(place.wood),
            good.dots,
            mm2(good.wood)
        );
    }
}

/// Claim 2.
#[test]
fn a_wall_at_zero_is_not_drilled() {
    assert_no_more_dots(&AT_ZERO);
}

/// Claim 3, the small pocket.
#[test]
fn no_place_keeps_more_wood() {
    let (good, others) = at_places(&[PLACES, AT_ZERO].concat());
    let more: Vec<String> = others
        .iter()
        .filter(|(_, r)| r.wood > good.wood)
        .map(|(at, r)| format!("{at}: {:.2} mm²", mm2(r.wood)))
        .collect();
    assert!(
        more.is_empty(),
        "at {GOOD:?} {:.2} mm² of wood stays, and more at:\n{}",
        mm2(good.wood),
        more.join("\n")
    );
}

/// Claim 3, the L pocket with a 6.35 mm bit.
#[test]
fn an_l_pocket_keeps_no_wood_that_the_rounding_hid() {
    let fault = read("L with the fault", &l_pocket(L_FAULT), BIT_635);
    assert_eq!(
        fault.low_wall,
        0,
        "{:.2} mm² stays on a low wall at {L_FAULT:?}",
        mm2(fault.low_wall)
    );
    assert!(
        fault.wood <= L_BASE_WOOD,
        "{:.2} mm² stays, and {:.2} mm² on the base commit",
        mm2(fault.wood),
        mm2(L_BASE_WOOD)
    );
}

/// What the simulator can read above the planner on the same cut, as a
/// fraction of the diameter: one planner cell (`max(R / 6, tolerance)`),
/// one simulation cell, and the path tolerance. The derivation is the doc of
/// `common::adaptive_islands::discretisation_tolerance`.
fn discretisation(bit: Cutter) -> f64 {
    (planner_cell(bit.diameter / 2.0) + SIM_CELL + TOLERANCE) / bit.diameter
}

/// Claim 4.
#[test]
fn each_keep_down_link_holds_the_pass_load() {
    let mut over = Vec::new();
    let mut links = 0_usize;
    let mut jobs: Vec<(String, Polygon2, Cutter)> = [[GOOD].as_slice(), &PLACES, &AT_ZERO]
        .concat()
        .into_iter()
        .map(|at| (format!("small at {at:?}"), small(at), BIT_5))
        .collect();
    jobs.push(("L with the fault".to_owned(), l_pocket(L_FAULT), BIT_635));
    for (name, region, bit) in jobs {
        let mut job = planned(&region, bit);
        let options = SimulationOptions {
            resolution: SimulationResolution::Fixed(SIM_CELL),
            skip_ids: Vec::new(),
            use_predicted_feed_in_gates: false,
            adaptive_feed_modulation: false,
            modulation_strategy:
                rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
            modulation_feed_scale: 1.0,
        };
        job.session
            .run_simulation(
                &options,
                &AtomicBool::new(false),
                &rs_cam_core::budget::MemoryRoom::UNLIMITED,
            )
            .expect("the simulation");
        let trace = job
            .session
            .simulation_result()
            .and_then(|s| s.cut_trace.as_deref())
            .expect("a cut trace");
        let limit = radial_woc_fraction_from_leading_arc(pass_engagement_limit(
            bit.stepover,
            bit.diameter / 2.0,
        ));
        let bound = limit + discretisation(bit);
        let mut peak = 0.0_f64;
        for sample in &trace.samples {
            if sample.source_intent == Some(MoveIntent::Linking) {
                links += 1;
                peak = peak.max(sample.engagement.radial_woc_fraction);
            }
        }
        eprintln!("{name}: the peak link load is {peak:.4}, the bound is {bound:.4}");
        if peak > bound {
            over.push(format!("{name}: {peak:.4} above {bound:.4}"));
        }
    }
    assert!(links > 0, "no keep-down link: the fixture tests nothing");
    assert!(over.is_empty(), "a link ploughs:\n{}", over.join("\n"));
}
