//! G-RINGWEDGE (cut safety row 5l) — a bit that does not cut at its centre
//! starts a wall line of a 3D Rough on the level, with a link.
//!
//! # The defect that this file pins
//!
//! `level_contour::emit_runs` started each wall line with a retract and a new
//! entry. A tool with a centre core goes down along its own cut, at most
//! `protrusion / core` for each mm of path (1 in 8 here). So the first part of
//! each closed line was above the level, and the line stopped where it
//! started. A wedge of wood stayed under the first part. The next level started
//! at the same place, so the wedge grew to the full depth of the pocket.
//! Numbers: `planning/cut_safety_review_2026-12-23/design_5l_ring_overlap.md`,
//! section 1.
//!
//! The contour-parallel style is not a case here. Its rings stop one planner
//! cell before their start, so they are no closed wall lines. Its wedge has a
//! different cause, the helix entry of the first ring, and its own sentry:
//! `a_contour_parallel_rough_of_a_core_tool_leaves_no_wedge_g_cpwedge`.
//!
//! # The claims
//!
//! They read the EMITTED moves.
//!
//! 1. **No wedge.** The program goes into a fresh stock. A copy of the
//!    program cuts each closed wall line once more, flat at its closing Z. The
//!    wood that only the copy takes is the wedge.
//! 2. **A wall line on each level.** So claim 1 does not hold because no line
//!    is there.
//! 3. **No core contact** in the simulation.
//! 4. **A link, not an entry**, before each wall line of the two core cases
//!    with a helix.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(clippy::print_stderr, reason = "The measured numbers ARE the record.")]

mod common;

use common::bulk_pocket::{
    CELL_MM, CORE_MM, DEPTH_PER_PASS, FLOOR_Z, PROTRUSION_MM, Pockets, STOCK_TOP_Z, cut, op01,
    replay,
};
use rs_cam_core::compute::operation_configs::{Adaptive3dEntryStyle, ClearingStrategy};
use rs_cam_core::geo::P3;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, Toolpath};

/// How much higher than the copy a column may stay (mm). The replay reads a
/// path to one cell in XY. The tool goes down at most `PROTRUSION / CORE` for
/// each mm of path, so one cell of path is this height.
const WEDGE_TOL_MM: f64 = CELL_MM * PROTRUSION_MM / CORE_MM;

/// Two points with this XY distance are one point (mm): twice the last printed
/// digit.
const SAME_XY_MM: f64 = 2e-3;

/// The shortest closed line that is a wall line (mm): over the circumference
/// of the tool, so no entry helix is one.
const WALL_LINE_MM: f64 = 60.0;

/// One case: the pocket, the tool and the entry.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    pockets: Pockets,
    centre_cutting: bool,
    entry: Adaptive3dEntryStyle,
}

/// A closed wall line in the emitted moves.
struct WallLine {
    /// The points from the start to the close, both included.
    points: Vec<P3>,
    /// The intent of the move that goes to the start.
    before: MoveIntent,
}

fn length(points: &[P3]) -> f64 {
    points
        .windows(2)
        .map(|w| match w {
            [a, b] => (b.x - a.x).hypot(b.y - a.y),
            _ => 0.0,
        })
        .sum()
}

/// The closed wall lines of `moves`. A cut line is a chain of `ClearingCut`
/// moves together with the point where the chain starts. It is a wall line
/// when it closes on its start, it is longer than [`WALL_LINE_MM`] and it is
/// under the stock top (the lines round the block on the stock top cut air).
fn wall_lines(moves: &[Move]) -> Vec<WallLine> {
    let is_cut = |k: usize| moves.get(k).map(|m| m.intent) == Some(MoveIntent::ClearingCut);
    let mut lines = Vec::new();
    let mut from = 0;
    while let Some(start) = (from..moves.len()).find(|&k| is_cut(k)) {
        let end = (start..moves.len())
            .find(|&k| !is_cut(k))
            .unwrap_or(moves.len());
        from = end;
        let Some(before) = start.checked_sub(1).and_then(|k| moves.get(k)) else {
            continue;
        };
        let mut points = vec![before.target];
        points.extend(moves.iter().take(end).skip(start).map(|m| m.target));
        let closes = points.last().is_some_and(|close| {
            (before.target.x - close.x).hypot(before.target.y - close.y) <= SAME_XY_MM
                && close.z < STOCK_TOP_Z - SAME_XY_MM
        });
        if closes && length(&points) > WALL_LINE_MM {
            lines.push(WallLine {
                points,
                before: before.intent,
            });
        }
    }
    lines
}

/// The wedge (mm3) and its largest height (mm).
fn wedge(case: Case, toolpath: &Toolpath, lines: &[WallLine]) -> (f64, f64) {
    let mut copy = toolpath.clone();
    for line in lines {
        let (Some(first), Some(close)) = (line.points.first(), line.points.last()) else {
            continue;
        };
        copy.rapid_to(P3::new(first.x, first.y, STOCK_TOP_Z + 5.0));
        for p in &line.points {
            copy.feed_to(P3::new(p.x, p.y, close.z), 1000.0);
        }
        copy.rapid_to(P3::new(close.x, close.y, STOCK_TOP_Z + 5.0));
    }
    let (now, flat) = (
        replay(case.pockets, case.centre_cutting, toolpath),
        replay(case.pockets, case.centre_cutting, &copy),
    );
    let (now, flat) = (&now.z_grid, &flat.z_grid);
    let (mut volume, mut highest) = (0.0, 0.0f64);
    for row in 0..now.rows {
        for col in 0..now.cols {
            let top = |t: Option<f32>| t.map_or(0.0, f64::from);
            let h = top(now.top_z_at(row, col)) - top(flat.top_z_at(row, col));
            highest = highest.max(h);
            if h > WEDGE_TOL_MM {
                volume += h * CELL_MM * CELL_MM;
            }
        }
    }
    (volume, highest)
}

#[track_caller]
fn check(case: Case, link_starts: bool) {
    let session = cut(
        case.pockets,
        case.centre_cutting,
        op01(case.entry, ClearingStrategy::GeodesicAdaptive),
    );
    let result = session.result_at(0).expect("a result");
    let toolpath = result.toolpath();
    let lines = wall_lines(&toolpath.moves);
    let (volume, highest) = wedge(case, toolpath, &lines);
    let rapids = toolpath
        .moves
        .iter()
        .filter(|m| matches!(m.move_type, MoveType::Rapid))
        .count();
    eprintln!(
        "{}: {} moves, {rapids} rapids, {} wall lines, wedge {volume:.1} mm3, {highest:.3} mm high",
        case.name,
        toolpath.moves.len(),
        lines.len()
    );
    for line in &lines {
        eprintln!(
            "  start {:?}, close {:?}, {:.1} mm, after {:?}",
            line.points.first(),
            line.points.last(),
            length(&line.points),
            line.before
        );
    }

    let levels = ((STOCK_TOP_Z - FLOOR_Z) / DEPTH_PER_PASS).round() as usize;
    for level in 1..=levels {
        let z = STOCK_TOP_Z - level as f64 * DEPTH_PER_PASS;
        assert!(
            lines.iter().any(|l| l
                .points
                .last()
                .is_some_and(|p| (p.z - z).abs() <= SAME_XY_MM)),
            "{}: no closed wall line on the level Z {z}",
            case.name
        );
    }
    let sim = session.simulation_result().expect("a simulation");
    assert!(
        sim.non_centre_cutting_descents.is_empty(),
        "{}: {} core contacts, first {:?}",
        case.name,
        sim.non_centre_cutting_descents.len(),
        sim.non_centre_cutting_descents.first()
    );
    assert!(
        highest <= WEDGE_TOL_MM,
        "{}: a wedge of {volume:.1} mm3 stays under the wall lines, {highest:.2} mm high \
         (limit {WEDGE_TOL_MM} mm)",
        case.name
    );
    if link_starts {
        for line in &lines {
            assert_eq!(
                line.before,
                MoveIntent::Linking,
                "{}: the wall line at {:?} does not start with a link",
                case.name,
                line.points.first()
            );
        }
    }
}

const CORE_GEODESIC_HELIX: Case = Case {
    name: "137.3 x 101.9, core, geodesic, helix",
    pockets: Pockets {
        widths: &[137.3],
        depth: 101.9,
    },
    centre_cutting: false,
    entry: Adaptive3dEntryStyle::Helix,
};

#[test]
fn a_wall_line_of_a_core_tool_leaves_no_wedge() {
    check(CORE_GEODESIC_HELIX, true);
}

#[test]
fn a_wall_line_of_a_core_tool_leaves_no_wedge_in_a_large_pocket() {
    check(
        Case {
            name: "200 x 120, core, geodesic, helix",
            pockets: Pockets {
                widths: &[200.0],
                depth: 120.0,
            },
            ..CORE_GEODESIC_HELIX
        },
        true,
    );
}

/// The control: a tool that cuts at its centre has no core limit.
#[test]
fn a_centre_cutting_tool_has_no_wedge() {
    check(
        Case {
            name: "137.3 x 101.9, centre-cutting, geodesic, helix",
            centre_cutting: true,
            ..CORE_GEODESIC_HELIX
        },
        false,
    );
}

/// The control: a ramp goes down to the level before the line starts.
#[test]
fn a_ramp_entry_has_no_wedge() {
    check(
        Case {
            name: "137.3 x 101.9, core, geodesic, ramp",
            entry: Adaptive3dEntryStyle::Ramp,
            ..CORE_GEODESIC_HELIX
        },
        false,
    );
}
