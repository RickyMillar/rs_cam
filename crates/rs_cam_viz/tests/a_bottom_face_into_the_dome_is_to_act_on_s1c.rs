//! S1C step S1: the anchor of the verdict door
//! (`planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` section 4,
//! steps 1 to 5 and the first two anchors of step 7).
//!
//! The test builds the two-setup dome job through the session doors only.
//! A face op on the bottom setup cuts into the dome. The core verdict
//! door must name `safety.cuts_into_model` as a finding to act on for
//! that op, and the project verdict must be `OpVerdict::ActOn`.
//!
//! The test lives in `rs_cam_viz` because the dome fixture
//! (`tests/fixtures/stale_cards/`) lives here. It calls only the
//! `rs_cam_core` API. The S2 sentry `one_verdict_on_every_surface_s1c`
//! adds the surface asserts on the same construction.
//!
//! `cargo test -p rs_cam_viz -q --test a_bottom_face_into_the_dome_is_to_act_on_s1c`

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::FaceUp;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{FaceConfig, ScallopConfig};
use rs_cam_core::diagnostics::{Danger, ids};
use rs_cam_core::session::{
    AddSetupArgs, AddToolpathArgs, Command, OpVerdict, ProjectEvidence, ProjectSession, RunState,
    SimulationOptions, SimulationResolution, toolpath_run_state,
};

/// The depth of the bottom face (mm below the presented top). The stock
/// is 20 mm thick; the dome base sits 4 mm above the stock bottom
/// (`origin_z = -4`, dome z 0..15). The design start value 8.0
/// (STAGE1C_DESIGN.md section 4 step 3) gives the finding.
const BOTTOM_FACE_DEPTH: f64 = 8.0;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stale_cards/face_and_rest_rough.toml")
}

/// Steps 1 to 4: the fixture, the bottom setup, the bottom face and the
/// blocked scallop op. The return holds the session and the index of the
/// bottom face.
fn two_setup_dome(depth: f64) -> ProjectSession {
    let mut session = ProjectSession::load(&fixture()).expect("the dome fixture loads");
    let _effects = session
        .apply(Command::AddSetup(AddSetupArgs {
            name: Some("Bottom side".to_owned()),
            face_up: FaceUp::Bottom,
        }))
        .expect("the bottom setup adds");
    let template = session
        .toolpath_config_at(0)
        .expect("the fixture holds Face 5")
        .clone();

    // The Face 5 config with the design values of step 3. A
    // `FaceConfig::default()` leaves values unset (P10), and the op then
    // reads `precondition.not_set`.
    let OperationConfig::Face(face_5) = &template.operation else {
        panic!("op 0 of the fixture is a face op");
    };
    let mut face = template.clone();
    face.name = "Bottom face".to_owned();
    face.operation = OperationConfig::Face(FaceConfig {
        depth,
        depth_per_pass: Some(1.0),
        feed_rate: Some(1000.0),
        ..face_5.clone()
    });
    let _effects = session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 1,
            config: Box::new(face),
        }))
        .expect("the bottom face adds");

    let mut scallop = template;
    scallop.name = "Scallop blocked".to_owned();
    scallop.operation = OperationConfig::Scallop(ScallopConfig::default());
    let _effects = session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 1,
            config: Box::new(scallop),
        }))
        .expect("the scallop op adds");
    session
}

#[test]
fn a_bottom_face_into_the_dome_is_to_act_on_s1c() {
    let mut session = two_setup_dome(BOTTOM_FACE_DEPTH);
    let ids_of: Vec<_> = session.toolpath_configs().iter().map(|tc| tc.id).collect();
    assert_eq!(
        ids_of.len(),
        4,
        "Face 5, the rest rough, the bottom face, the scallop"
    );
    let (bottom, scallop) = (ids_of[2], ids_of[3]);

    // Step 4: the scallop op refuses generation. With
    // `ScallopConfig::default()` the first blocking id is
    // `precondition.not_set` (an unset value), not
    // `compat.tool_kind_cannot_compute`; the anchor needs only `NotReady`.
    let scallop_run = toolpath_run_state(&session, scallop, false);
    assert!(
        matches!(&scallop_run, Some(RunState::NotReady { blocking }) if !blocking.is_empty()),
        "the scallop op must read NotReady: {scallop_run:?}"
    );

    // Step 5: generate ops 0 to 2 and simulate without the scallop op.
    let cancel = AtomicBool::new(false);
    for index in 0..3 {
        // The rest rough (op 1) can wait on the simulation of op 0; the
        // anchor reads only the bottom face.
        let _generated = session.generate_toolpath(index, &cancel);
    }
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        skip_ids: vec![scallop],
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("the simulation completes");

    // The verdict door, as MCP and the CLI call it.
    let simulation = session.simulation_result().expect("the simulation is held");
    let trace = simulation.cut_trace.clone();
    let evidence = ProjectEvidence::from_simulation_with_holder_collisions(simulation, Vec::new());
    let findings = session.verdict_findings(&evidence, trace.as_ref());
    let export = session
        .export_gcode_checked(trace.as_deref())
        .expect("no finding refuses the export (K6)")
        .warnings;
    let report = session.verdict_report(&findings, &export, &HashSet::new());

    // Anchor 1: the bottom face cuts into the dome, and the door names it.
    assert_eq!(
        toolpath_run_state(&session, bottom, false),
        Some(RunState::Done),
        "the bottom face generates"
    );
    assert!(
        findings
            .to_act_on
            .iter()
            .any(|f| f.id.as_str() == ids::SAFETY_CUTS_INTO_MODEL
                && f.op == Some(bottom)
                && f.danger == Some(Danger::Part)),
        "{} must be to act on for the bottom face at depth {BOTTOM_FACE_DEPTH}: {:?}",
        ids::SAFETY_CUTS_INTO_MODEL,
        findings.to_act_on
    );
    // Anchor 2: the project verdict.
    assert_eq!(report.project, OpVerdict::ActOn, "{}", report.headline());
    let bottom_row = report.op(bottom).expect("the bottom face has a row");
    assert_eq!(
        bottom_row.verdict,
        OpVerdict::ActOn,
        "{}",
        bottom_row.line()
    );
    assert_eq!(
        report.op(scallop).map(|op| op.verdict),
        Some(OpVerdict::Blocked)
    );
    // Every export row is a finding of the report.
    for warning in &export {
        assert!(
            report
                .findings
                .to_act_on
                .iter()
                .any(|f| f.id.as_str() == warning.id && f.op == warning.toolpath_id),
            "the export row {} of {:?} is no finding of the report",
            warning.id,
            warning.toolpath_id
        );
    }
}
