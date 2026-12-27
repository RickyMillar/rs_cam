//! G-NOTSIM (queue row 21,
//! `planning/cut_safety_review_2026-12-23/design_21_missing_warnings.md`
//! section 2 "S1"): a program with a toolpath that no current simulation
//! covers has ONE line that says it, and that the rapid moves, the holder
//! and the cutting loads are not checked.
//!
//! Before this stage the header held four "not measured" lines per op and
//! no line that said why, or that the rapid moves and the holder were not
//! checked. The row only warns: each export here writes its program.
//!
//! The project: three pockets and a drill op on one board.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::session::{
    generate, polygon_model_with_points, square_polygon, stock_under, toolpath_config,
};
use common::tools::endmill_tool_config;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{DrillConfig, PocketConfig, PocketPattern};
use rs_cam_core::diagnostics::{Danger, ids};
use rs_cam_core::gcode::{ExportWarning, ExportedGcode, load_findings, program_without_comments};
use rs_cam_core::limits::CutGroup;
use rs_cam_core::session::{
    Command, FeedModulationSwitch, ProjectSession, ProjectSessionBuilder,
    ReplaceToolpathConfigArgs, SetFeedModulationArgs, SimulationOptions, SimulationResolution,
};
use rs_cam_core::stock::simulation_cut::SimulationCutTrace;
use rs_cam_core::tool_load::verdict::{
    ChipBounds, ChipBoundsSource, ChipSide, ChiploadMetric, ChiploadStatistic, ChiploadVerdict,
    Confidence, SampleEvidence,
};
use rs_cam_core::tool_load::{GroupCell, UnmodeledReason};

/// Half the side of the drawing, and the board thickness (mm).
const HALF: f64 = 20.0;
const BOARD: f64 = 10.0;
const SIM_CELL: f64 = 0.5;
/// The toolpaths, in index order. The last one is the drill op.
const NAMES: [&str; 4] = ["First", "Second", "Third", "Holes"];
const DRILL: usize = 3;
const NOT_CHECKED: &str = "Rapid moves, the holder and the cutting loads are not checked.";
const NO_CAPS: &str = " The feed caps did not run.";

/// The session with the ops of `kept` generated, in index order.
fn session(kept: &[usize]) -> ProjectSession {
    let mut stock = stock_under(HALF, BOARD);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool = builder.add_tool(endmill_tool_config(6.0));
    let tool = builder.tools()[tool].id;
    let model = builder.add_model(polygon_model_with_points(
        vec![square_polygon(HALF / 2.0)],
        &[[-15.0, -15.0], [15.0, 15.0]],
        "board",
    ));
    for &index in kept {
        let op = if index == DRILL {
            OperationConfig::Drill(DrillConfig::default())
        } else {
            OperationConfig::Pocket(PocketConfig {
                stepover: Some(2.0),
                floor: rs_cam_core::compute::floor::Floor::top(1.0 + index as f64),
                depth_per_pass: Some(1.0),
                pattern: PocketPattern::Contour,
                ..PocketConfig::default()
            })
        };
        let _ = builder
            .add_toolpath(0, toolpath_config(NAMES[index], op, tool, model))
            .expect("a fresh session takes the op");
    }
    let mut session = builder.build();
    for index in 0..kept.len() {
        generate(&mut session, index);
    }
    session
}

fn simulate(session: &mut ProjectSession) {
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(SIM_CELL),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
}

fn trace_of(session: &ProjectSession) -> Arc<SimulationCutTrace> {
    session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone())
        .expect("the simulation holds its cut trace")
}

fn exported(session: &ProjectSession, trace: Option<&SimulationCutTrace>) -> ExportedGcode {
    session
        .export_gcode_checked(trace)
        .expect("no finding refuses an export")
}

fn rows<'a>(program: &'a ExportedGcode, id: &str) -> Vec<&'a ExportWarning> {
    program.warnings.iter().filter(|w| w.id == id).collect()
}

/// The program states `label` one time as not simulated, in the rows and in
/// the header, with the exact text.
#[track_caller]
fn assert_said_once<'a>(
    program: &'a ExportedGcode,
    label: &str,
    detail: &str,
) -> &'a ExportWarning {
    let found = rows(program, ids::EXPORT_NOT_SIMULATED);
    assert_eq!(found.len(), 1, "one row: {:?}", program.warnings);
    let row = found[0];
    assert_eq!(
        (row.toolpath.as_str(), row.danger),
        (label, Danger::Machine)
    );
    assert_eq!(row.detail, detail);
    let line = format!(
        "(WARNING Machine export.not_simulated {label}: \
         Not simulated: rapids, holder and loads not checked)"
    );
    assert_eq!(
        program.gcode.lines().filter(|l| *l == line).count(),
        1,
        "{line}\n{}",
        program.gcode
    );
    row
}

/// The rows "not measured" of the program, as `(id, toolpath)`.
fn unmodeled(program: &ExportedGcode) -> Vec<(&str, &str)> {
    program
        .warnings
        .iter()
        .filter(|w| w.id.ends_with(".unmodeled"))
        .map(|w| (w.id, w.toolpath.as_str()))
        .collect()
}

/// a. No simulation: one row for the four ops, and no "not measured" row.
#[test]
fn no_simulation_gives_one_line_g_notsim() {
    let session = session(&[0, 1, 2, DRILL]);
    let program = exported(&session, None);
    let row = assert_said_once(
        &program,
        "First and 3 more",
        &format!("4 of 4 toolpaths have no current simulation. {NOT_CHECKED}{NO_CAPS}"),
    );
    assert_eq!(row.toolpath_id, None, "a row of more ops is of no op");
    assert_eq!(unmodeled(&program), [], "one line says it, not four per op");
    assert!(!program_without_comments(&program.gcode).trim().is_empty());
}

/// b. With the feed modulation off, no cap waits, so the row names none.
#[test]
fn the_row_names_the_caps_only_when_they_wait_g_notsim() {
    let mut session = session(&[0]);
    let _ = session
        .apply(Command::SetFeedModulation(SetFeedModulationArgs {
            switch: FeedModulationSwitch::Off,
        }))
        .expect("the switch");
    let program = exported(&session, None);
    let row = assert_said_once(
        &program,
        "First",
        &format!("1 of 1 toolpaths has no current simulation. {NOT_CHECKED}"),
    );
    assert_eq!(row.toolpath_id, Some(session.toolpath_configs()[0].id));
}

/// c. One stale op of three: the row is of that op, and the ops with a
/// current simulation get no row.
#[test]
fn one_stale_op_is_the_one_named_g_notsim() {
    let mut session = session(&[0, 1, 2]);
    simulate(&mut session);
    let trace = trace_of(&session);
    let mut config = session.toolpath_configs()[1].clone();
    if let OperationConfig::Pocket(params) = &mut config.operation {
        params.stepover = Some(1.5);
    }
    let _ = session
        .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
            index: 1,
            config: Box::new(config),
        }))
        .expect("the edit");
    for index in 0..3 {
        generate(&mut session, index);
    }
    assert_eq!(session.ops_not_simulated(&[0, 1, 2], Some(&trace)), [1]);
    let program = exported(&session, Some(&trace));
    let row = assert_said_once(
        &program,
        "Second",
        &format!("1 of 3 toolpaths has no current simulation. {NOT_CHECKED}{NO_CAPS}"),
    );
    assert_eq!(row.toolpath_id, Some(session.toolpath_configs()[1].id));
    assert!(
        !unmodeled(&program).iter().any(|(_, op)| *op == "Second"),
        "{:?}",
        program.warnings
    );
}

/// d. A fresh simulation of each op, the drill op included: no row and no
/// line, and the program differs from the one of (a) in comments only.
#[test]
fn a_fresh_simulation_gives_no_line_g_notsim() {
    let mut session = session(&[0, 1, 2, DRILL]);
    let before = exported(&session, None);
    simulate(&mut session);
    let trace = trace_of(&session);
    let program = exported(&session, Some(&trace));
    assert_eq!(
        rows(&program, ids::EXPORT_NOT_SIMULATED),
        Vec::<&ExportWarning>::new()
    );
    assert!(!program.gcode.contains(ids::EXPORT_NOT_SIMULATED));
    assert_eq!(
        program_without_comments(&before.gcode),
        program_without_comments(&program.gcode),
        "the row changes comment lines only"
    );
}

/// e. A drill op alone: its rapid moves are not checked either.
#[test]
fn a_drill_op_counts_g_notsim() {
    let session = session(&[DRILL]);
    let program = exported(&session, None);
    let _ = assert_said_once(
        &program,
        "Holes",
        &format!("1 of 1 toolpaths has no current simulation. {NOT_CHECKED}{NO_CAPS}"),
    );
}

/// f. An op with a CURRENT simulation whose load rows still read "no
/// simulation" lost its evidence. No other line says that, so the rows stay.
#[test]
fn a_fresh_op_with_a_lost_reason_keeps_its_rows_g_notsim() {
    let mut session = session(&[0, 1]);
    simulate(&mut session);
    let trace = trace_of(&session);
    assert!(session.ops_not_simulated(&[0, 1], Some(&trace)).is_empty());
    let lost = session.build_tool_load_report(None);
    let waiting = load_findings(&lost)
        .rows
        .iter()
        .filter(|r| r.awaits_simulation)
        .count();
    assert!(
        waiting > 0,
        "non-vacuity: the report waits for a simulation"
    );
    let program = session
        .export_gcode_with_report(&lost)
        .expect("no finding refuses an export");
    assert_eq!(rows(&program, ids::EXPORT_NOT_SIMULATED).len(), 0);
    assert_eq!(unmodeled(&program).len(), waiting, "{:?}", program.warnings);
}

/// g. A reason that no simulation can fill keeps its own row beside the new
/// one: here, no vendor data for the chipload.
#[test]
fn another_reason_keeps_its_row_g_notsim() {
    let session = session(&[0]);
    let mut report = session.build_tool_load_report(None);
    report.per_toolpath[0].chipload = ChiploadVerdict::Unmodeled {
        reason: UnmodeledReason::NoVendorData,
    };
    let program = session
        .export_gcode_with_report(&report)
        .expect("no finding refuses an export");
    assert_eq!(rows(&program, ids::EXPORT_NOT_SIMULATED).len(), 1);
    assert_eq!(
        unmodeled(&program),
        [(ids::LOAD_CHIPLOAD_UNMODELED, "First")]
    );
}

/// i. A load with no model under a CURRENT simulation: its row stays, and no
/// row says that the op is not simulated.
#[test]
fn a_load_with_no_model_warns_under_a_current_simulation_g_notsim() {
    let mut session = session(&[0]);
    simulate(&mut session);
    let trace = trace_of(&session);
    let mut report = session.build_tool_load_report(Some(&trace));
    assert_eq!(
        load_findings(&report)
            .rows
            .iter()
            .filter(|r| r.id == ids::LOAD_CHIPLOAD_UNMODELED)
            .count(),
        0,
        "non-vacuity: the simulation measured the chipload"
    );
    report.per_toolpath[0].chipload = ChiploadVerdict::Unmodeled {
        reason: UnmodeledReason::NoVendorData,
    };
    let program = session
        .export_gcode_with_report(&report)
        .expect("no finding refuses an export");
    assert_eq!(rows(&program, ids::EXPORT_NOT_SIMULATED).len(), 0);
    let kept = rows(&program, ids::LOAD_CHIPLOAD_UNMODELED);
    assert_eq!(kept.len(), 1, "{:?}", program.warnings);
    assert!(program.gcode.contains(&kept[0].header_line()));
}

/// h. Two cut groups of one op over the chipload limit: one row and one
/// header line, and the detail holds both.
#[test]
fn two_groups_over_one_limit_print_one_line_g_notsim() {
    let mut session = session(&[0]);
    simulate(&mut session);
    let trace = trace_of(&session);
    let mut report = session.build_tool_load_report(Some(&trace));
    let over = |observed_mm_per_tooth: f64| ChiploadVerdict::Exceeds {
        side: ChipSide::High,
        triggering: ChiploadMetric {
            observed_mm_per_tooth,
            statistic: ChiploadStatistic::PeakInRange,
            evidence: SampleEvidence::empty(),
            bounds: ChipBounds {
                min_mm_per_tooth: None,
                max_mm_per_tooth: 0.07,
                source: ChipBoundsSource::VendorLut,
            },
        },
        confidence: Confidence::Validated,
    };
    let verdict = &mut report.per_toolpath[0];
    verdict.chipload = over(0.10);
    *verdict.groups.chipload.get_mut(CutGroup::Entry) = GroupCell::Judged {
        samples: 1,
        verdict: over(0.12),
    };
    let details: Vec<String> = load_findings(&report)
        .rows
        .into_iter()
        .filter(|r| r.id == ids::LOAD_CHIPLOAD_HIGH)
        .map(|r| r.detail)
        .collect();
    assert_eq!(details.len(), 2, "non-vacuity: two groups exceed");
    let program = session
        .export_gcode_with_report(&report)
        .expect("no finding refuses an export");
    let high = rows(&program, ids::LOAD_CHIPLOAD_HIGH);
    assert_eq!(high.len(), 1, "{:?}", program.warnings);
    assert_eq!(high[0].detail, details.join("; "));
    let lines = program
        .gcode
        .lines()
        .filter(|l| l.contains(ids::LOAD_CHIPLOAD_HIGH))
        .count();
    assert_eq!(lines, 1);
}
