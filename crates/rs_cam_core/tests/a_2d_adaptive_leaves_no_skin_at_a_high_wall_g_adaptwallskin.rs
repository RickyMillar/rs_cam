//! G-ADAPTWALLSKIN — 2D Adaptive leaves no skin of wood at a wall.
//!
//! # The defect this file pins (row 30)
//!
//! The planner reads wood on a lattice. A lattice cell with its centre
//! outside the part had no record of the wood in its inner half, and the
//! last wall loop started only on a lattice centre that still stood. A strip
//! of up to one cell stayed at a wall, with no warning. The planner lattice
//! starts at the low corner, so the strip was at the high walls. It was also
//! at a low wall that f64 puts one ulp past the first column
//! (`planning/cut_safety_review_2026-12-23/design_30_wall_skin.md`).
//!
//! # The claims
//!
//! They read the EMITTED moves at the floor.
//!
//! 1. **No skin.** Each point one quarter of a planner cell inside a wall is
//!    in the reach of a cutting move. One quarter of a cell is the pitch of
//!    the sub-points of the planner. A point that no legal tool centre can
//!    reach (a corner) does not count. The tool with a core goes down on a
//!    helix only. In a right corner of the part it can have no room for one,
//!    and no link that holds the load: the skin there, within R of the
//!    corner, stays (lead ruling 9 of the design). The test prints its points
//!    and does not refuse them for this tool.
//! 2. **No cut outside.** Each move below the stock top stays inside the
//!    region of the tool centre, with [`EMISSION`].
//! 3. **No loop through air.** With the last column on the high walls, the
//!    last wall loop does not run along the two low walls: they have no skin.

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
use rs_cam_core::geo::{P2, point_to_segment_distance};
use rs_cam_core::polygon::{Polygon2, offset_polygon};
use rs_cam_core::toolpath::{MoveIntent, MoveType};

/// The path tolerance of the operation (mm).
const TOLERANCE: f64 = 0.1;

/// How far a move may leave the region of the tool centre, and how far a
/// point may stay past the reach of a cut (mm): the last printed digit.
const EMISSION: f64 = 1e-3;

/// One pass to the floor (mm).
const DEPTH: f64 = 2.0;

/// Stock margin around the pocket, and stock height (mm).
const MARGIN: f64 = 10.0;
const STOCK_Z: f64 = 12.0;

/// The size of a piece in planner cells (`design30/gen.py`).
const COLUMNS: f64 = 72.0;
const ROWS: f64 = 54.0;

/// The part of a cell that a wall lies past its last lattice column.
const OFF_LATTICE: f64 = 0.95;

/// The planner cell of a cutter: `max(R / 6, tolerance)`
/// (`adaptive::path::planner_cell_size`).
fn planner_cell(radius: f64) -> f64 {
    (radius / 6.0).max(TOLERANCE)
}

fn bit_6() -> ToolConfig {
    endmill_tool_config(6.0)
}

/// The 18 mm tool that does not cut at its centre.
fn core_18() -> ToolConfig {
    let mut tool = endmill_tool_config(18.0);
    tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
        NonCentreCuttingGeometry {
            centre_core_diameter_mm: 7.3,
            blade_protrusion_mm: 0.5,
        },
    )));
    tool
}

/// The two tools of the design, with a stepover of 0.3 of the diameter.
fn tools() -> [(ToolConfig, f64); 2] {
    [(bit_6(), 1.8), (core_18(), 5.4)]
}

/// The least X and Y, and the most X and Y, of the exterior of `region`.
fn bounds(region: &Polygon2) -> (P2, P2) {
    let mut low = P2::new(f64::INFINITY, f64::INFINITY);
    let mut high = P2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &region.exterior {
        low = P2::new(low.x.min(p.x), low.y.min(p.y));
        high = P2::new(high.x.max(p.x), high.y.max(p.y));
    }
    (low, high)
}

/// A feed at the floor.
struct Feed {
    from: P2,
    to: P2,
    /// False for a link and for an entry.
    cutting: bool,
}

impl Feed {
    fn distance(&self, p: &P2) -> f64 {
        point_to_segment_distance(p, &self.from, &self.to)
    }
}

/// The feeds at the floor, in the frame of the part. A plunge is a segment
/// of no length.
fn cuts(tool: ToolConfig, stepover: f64, part: &Polygon2) -> Vec<Feed> {
    let (low, high) = bounds(part);
    let stock = StockConfig {
        x: high.x - low.x + 2.0 * MARGIN,
        y: high.y - low.y + 2.0 * MARGIN,
        z: Some(STOCK_Z),
        origin_x: low.x - MARGIN,
        origin_y: low.y - MARGIN,
        origin_z: -STOCK_Z,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let op = OperationConfig::Adaptive(AdaptiveConfig {
        floor: Floor::top(DEPTH),
        stepover: Some(stepover),
        depth_per_pass: Some(DEPTH),
        tolerance: TOLERANCE,
        ..AdaptiveConfig::default()
    });
    let model = polygon_model(vec![part.clone()], "pocket");
    let mut session = single_op_session_with(stock, tool, model, "adaptive", op, |cfg| {
        cfg.dressups.entry_style = DressupEntryStyle::None;
        cfg.dressups.arc_fitting = None;
    });
    generate(&mut session, 0);
    let toolpath = session.result_at(0).expect("a result").toolpath();
    let mut from: Option<P2> = None;
    let mut out = Vec::new();
    for m in &toolpath.moves {
        let at = P2::new(m.target.x, m.target.y);
        // The setup frame has its zero at the stock top.
        if m.target.z > EMISSION - DEPTH {
            from = None;
            continue;
        }
        assert!(
            matches!(m.move_type, MoveType::Linear { .. }),
            "a move at the floor is a straight feed move"
        );
        out.push(Feed {
            from: from.unwrap_or(at),
            to: at,
            cutting: m.intent == MoveIntent::ClearingCut,
        });
        from = Some(at);
    }
    assert!(out.len() > 20, "the program must cut the pocket");
    out
}

/// The region of the tool centre: the part inset by `radius`.
struct Region(Vec<Polygon2>);

impl Region {
    /// The distance of `p` from the region (mm). Zero inside.
    fn distance(&self, p: &P2) -> f64 {
        self.0
            .iter()
            .map(|q| {
                if q.contains_point(p) {
                    0.0
                } else {
                    q.distance_to_boundary(p)
                }
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// The wood and the reach of one program.
struct Reading {
    /// Points one quarter of a cell inside a wall that a tool centre can reach.
    points: usize,
    /// The points of `points` that no cut reaches, with no point of `corner`.
    skin: Vec<P2>,
    /// The points that no cut reaches and that a tool with a core may leave in a corner.
    corner: usize,
    /// The most that a move leaves the region of the tool centre (mm).
    outside: f64,
}

/// The right corners of the exterior of `part`. A cutter that stands in one
/// touches each wall at R from it, so the wood that only this stand cuts is
/// within R of the corner.
fn right_corners(part: &Polygon2) -> Vec<P2> {
    let ring = &part.exterior;
    let next = ring.iter().cycle().skip(1);
    let after = ring.iter().cycle().skip(2);
    ring.iter()
        .zip(next)
        .zip(after)
        .filter(|((a, b), c)| {
            let (u, v) = ((b.x - a.x, b.y - a.y), (c.x - b.x, c.y - b.y));
            (u.0 * v.0 + u.1 * v.1).abs() < 1e-6 * u.0.hypot(u.1) * v.0.hypot(v.1)
        })
        .map(|((_, b), _)| *b)
        .collect()
}

fn read(name: &str, part: &Polygon2, tool: &ToolConfig, cuts: &[Feed]) -> Reading {
    let radius = tool.diameter / 2.0;
    let corners = if matches!(
        tool.centre_cutting_fact(),
        ToolFact::Stated(CentreCutting::No(_))
    ) {
        right_corners(part)
    } else {
        Vec::new()
    };
    let region = Region(offset_polygon(part, radius));
    let quarter = planner_cell(radius) / 4.0;
    let mut out = Reading {
        points: 0,
        skin: Vec::new(),
        corner: 0,
        outside: 0.0,
    };
    for ring in std::iter::once(&part.exterior).chain(&part.holes) {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = dx.hypot(dy);
            let steps = (len / quarter).ceil().max(1.0);
            for k in 0..steps as usize {
                let t = (k as f64 + 0.5) / steps;
                for side in [quarter, -quarter] {
                    let p = P2::new(
                        a.x + t * dx - side * dy / len,
                        a.y + t * dy + side * dx / len,
                    );
                    if !part.contains_point(&p) || region.distance(&p) > radius - EMISSION {
                        continue;
                    }
                    out.points += 1;
                    if !cuts
                        .iter()
                        .any(|feed| feed.distance(&p) <= radius + EMISSION)
                    {
                        if corners
                            .iter()
                            .any(|c| (p.x - c.x).hypot(p.y - c.y) <= radius)
                        {
                            out.corner += 1;
                        } else {
                            out.skin.push(p);
                        }
                    }
                }
            }
        }
    }
    for Feed { from: a, to: b, .. } in cuts {
        let steps = ((b.x - a.x).hypot(b.y - a.y) / quarter).ceil().max(1.0);
        for k in 0..=steps as usize {
            let t = k as f64 / steps;
            let p = P2::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            out.outside = out.outside.max(region.distance(&p));
        }
    }
    eprintln!(
        "{name}: {} moves, {} of {} wall points keep a skin (first {:?}), {} more in corners, {:.6} mm outside",
        cuts.len(),
        out.skin.len(),
        out.points,
        out.skin.first(),
        out.corner,
        out.outside
    );
    out
}

#[track_caller]
fn assert_clean(name: &str, part: &Polygon2, tool: &ToolConfig, stepover: f64) {
    let name = format!("D{} {name}", tool.diameter);
    let cuts = cuts(tool.clone(), stepover, part);
    let r = read(&name, part, tool, &cuts);
    assert!(r.points > 100, "{name}: the test must read the walls");
    assert!(
        r.skin.is_empty(),
        "{name}: {} of {} wall points keep a skin, the first at {:?}",
        r.skin.len(),
        r.points,
        r.skin.first()
    );
    assert!(
        r.outside <= EMISSION,
        "{name}: a move is {:.6} mm outside the region",
        r.outside
    );
}

/// The piece with a last lattice column ON its two high walls.
fn on_lattice(cell: f64) -> Polygon2 {
    Polygon2::rectangle(0.0, 0.0, COLUMNS * cell, ROWS * cell)
}

/// Claims 1 and 2, the last column on both high walls.
#[test]
fn no_skin_with_the_last_column_on_the_high_walls() {
    for (tool, stepover) in tools() {
        let part = on_lattice(planner_cell(tool.diameter / 2.0));
        assert_clean("on the lattice", &part, &tool, stepover);
    }
}

/// Claims 1 and 2, a high wall between two columns.
#[test]
fn no_skin_with_a_high_wall_off_the_lattice() {
    for (tool, stepover) in tools() {
        let cell = planner_cell(tool.diameter / 2.0);
        let (w, h, gap) = (COLUMNS * cell, ROWS * cell, OFF_LATTICE * cell);
        let high_x = Polygon2::rectangle(0.0, 0.0, w + gap, h);
        assert_clean("high X", &high_x, &tool, stepover);
        let high_y = Polygon2::rectangle(0.0, 0.0, w, h + gap);
        assert_clean("high Y", &high_y, &tool, stepover);
    }
}

/// Claims 1 and 2, a rectangle turned by 20 degrees.
#[test]
fn no_skin_on_a_turned_wall() {
    let (sin, cos) = 20.0_f64.to_radians().sin_cos();
    for (tool, stepover) in tools() {
        let cell = planner_cell(tool.diameter / 2.0);
        let turned = on_lattice(cell)
            .exterior
            .iter()
            .map(|p| P2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y))
            .collect();
        assert_clean("turned", &Polygon2::new(turned), &tool, stepover);
    }
}

/// Claims 1 and 2, a circle of 180 sides.
#[test]
fn no_skin_on_a_circle() {
    for (tool, stepover) in tools() {
        let r = (27.0 + 0.5 * OFF_LATTICE) * planner_cell(tool.diameter / 2.0);
        let ring = (0..180)
            .map(|i| {
                let (sin, cos) = f64::from(2 * i).to_radians().sin_cos();
                P2::new(r + r * cos, r + r * sin)
            })
            .collect();
        assert_clean("circle", &Polygon2::new(ring), &tool, stepover);
    }
}

/// Claims 1 and 2, an island: its LOW sides are high walls of the pocket.
#[test]
fn no_skin_on_an_island() {
    for (tool, stepover) in tools() {
        let cell = planner_cell(tool.diameter / 2.0);
        let (low, high) = ((44.0 * cell, 30.0 * cell), (60.0 * cell, 46.0 * cell));
        let part = Polygon2::with_holes(
            Polygon2::rectangle(0.0, 0.0, 104.0 * cell, 78.0 * cell).exterior,
            vec![vec![
                P2::new(low.0, low.1),
                P2::new(low.0, high.1),
                P2::new(high.0, high.1),
                P2::new(high.0, low.1),
            ]],
        );
        assert_clean("island", &part, &tool, stepover);
    }
}

/// Claims 1 and 2 at a LOW wall. The lattice starts one cell before the
/// corner, and here f64 puts its first column one ulp outside the wall.
#[test]
fn no_skin_on_a_low_wall_that_the_lattice_rounds_out() {
    const LOW: f64 = -0.9;
    let tool = endmill_tool_config(4.0);
    let cell = planner_cell(tool.diameter / 2.0);
    let part = Polygon2::rectangle(LOW, LOW, LOW + 30.0, LOW + 25.0);
    let column = P2::new((LOW - cell) + cell, LOW + 12.0);
    assert!(
        (column.x - LOW).abs() < 1e-12 && !part.contains_point(&column),
        "the first lattice column must read outside, or this piece has no purpose"
    );
    assert_clean("low corner at -0.9", &part, &tool, 1.6);
}

/// The travel of the cutting moves along the lines of the two low walls where
/// an earlier feed ran on the same line (mm): it cuts nothing.
fn air_on_low_walls(part: &Polygon2, radius: f64, cuts: &[Feed]) -> f64 {
    let (low, _) = bounds(part);
    let on = |a: f64, b: f64, wall: f64| {
        (a - wall - radius).abs() < EMISSION && (b - wall - radius).abs() < EMISSION
    };
    let quarter = planner_cell(radius) / 4.0;
    let mut air = 0.0;
    for (i, feed) in cuts.iter().enumerate() {
        let (a, b) = (feed.from, feed.to);
        if !feed.cutting || !(on(a.x, b.x, low.x) || on(a.y, b.y, low.y)) {
            continue;
        }
        let before = cuts.get(..i).unwrap_or_default();
        let len = (b.x - a.x).hypot(b.y - a.y);
        let steps = (len / quarter).ceil().max(1.0);
        for k in 0..steps as usize {
            let t = (k as f64 + 0.5) / steps;
            let p = P2::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            if before.iter().any(|feed| feed.distance(&p) <= EMISSION) {
                air += len / steps;
            }
        }
    }
    air
}

/// Claim 3.
#[test]
fn the_wall_loop_does_not_run_along_a_wall_with_no_skin() {
    for (tool, stepover) in tools() {
        let radius = tool.diameter / 2.0;
        let part = on_lattice(planner_cell(radius));
        let name = format!("D{} low walls", tool.diameter);
        let cuts = cuts(tool, stepover, &part);
        let air = air_on_low_walls(&part, radius, &cuts);
        eprintln!("{name}: {air:.2} mm of repeated feed");
        // The loop ends a span after six cells of air
        // (`adaptive::path::WALL_AIR_CELLS`): it may repeat one such run.
        assert!(
            air <= 6.0 * planner_cell(radius),
            "{name}: the wall loop feeds {air:.2} mm along walls with no skin"
        );
    }
}
