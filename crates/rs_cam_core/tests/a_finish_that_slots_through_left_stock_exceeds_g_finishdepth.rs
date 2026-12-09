//! G-FINISHDEPTH — a finishing pass that slots through stock an earlier
//! pass left is a visible, warning exceedance (operator report 2026-12-07).
//!
//! # The defect this is red against
//!
//! On the Wanaka job a scallop finish with the R1 x 6 x 20 mm tapered ball
//! met stock that an earlier op had not cut and slotted through it: the
//! simulation measured a peak depth of 5.75 mm. The depth row of the force
//! budget has no bound on a one-sided finish (row `P28-02`), so it said
//! "depth no limit here"; no row, no finding and no export warning named
//! the cut. The vendor depth line of the chart said "Vendor DOC 3xD": the
//! SpeTool row factor 1.0 was multiplied by the shaft (6 mm), not by the
//! tip that the row is keyed at (2 mm, ruling A1).
//!
//! # The claims
//!
//! The tool is the Wanaka R1 x 6 x 20 mm tapered ball (the numbers of
//! `planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml`), on
//! white oak, over a flat plate at Z 10. The op is a Drop Cutter finish (a
//! one-sided finish pass, `NoDepthLimit::FinishPass`).
//!
//! 1. The ceiling is the row's printed depth at the key diameter: 1.0 x the
//!    2 mm tip = 2 mm, on the planned rows of `LimitId::VendorAxial`, on
//!    the drawn line and on the gate row (one number on three doors).
//! 2. The terrace case: the stock stands 5.75 mm over the plate (the Wanaka
//!    depth), so the finish cuts 5.75 mm deep. The gate row of the body is
//!    `Exceeds` with the gating tone, its face names the vendor depth, its
//!    detail says that the finishing pass met stock an earlier pass left,
//!    the load report holds the finishing verdict, and the export warns
//!    with `load.vendor_depth.exceeds`. The force-budget row keeps its scope
//!    answer (`NoNumber(NoBound)`), so the new row is what speaks.
//! 3. The finished case: the stock stands 0.2 mm over the plate. The same
//!    row is `Within` and the export does not warn with that id.
//! 4. Operator ruling 2026-12-07 (option A): a 2D roughing cut deeper than
//!    1 x D (a 6 mm end mill Pocket at 7 mm, at a light chip) but inside its
//!    force budget gets no vendor depth verdict: the row is
//!    `NoNumber(ForceBudgetSetsTheDepth)`, the force-budget row judges the
//!    depth, and the export does not warn with the vendor depth id.
//!
//! `cargo test -p rs_cam_core -q --test a_finish_that_slots_through_left_stock_exceeds_g_finishdepth`

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{mesh_model, single_op_session, stock_over};
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::DropCutterConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::diagnostics::{Severity, ids};
use rs_cam_core::limits::{CheckRow, CheckState, LimitId, NoNumberReason, Subject};
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{ProjectSession, SimulationOptions, SimulationResolution};
use rs_cam_core::tool_load::vendor_depth::{CutPass, VendorDepthVerdict};

/// The plate top (mm).
const PLATE_Z_MM: f64 = 10.0;
/// The half width of the plate (mm).
const HALF_MM: f64 = 6.0;
/// The Wanaka peak depth of the slotting finish (operator report).
const WANAKA_DEPTH_MM: f64 = 5.75;
/// A finish allowance well inside the ceiling.
const FINISHED_LEAVE_MM: f64 = 0.2;
/// The tip of the Wanaka tool (the review file: `diameter = 2.0`).
const TIP_MM: f64 = 2.0;
/// The SpeTool tapered row factor (`ap_max_factor` 1.0, "a cutting depth
/// that is equal to or less than the bit's diameter").
const ROW_FACTOR: f64 = 1.0;

/// The Wanaka R1 x 6 x 20 mm 2F tapered ball (review file, tool 4).
fn wanaka_tool() -> ToolConfig {
    let mut t = ToolConfig::test_default(ToolId::from_raw(1), ToolType::TaperedBallNose);
    t.diameter = TIP_MM;
    t.set_flute_count(ToolFact::Stated(2));
    t.set_cutting_length(ToolFact::Stated(20.0));
    t.set_taper_half_angle(ToolFact::Stated(5.7106));
    t.set_shank_diameter(ToolFact::Stated(6.0));
    t.shaft_diameter = 6.0;
    t.set_stickout(ToolFact::Stated(28.0));
    t
}

/// A Drop Cutter finish over the plate with the stock top `leave_mm` over
/// it, generated and simulated.
fn run(leave_mm: f64) -> ProjectSession {
    let stock = StockConfig {
        material: Material::SolidWood {
            species: WoodSpecies::WhiteOak,
        },
        ..stock_over(HALF_MM, PLATE_Z_MM + leave_mm)
    };
    let op = OperationConfig::DropCutter(DropCutterConfig {
        stepover: Some(0.5),
        // The op 45 speeds of the review file.
        feed_rate: Some(3657.0),
        plunge_rate: Some(240.0),
        spindle_rpm: Some(24_000),
        ..DropCutterConfig::default()
    });
    let mut session = single_op_session(
        stock,
        wanaka_tool(),
        mesh_model(height_field(HALF_MM, 1.0, |_, _| PLATE_Z_MM), "plate"),
        "Finish",
        op,
    );
    session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the finish generates");
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(0.25),
                ..SimulationOptions::default()
            },
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
    session
}

fn trace(
    session: &ProjectSession,
) -> Option<std::sync::Arc<rs_cam_core::stock::simulation_cut::SimulationCutTrace>> {
    session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone())
}

/// The headline gate row of the vendor row depth.
fn gate_row(session: &ProjectSession) -> CheckRow {
    let trace = trace(session);
    session
        .limit_rows(0, trace.as_ref())
        .expect("the toolpath has rows")
        .verdict()
        .into_iter()
        .find(|r| r.check().limit == LimitId::VendorAxial && r.is_headline())
        .expect("the vendor row depth has a headline row")
}

fn force_budget_row(session: &ProjectSession) -> CheckRow {
    let trace = trace(session);
    session
        .limit_rows(0, trace.as_ref())
        .expect("the toolpath has rows")
        .verdict()
        .into_iter()
        .find(|r| r.check().limit == LimitId::ForceBudget && r.is_headline())
        .expect("the force budget has a headline row")
}

fn vendor_verdict(session: &ProjectSession) -> VendorDepthVerdict {
    let trace = trace(session);
    session
        .build_tool_load_report(trace.as_deref())
        .per_toolpath
        .into_iter()
        .next()
        .expect("one verdict")
        .vendor_depth
}

fn export_ids(session: &ProjectSession) -> Vec<&'static str> {
    let trace = trace(session);
    session
        .export_gcode_checked(trace.as_deref())
        .expect("a warning never refuses the export")
        .warnings
        .iter()
        .map(|w| w.id)
        .collect()
}

#[test]
fn one_printed_depth_on_the_rows_the_line_and_the_gate() {
    let session = run(FINISHED_LEAVE_MM);
    let ceiling = ROW_FACTOR * TIP_MM;
    // The gate.
    let row = gate_row(&session);
    let bound = row.check().bound.expect("the gate row holds the ceiling");
    assert!(
        (bound - ceiling).abs() < 1e-9,
        "the gate ceiling is the row factor x the tip: {bound} against {ceiling}"
    );
    // The planned rows and the drawn line of the envelope.
    let env = session
        .safe_envelope(session.toolpath_config_at(0).expect("a toolpath"))
        .expect("the tool has an envelope")
        .expect("the envelope builds");
    let planned: Vec<&CheckRow> = env
        .rows()
        .iter()
        .filter(|r| r.check().limit == LimitId::VendorAxial && r.check().bound.is_some())
        .collect();
    assert!(!planned.is_empty(), "the envelope writes vendor depth rows");
    for r in &planned {
        let b = r.check().bound.expect("filtered");
        assert!(
            (b - ceiling).abs() < 1e-9,
            "a planned vendor depth row reads {b}, not {ceiling}: {}",
            r.face()
        );
    }
    let line = env
        .limit(rs_cam_core::feeds::envelope::LimitKind::VendorAxial)
        .expect("a 3D finish draws the vendor depth line (axial envelope Finish3d)");
    let rs_cam_core::feeds::envelope::Edge::ApCeiling { mm } = line.edge else {
        panic!("the vendor line is an ap ceiling: {:?}", line.edge);
    };
    assert!(
        (mm - ceiling).abs() < 1e-9,
        "the drawn line is {mm} mm, not {ceiling} mm (the shaft defect drew 6 mm)"
    );
}

#[test]
fn a_finish_through_a_left_terrace_exceeds_and_warns() {
    let session = run(WANAKA_DEPTH_MM);
    let verdict = vendor_verdict(&session);
    let VendorDepthVerdict::Exceeds {
        peak_mm,
        ceiling,
        role,
        ..
    } = &verdict
    else {
        panic!("the finish through 5.75 mm of stock exceeds: {verdict:?}");
    };
    assert_eq!(*role, CutPass::Finish, "the op is a finish pass");
    assert!(
        *peak_mm > ceiling.cap_mm && *peak_mm > WANAKA_DEPTH_MM - 0.5,
        "the measured depth is the terrace: {peak_mm} mm over {} mm",
        ceiling.cap_mm
    );
    let row = gate_row(&session);
    assert_eq!(row.check().state, CheckState::Exceeds, "{}", row.detail());
    assert!(
        matches!(row.subject(), Subject::Group { headline: true, .. }),
        "the headline group row"
    );
    assert!(
        row.face().contains("vendor depth"),
        "the face names the vendor depth: {}",
        row.face()
    );
    assert!(
        row.detail().contains("Finishing pass cuts") && row.detail().contains("earlier pass left"),
        "the detail names the problem in plain words: {}",
        row.detail()
    );
    assert_eq!(
        force_budget_row(&session).check().state,
        CheckState::NoNumber(NoNumberReason::NoBound),
        "the force budget keeps its scope answer on a finish pass"
    );
    let warnings = export_ids(&session);
    assert!(
        warnings.contains(&ids::LOAD_VENDOR_DEPTH_EXCEEDS),
        "the export warns: {warnings:?}"
    );
    // The finding of the session door: Critical on a finish pass, above the
    // Caution of the force-budget depth.
    let findings = session.diagnose_toolpath(0).expect("the toolpath");
    let finding = findings
        .iter()
        .find(|d| d.id.as_str() == ids::LOAD_VENDOR_DEPTH_EXCEEDS)
        .expect("the vendor depth finding");
    assert_eq!(finding.severity, Severity::Critical, "{}", finding.message);
    assert!(
        finding.message.contains("Finishing pass cuts"),
        "{}",
        finding.message
    );
}

#[test]
fn a_roughing_cut_past_one_diameter_keeps_its_force_budget() {
    use common::session::{polygon_model, single_op_session_with, square_polygon, stock_under};
    use rs_cam_core::compute::operation_configs::PocketConfig;
    const D_MM: f64 = 6.0;
    const DEPTH_MM: f64 = 7.0;
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = D_MM;
    tool.set_flute_count(ToolFact::Stated(2));
    tool.set_cutting_length(ToolFact::Stated(20.0));
    tool.set_shank_diameter(ToolFact::Stated(D_MM));
    tool.shaft_diameter = D_MM;
    tool.set_stickout(ToolFact::Stated(28.0));
    let stock = StockConfig {
        material: Material::SolidWood {
            species: WoodSpecies::WhiteOak,
        },
        ..stock_under(10.0, 12.0)
    };
    let op = OperationConfig::Pocket(PocketConfig {
        stepover: Some(1.0),
        floor: rs_cam_core::compute::floor::Floor::top(DEPTH_MM),
        depth_per_pass: Some(DEPTH_MM),
        feed_rate: Some(300.0),
        plunge_rate: Some(150.0),
        spindle_rpm: Some(18_000),
        ..PocketConfig::default()
    });
    let mut session = single_op_session_with(
        stock,
        tool,
        polygon_model(vec![square_polygon(10.0)], "pocket"),
        "Pocket",
        op,
        |tc| tc.dressups.feed_optimization = false,
    );
    session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the pocket generates");
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(0.5),
                ..SimulationOptions::default()
            },
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
    let verdict = vendor_verdict(&session);
    assert!(
        matches!(verdict, VendorDepthVerdict::ForceBudgetCut),
        "a roughing cut keeps its force budget: {verdict:?}"
    );
    let row = gate_row(&session);
    assert_eq!(
        row.check().state,
        CheckState::NoNumber(NoNumberReason::ForceBudgetSetsTheDepth),
        "{}",
        row.detail()
    );
    let force = force_budget_row(&session);
    let value = force.check().value.expect("the depth row holds the depth");
    assert!(
        value > D_MM,
        "non-vacuity: the cut is deeper than 1 x D: {value} mm"
    );
    assert_eq!(
        force.check().state,
        CheckState::Within,
        "the depth is inside the force budget: {}",
        force.detail()
    );
    let warnings = export_ids(&session);
    assert!(
        !warnings.contains(&ids::LOAD_VENDOR_DEPTH_EXCEEDS),
        "no vendor depth warning on a roughing cut: {warnings:?}"
    );
}

#[test]
fn the_same_finish_on_finished_stock_is_within() {
    let session = run(FINISHED_LEAVE_MM);
    let verdict = vendor_verdict(&session);
    let VendorDepthVerdict::Within {
        peak_mm, evidence, ..
    } = &verdict
    else {
        panic!("a 0.2 mm finish is inside the 2 mm ceiling: {verdict:?}");
    };
    // Non-vacuity: the finish removed its allowance.
    assert!(
        evidence.population.is_some_and(|p| !p.is_vacuous()),
        "the gate read samples: {evidence:?}"
    );
    assert!(
        (*peak_mm - FINISHED_LEAVE_MM).abs() < 0.15,
        "the finish cut its allowance: {peak_mm} mm"
    );
    let row = gate_row(&session);
    assert_eq!(row.check().state, CheckState::Within, "{}", row.detail());
    let warnings = export_ids(&session);
    assert!(
        !warnings.contains(&ids::LOAD_VENDOR_DEPTH_EXCEEDS),
        "no vendor depth warning: {warnings:?}"
    );
}
