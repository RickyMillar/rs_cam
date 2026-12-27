//! Row 34, stage 2 (`planning/cut_safety_review_2026-12-23/design_34_slivers.md`).
//!
//! Claim: after a simulation, each setup that keeps thin, tall wood (more
//! than 1.5 mm tall, less than 2 mm wide) gives ONE caution. The caution
//! names the setup, the last operation and the tallest places in the G-code
//! frame. The triage, the verdict report and the program header read the
//! same finding. A cell too wide to show such wood gives a note that says
//! NOT MEASURED, and never "none".
//!
//! The fixture: a 4 mm end mill cuts two closed grooves, 3 mm deep, with
//! their centre lines `GAP` apart. The rib between the grooves is
//! `GAP - 4` wide and 3 mm tall. It has four sides, and at each corner it
//! is more than 2 mm thick, so it is four places. All other wood is wide.
//!
//! Falsifiers:
//!
//! * `THIN_WOOD_OPEN_RADIUS_MM = 0`: no place, the rib test fails.
//! * Remove the "not measurable" case of `measure_thin_wood`: the coarse
//!   cell test fails.
//! * Drop the setup from the key of `fold_in` or of `FindingSet::add`: two
//!   setups give one header line or one finding.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;
use common::session::{polygon_model, toolpath_config};

use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::TraceConfig;
use rs_cam_core::compute::transform::FaceUp;
use rs_cam_core::compute::{ToolConfig, ToolType};
use rs_cam_core::diagnostics::{Danger, Diagnostic, DiagnosticState, Scope, Severity, ids};
use rs_cam_core::gcode::{export_datum_shift_for_toolpath, toolpath_in_export_datum};
use rs_cam_core::geo::P2;
use rs_cam_core::ids::ToolId;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    ProjectSession, ProjectSessionBuilder, SimulationOptions, SimulationResolution,
};
use rs_cam_core::stock::sim_triage::TriageClass;
use rs_cam_core::stock::standing_islands::ThinWoodOutcome;

const TOOL_MM: f64 = 4.0;
const DEPTH_MM: f64 = 3.0;
/// The rib is 1.2 mm wide: thin wood.
const THIN_GAP: f64 = TOOL_MM + 1.2;
/// The rib is 3 mm wide: not thin wood.
const WIDE_GAP: f64 = TOOL_MM + 3.0;
const FINE_CELL_MM: f64 = 0.2;
const COARSE_CELL_MM: f64 = 1.0;
const OUTER_MM: f64 = 40.0;
const FLIP: &str = "Side flip";
const TOP_OP: &str = "Grooves top";
const FLIP_OP: &str = "Grooves flip";

fn square(inset: f64) -> Polygon2 {
    let (lo, hi) = (inset, OUTER_MM - inset);
    Polygon2::new(vec![
        P2::new(lo, lo),
        P2::new(hi, lo),
        P2::new(hi, hi),
        P2::new(lo, hi),
    ])
}

/// One op per setup; each op cuts two grooves with the rib between them.
fn simulated(gap: f64, cell_mm: f64) -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new().stock(StockConfig {
        x: 60.0,
        y: 60.0,
        z: Some(20.0),
        origin_x: -10.0,
        origin_y: -10.0,
        origin_z: 5.0,
        auto_from_model: false,
        ..StockConfig::default()
    });
    let tool = builder.add_tool(
        ToolConfig::builder(ToolId::from_raw(0), ToolType::EndMill)
            .diameter(TOOL_MM)
            .flute_mm(20.0)
            .shank_mm(TOOL_MM)
            .stickout_mm(30.0)
            .flutes(2)
            .name("4 mm flat")
            .build(),
    );
    let tool = builder.tools().get(tool).map(|t| t.id).expect("the tool");
    let model = builder.add_model(polygon_model(vec![square(0.0), square(gap)], "squares"));
    let flip = builder.add_setup(FLIP.to_owned(), FaceUp::Bottom);
    for (setup, name) in [(0, TOP_OP), (flip, FLIP_OP)] {
        let mut op = toolpath_config(
            name,
            OperationConfig::Trace(TraceConfig {
                depth: Some(DEPTH_MM),
                depth_per_pass: Some(1.0),
                ..TraceConfig::default()
            }),
            tool,
            model,
        );
        op.dressups.lead_in_out = None;
        let _ = builder
            .add_toolpath(setup, op)
            .expect("the setup takes the op");
    }
    let mut session = builder.build();
    let cancel = AtomicBool::new(false);
    for index in 0..session.toolpath_configs().len() {
        session
            .generate_toolpath(index, &cancel)
            .unwrap_or_else(|e| panic!("generate {index}: {e}"));
    }
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(cell_mm),
                ..SimulationOptions::default()
            },
            &cancel,
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("simulate");
    session
}

/// The thin wood findings of the triage, with their classes.
fn in_triage(session: &ProjectSession) -> Vec<(TriageClass, Diagnostic)> {
    session
        .triage()
        .findings()
        .filter(|f| f.diagnostic.id.as_str() == ids::PROJECT_THIN_WOOD_STAYS)
        .map(|f| (f.class, f.diagnostic.clone()))
        .collect()
}

fn header_lines(session: &ProjectSession) -> Vec<String> {
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone());
    let program = session
        .export_gcode_checked(trace.as_deref())
        .expect("the export door is open");
    program
        .gcode
        .lines()
        .filter(|line| line.contains(ids::PROJECT_THIN_WOOD_STAYS))
        .map(str::to_owned)
        .collect()
}

/// The number after `axis` in the first "at X.. Y.. Z.." of `text`.
fn first_peak(text: &str) -> [f64; 3] {
    let at = text
        .split(" at X")
        .nth(1)
        .unwrap_or_else(|| panic!("no position in {text}"));
    let mut words = at.split([' ', ';', 'Y', 'Z']).filter(|w| !w.is_empty());
    let mut number = || -> f64 {
        words
            .next()
            .map(|w| w.trim_end_matches('.'))
            .and_then(|w| w.parse().ok())
            .unwrap_or_else(|| panic!("no number in {at}"))
    };
    [number(), number(), number()]
}

/// The lowest X, Y and Z of the moves of op `index`, in the G-code frame.
fn program_min(session: &ProjectSession, index: usize) -> [f64; 3] {
    let result = session.result_at(index).expect("a result");
    let shift = export_datum_shift_for_toolpath(session, index);
    let path = toolpath_in_export_datum(result.toolpath(), shift);
    path.moves.iter().fold([f64::INFINITY; 3], |min, m| {
        let [x, y, z] = min;
        [x.min(m.target.x), y.min(m.target.y), z.min(m.target.z)]
    })
}

#[test]
fn each_setup_with_a_thin_rib_gives_one_caution_row34() {
    let session = simulated(THIN_GAP, FINE_CELL_MM);
    let found = in_triage(&session);
    assert_eq!(found.len(), 2, "one caution per setup: {found:#?}");
    let setups = session.list_setups();
    for (position, ((class, d), (setup, op))) in found
        .iter()
        .zip(setups.iter().zip([TOP_OP, FLIP_OP]))
        .enumerate()
    {
        assert_eq!(*class, TriageClass::Action, "{d:?}");
        assert_eq!(d.scope, Scope::Setup { id: setup.id });
        assert_eq!(d.state, DiagnosticState::Current);
        assert_eq!(d.severity, Severity::Caution);
        let start = format!(
            "Setup '{}': 4 places of thin, tall wood stay after '{op}' (more than 1.5 mm tall, \
             less than 2 mm wide).",
            setup.name
        );
        assert!(d.message.starts_with(&start), "{}", d.message);
        assert!(d.message.contains("3.0 mm tall"), "{}", d.message);

        // The position is on the rib, in the frame of the program: 2 to
        // 3.2 mm inside the outer centre line, and at the top of the wood,
        // DEPTH_MM above the lowest cut.
        let [x0, y0, z0] = program_min(&session, position);
        let [x, y, z] = first_peak(&d.message);
        let inside = [x - x0, y - y0, x0 + OUTER_MM - x, y0 + OUTER_MM - y]
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        let slack = FINE_CELL_MM + 0.05;
        assert!(
            inside > TOOL_MM / 2.0 - slack && inside < THIN_GAP - TOOL_MM / 2.0 + slack,
            "{inside:.2} mm inside the outer line: {}",
            d.message
        );
        assert!((z - (z0 + DEPTH_MM)).abs() < 0.06, "z {z}, floor {z0}");
    }

    // The verdict report and the header of the program read the same text
    // and the same setups.
    let report = session.batch_verdict_report();
    let rows: Vec<_> = report
        .counted_to_act_on()
        .filter(|row| row.id.as_str() == ids::PROJECT_THIN_WOOD_STAYS)
        .collect();
    assert_eq!(rows.len(), 2, "{rows:#?}");
    let lines = header_lines(&session);
    assert_eq!(lines.len(), 2, "{lines:#?}");
    for (line, setup) in lines.iter().zip(setups) {
        assert!(line.contains(&setup.name), "{line}");
        assert!(line.contains("Thin, tall wood stays"), "{line}");
    }
    assert_eq!(
        ids::warn_danger(ids::PROJECT_THIN_WOOD_STAYS),
        Some(Danger::Part)
    );
}

#[test]
fn a_wide_rib_gives_no_finding_and_no_line_row34() {
    let session = simulated(WIDE_GAP, FINE_CELL_MM);
    let sim = session.simulation_result().expect("a simulation");
    assert_eq!(sim.thin_wood.len(), 2, "each setup is measured");
    for reading in &sim.thin_wood {
        assert_eq!(
            reading.outcome,
            ThinWoodOutcome::Measured { places: vec![] },
            "a measured zero"
        );
    }
    assert!(in_triage(&session).is_empty());
    assert!(header_lines(&session).is_empty());
}

#[test]
fn a_coarse_cell_says_not_measured_row34() {
    let session = simulated(THIN_GAP, COARSE_CELL_MM);
    let found = in_triage(&session);
    assert_eq!(found.len(), 2, "{found:#?}");
    for (class, d) in &found {
        assert_eq!(*class, TriageClass::Advisory, "a note, not an action");
        assert_eq!(d.state, DiagnosticState::NotApplicable);
        assert!(d.message.contains("NOT MEASURED"), "{}", d.message);
        assert!(d.message.contains("1.00 mm cell"), "{}", d.message);
    }
    assert!(
        header_lines(&session).is_empty(),
        "the header names findings"
    );
}
