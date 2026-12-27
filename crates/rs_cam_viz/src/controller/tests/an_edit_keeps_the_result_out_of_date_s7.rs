//! GUI fix plan stage 7 P2 (F02, operator ruling O5): an edit keeps the
//! viewport simulation and marks it out of date.
//!
//! The viewport keeps the old stock after an edit, so the operator still
//! sees the last run. The findings and the verdict count as not checked
//! until Re-run: they equal the answer of the same project after Reset.
//! An old finding never counts as current
//! (`SimulationState::refresh_triage_cache` is the one gate).

use rs_cam_core::stock::collision::RapidCollision;

use super::*;
use crate::state::freshness::{SimFreshness, verdict_report};

/// The run covers moves 0..`RUN_END`.
const RUN_END: usize = 100;
/// The run-global move index of the one rapid collision.
const HIT_MOVE: usize = 40;

/// Land one run with one rapid collision on the toolpath `id`.
fn land_run_with_a_rapid(controller: &mut AppController<ScriptedBackend>, id: ToolpathId) {
    controller
        .compute
        .drained
        .push(ComputeMessage::Simulation(Ok(Box::new(SimulationResult {
            core: rs_cam_core::compute::simulate::SimulationResult {
                display: Some(rs_cam_core::compute::simulate::SimDisplay {
                    mesh: Arc::new(rs_cam_core::stock::stock_mesh::StockMesh::empty()),
                    deviations: None,
                }),
                total_moves: RUN_END,
                boundaries: vec![crate::compute::worker::SimBoundary {
                    id,
                    name: "Only".to_owned(),
                    tool_name: "EndMill".to_owned(),
                    start_move: 0,
                    end_move: RUN_END,
                    direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                }],
                checkpoints: Vec::new(),
                rapid_collisions: vec![RapidCollision {
                    move_index: HIT_MOVE,
                    start: P3::new(0.0, 0.0, 5.0),
                    end: P3::new(1.0, 1.0, -2.0),
                }],
                rapid_collision_move_indices: vec![HIT_MOVE],
                // A non-empty trace: the load report, the cycle time and
                // the lineage read it (S7-L11).
                cut_trace: Some(Arc::new(
                    rs_cam_core::stock::simulation_cut::SimulationCutTrace::from_samples(
                        0.5,
                        vec![cutting_sample(id, 10, 0.5), cutting_sample(id, 11, 1.0)],
                    ),
                )),
                column_grid_cell_mm: 0.5,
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
                thin_wood: Vec::new(),
            },
            playback_data: Vec::new(),
            cut_trace_path: None,
        }))));
    controller.drain_compute_results();
}

/// One cutting sample of the toolpath `id` at `move_index`.
fn cutting_sample(
    id: ToolpathId,
    move_index: usize,
    cumulative_time_s: f64,
) -> rs_cam_core::stock::simulation_cut::SimulationCutSample {
    rs_cam_core::stock::simulation_cut::SimulationCutSample {
        toolpath_id: id,
        move_index,
        position: [0.0, 0.0, -1.0],
        cumulative_time_s,
        segment_time_s: 0.5,
        is_cutting: true,
        feed_rate_mm_min: 1000.0,
        spindle_rpm: 18_000,
        flute_count: 2,
        axial_doc_mm: 1.0,
        removed_volume_est_mm3: 1.0,
        ..rs_cam_core::stock::simulation_cut::SimulationCutSample::test_fixture()
    }
}

fn is_rapid(finding: &rs_cam_core::session::VerdictFinding) -> bool {
    finding.id.as_str() == rs_cam_core::diagnostics::ids::PROJECT_RAPID_COLLISION
}

fn report(controller: &AppController<ScriptedBackend>) -> rs_cam_core::session::VerdictReport {
    let state = &controller.state;
    verdict_report(state.session(), &state.gui, &state.simulation)
}

#[test]
fn an_edit_keeps_the_result_out_of_date_s7() {
    let mut controller = sample_controller();
    let id = controller.state.session().toolpath_configs()[0].id;
    generate_all_for_test(&mut controller);
    controller.handle_internal_event(AppEvent::RunSimulation);
    land_run_with_a_rapid(&mut controller, id);

    // The control: the run is current, and its rapid collision is a
    // to-act-on finding.
    assert_eq!(
        controller.state.simulation_freshness(),
        SimFreshness::Current,
        "the control: the run is current"
    );
    let before = report(&controller);
    assert!(
        before.findings.to_act_on.iter().any(is_rapid),
        "the control: the current run's rapid collision is to act on; \
         to act on: {:?}",
        before.findings.to_act_on
    );
    controller.state.simulation.playback.playing = true;

    // The edit, through the controller door.
    let old_stock = controller.state.session().stock_config().clone();
    let mut new_stock = old_stock.clone();
    new_stock.x += 1.0;
    let effects = controller
        .apply(Command::SetStockConfig(
            rs_cam_core::session::SetStockConfigArgs {
                stock: Box::new(new_stock.clone()),
            },
        ))
        .expect("the stock edit applies");
    assert!(
        effects.simulation_cleared,
        "non-vacuity: the edit drops the session's simulation"
    );

    let sim = &controller.state.simulation;
    assert!(sim.has_results(), "the edit must keep the view result");
    assert!(!sim.playback.playing, "the edit must stop the playback");
    assert!(
        matches!(
            controller.state.simulation_freshness(),
            SimFreshness::EditedSince(_)
        ),
        "the kept result must read out of date, not {:?}",
        controller.state.simulation_freshness()
    );
    let after_edit = report(&controller);
    assert!(
        !after_edit.findings.to_act_on.iter().any(is_rapid),
        "the old rapid collision must not count as current after the edit"
    );

    // The undo of the edit must not make the old findings current again.
    controller
        .state
        .history
        .push(crate::state::history::UndoAction::StockChange {
            old: old_stock.clone(),
            new: new_stock,
        });
    controller.handle_internal_event(AppEvent::Undo);
    assert_eq!(
        controller.state.session().stock_config().x,
        old_stock.x,
        "non-vacuity: the undo put the old stock back"
    );
    assert!(
        controller.state.simulation.has_results(),
        "the undo must keep the view result"
    );
    let after_undo_freshness = controller.state.simulation_freshness();
    assert!(
        matches!(after_undo_freshness, SimFreshness::EditedSince(_)),
        "the undo must leave the kept result out of date, not {after_undo_freshness:?}"
    );
    let after_undo = report(&controller);

    // The reference: the same project after Reset.
    controller.reset_simulation();
    assert!(!controller.state.simulation.has_results());
    let reference = report(&controller);
    assert_eq!(
        after_undo, reference,
        "after the edit and its undo, the verdict must equal the verdict after Reset"
    );

    // The verdict right after the edit, against the same project after
    // Reset: the undo moves no toolpath state the verdict reads, so check
    // the findings, which come only from the evidence.
    assert_eq!(
        after_edit.findings, reference.findings,
        "after the edit, the findings must equal the findings after Reset"
    );
}

/// The answers of the direct readers of the evidence (lead ruling S7-L11).
#[cfg(feature = "mcp")]
#[derive(Debug, PartialEq)]
struct ReaderAnswers {
    /// The core diagnostics of the MCP builder (`viz_project_evidence`).
    diagnostics: serde_json::Value,
    /// The MCP `inspect_collisions` reply.
    inspect: serde_json::Value,
    /// The export pre-flight warnings.
    preflight: String,
    /// The rapid rows of the pre-flight warnings.
    preflight_rapid_rows: usize,
    /// The readiness rapid row: the status and the detail.
    rapid_row: String,
    /// The readiness cycle-time estimate.
    total_time: String,
}

#[cfg(feature = "mcp")]
fn reader_answers(controller: &AppController<ScriptedBackend>) -> ReaderAnswers {
    let state = &controller.state;
    let session = state.session();
    let evidence = crate::app::mcp::viz_project_evidence(state);
    let warnings = crate::io::export::preflight_warnings(session, &state.gui, &state.simulation);
    ReaderAnswers {
        diagnostics: serde_json::to_value(session.diagnostics_with_evidence(&evidence))
            .expect("the diagnostics serialize"),
        inspect: crate::app::mcp::inspect_collisions_json(&state.simulation, session),
        preflight: format!("{warnings:?}"),
        preflight_rapid_rows: crate::ui::readiness::rapid_collision_rows(&warnings),
        rapid_row: format!(
            "{:?} / {}",
            crate::ui::readiness::rapid_collision_check(state, &warnings),
            crate::ui::readiness::rapid_collision_detail(state, &warnings)
        ),
        total_time: format!("{:?}", crate::ui::readiness::estimate_total_time(state)),
    }
}

/// Lead ruling S7-L11: every direct reader of the evidence reads the
/// gated door. After an edit, the MCP diagnostics, `inspect_collisions`,
/// the export pre-flight, the readiness rapid row and the cycle time
/// equal their answers after Reset, and none lists the old rapid
/// collision. The run holds a rapid collision and a non-empty cut trace.
#[cfg(feature = "mcp")]
#[test]
fn every_evidence_reader_reads_the_reset_answer_after_an_edit_s7() {
    let mut controller = sample_controller();
    let id = controller.state.session().toolpath_configs()[0].id;
    generate_all_for_test(&mut controller);
    controller.handle_internal_event(AppEvent::RunSimulation);
    land_run_with_a_rapid(&mut controller, id);

    // The control: while the run is current, each reader lists the rapid.
    assert_eq!(
        controller.state.simulation_freshness(),
        SimFreshness::Current,
        "the control: the run is current"
    );
    let hit = format!("\"global_move\":{HIT_MOVE}");
    let before = reader_answers(&controller);
    assert_eq!(
        before.diagnostics["rapid_collision_count"], 1,
        "the control: the MCP diagnostics count the rapid, got {}",
        before.diagnostics
    );
    assert!(
        before.inspect.to_string().contains(&hit),
        "the control: inspect_collisions lists the rapid, got {}",
        before.inspect
    );
    assert_eq!(
        before.preflight_rapid_rows, 1,
        "the control: the pre-flight lists the rapid, got {}",
        before.preflight
    );
    assert!(
        before.rapid_row.starts_with("Fail"),
        "the control: the readiness rapid row fails, got {}",
        before.rapid_row
    );
    assert!(
        controller
            .state
            .simulation
            .cut_trace_arc()
            .is_some_and(|t| !t.samples.is_empty()),
        "the control: the run holds a non-empty cut trace"
    );

    let mut stock = controller.state.session().stock_config().clone();
    stock.x += 1.0;
    let _ = controller
        .apply(Command::SetStockConfig(
            rs_cam_core::session::SetStockConfigArgs {
                stock: Box::new(stock),
            },
        ))
        .expect("the stock edit applies");
    assert!(
        controller.state.simulation.has_results(),
        "the control: the view keeps the old run (O5)"
    );

    let after_edit = reader_answers(&controller);
    assert!(
        after_edit.diagnostics["rapid_collision_count"] == 0
            && !after_edit.inspect.to_string().contains(&hit)
            && after_edit.preflight_rapid_rows == 0
            && !after_edit.rapid_row.starts_with("Fail"),
        "after the edit no reader may list the old rapid: {after_edit:#?}"
    );

    controller.reset_simulation();
    let after_reset = reader_answers(&controller);
    assert_eq!(
        after_edit, after_reset,
        "after the edit each reader must give its answer after Reset"
    );
}

/// Lead ruling S7-L12: `is_current` means "the core holds the run on
/// screen". A run with an enabled op that has no result reads
/// `Ungenerated`, and its evidence still counts (as before P2). An edit
/// drops the core run, so the same view then reads empty evidence.
#[test]
fn an_ungenerated_op_keeps_the_evidence_and_an_edit_empties_it_s7() {
    let mut controller = sample_controller();
    let id = controller.state.session().toolpath_configs()[0].id;
    // No `generate_all_for_test`: the one op has no core result. The core
    // refuses that landing, so the fixture adopts a core run through the
    // command door, as the K6 project of q6 holds one with an op left out.
    controller.handle_internal_event(AppEvent::RunSimulation);
    land_run_with_a_rapid(&mut controller, id);
    adopt_a_core_run(&mut controller);

    let state = &controller.state;
    assert_eq!(
        state.simulation_freshness(),
        SimFreshness::Ungenerated(id),
        "the control: the core holds the run and the op has no result"
    );
    assert!(
        state.simulation.is_current(state.session()),
        "S7-L12: the core holds the run on screen, so it counts"
    );
    let evidence = state.simulation.project_evidence_for(state.session());
    assert_eq!(evidence.rapid_collisions.len(), 1, "the rapid counts");
    assert!(
        evidence.cut_trace.is_some_and(|t| !t.samples.is_empty()),
        "the trace counts"
    );

    let mut stock = controller.state.session().stock_config().clone();
    stock.x += 1.0;
    let _ = controller
        .apply(Command::SetStockConfig(
            rs_cam_core::session::SetStockConfigArgs {
                stock: Box::new(stock),
            },
        ))
        .expect("the stock edit applies");
    let state = &controller.state;
    assert!(
        state.simulation.has_results(),
        "the view keeps the run (O5)"
    );
    assert!(
        !state.simulation.is_current(state.session()),
        "the edit dropped the core run, so the kept run does not count"
    );
    let evidence = state.simulation.project_evidence_for(state.session());
    assert!(
        evidence.rapid_collisions.is_empty()
            && evidence.rapid_collision_move_indices.is_empty()
            && evidence.cut_trace.is_none()
            && evidence.boundaries.is_empty(),
        "after the edit the door reads the empty evidence"
    );
}

/// Amendment to S7-L12: identity, not presence. The view holds run A; the
/// core stores a run B that the view did not adopt. The kept result does
/// not count, and the door reads the empty evidence.
#[test]
fn a_core_run_the_view_did_not_adopt_does_not_count_s7() {
    let mut controller = sample_controller();
    let id = controller.state.session().toolpath_configs()[0].id;
    generate_all_for_test(&mut controller);
    controller.handle_internal_event(AppEvent::RunSimulation);
    land_run_with_a_rapid(&mut controller, id);
    let state = &controller.state;
    assert!(
        state.simulation.is_current(state.session()),
        "the control: the core holds run A, the run on screen"
    );
    let run_a = state.simulation.last_run.as_ref().and_then(|r| r.core_run);
    assert!(run_a.is_some(), "the GUI adopt records the core run number");

    // Run B: a core store with no view adopt. The helper also writes the
    // view's marker, so the test puts run A back on the view.
    adopt_a_core_run(&mut controller);
    controller.state.simulation.last_run = Some(crate::state::simulation::SimulationRunMeta {
        epoch: None,
        core_run: run_a,
    });

    let state = &controller.state;
    assert_ne!(
        state.session().simulation_run(),
        run_a,
        "the core holds run B"
    );
    assert!(state.simulation.has_results(), "the view still shows run A");
    assert!(
        !state.simulation.is_current(state.session()),
        "run B is not the run on screen"
    );
    assert!(
        matches!(state.simulation_freshness(), SimFreshness::EditedSince(_)),
        "a core run that is not the view's run reads out of date, got {:?}",
        state.simulation_freshness()
    );
    let evidence = state.simulation.project_evidence_for(state.session());
    assert!(
        evidence.rapid_collisions.is_empty() && evidence.cut_trace.is_none(),
        "the door reads the empty evidence"
    );
}
