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
//! The contour-parallel style is not a case here. Its rings do not close on
//! their start, so they have no closed wall line. The descent of its first ring
//! of a level is a different defect (`fix_5l_report.md` in the same folder).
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

use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{DressupEntryStyle, HeightMode, SegmentMergeParams};
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy, RegionOrdering,
};
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::P3;
use rs_cam_core::machine::kinematics::MachineKinematics;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    Command, ProjectSession, SetMachineArgs, SetPostConfigArgs, SimulationOptions,
    SimulationResolution,
};
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, Toolpath};

/// The block round the pocket on each side (mm).
const MARGIN: f64 = 30.0;
/// The stock top and the pocket floor (mm): four levels of [`DEPTH_PER_PASS`].
const STOCK_TOP_Z: f64 = 24.75;
const FLOOR_Z: f64 = 8.25;
const DEPTH_PER_PASS: f64 = 4.125;

/// The core and the blade protrusion of the 18 mm bit (mm), as the
/// `k5_centrecut` sentry.
const CORE_MM: f64 = 8.0;
const PROTRUSION_MM: f64 = 1.0;

/// The cell of the replay and of the simulation (mm): the resolution of the
/// project of the operation.
const CELL_MM: f64 = 0.2;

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

/// The 18 mm bit of the `k5_centrecut` sentry, with or without a core.
fn bulk_18(centre: bool) -> ToolConfig {
    let basis = "bare number before K3 (2026-11)";
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.name = "18 mm 2F".to_owned();
    tool.diameter = 18.0;
    tool.set_cutting_length(ToolFact::estimated(20.0, basis));
    tool.set_shank_diameter(ToolFact::estimated(6.0, basis));
    tool.set_stickout(ToolFact::estimated(25.0, basis));
    tool.set_flute_count(ToolFact::estimated(2, basis));
    tool.set_centre_cutting(ToolFact::Stated(if centre {
        CentreCutting::Yes
    } else {
        CentreCutting::No(NonCentreCuttingGeometry {
            centre_core_diameter_mm: CORE_MM,
            blade_protrusion_mm: PROTRUSION_MM,
        })
    }));
    tool
}

/// A block with a rectangular pocket `w` x `d`, with vertical walls.
fn pocket_block(w: f64, d: f64) -> TriangleMesh {
    let (x, y) = (w + 2.0 * MARGIN, d + 2.0 * MARGIN);
    let (x0, x1, y0, y1) = (MARGIN, MARGIN + w, MARGIN, MARGIN + d);
    let (top, floor) = (STOCK_TOP_Z, FLOOR_Z);
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let mut quad = |q: [[f64; 3]; 4]| {
        let k = vertices.len() as u32;
        vertices.extend(q.map(|[x, y, z]| P3::new(x, y, z)));
        triangles.push([k, k + 1, k + 2]);
        triangles.push([k, k + 2, k + 3]);
    };
    let mut flat = |[ax, ay, bx, by]: [f64; 4], z: f64| {
        quad([[ax, ay, z], [bx, ay, z], [bx, by, z], [ax, by, z]]);
    };
    flat([x0, y0, x1, y1], floor);
    for rect in [
        [0.0, 0.0, x, y0],
        [0.0, y1, x, y],
        [0.0, y0, x0, y1],
        [x1, y0, x, y1],
    ] {
        flat(rect, top);
    }
    let mut wall = |a: [f64; 2], b: [f64; 2], low: f64| {
        quad([
            [a[0], a[1], top],
            [b[0], b[1], top],
            [b[0], b[1], low],
            [a[0], a[1], low],
        ]);
    };
    for (a, b) in [
        ([x0, y0], [x1, y0]),
        ([x1, y0], [x1, y1]),
        ([x1, y1], [x0, y1]),
        ([x0, y1], [x0, y0]),
    ] {
        wall(a, b, floor);
    }
    for (a, b) in [
        ([x, 0.0], [0.0, 0.0]),
        ([x, y], [x, 0.0]),
        ([0.0, y], [x, y]),
        ([0.0, 0.0], [0.0, y]),
    ] {
        wall(a, b, 0.0);
    }
    quad([[0.0, 0.0, 0.0], [0.0, y, 0.0], [x, y, 0.0], [x, 0.0, 0.0]]);
    TriangleMesh::from_raw(vertices, triangles)
}

/// Operation 1 of the project of the design ("Back bulk rough 18 mm").
fn op01(entry_style: Adaptive3dEntryStyle) -> OperationConfig {
    OperationConfig::Adaptive3d(Adaptive3dConfig {
        stepover: Some(5.5),
        depth_per_pass: Some(DEPTH_PER_PASS),
        stock_to_leave_axial: 0.0,
        feed_rate: Some(3999.0),
        plunge_rate: Some(2162.0),
        ramp_feed_rate: Some(3769.0),
        tolerance: 0.1,
        min_cutting_radius: 0.0,
        entry_style,
        ramp_angle_deg: rs_cam_core::feeds::entry_rule::EntryAngle::Stated(3.0),
        helix_radius_factor: 0.3,
        helix_pitch: 2.0,
        entry_clearance_mm: 0.5,
        detect_flat_areas: false,
        region_ordering: RegionOrdering::Global,
        clearing_strategy: ClearingStrategy::GeodesicAdaptive,
        trochoid_cap_mult: 1.6,
        spindle_rpm: Some(18_000),
        min_region_cut_length_mm: 15.0,
        stay_down_clearance_mm: 0.5,
        ..Adaptive3dConfig::default()
    })
}

/// The kinematics of the machine of the project (its `[job.machine.kinematics]`).
fn kinematics() -> MachineKinematics {
    MachineKinematics {
        acceleration_mm_s2: (700.0 + 700.0 + 320.0) / 3.0,
        acceleration_xyz_mm_s2: Some([700.0, 700.0, 320.0]),
        max_rate_xyz_mm_min: Some([10_000.0, 10_000.0, 1500.0]),
        junction_deviation_mm: 0.035,
        ..MachineKinematics::default()
    }
}

/// One case: the pocket, the tool and the entry.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    pocket: (f64, f64),
    centre_cutting: bool,
    entry: Adaptive3dEntryStyle,
}

/// The generated and simulated operation of `case`.
fn cut(case: Case) -> ProjectSession {
    let (w, d) = case.pocket;
    let mut session = common::session::single_op_session_with(
        StockConfig {
            x: w + 2.0 * MARGIN,
            y: d + 2.0 * MARGIN,
            z: Some(STOCK_TOP_Z),
            origin_x: 0.0,
            origin_y: 0.0,
            origin_z: 0.0,
            auto_from_model: false,
            ..StockConfig::default()
        },
        bulk_18(case.centre_cutting),
        common::session::mesh_model(pocket_block(w, d), "g_ringwedge"),
        "Back bulk rough 18 mm",
        op01(case.entry),
        |tc| {
            tc.heights.bottom_z = HeightMode::Manual(FLOOR_Z);
            tc.dressups.entry_style = DressupEntryStyle::None;
            tc.dressups.arc_fitting = None;
            tc.dressups.segment_merge = Some(SegmentMergeParams { tolerance: 0.05 });
            tc.dressups.link_moves = None;
            tc.dressups.feed_optimization = false;
            tc.dressups.optimize_rapid_order = true;
        },
    );
    let mut machine = session.machine().clone();
    machine.kinematics = Some(kinematics());
    let _ = session
        .apply(Command::SetMachine(SetMachineArgs {
            machine: Box::new(machine),
        }))
        .expect("the machine applies");
    let mut post = session.post_config().clone();
    post.safe_z = 31.0;
    let _ = session
        .apply(Command::SetPostConfig(SetPostConfigArgs {
            post: Box::new(post),
        }))
        .expect("the post applies");
    common::session::generate(&mut session, 0);
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(CELL_MM),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation runs");
    session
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

/// The stock of `case` after `toolpath`.
fn replay(case: Case, toolpath: &Toolpath) -> TriDexelStock {
    let (w, d) = case.pocket;
    let cutter = rs_cam_core::compute::cutter::build_cutter(&bulk_18(case.centre_cutting))
        .expect("a valid tool");
    let mut stock = TriDexelStock::from_stock(
        0.0,
        0.0,
        w + 2.0 * MARGIN,
        d + 2.0 * MARGIN,
        0.0,
        STOCK_TOP_Z,
        CELL_MM,
    );
    stock.simulate_toolpath(toolpath, &cutter, StockCutDirection::FromTop);
    stock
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
    let (now, flat) = (replay(case, toolpath), replay(case, &copy));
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
    let session = cut(case);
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
    pocket: (137.3, 101.9),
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
            pocket: (200.0, 120.0),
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
