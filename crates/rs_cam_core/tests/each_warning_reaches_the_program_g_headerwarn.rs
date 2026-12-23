//! G-HEADERWARN: a finding that is active, whose id warns and whose op is in
//! the program is in the export rows and in the header, one time
//! (`planning/cut_safety_review_2026-12-23/fix_6a_header_report.md`).
//!
//! Before the gate `Gate::CurrentFindings`, an export named a finding only
//! when a gate had an arm for its id. About 85 ids warn and 17 gates
//! existed, so a program could cut the board or leave wood with no line in
//! its header. No finding refuses (K6, ruling Q6): each job here exports.
//!
//! Part e of the proof (each warning id of `ids::CONSEQUENCES` has a special
//! gate as its owner, or passes the general gate from a made finding) is a
//! unit test beside the walk: `session::compute::export::tests`. Part i holds
//! the other side: the general gate does not overrule a special gate.
//!
//! The last four tests hold findings C-6 and C-9: an obstacle that removes
//! a part of a cut, and a hole with no stock over it.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;
#[path = "common/k6_project.rs"]
mod k6_project;

use std::sync::atomic::AtomicBool;

use common::session::{
    generate, polygon_model, polygon_model_with_points, single_op_session, single_op_session_with,
    square_polygon, stock_under, toolpath_config,
};
use common::tools::endmill_tool_config;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::StockSource;
use rs_cam_core::compute::obstacle::{Obstacle, ObstacleGeometry};
use rs_cam_core::compute::operation_configs::{
    ChamferConfig, DrillConfig, DrillCycleType, PocketConfig, PocketPattern, ProfileConfig,
    TraceConfig,
};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::diagnostics::{DiagnosticState, ids};
use rs_cam_core::gcode::{ExportWarning, ExportedGcode};
use rs_cam_core::geo::P2;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddObstacleArgs, AdoptResultArgs, Command, ProjectSession, ProjectSessionBuilder,
    SetToolpathEnabledArgs,
};

/// Half the side of the drawing (mm).
const HALF: f64 = 20.0;
/// The board thickness (mm).
const BOARD: f64 = 10.0;

/// The program of the session, with its rows. The export never refuses.
fn exported(session: &ProjectSession) -> ExportedGcode {
    session
        .export_gcode_checked(None)
        .expect("no finding refuses an export")
}

/// The rows of `id`, and the count of header lines that hold the id.
fn rows_and_lines<'a>(program: &'a ExportedGcode, id: &str) -> (Vec<&'a ExportWarning>, usize) {
    let rows = program.warnings.iter().filter(|w| w.id == id).collect();
    let lines = program
        .gcode
        .lines()
        .filter(|line| line.contains("WARNING") && line.contains(id))
        .count();
    (rows, lines)
}

/// The program names `id` one time in the rows and one time in the header,
/// for the op `name`.
#[track_caller]
fn assert_named_once(session: &ProjectSession, id: &str, name: &str) {
    let program = exported(session);
    let (rows, lines) = rows_and_lines(&program, id);
    assert_eq!(rows.len(), 1, "{id}: rows {:?}", program.warnings);
    assert_eq!(lines, 1, "{id}: one header line");
    let row = rows.first().expect("the one row");
    assert_eq!(row.toolpath, name);
    assert!(
        row.detail.starts_with(&format!("Toolpath '{name}': ")),
        "{}",
        row.detail
    );
}

fn trace(depth: f64) -> OperationConfig {
    OperationConfig::Trace(TraceConfig {
        depth: Some(depth),
        depth_per_pass: Some(2.0),
        ..TraceConfig::default()
    })
}

fn pocket(stepover: f64) -> OperationConfig {
    OperationConfig::Pocket(PocketConfig {
        stepover: Some(stepover),
        floor: rs_cam_core::compute::floor::Floor::top(2.0),
        depth_per_pass: Some(2.0),
        pattern: PocketPattern::Contour,
        ..PocketConfig::default()
    })
}

/// One generated op on the square drawing, on the 10 mm board.
fn square_job(name: &str, tool: ToolConfig, op: OperationConfig) -> ProjectSession {
    let mut session = single_op_session(
        stock_under(HALF, BOARD),
        tool,
        polygon_model(vec![square_polygon(HALF / 2.0)], "square"),
        name,
        op,
    );
    generate(&mut session, 0);
    session
}

/// a. Finding B-7: a trace of depth 16 mm on a 10 mm board cuts 6 mm under
/// the board. The control goes exactly through (excess 0) and is silent.
#[test]
fn a_cut_under_the_board_is_in_the_header_g_headerwarn() {
    let session = square_job("Deep trace", endmill_tool_config(6.0), trace(16.0));
    assert_named_once(&session, ids::GEOM_DEPTH_BEYOND_STOCK, "Deep trace");

    let through = square_job("Through", endmill_tool_config(6.0), trace(BOARD));
    let (rows, _) = {
        let program = exported(&through);
        let (rows, lines) = rows_and_lines(&program, ids::GEOM_DEPTH_BEYOND_STOCK);
        (rows.len(), lines)
    };
    assert_eq!(rows, 0, "an exact through cut is not under the board");
}

/// A V-bit of `angle` degrees with a sharp tip.
fn v_bit(angle: f64) -> ToolConfig {
    ToolConfig::builder(ToolId::from_raw(0), ToolType::VBit)
        .diameter(25.0)
        .included_angle_deg(angle)
        .build()
}

fn chamfer(width: f64) -> OperationConfig {
    OperationConfig::Chamfer(ChamferConfig {
        chamfer_width: width,
        tip_offset: 0.0,
        ..ChamferConfig::default()
    })
}

/// b. Finding B-7, second part: a chamfer of width 7 mm with a 60 degree
/// bit has its tip 7 / tan(30 deg) = 12.1 mm under the top, so it cuts
/// 2.1 mm under a 10 mm board. With a 90 degree bit the tip is 7 mm down:
/// the control is silent.
#[test]
fn a_chamfer_tip_under_the_board_is_in_the_header_g_headerwarn() {
    let session = square_job("Chamfer 60", v_bit(60.0), chamfer(7.0));
    // Non-vacuity: the emitted tip is under the board.
    let lowest = |session: &ProjectSession| {
        session
            .result_at(0)
            .expect("a result")
            .annotated()
            .toolpath
            .moves
            .iter()
            .map(|m| m.target.z)
            .fold(f64::INFINITY, f64::min)
    };
    let tip = -(7.0 / 30.0_f64.to_radians().tan());
    assert!(
        (lowest(&session) - tip).abs() < 1e-6,
        "{}",
        lowest(&session)
    );
    assert!(tip < -BOARD);
    assert_named_once(&session, ids::GEOM_DEPTH_BEYOND_STOCK, "Chamfer 60");

    let shallow = square_job("Chamfer 90", v_bit(90.0), chamfer(7.0));
    assert!(lowest(&shallow) > -BOARD);
    let program = exported(&shallow);
    let (rows, _) = rows_and_lines(&program, ids::GEOM_DEPTH_BEYOND_STOCK);
    assert!(rows.is_empty(), "{rows:?}");
}

/// c. A contour pocket with a stepover near the tool diameter leaves wood
/// inside the drawing. The control clears the floor and is silent.
#[test]
fn wood_that_stays_is_in_the_header_g_headerwarn() {
    let session = square_job("Core left", endmill_tool_config(6.0), pocket(5.9));
    assert_named_once(&session, ids::GEOM_STANDING_MATERIAL, "Core left");

    let clean = square_job("Cleared", endmill_tool_config(6.0), pocket(2.0));
    let program = exported(&clean);
    let (rows, _) = rows_and_lines(&program, ids::GEOM_STANDING_MATERIAL);
    assert!(rows.is_empty(), "{rows:?}");
}

/// Two squares of side 20 mm and a neck of width 2 mm between them.
fn dumbbell() -> Polygon2 {
    let ring = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 9.0),
        (40.0, 9.0),
        (40.0, 0.0),
        (60.0, 0.0),
        (60.0, 20.0),
        (40.0, 20.0),
        (40.0, 11.0),
        (20.0, 11.0),
        (20.0, 20.0),
        (0.0, 20.0),
    ];
    Polygon2::new(ring.iter().map(|&(x, y)| P2::new(x, y)).collect())
}

/// d. A profile on the line of a dumbbell, 1.4 mm inside it: the neck is
/// 2 mm wide, so the loop splits into two rings.
#[test]
fn a_split_profile_loop_is_in_the_header_g_headerwarn() {
    let mut session = single_op_session_with(
        stock_under(80.0, BOARD),
        endmill_tool_config(6.0),
        polygon_model(vec![dumbbell()], "dumbbell"),
        "Split loop",
        OperationConfig::Profile(ProfileConfig {
            side: rs_cam_core::compute::operation_configs::ProfileSide::On,
            floor: rs_cam_core::compute::floor::Floor::top(3.0),
            depth_per_pass: Some(3.0),
            stock_to_leave_radial: Some(-1.4),
            ..ProfileConfig::default()
        }),
        |tc| tc.dressups = rs_cam_core::compute::config::DressupConfig::default(),
    );
    generate(&mut session, 0);
    assert_named_once(&session, ids::GEOM_PROFILE_LOOP_SPLIT, "Split loop");
}

/// A closed loop with no straight side has all its tabs, spaced evenly: the
/// note informs only. An open path takes none of the tabs asked, so the part
/// can come loose: the finding is in the header.
#[test]
fn a_missing_tab_is_in_the_header_and_even_spacing_is_not_g_headerwarn() {
    let job = |drawing: Polygon2| {
        let mut session = single_op_session_with(
            stock_under(80.0, BOARD),
            endmill_tool_config(6.0),
            polygon_model(vec![drawing], "drawing"),
            "Tabs",
            OperationConfig::Profile(ProfileConfig {
                side: rs_cam_core::compute::operation_configs::ProfileSide::On,
                floor: rs_cam_core::compute::floor::Floor::top(3.0),
                depth_per_pass: Some(3.0),
                tab_count: 4,
                ..ProfileConfig::default()
            }),
            |tc| tc.dressups = rs_cam_core::compute::config::DressupConfig::default(),
        );
        generate(&mut session, 0);
        session
    };
    let round = job(Polygon2::new(
        (0..72)
            .map(|step| f64::from(step) * std::f64::consts::TAU / 72.0)
            .map(|angle| P2::new(HALF * angle.cos(), HALF * angle.sin()))
            .collect(),
    ));
    let found = round.diagnose_toolpath(0).expect("diagnostics");
    assert!(
        found
            .iter()
            .any(|d| d.id.as_str() == ids::GEOM_TAB_EVEN_SPACING),
        "non-vacuity: the tabs are spaced evenly"
    );
    assert!(ids::warn_danger(ids::GEOM_TAB_EVEN_SPACING).is_none());
    let program = exported(&round);
    assert!(
        !program.gcode.contains("geom.tab_"),
        "{:?}",
        program.warnings
    );

    let open = job(Polygon2::open_path(vec![
        P2::new(-HALF, 0.0),
        P2::new(HALF, 0.0),
    ]));
    assert_named_once(&open, ids::GEOM_TAB_PLACEMENT, "Tabs");
}

/// The program of the K6 project. Its ops raise gate findings.
fn k6_program() -> (ProjectSession, ExportedGcode) {
    let session = k6_project::generated_and_simulated();
    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone());
    let program = session
        .export_gcode_checked(trace.as_deref())
        .expect("no finding refuses an export");
    (session, program)
}

/// f. Each `(id, op)` comes one time, with the text of its own gate. A
/// finding that a current simulation supersedes does not come, and an
/// `INFO` finding does not come.
#[test]
fn a_finding_comes_one_time_and_only_when_it_is_active_g_headerwarn() {
    let (session, program) = k6_program();
    let mut seen = std::collections::HashSet::new();
    for row in &program.warnings {
        assert!(
            seen.insert((row.id, row.toolpath_id)),
            "{} comes two times: {:?}",
            row.id,
            program.warnings
        );
    }
    // The gate of the gouge raised it, so the general gate adds no second
    // row. Non-vacuity: the diagnostics hold the finding too.
    let gouge = session
        .diagnose_toolpath(k6_project::GOUGE)
        .expect("the op has diagnostics");
    assert!(
        gouge
            .iter()
            .any(|d| d.id.as_str() == ids::SAFETY_CUTS_INTO_MODEL)
    );
    let (rows, lines) = rows_and_lines(&program, ids::SAFETY_CUTS_INTO_MODEL);
    assert_eq!((rows.len(), lines), (1, 1), "{:?}", program.warnings);

    // The simulation measured the core contact, so its row stands for the
    // plunge that generation found.
    let (descent, _) = rows_and_lines(&program, ids::SAFETY_NON_CENTRE_CUTTING_DESCENT);
    let (plunge, _) = rows_and_lines(&program, ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE);
    assert_eq!((descent.len(), plunge.len()), (1, 0));

    // An INFO finding, and a finding that waits for a simulation, inform
    // only. Non-vacuity: the emitted ops hold an INFO finding.
    let mut info = 0;
    for index in [k6_project::INVERTED, k6_project::GOUGE, k6_project::PLUNGE] {
        let id = session.toolpath_configs().get(index).map(|tc| tc.id);
        for d in session.diagnose_toolpath(index).expect("diagnostics") {
            if ids::warn_danger(d.id.as_str()).is_some() && d.state == DiagnosticState::Current {
                continue;
            }
            if ids::warn_danger(d.id.as_str()).is_none() {
                info += 1;
            }
            assert!(
                !program
                    .warnings
                    .iter()
                    .any(|w| w.id == d.id.as_str() && w.toolpath_id == id),
                "{} informs only: {:?}",
                d.id.as_str(),
                program.warnings
            );
        }
    }
    assert!(info > 0, "non-vacuity: the ops hold an INFO finding");
}

/// g. Two deep traces. A program that holds one of them names that one
/// only; a program that holds none names nothing.
#[test]
fn an_op_outside_the_program_gives_no_row_g_headerwarn() {
    let mut stock = stock_under(HALF, BOARD);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool = builder.add_tool(endmill_tool_config(6.0));
    let tool = builder.tools().get(tool).map(|t| t.id).expect("the tool");
    let model = builder.add_model(polygon_model(vec![square_polygon(HALF / 2.0)], "square"));
    for name in ["First", "Second"] {
        let _ = builder
            .add_toolpath(0, toolpath_config(name, trace(16.0), tool, model))
            .expect("a fresh session takes the op");
    }
    let mut session = builder.build();
    generate(&mut session, 0);
    generate(&mut session, 1);

    let report = session.tool_load_report_for(None);
    let named = |emitted: &[usize]| {
        let mut names: Vec<String> = session
            .export_warnings(emitted, &[], &report, None)
            .into_iter()
            .filter(|w| w.id == ids::GEOM_DEPTH_BEYOND_STOCK)
            .map(|w| w.toolpath)
            .collect();
        names.sort();
        names
    };
    assert_eq!(named(&[0, 1]), ["First", "Second"]);
    assert_eq!(named(&[1]), ["Second"]);
    let rows = session.export_warnings(&[1], &[], &report, None);
    assert!(
        rows.iter().all(|w| w.toolpath == "Second"),
        "each row names the op of the program: {rows:?}"
    );
    let none = session.export_warnings(&[], &[], &report, None);
    assert!(none.is_empty(), "{none:?}");
}

/// h. A clean job (the K6 pocket with the speeds of Suggest) has no line of
/// a finding, and its program is the program of the same moves with no
/// rows.
#[test]
fn a_clean_job_gets_no_new_line_g_headerwarn() {
    let mut session = k6_project::generated_and_simulated();
    for index in [k6_project::GOUGE, k6_project::PLUNGE, k6_project::LEFT_OUT] {
        let _ = session
            .apply(Command::SetToolpathEnabled(SetToolpathEnabledArgs {
                index,
                enabled: false,
            }))
            .expect("the op takes the switch");
    }
    let index = k6_project::INVERTED;
    let _ = session
        .apply(Command::SetToolpathHeights(
            rs_cam_core::session::SetToolpathHeightsArgs {
                index,
                heights: rs_cam_core::compute::config::HeightsConfig::default(),
            },
        ))
        .expect("the default heights are in order");
    let _ = session
        .apply(Command::ApplyFeeds(rs_cam_core::session::ApplyFeedsArgs {
            index,
            pick: None,
            explored: None,
        }))
        .expect("Suggest serves the 6 mm end mill");
    session
        .generate_toolpath(index, &AtomicBool::new(false))
        .expect("the op generates");
    let opts = rs_cam_core::session::SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        skip_ids: Vec::new(),
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone());
    assert!(trace.is_some(), "non-vacuity: the job is simulated");
    let program = session
        .export_gcode_checked(trace.as_deref())
        .expect("no finding refuses an export");
    assert!(program.warnings.is_empty(), "{:?}", program.warnings);
    assert!(!program.gcode.contains("WARNING"), "{}", program.gcode);
}

/// Simulate at a 0.5 mm cell, with the feeds of the ops.
fn simulate(session: &mut ProjectSession) {
    let opts = rs_cam_core::session::SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..rs_cam_core::session::SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
}

/// The diagnosis of op 0 holds `id` as a current finding, with the text
/// `part`: the finding stands, and the app shows it.
#[track_caller]
fn assert_diagnosed(session: &ProjectSession, id: &str, part: &str) {
    let found = session.diagnose_toolpath(0).expect("diagnostics");
    assert!(
        found.iter().any(|d| d.id.as_str() == id
            && d.state == DiagnosticState::Current
            && d.message.contains(part)),
        "non-vacuity: {id} stands: {:?}",
        found
            .iter()
            .map(|d| (d.id.as_str(), d.message.as_str()))
            .collect::<Vec<_>>()
    );
    assert!(ids::warn_danger(id).is_some(), "{id} warns");
}

/// The program of `session` has no row and no header line of `id`.
#[track_caller]
fn assert_not_in_the_header(session: &ProjectSession, id: &str) {
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone());
    let program = session
        .export_gcode_checked(trace.as_deref())
        .expect("no finding refuses an export");
    let (rows, lines) = rows_and_lines(&program, id);
    assert_eq!((rows.len(), lines), (0, 0), "{rows:?}");
}

/// i. A slot of one 9 mm pass at 4000 mm/min is over the machine force budget. The budget
/// stands in for an unmeasured frame, so `CriterionStatus::warns_on_export`
/// says no: the finding stands in the app and the header has no line.
#[test]
fn a_depth_over_the_force_budget_is_not_in_the_header_g_headerwarn() {
    let mut session = square_job(
        "Deep slot",
        endmill_tool_config(6.0),
        OperationConfig::Trace(TraceConfig {
            depth: Some(9.0),
            depth_per_pass: Some(9.0),
            feed_rate: Some(4000.0),
            ..TraceConfig::default()
        }),
    );
    simulate(&mut session);
    assert_diagnosed(&session, ids::LOAD_DEPTH_EXCEEDS, "");
    assert_not_in_the_header(&session, ids::LOAD_DEPTH_EXCEEDS);
}

/// i. A cut into the stock to leave stays above the model, so
/// `ModelGougeFinding::warns_at_export` says no (B2). The same finding, one
/// millimetre into the model, is in the header: the control.
#[test]
fn a_cut_into_the_leave_is_not_in_the_header_g_headerwarn() {
    let job = |below_surface_mm: f64| {
        let mut session = k6_project::generated_and_simulated();
        let index = k6_project::GOUGE;
        let mut result = session.result_at(index).expect("a result").clone();
        let gouge = result.stats.model_gouge.as_mut().expect("the guard ran");
        assert!(gouge.gouges());
        gouge.below_surface_mm = below_surface_mm;
        let _ = session
            .apply(Command::AdoptResult(AdoptResultArgs {
                index,
                revision: session.toolpath_revision_at(index),
                result: Box::new(result),
            }))
            .expect("the revision is current");
        session
    };
    let rows = |session: &ProjectSession| {
        let program = exported(session);
        rows_and_lines(&program, ids::SAFETY_CUTS_INTO_MODEL).1
    };
    let leave = job(-0.2);
    assert!(
        leave
            .diagnose_toolpath(k6_project::GOUGE)
            .expect("diagnostics")
            .iter()
            .any(|d| d.id.as_str() == ids::SAFETY_CUTS_INTO_MODEL
                && d.state == DiagnosticState::Current),
        "non-vacuity: the finding stands"
    );
    assert_eq!(rows(&leave), 0);
    assert_eq!(rows(&job(1.0)), 1);
}

/// i. A simple drill of 3 mm to 21 mm has the chip welding ratio 7. The
/// limit of softwood is 8: the gate says "approaching", and the header has no
/// line of it. The peck gate is over its limit 6, so its line comes: the
/// special gate judges each row. To 6 mm all three gates are inside, and
/// their ids inform only.
#[test]
fn a_drill_gate_inside_its_limit_is_not_in_the_header_g_headerwarn() {
    let job = |depth: f64| {
        let OperationConfig::Drill(mut config) = drill() else {
            unreachable!("`drill` builds a Drill");
        };
        config.floor = rs_cam_core::compute::floor::Floor::top(depth);
        config.cycle = DrillCycleType::Simple;
        config.feed_rate = Some(300.0);
        let mut session = single_op_session(
            stock_under(HALF, 30.0),
            endmill_tool_config(3.0),
            polygon_model_with_points(Vec::new(), &HOLES, "holes"),
            "Holes",
            OperationConfig::Drill(config),
        );
        generate(&mut session, 0);
        session
    };
    let drill_rows = |session: &ProjectSession| {
        let program = exported(session);
        let ids = program.warnings.iter().map(|w| w.id);
        ids.filter(|id| id.starts_with("drill."))
            .collect::<Vec<_>>()
    };
    let near = job(21.0);
    assert_diagnosed(&near, ids::DRILL_CHIP_WELDING, "approaching limit");
    assert_eq!(drill_rows(&near), [ids::DRILL_PECK_ADEQUACY]);

    let deep = drill_rows(&job(27.0));
    assert!(deep.contains(&ids::DRILL_CHIP_WELDING), "{deep:?}");

    let shallow = job(6.0);
    assert!(drill_rows(&shallow).is_empty());
    let found = shallow.diagnose_toolpath(0).expect("diagnostics");
    for id in [
        ids::DRILL_CHIP_WELDING_WITHIN,
        ids::DRILL_PECK_ADEQUACY_WITHIN,
        ids::DRILL_PLUNGE_FEED_WITHIN,
    ] {
        assert!(found.iter().any(|d| d.id.as_str() == id), "{id}");
        assert!(ids::warn_danger(id).is_none(), "{id} informs only");
    }
}

/// The three holes of the drill tests.
const HOLES: [[f64; 2]; 3] = [[-12.0, 0.0], [0.0, 0.0], [12.0, 0.0]];

/// A drill of [`HOLES`] to the depth 6 mm, in one stroke per hole.
fn drill() -> OperationConfig {
    let mut op = OperationConfig::Drill(DrillConfig {
        floor: rs_cam_core::compute::floor::Floor::top(6.0),
        ..DrillConfig::default()
    });
    rs_cam_core::compute::fixture_values::fill_unset_geometry(&mut op);
    op
}

/// A clamp from the board bottom to `max` Z over the board, clearance 1 mm.
fn add_clamp(session: &mut ProjectSession, min: [f64; 2], max: [f64; 3], enabled: bool) {
    let _ = session
        .apply(Command::AddObstacle(AddObstacleArgs {
            setup_index: 0,
            obstacle: Box::new(Obstacle {
                id: rs_cam_core::ids::ObstacleId::from_raw(0),
                name: "Clamp".to_owned(),
                enabled,
                clearance: 1.0,
                geometry: ObstacleGeometry::Box {
                    min: [min[0], min[1], -BOARD],
                    max,
                },
            }),
        }))
        .expect("a valid clamp");
}

/// The rows of the obstacle finding.
fn obstacle_rows(session: &ProjectSession) -> Vec<String> {
    let program = exported(session);
    let (rows, _) = rows_and_lines(&program, ids::GEOM_OBSTACLE_REMOVED_CUT);
    rows.iter().map(|w| w.detail.clone()).collect()
}

/// (drilled, selected): the hole count that the drill gates state.
fn hole_count(session: &ProjectSession, index: usize) -> (usize, usize) {
    let result = session.result_at(index).expect("a result");
    let view = result.op_data.drill_op().expect("a drill view");
    let report = session.tool_load_report_for(None);
    let id = session.toolpath_configs().get(index).expect("the op").id;
    let population = report
        .per_toolpath
        .iter()
        .find(|v| v.toolpath_id == id)
        .and_then(|v| v.drill_gates.as_ref())
        .and_then(|gates| gates.population)
        .expect("the drill gates state their holes");
    assert_eq!(view.holes.len(), population.contributing);
    (population.contributing, population.offered)
}

/// C-6. A clamp stands over one hole of three. The program drills two; the
/// finding names the hole, and the hole count is 2 of 3. The same clamp,
/// disabled, gives no line and 3 of 3.
#[test]
fn a_hole_under_a_clamp_is_in_the_header_g_headerwarn() {
    let job = |enabled: bool| {
        let mut session = single_op_session(
            stock_under(HALF, BOARD),
            endmill_tool_config(6.0),
            polygon_model_with_points(Vec::new(), &HOLES, "holes"),
            "Holes",
            drill(),
        );
        add_clamp(&mut session, [10.0, -2.0], [14.0, 2.0, 5.0], enabled);
        generate(&mut session, 0);
        session
    };
    let session = job(true);
    assert_named_once(&session, ids::GEOM_OBSTACLE_REMOVED_CUT, "Holes");
    let rows = obstacle_rows(&session);
    let detail = rows.first().expect("one row");
    assert!(
        detail.contains("'Clamp'") && detail.contains("1 hole is not drilled"),
        "{detail}"
    );
    assert!(detail.contains("X12.000 Y0.000"), "{detail}");
    assert_eq!(hole_count(&session, 0), (2, 3));

    let off = job(false);
    assert!(obstacle_rows(&off).is_empty());
    assert_eq!(hole_count(&off, 0), (3, 3));
}

/// C-6, the other side. A hole 6 mm deep is past a flute of 5 mm and meets
/// the holder at a stick-out of 6 mm, so both reach lines come. A clamp over
/// that hole removes it: the program does not drill it, and no reach line
/// names it. The clamp beside the hole is the control.
#[test]
fn a_hole_that_a_clamp_removes_gives_no_reach_line_g_headerwarn() {
    let job = |clamp_x: f64| {
        let mut tool = endmill_tool_config(6.0);
        tool.set_cutting_length(ToolFact::Stated(5.0));
        tool.set_stickout(ToolFact::Stated(6.0));
        let mut stock = stock_under(HALF, BOARD);
        rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
        let mut builder = ProjectSessionBuilder::new().stock(stock);
        let tool = builder.add_tool(tool);
        let tool = builder.tools().get(tool).map(|t| t.id).expect("the tool");
        let square = builder.add_model(polygon_model(vec![square_polygon(5.0)], "square"));
        let hole = builder.add_model(polygon_model_with_points(
            Vec::new(),
            &[[12.0, 0.0]],
            "hole",
        ));
        // The trace keeps the program not empty when the hole is gone.
        for (name, op, model) in [("Trace", trace(2.0), square), ("Hole", drill(), hole)] {
            let _ = builder
                .add_toolpath(0, toolpath_config(name, op, tool, model))
                .expect("a fresh session takes the op");
        }
        let mut session = builder.build();
        // Under the holder of the trace (tip -2, stick-out 6), so the clamp
        // takes the hole only.
        add_clamp(
            &mut session,
            [clamp_x - 2.0, -2.0],
            [clamp_x + 2.0, 2.0, 1.0],
            true,
        );
        generate(&mut session, 0);
        generate(&mut session, 1);
        simulate(&mut session);
        session
    };
    let reach = [ids::TOOL_REACH_TO_HOLDER, ids::TOOL_FLUTE_OVERREACH];

    let stays = job(-15.0);
    for id in reach {
        assert_named_once(&stays, id, "Hole");
    }
    let removed = job(12.0);
    assert_named_once(&removed, ids::GEOM_OBSTACLE_REMOVED_CUT, "Hole");
    for id in reach {
        assert_not_in_the_header(&removed, id);
    }
}

/// C-6. A trace crosses a clamp. The tool radius 3 mm and the clearance
/// 1 mm grow the clamp from Y -3..3 to Y -7..7, so 14 mm of the side at
/// X 10 is gone. The control moves the clamp off the line, between two
/// traces: only a rapid rises over it, and no cut is lost.
#[test]
fn a_cut_that_a_clamp_removes_is_in_the_header_g_headerwarn() {
    let mut session = single_op_session(
        stock_under(HALF, BOARD),
        endmill_tool_config(6.0),
        polygon_model(vec![square_polygon(HALF / 2.0)], "square"),
        "Trace",
        trace(2.0),
    );
    add_clamp(&mut session, [8.0, -3.0], [12.0, 3.0, 5.0], true);
    generate(&mut session, 0);
    assert_named_once(&session, ids::GEOM_OBSTACLE_REMOVED_CUT, "Trace");
    let result = session.result_at(0).expect("a result");
    let lost = result
        .stats
        .obstacle_removed_cut
        .as_ref()
        .expect("the finding");
    // The clearance and the radius are two grows. Each adds the flatten
    // deviation 0.01 mm (`compute::obstacle`) at each of the two ends.
    assert!((lost.length_mm - 14.04).abs() < 1e-6, "{lost:?}");
    assert!(lost.holes.is_empty());

    let over = |clamped: bool| {
        let mut session = single_op_session(
            stock_under(40.0, BOARD),
            endmill_tool_config(6.0),
            polygon_model(
                vec![
                    Polygon2::rectangle(-30.0, -10.0, -15.0, 10.0),
                    Polygon2::rectangle(15.0, -10.0, 30.0, 10.0),
                ],
                "two",
            ),
            "Two traces",
            trace(2.0),
        );
        // The clamp stands higher than the rapids of the job.
        add_clamp(&mut session, [-2.0, -20.0], [2.0, 20.0, 25.0], clamped);
        generate(&mut session, 0);
        session
    };
    let clamped = over(true);
    assert!(obstacle_rows(&clamped).is_empty());
    // Non-vacuity: the rapid from trace to trace rises over the clamp.
    let traverse = |session: &ProjectSession| {
        let result = session.result_at(0).expect("a result");
        let moves = &result.toolpath().moves;
        let heights = moves.windows(2).filter_map(|w| match w {
            [a, b] if !b.move_type.is_cutting() && a.target.x * b.target.x < 0.0 => {
                Some(a.target.z.max(b.target.z))
            }
            _ => None,
        });
        heights.fold(f64::MIN, f64::max)
    };
    assert!(traverse(&over(false)) > 0.0);
    assert!(traverse(&over(false)) < 25.0);
    assert!(traverse(&clamped) > 25.0);
}

/// C-9. A through pocket opens the board around the middle hole. The drill
/// on the remaining stock leaves that hole out; the note names it, and the
/// hole count is 2 of 3.
#[test]
fn a_hole_over_an_opening_is_in_the_header_g_headerwarn() {
    let mut stock = stock_under(HALF, BOARD);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool = builder.add_tool(endmill_tool_config(6.0));
    let tool = builder.tools().get(tool).map(|t| t.id).expect("the tool");
    let square = builder.add_model(polygon_model(vec![square_polygon(5.0)], "square"));
    let holes = builder.add_model(polygon_model_with_points(Vec::new(), &HOLES, "holes"));
    let OperationConfig::Pocket(mut opening) = pocket(2.0) else {
        unreachable!("`pocket` builds a Pocket");
    };
    opening.floor = rs_cam_core::compute::floor::Floor::top(BOARD);
    let _ = builder
        .add_toolpath(
            0,
            toolpath_config("Opening", OperationConfig::Pocket(opening), tool, square),
        )
        .expect("a fresh session takes the op");
    let mut rest = toolpath_config("Rest holes", drill(), tool, holes);
    rest.stock_source = StockSource::FromRemainingStock;
    let _ = builder
        .add_toolpath(0, rest)
        .expect("a fresh session takes the op");
    let mut session = builder.build();
    generate(&mut session, 0);
    simulate(&mut session);
    generate(&mut session, 1);

    assert_named_once(&session, ids::GEOM_SELECTION_NOTE, "Rest holes");
    let program = exported(&session);
    let (rows, _) = rows_and_lines(&program, ids::GEOM_SELECTION_NOTE);
    let detail = &rows.first().expect("one row").detail;
    assert!(detail.contains("no stock stands over the hole"), "{detail}");
    assert_eq!(hole_count(&session, 1), (2, 3));
}
