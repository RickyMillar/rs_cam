//! G-ADAPTENTRYWALL — 2D Adaptive goes down inside the walls of the pocket.
//!
//! # The defect this file pins (row 29, step D)
//!
//! When no point of the boundary walk is left, `find_entry_point` reads
//! lattice points around the wood that stays. It read the mask of the region
//! with a truncated coordinate. At some places f64 rounds the first column
//! past a HIGH wall down into the column before it, so that column read as
//! inside. The cutter then went down up to one planner cell past the wall:
//! 0.333 mm for a 4 mm bit, 1.4 mm for an 18 mm tool
//! (`planning/cut_safety_review_2026-12-23/fix_29d_report.md`).
//!
//! # The claim
//!
//! Each emitted move that ends below the stock top ends inside the region of
//! the tool centre: the pocket inset by R, exact, with [`TOLERANCE`]. The
//! regions are rectangles, so two ends inside keep the whole move inside.
//! The test reads the moves of the toolpath, not the G-code: the G-code
//! prints 0.001 mm.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(clippy::print_stderr, reason = "The measured numbers ARE the record.")]

mod common;

use common::session::{generate, polygon_model, single_op_session_with};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::AdaptiveConfig;
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact,
};
use rs_cam_core::geo::P2;
use rs_cam_core::polygon::{Polygon2, offset_polygon};
use rs_cam_core::toolpath::MoveType;

/// How far past the region a move may end (mm).
const TOLERANCE: f64 = 1e-6;

/// One pass to the floor (mm).
const DEPTH: f64 = 2.0;

/// Stock margin around the pocket, and stock height (mm).
const MARGIN: f64 = 10.0;
const STOCK_Z: f64 = 12.0;

/// A rectangular pocket from its low corner to its high corner (mm). Both
/// corners are stated: `low + size` rounds to another f64, and the fault
/// depends on the last bit.
#[derive(Clone, Copy, Debug)]
struct Pocket {
    low: (f64, f64),
    high: (f64, f64),
    stepover: f64,
}

const fn pocket(low: (f64, f64), high: (f64, f64), stepover: f64) -> Pocket {
    Pocket {
        low,
        high,
        stepover,
    }
}

/// The 4 mm bit: three places where the base commit `659e0e609` went past.
const BIT_4: [Pocket; 3] = [
    pocket((2.7, 2.7), (32.7, 27.7), 1.6),
    pocket((40.9, 40.9), (70.9, 65.9), 1.6),
    pocket((51.9, 51.9), (81.9, 76.9), 1.6),
];

/// The 6 mm bit: places from a scan of the base commit.
const BIT_6: [Pocket; 3] = [
    pocket((116.7, 10.3), (137.1, 35.9), 1.2),
    pocket((116.7, 18.8), (136.5, 43.7), 1.2),
    pocket((15.3, 125.7), (37.8, 148.6), 1.2),
];

/// The 18 mm tool that does not cut at its centre: places from the scan.
const CORE_18: [Pocket; 2] = [
    pocket((112.2, 88.7), (183.9, 172.8), 9.0),
    pocket((125.7, 116.7), (203.8, 198.2), 5.4),
];

/// The most that a cutting move of the program ends past the region (mm).
fn past_the_wall(tool: ToolConfig, p: Pocket) -> f64 {
    let radius = tool.diameter / 2.0;
    let part = Polygon2::rectangle(p.low.0, p.low.1, p.high.0, p.high.1);
    let stock = StockConfig {
        x: p.high.0 - p.low.0 + 2.0 * MARGIN,
        y: p.high.1 - p.low.1 + 2.0 * MARGIN,
        z: Some(STOCK_Z),
        origin_x: p.low.0 - MARGIN,
        origin_y: p.low.1 - MARGIN,
        origin_z: -STOCK_Z,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let op = OperationConfig::Adaptive(AdaptiveConfig {
        floor: Floor::top(DEPTH),
        stepover: Some(p.stepover),
        depth_per_pass: Some(DEPTH),
        tolerance: 0.1,
        ..AdaptiveConfig::default()
    });
    let model = polygon_model(vec![part.clone()], "pocket");
    let mut session = single_op_session_with(stock, tool, model, "adaptive", op, |cfg| {
        cfg.dressups.entry_style = DressupEntryStyle::None;
        cfg.dressups.arc_fitting = None;
    });
    generate(&mut session, 0);
    let toolpath = session.result_at(0).expect("a result").toolpath();

    let region = offset_polygon(&part, radius);
    let mut cuts = 0;
    let mut worst = 0.0_f64;
    for m in &toolpath.moves {
        // The setup frame has its zero at the stock top.
        if m.target.z > -TOLERANCE {
            continue;
        }
        assert!(
            matches!(m.move_type, MoveType::Rapid | MoveType::Linear { .. }),
            "the fixture has no arc move"
        );
        cuts += 1;
        let at = P2::new(m.target.x, m.target.y);
        if !region.iter().any(|q| q.contains_point_eps(&at, TOLERANCE)) {
            let out = region
                .iter()
                .map(|q| q.distance_to_boundary(&at))
                .fold(f64::INFINITY, f64::min);
            worst = worst.max(out);
        }
    }
    assert!(cuts > 20, "{p:?}: the program must cut the pocket");
    eprintln!(
        "D{} {p:?}: {cuts} cutting moves, {worst:.6} mm past",
        2.0 * radius
    );
    worst
}

fn assert_inside(tool: &ToolConfig, places: &[Pocket]) {
    let bad: Vec<_> = places
        .iter()
        .map(|&p| (p, past_the_wall(tool.clone(), p)))
        .filter(|(_, out)| *out > TOLERANCE)
        .collect();
    assert!(bad.is_empty(), "the cutter stands past a wall: {bad:?}");
}

#[test]
fn a_4_mm_bit_stays_inside_the_walls() {
    assert_inside(&endmill_tool_config(4.0), &BIT_4);
}

#[test]
fn a_6_mm_bit_stays_inside_the_walls() {
    assert_inside(&endmill_tool_config(6.0), &BIT_6);
}

#[test]
fn an_18_mm_core_tool_stays_inside_the_walls() {
    let mut tool = endmill_tool_config(18.0);
    tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
        NonCentreCuttingGeometry {
            centre_core_diameter_mm: 7.3,
            blade_protrusion_mm: 0.5,
        },
    )));
    assert_inside(&tool, &CORE_18);
}
