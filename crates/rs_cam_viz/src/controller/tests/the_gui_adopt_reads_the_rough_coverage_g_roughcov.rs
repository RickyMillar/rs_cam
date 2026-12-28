//! G-ROUGHCOV A2 (adaptive research 2026-10-23, evidence run Finding 0).
//!
//! Claim: a 3D Rough adopted through the GUI path has a coverage reading on
//! every session surface, although the session copy keeps no checkpoint
//! (W2-E).
//!
//! The defect: `core_simulation_from_lane` gives the session
//! `checkpoints: Vec::new()`, so the session found no checkpoint stock and
//! published `triage.coverage == []`, which reads like a measured zero.
//! The drain now lends the VIEW's checkpoints to the command
//! (`AdoptSimulationArgs::coverage_checkpoints`). The session reads the
//! coverage once at adopt and keeps the readings with its stored run.
//!
//! These tests hold:
//! - a run whose checkpoint holds a standing block reads ONE island through
//!   the session's triage, and the session copy still holds no checkpoint;
//! - a run with no checkpoint for the rough reads an abstention, never an
//!   empty list.
//!
//! Falsifier: give an empty `coverage_checkpoints` in the drain
//! (`controller/events/compute.rs`), and arm 1 reads `NoCheckpoint`, not an
//! island.
//!
//! Row 34, stage 2: the thin wood of a setup is in the run record, so the
//! view, the session and the program header read it although the session
//! copy holds no checkpoint. Falsifier: remove the copy of `thin_wood` in
//! the drain (the view) or in `core_simulation_from_lane` (the session).

use rs_cam_core::compute::simulate::SimCheckpointMesh;
use rs_cam_core::dexel_stock::TriDexelStock;
use rs_cam_core::diagnostics::ids::PROJECT_THIN_WOOD_STAYS;
use rs_cam_core::stock::sim_triage::TriageClass;
use rs_cam_core::stock::simulation_cut::SimulationCutTrace;
use rs_cam_core::stock::standing_islands::{
    RoughCoverageAbstention, RoughCoverageOutcome, ThinWood, ThinWoodOutcome, ThinWoodReading,
};

use super::*;

/// The flat fixture model spans [-20, 20]² at Z 0.
fn stock_bbox() -> rs_cam_core::geo::BoundingBox3 {
    rs_cam_core::geo::BoundingBox3 {
        min: P3::new(-20.0, -20.0, 0.0),
        max: P3::new(20.0, 20.0, 10.0),
    }
}

const STL_MM: f64 = 0.5;
const CELL_MM: f64 = 0.25;

/// The sample project with its one toolpath turned into a 3D Rough.
fn rough_controller() -> AppController<ScriptedBackend> {
    let mut controller = sample_controller();
    let (index, stored) = controller
        .state
        .session()
        .toolpath_configs()
        .iter()
        .enumerate()
        .next()
        .map(|(i, tc)| (i, tc.clone()))
        .expect("the sample holds one toolpath");
    let mut config = stored;
    let mut operation = rs_cam_core::compute::fixture_values::fixture_op(
        rs_cam_core::compute::catalog::OperationType::Adaptive3d,
    );
    if let rs_cam_core::compute::catalog::OperationConfig::Adaptive3d(c) = &mut operation {
        c.stock_to_leave_axial = STL_MM;
    }
    config.operation = operation;
    // The flat sample model and the sample stock top both sit at Z 0, so
    // the 3D Rough's Auto bottom equals its top (the stock top) and the
    // height order refuses. Pin the bottom at the sample stock bottom: it is
    // below the model, so the coverage target (model + leave) is unchanged.
    config.heights.bottom_z = rs_cam_core::compute::config::HeightMode::Manual(
        -rs_cam_core::compute::fixture_values::FIXTURE_STOCK_Z_MM,
    );
    let _ = controller
        .state
        .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
            index,
            config: Box::new(config),
        }))
        .expect("the toolpath sits at a live index");
    generate_all_for_test(&mut controller);
    controller
}

/// A checkpoint stock cut to the rough's target (model Z 0 + 0.5) except a
/// block at x, y in [2, 4] × [2, 6] left at the stock top.
fn checkpoint_with_a_block() -> Arc<SimCheckpointMesh> {
    let mut stock = TriDexelStock::from_bounds(&stock_bbox(), CELL_MM);
    for row in 0..stock.z_grid.rows {
        for col in 0..stock.z_grid.cols {
            let (x, y) = stock.z_grid.cell_to_world(row, col);
            let in_block = (2.0..=4.0).contains(&x) && (2.0..=6.0).contains(&y);
            if !in_block {
                stock.clear_above_at(row, col, STL_MM as f32);
            }
        }
    }
    Arc::new(SimCheckpointMesh {
        boundary_index: 0,
        group_ordinal: 0,
        stock: rs_cam_core::compute::simulate::CheckpointStock::Held(Arc::new(stock)),
        mesh_drill_ops: Vec::new(),
        mesh_frame: None,
        mesh_stock_min: stock_bbox().min,
        stock_local_to_global: None,
        display_stride: 1,
    })
}

/// Submit a run and land a lane answer for the rough with `checkpoints`.
fn land_run(
    controller: &mut AppController<ScriptedBackend>,
    checkpoints: Vec<Arc<SimCheckpointMesh>>,
) -> ToolpathId {
    land_run_with(controller, checkpoints, Vec::new())
}

/// [`land_run`] with the thin wood that the lane measured.
fn land_run_with(
    controller: &mut AppController<ScriptedBackend>,
    checkpoints: Vec<Arc<SimCheckpointMesh>>,
    thin_wood: Vec<ThinWoodReading>,
) -> ToolpathId {
    let trace = SimulationCutTrace::from_samples(0.5, Vec::new());
    land_run_of(controller, checkpoints, thin_wood, trace)
}

/// [`land_run_with`] with the cut trace of the lane. A trace with no
/// provenance is not a current simulation of any operation, so the export
/// walk and the badge read no finding of the run for an operation.
fn land_run_of(
    controller: &mut AppController<ScriptedBackend>,
    checkpoints: Vec<Arc<SimCheckpointMesh>>,
    thin_wood: Vec<ThinWoodReading>,
    trace: SimulationCutTrace,
) -> ToolpathId {
    let toolpath = controller.state.session().toolpath_configs()[0].id;
    controller.handle_internal_event(AppEvent::RunSimulation);
    controller
        .compute
        .drained
        .push(ComputeMessage::Simulation(Ok(Box::new(SimulationResult {
            core: rs_cam_core::compute::simulate::SimulationResult {
                display: Some(rs_cam_core::compute::simulate::SimDisplay {
                    mesh: Arc::new(rs_cam_core::stock::stock_mesh::StockMesh::empty()),
                    deviations: None,
                }),
                total_moves: 10,
                boundaries: vec![crate::compute::worker::SimBoundary {
                    id: toolpath,
                    name: "3D Rough".to_owned(),
                    tool_name: "Sample tool".to_owned(),
                    start_move: 0,
                    end_move: 10,
                    direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                }],
                checkpoints,
                rapid_collisions: Vec::new(),
                rapid_collision_move_indices: Vec::new(),
                cut_trace: Some(Arc::new(trace)),
                column_grid_cell_mm: CELL_MM,
                prior_stocks: std::collections::HashMap::new(),
                prior_stock_sources: std::collections::HashMap::new(),
                display_degrade: None,
                group_starts: Vec::new(),
                stock_change_volumes: Vec::new(),
                obstacle_collisions: Vec::new(),
                non_centre_cutting_descents: Vec::new(),
                flute_overreach: Vec::new(),
                body_contacts: Vec::new(),
                undecided_rapids: Vec::new(),
                thin_wood,
            },
            playback_data: Vec::new(),
            cut_trace_path: None,
        }))));
    controller.drain_compute_results();
    toolpath
}

#[test]
fn a_gui_adopted_rough_reads_its_island_through_the_session_g_roughcov() {
    let mut controller = rough_controller();
    let toolpath = land_run(&mut controller, vec![checkpoint_with_a_block()]);

    // W2-E stays: the session copy holds no checkpoint.
    let session_sim = controller
        .state
        .session()
        .simulation_result()
        .expect("the session adopted the run");
    assert!(
        session_sim.checkpoints.is_empty(),
        "W2-E: no checkpoint in the session"
    );

    let evidence = controller.state.simulation.project_evidence();
    let triage = controller.state.session().simulation_triage(&evidence);
    let reading = triage
        .coverage
        .iter()
        .find(|r| r.toolpath_id == toolpath)
        .expect("the rough has a coverage reading on the session's triage");
    let coverage = match &reading.outcome {
        RoughCoverageOutcome::Measured(c) => c,
        RoughCoverageOutcome::NotMeasurable(why) => {
            panic!("expected a measured reading, got {why:?}")
        }
    };
    assert_eq!(coverage.islands.len(), 1, "{:?}", coverage.islands);
    let island = coverage.islands.first().expect("one island");
    assert_eq!(island.cells, 9 * 17, "{island:?}");
    assert!(
        triage.findings().any(|f| f.diagnostic.id.as_str()
            == rs_cam_core::diagnostics::ids::PROJECT_ROUGH_LEAVES_ISLANDS),
        "the island raises its finding"
    );

    // The same reading reaches the per-op doors.
    let one = controller
        .state
        .session()
        .rough_coverage_reading(toolpath, &evidence)
        .expect("narrate_toolpath's door reads it");
    assert_eq!(&one, reading);
}

#[test]
fn a_gui_run_with_no_checkpoint_for_the_rough_abstains_g_roughcov() {
    let mut controller = rough_controller();
    let toolpath = land_run(&mut controller, Vec::new());
    let evidence = controller.state.simulation.project_evidence();
    let triage = controller.state.session().simulation_triage(&evidence);
    let reading = triage
        .coverage
        .iter()
        .find(|r| r.toolpath_id == toolpath)
        .expect("a rough in the run is never absent from the coverage list");
    assert_eq!(
        reading.outcome,
        RoughCoverageOutcome::NotMeasurable(RoughCoverageAbstention::NoCheckpoint)
    );
}

/// The class and the text of the thin wood findings of the triage that the
/// Warnings tab draws, after a check that the session answers the same.
fn thin_wood_rows(controller: &mut AppController<ScriptedBackend>) -> Vec<(TriageClass, String)> {
    let rows = |triage: &rs_cam_core::stock::sim_triage::SimulationTriage| {
        triage
            .findings()
            .filter(|f| f.diagnostic.id.as_str() == PROJECT_THIN_WOOD_STAYS)
            .map(|f| (f.class, f.diagnostic.message.clone()))
            .collect::<Vec<_>>()
    };
    // The view caches the triage, so a new run must change its key.
    let simulation = std::mem::take(&mut controller.state.simulation);
    let view = rows(&simulation.cached_simulation_triage(controller.state.session()));
    controller.state.simulation = simulation;
    let session = rows(&controller.state.session().triage());
    assert_eq!(view, session, "the view and the session");
    view
}

#[test]
fn the_view_the_session_and_the_header_read_one_thin_wood_row34() {
    let mut controller = rough_controller();
    let after = controller.state.session().toolpath_configs()[0].id;
    let place = ThinWood {
        height_mm: 7.4,
        width_mm: 1.4,
        area_mm2: 15.0,
        peak: [1.0, 2.0, 0.0],
    };
    let reading = |outcome| vec![ThinWoodReading { after, outcome }];
    let warned = |controller: &AppController<ScriptedBackend>| {
        let session = controller.state.session();
        session
            .export_warnings(&[0], &[], &session.tool_load_report_for(None), None)
            .iter()
            .filter(|w| w.id == PROJECT_THIN_WOOD_STAYS)
            .count()
    };

    let places = vec![place];
    let outcome = ThinWoodOutcome::Measured { places };
    let _ = land_run_with(&mut controller, Vec::new(), reading(outcome));
    let rows = thin_wood_rows(&mut controller);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, TriageClass::Action);
    assert!(rows[0].1.contains("7.4 mm tall, 1.4 mm wide"), "{rows:?}");
    assert_eq!(warned(&controller), 1);

    let outcome = ThinWoodOutcome::NotMeasurable { cell_mm: 0.8 };
    let _ = land_run_with(&mut controller, Vec::new(), reading(outcome));
    let rows = thin_wood_rows(&mut controller);
    assert_eq!(rows.len(), 1, "a new run gives a new list: {rows:?}");
    assert_eq!(rows[0].0, TriageClass::Advisory);
    assert!(rows[0].1.contains("NOT MEASURED"), "{rows:?}");
    assert_eq!(warned(&controller), 0, "the header names findings only");

    // The key of the cached verdict findings holds the list: with no other
    // change between the two reads, the second read is a new build. The
    // triage reads the stored run of the session, so an edit of the view
    // alone does not change it (warnings stage S3).
    let mut simulation = std::mem::take(&mut controller.state.simulation);
    let named = |simulation: &crate::state::simulation::SimulationState| {
        let found = simulation.cached_verdict_findings(controller.state.session());
        let mut all = found.to_act_on.iter().chain(&found.notes);
        all.any(|f| f.id.as_str() == PROJECT_THIN_WOOD_STAYS)
    };
    let before = simulation.cached_simulation_triage(controller.state.session());
    assert!(named(&simulation));
    simulation.checks.thin_wood = Vec::new();
    assert!(!named(&simulation), "stale findings");
    let after = simulation.cached_simulation_triage(controller.state.session());
    assert!(Arc::ptr_eq(&before, &after), "the triage reads the session");
}

/// The cut trace of a core run of the project, with its provenance.
fn simulated_trace(controller: &AppController<ScriptedBackend>) -> SimulationCutTrace {
    let (groups, _, stock_bbox) = controller
        .build_simulation_groups(|_, _| true, |_| false)
        .expect("the project has a result");
    let request = rs_cam_core::compute::simulate::SimulationRequest {
        groups,
        stock_top_z: stock_bbox.max.z,
        stock_bbox,
        resolution: 1.0,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 4_000.0,
        reads: rs_cam_core::compute::simulate::SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    };
    let result = rs_cam_core::compute::simulate::run_simulation(
        &request,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .expect("the run ends");
    let trace = result.cut_trace.expect("the run has a trace");
    Arc::try_unwrap(trace).unwrap_or_else(|held| (*held).clone())
}

/// Row 64: on a real job with islands and thin wood, the count of the badge
/// is the count of the rows to act on, and the row of the islands is the
/// triage text. The triage adds no second row for a finding of the badge.
#[test]
fn the_badge_count_is_the_count_of_the_rows_row64() {
    use crate::ui::sim_diagnostics::{WarningRowKind, warning_rows};
    use rs_cam_core::diagnostics::ids::PROJECT_ROUGH_LEAVES_ISLANDS;

    let mut controller = rough_controller();
    let after = controller.state.session().toolpath_configs()[0].id;
    let places = vec![ThinWood {
        height_mm: 7.4,
        width_mm: 1.4,
        area_mm2: 15.0,
        peak: [1.0, 2.0, 0.0],
    }];
    let thin = vec![ThinWoodReading {
        after,
        outcome: ThinWoodOutcome::Measured { places },
    }];
    let trace = simulated_trace(&controller);
    let _ = land_run_of(
        &mut controller,
        vec![checkpoint_with_a_block()],
        thin,
        trace,
    );

    let state = &controller.state;
    let report =
        crate::state::freshness::verdict_report(state.session(), &state.gui, &state.simulation);
    let triage = state.simulation.cached_simulation_triage(state.session());
    let rows = warning_rows(&report, &triage);
    let act_on: Vec<_> = rows
        .iter()
        .filter(|row| row.kind == WarningRowKind::ToActOn)
        .collect();
    assert_eq!(act_on.len(), report.counts.to_act_on, "{rows:#?}");
    for id in [PROJECT_ROUGH_LEAVES_ISLANDS, PROJECT_THIN_WOOD_STAYS] {
        assert_eq!(
            report
                .counted_to_act_on()
                .filter(|f| f.id.as_str() == id)
                .count(),
            1,
            "non-vacuity: the badge counts {id}"
        );
        let text = triage
            .findings()
            .find(|f| f.diagnostic.id.as_str() == id)
            .map(|f| f.diagnostic.message.clone())
            .expect("the triage holds the finding");
        let kinds: Vec<_> = rows
            .iter()
            .filter(|row| row.text.contains(&text))
            .map(|row| row.kind)
            .collect();
        assert_eq!(
            kinds,
            [WarningRowKind::ToActOn],
            "{id}: one finding is one row: {rows:#?}"
        );
    }
}

/// The one coverage reading that the session gives the view.
fn slot(controller: &AppController<ScriptedBackend>, toolpath: ToolpathId) -> RoughCoverageOutcome {
    let session = controller.state.session();
    session
        .rough_coverage_reading(
            toolpath,
            &controller.state.simulation.project_evidence_for(session),
        )
        .expect("the rough is in the run")
        .outcome
}

/// A stored run with the boundary of the rough and `coverage_checkpoints`
/// beside it, for the epoch `epoch`.
fn adopt_args(
    controller: &AppController<ScriptedBackend>,
    coverage_checkpoints: Vec<Arc<SimCheckpointMesh>>,
    epoch: u64,
) -> Box<rs_cam_core::session::AdoptSimulationArgs> {
    let result = controller
        .state
        .session()
        .simulation_result()
        .expect("a stored run")
        .clone();
    Box::new(rs_cam_core::session::AdoptSimulationArgs {
        result: Box::new(result),
        coverage_checkpoints,
        epoch,
        modulation: None,
    })
}

/// Warnings stage S3, lead decision 1: the session keeps the readings and
/// no checkpoint; an edit that keeps the simulation keeps the readings; a
/// refused adopt changes no reading; a new run replaces them.
#[test]
fn the_session_keeps_the_readings_and_no_checkpoint_g_triageheader() {
    let mut controller = rough_controller();
    let toolpath = land_run(&mut controller, vec![checkpoint_with_a_block()]);
    let measured = slot(&controller, toolpath);
    assert!(matches!(measured, RoughCoverageOutcome::Measured(_)));

    // A rename keeps the run and its readings.
    let mut config = controller.state.session().toolpath_configs()[0].clone();
    config.name = "Other name".to_owned();
    let _ = controller
        .state
        .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
            index: 0,
            config: Box::new(config),
        }))
        .expect("the toolpath sits at a live index");
    assert!(controller.state.session().simulation_result().is_some());
    assert_eq!(slot(&controller, toolpath), measured, "after a rename");

    // A refused adopt with no checkpoint: the readings stay.
    let live = controller.state.session().simulation_epoch();
    let stale = adopt_args(&controller, Vec::new(), live.wrapping_add(1));
    assert!(
        controller
            .state
            .apply(Command::AdoptSimulation(*stale))
            .is_err(),
        "the epoch is not the live one"
    );
    assert_eq!(slot(&controller, toolpath), measured, "after a refusal");

    // The command drops the checkpoint that it reads.
    let checkpoint = checkpoint_with_a_block();
    let before = Arc::strong_count(&checkpoint);
    let args = adopt_args(&controller, vec![Arc::clone(&checkpoint)], live);
    let _ = controller
        .state
        .apply(Command::AdoptSimulation(*args))
        .expect("the live epoch");
    assert_eq!(Arc::strong_count(&checkpoint), before, "W2-E");

    // A new run with no checkpoint does not keep the readings of the old one.
    let args = adopt_args(&controller, Vec::new(), live);
    let _ = controller
        .state
        .apply(Command::AdoptSimulation(*args))
        .expect("the live epoch");
    let session = controller.state.session();
    let triage = session.triage();
    assert_eq!(
        triage.coverage.first().map(|r| &r.outcome),
        Some(&RoughCoverageOutcome::NotMeasurable(
            RoughCoverageAbstention::NoCheckpoint
        ))
    );
}

/// The rough over 10 mm of wood, with one adopted pass 0.5 mm deep. The rest
/// of the wood stays above the target of the rough.
fn one_pass_rough_controller() -> AppController<ScriptedBackend> {
    const WOOD_MM: f64 = 10.0;
    let mut controller = rough_controller();
    let mut stock = controller.state.session().stock_config().clone();
    // The model is flat at Z 0, so the wood stands above it.
    stock.origin_z = 0.0;
    stock.z = Some(WOOD_MM);
    stock.auto_from_model = false;
    let (x0, x1) = (stock.origin_x, stock.origin_x + stock.x);
    let y = stock.origin_y + stock.y / 2.0;
    let _ = controller
        .state
        .apply(Command::SetStockConfig(
            rs_cam_core::session::SetStockConfigArgs {
                stock: Box::new(stock),
            },
        ))
        .expect("the stock is a block");
    generate_all_for_test(&mut controller);

    let mut path = Toolpath::new();
    path.rapid_to(P3::new(x0, y, WOOD_MM + 5.0));
    path.feed_to(P3::new(x0, y, WOOD_MM - STL_MM), 300.0);
    path.feed_to(P3::new(x1, y, WOOD_MM - STL_MM), 1000.0);
    path.rapid_to(P3::new(x1, y, WOOD_MM + 5.0));
    let mut result = core_result();
    result.op_data = rs_cam_core::ops::drill_op::OpData::Toolpath(Arc::new(
        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(path),
    ));
    let revision = controller.state.session().toolpath_revision_at(0);
    let _ = controller
        .state
        .apply(Command::AdoptResult(AdoptResultArgs {
            index: 0,
            revision,
            result: Box::new(result),
        }))
        .expect("the revision is current");
    controller
}

/// The header lines of the island finding.
fn island_lines(gcode: &str) -> Vec<&str> {
    let id = rs_cam_core::diagnostics::ids::PROJECT_ROUGH_LEAVES_ISLANDS;
    gcode
        .lines()
        .filter(|line| line.starts_with("(WARNING ") && line.contains(id))
        .collect()
}

/// Warnings stage S3, lead decision 1: the GUI door and the CLI door write
/// the same island line for the same project. The CLI door is
/// `run_simulation`, then `export_gcode_checked`. The GUI door is the lane
/// answer, the drain and the export of the view.
///
/// One adopt is one build of the triage: the Warnings tab, the verdict
/// findings, the per-op diagnostics and the export walk read one `Arc`. An
/// edit that keeps the run is one more build.
#[test]
fn the_gui_door_and_the_cli_door_write_one_island_line_g_triageheader() {
    // The CLI door.
    let mut session = one_pass_rough_controller().state.session().clone();
    let options = rs_cam_core::session::SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(CELL_MM),
        ..rs_cam_core::session::SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &options,
            &std::sync::atomic::AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
    let run = session.simulation_result().expect("a run").clone();
    let by_cli = session
        .export_gcode_checked(run.cut_trace.as_deref())
        .expect("no finding refuses an export")
        .gcode;
    assert_eq!(island_lines(&by_cli).len(), 1, "{by_cli}");
    assert!(!run.checkpoints.is_empty(), "the run has its checkpoint");

    // The GUI door, with the same run as the answer of the lane.
    let mut gui = one_pass_rough_controller();
    gui.handle_internal_event(AppEvent::RunSimulation);
    let builds = gui.state.session().triage_builds();
    gui.compute
        .drained
        .push(ComputeMessage::Simulation(Ok(Box::new(SimulationResult {
            core: run,
            playback_data: Vec::new(),
            cut_trace_path: None,
        }))));
    gui.drain_compute_results();
    let read_all = |gui: &AppController<ScriptedBackend>| {
        let session = gui.state.session();
        let view = &gui.state.simulation;
        let _ = view.cached_simulation_triage(session);
        let _ = view.cached_verdict_findings(session);
        let _ = session
            .diagnose_toolpath_with_evidence(0, &view.project_evidence_for(session))
            .expect("the op exists");
        crate::io::export::export_gcode_from_session_reporting(session, &gui.state.gui, view)
            .expect("no finding refuses an export")
            .gcode
    };
    let by_gui = read_all(&gui);
    assert_eq!(island_lines(&by_gui), island_lines(&by_cli), "{by_gui}");
    assert_eq!(gui.state.session().triage_builds() - builds, 1, "one adopt");

    let mut config = gui.state.session().toolpath_configs()[0].clone();
    config.name = "Other name".to_owned();
    let _ = gui
        .state
        .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
            index: 0,
            config: Box::new(config),
        }))
        .expect("the toolpath sits at a live index");
    let renamed = read_all(&gui);
    assert_eq!(island_lines(&renamed).len(), 1, "{renamed}");
    assert_eq!(gui.state.session().triage_builds() - builds, 2, "one edit");
}
