//! G-HOLDERSCOPE (F2.13) — the holder-clearance row must not present a
//! one-operation answer as a job-wide verdict.
//!
//! `AppController::request_collision_check` runs `find_map` over the
//! operation list and submits the FIRST toolpath that has a result, a cutter
//! and a mesh. One toolpath, one tool, one holder. Both surfaces that consume
//! the reply — the Readiness panel and the export pre-flight card — then title
//! the row "Holder clearance" for the whole job.
//!
//! So a job whose second operation carries a longer holder, or a shorter
//! stickout, is never asked about, and the row reads `Clear`. The operator
//! reads that as "the tool will not hit the workholding".
//!
//! The defect is the SCOPE, not the arithmetic. The verdict about operation 1
//! is correct; the label it is published under is not.
//!
//! # What this file pins
//!
//! One rule: **a safety row must not overstate its scope.** A verdict that
//! covers one operation of two must not read `Pass`, and the row must say
//! which operation it measured.
//!
//! It deliberately does NOT pin how many toolpaths a check examines. Widening
//! the check to every toolpath is the other honest fix, and a lane that later
//! measures the cost and widens it must not have to edit this file: a widened
//! check covers the job, and every assertion here still holds.
//!
//! # What this file cannot show
//!
//! The lane double returns whatever the test queues on it — the real collision
//! sweep never runs here — so the second operation's STRIKE is the motivating
//! scenario, not a measured fact. What is measured is the POPULATION: two
//! operations carry motion, exactly one submit reaches the lane, and the
//! motion it carries is operation 1's.
//!
//! # Non-vacuity
//!
//! A gate handed an empty or partial population passes and looks healthy.
//! Four floors stop that here:
//!
//! - the job carries more than one enabled operation;
//! - every operation carries a result, so every one of them COULD have been
//!   examined;
//! - the two operations carry distinct motion, so `Arc::ptr_eq` discriminates;
//! - exactly one submit reaches the lane, and it carries operation 1's motion.
//!
//! A single-operation control asserts the row still reads `Pass` where the
//! evidence really does cover the job, so a fix that answered `Warning` to
//! everything would fail here.
//!
//! # Placement
//!
//! Beside the code, for the reason F2.12 gives in the file next door:
//! `request_collision_check` and `drain_compute_results` are `pub(crate)`, so
//! an integration test could only assert over a hand-written `AppState` and
//! would prove the derivation rather than the wiring. Nothing here starts a
//! GUI or an MCP server.

use rs_cam_core::compute::tool_config::ToolFact;
use std::sync::Arc;

use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::{AddToolpathArgs, Command, ReplaceToolsArgs};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

use crate::controller::AppController;
use crate::state::toolpath::ToolpathId;
use crate::ui::AppEvent;
use crate::ui::readiness::{CheckStatus, holder_clearance_check, holder_clearance_detail};

use super::holder_clearance_staleness_g_holderstale::{
    ScriptedLane, Verdict, land_a_result_for, run_collision_check, seeded_controller, toolpath,
};

// ── the job ────────────────────────────────────────────────────────────────

/// Two enabled operations, each with its own cutter and its own motion.
///
/// The second tool carries a longer stickout than the first, which is the
/// case the row cannot see: a holder that clears the workholding on operation
/// 1 need not clear it on operation 2.
fn two_operation_job() -> AppController<ScriptedLane> {
    let mut controller = seeded_controller();

    let mut second_tool = ToolConfig::test_default(ToolId::from_raw(2), ToolType::EndMill);
    second_tool.set_stickout(ToolFact::Stated(second_tool.stickout_planning_mm() + 20.0));
    let mut tools = controller.state.session().tools().to_vec();
    tools.push(second_tool);
    let _ = controller
        .state
        .apply(Command::ReplaceTools(ReplaceToolsArgs { tools }))
        .expect("the session takes the tool list");

    let mut second_op = toolpath(1);
    second_op.tool_id = Some(rs_cam_core::ids::ToolId::from_raw(2));
    let _ = controller
        .state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(second_op),
        }))
        .expect("the fixture project takes a second operation");
    land_a_result_for(&mut controller, ToolpathId::from_raw(1));

    controller
}

/// The motion the GUI holds for one operation. `expect` rather than an
/// `Option`, because a fixture that landed no result would make every
/// assertion below vacuous.
fn motion_of(controller: &AppController<ScriptedLane>, id: ToolpathId) -> Arc<AnnotatedToolpath> {
    let rt = controller
        .state
        .gui
        .toolpath_rt
        .get(&id)
        .expect("the fixture lands a result for every operation");
    let result = rt
        .run
        .result()
        .expect("the fixture lands a result for every operation");
    Arc::clone(&result.annotated)
}

/// Enabled operations in the job — the population the row is labelled for.
fn enabled_operations(controller: &AppController<ScriptedLane>) -> usize {
    controller
        .state
        .session()
        .toolpath_configs()
        .iter()
        .filter(|tc| tc.enabled)
        .count()
}

// ── the contract ───────────────────────────────────────────────────────────

/// THE sentry. Two operations, one examined, and the row must not read a
/// clean job-wide verdict off that one.
#[test]
fn a_two_operation_job_does_not_read_clear_off_one_operation_g_holderscope() {
    let mut controller = two_operation_job();

    assert_eq!(
        enabled_operations(&controller),
        2,
        "the job must carry more than one operation, or there is no scope to \
         overstate"
    );

    let first = motion_of(&controller, ToolpathId::from_raw(0));
    let second = motion_of(&controller, ToolpathId::from_raw(1));
    assert!(
        !Arc::ptr_eq(&first, &second),
        "the two operations must carry distinct motion, or the check below \
         cannot be told apart from a job-wide one"
    );

    run_collision_check(&mut controller, Verdict::Clear);

    let submitted = &controller.compute.collision_requests;
    assert_eq!(
        submitted.len(),
        1,
        "one check, one submit — this is the fact the row is published on top of"
    );
    assert!(
        Arc::ptr_eq(&submitted[0].annotated, &first),
        "the check examines operation 1 and never asks about operation 2"
    );

    assert_eq!(
        controller.state.simulation.checks.holder_strikes(),
        0,
        "operation 1 is clear; the whole defect is what the row then says \
         about operation 2"
    );

    assert_ne!(
        holder_clearance_check(&controller.state),
        CheckStatus::Pass,
        "the evidence covers one operation of two, so the row must not read a \
         clean job-wide verdict"
    );
}

/// The row must say what it measured, not only decline to say more.
///
/// A `Warning` with the word "Clear" beside it is still an operator reading
/// clearance for a job. The detail names the operation the check examined.
#[test]
fn a_partial_verdict_names_the_operation_it_measured_g_holderscope() {
    let mut controller = two_operation_job();
    run_collision_check(&mut controller, Verdict::Clear);

    let detail = holder_clearance_detail(&controller.state);
    assert_ne!(
        detail, "Clear",
        "a verdict about one operation must not be published as the job's"
    );
    assert!(
        detail.contains("Op 0"),
        "the row must name the operation it measured: {detail}"
    );
}

/// The discriminator. Where the evidence really does cover the job, the row
/// still says so.
///
/// A fix that answered `Warning` to every holder verdict would satisfy the
/// two tests above and destroy the row F2.12 made reachable. This is also the
/// arm that keeps F2.12's own contract green.
#[test]
fn a_single_operation_job_still_reads_clear_g_holderscope() {
    let mut controller = seeded_controller();
    assert_eq!(
        enabled_operations(&controller),
        1,
        "the control must be a job of one, or it is not controlling anything"
    );

    run_collision_check(&mut controller, Verdict::Clear);

    assert_eq!(
        holder_clearance_check(&controller.state),
        CheckStatus::Pass,
        "one operation examined, one operation in the job — the evidence \
         covers it and the row may say so"
    );
    assert_eq!(holder_clearance_detail(&controller.state), "Clear");
}

/// The examined operation need not be one the job will cut.
///
/// `find_map` carries no `tc.enabled` test, and `AppEvent::ToggleToolpathEnabled`
/// does not drop `gui.toolpath_rt[..].result` — it flips the config and calls
/// `mark_edited` (`controller/events/mod.rs:120-129`). So a DISABLED first
/// operation whose result the GUI still holds is the one that gets checked,
/// the verdict describes motion the job does not contain, and every operation
/// the job DOES contain is unexamined.
///
/// This is the same overstatement as the test above, through the door the
/// selection rule leaves open. The arithmetic closes it; the selection is not
/// changed.
#[test]
fn a_disabled_operation_is_not_a_verdict_about_the_job_g_holderscope() {
    let mut controller = two_operation_job();
    controller.handle_internal_event(AppEvent::ToggleToolpathEnabled(ToolpathId::from_raw(0)));

    assert_eq!(
        enabled_operations(&controller),
        1,
        "one operation is switched off, so the job is the other one"
    );
    // `expect` inside: the toggle must LEAVE the result, or the check would
    // not reach this operation at all and the test would prove nothing.
    let disabled_motion = motion_of(&controller, ToolpathId::from_raw(0));

    run_collision_check(&mut controller, Verdict::Clear);

    let submitted = &controller.compute.collision_requests;
    assert_eq!(submitted.len(), 1, "one check, one submit");
    assert!(
        Arc::ptr_eq(&submitted[0].annotated, &disabled_motion),
        "the switched-off operation is still the one the check examines"
    );

    assert_ne!(
        holder_clearance_check(&controller.state),
        CheckStatus::Pass,
        "the one operation the job will cut was never examined, so the row \
         must not read a clean job-wide verdict"
    );
}

// ── the population, and the fix that introduces it ─────────────────────────
//
// `HolderCheckScope` and `HolderClearance::PartialClear` do not exist on the
// unfixed code, so the test below arrives with the fix. It is not red-first
// and is not claimed to be: there is no earlier behaviour for it to
// contradict. It matters because the population is what the three tests above
// assert THROUGH, and an empty population is the shape that passes every gate
// and looks healthy.

/// The verdict carries the population it was measured over, and an empty
/// population never reads as a clean job.
#[test]
fn a_partial_verdict_carries_its_own_population_g_holderscope() {
    use crate::state::simulation::HolderCheckScope;
    use crate::ui::readiness::{HolderClearance, holder_clearance_state};

    let mut controller = two_operation_job();
    run_collision_check(&mut controller, Verdict::Clear);

    let scope = controller.state.simulation.checks.checked_scope;
    assert_eq!(scope.examined, 1, "one toolpath reached the checker");
    assert_eq!(scope.population, 2, "the job carries two operations");
    assert_eq!(scope.position, Some(1), "the first one is what it read");
    assert!(
        !scope.covers_the_job(),
        "one of two is not the job, and the row is titled for the job"
    );
    assert_eq!(scope.unexamined(), 1, "one operation was never asked");

    assert_eq!(
        holder_clearance_state(&controller.state),
        HolderClearance::PartialClear(scope),
        "the state names the partiality; it does not leave it to the words"
    );

    assert!(
        !HolderCheckScope::default().covers_the_job(),
        "an EMPTY population must not read as a covered job — a gate handed \
         one passes and looks healthy"
    );
}

// ── the MCP door ───────────────────────────────────────────────────────────

/// MCP `collision_check` names a toolpath by index. Before 2026-12-22 the
/// handler dropped the index, so a caller that asked about operation 2 read
/// the verdict of operation 1. A refusal gave no answer at all.
#[cfg(feature = "mcp")]
mod the_mcp_check_reads_its_index {
    use super::*;
    use crate::compute::{CollisionResult, ComputeMessage};
    use crate::controller::holder_clearance_staleness_g_holderstale::report_for;
    use crate::mcp_bridge::{McpResponse, PendingMcpCompute};
    use tokio::sync::oneshot;

    fn job() -> AppController<ScriptedLane> {
        let mut controller = two_operation_job();
        controller.pending_mcp = Some(PendingMcpCompute::new());
        controller
    }

    fn ask(
        controller: &mut AppController<ScriptedLane>,
        index: usize,
    ) -> oneshot::Receiver<McpResponse> {
        let (tx, rx) = oneshot::channel();
        controller.request_collision_check_for_mcp(index, tx);
        rx
    }

    fn land(controller: &mut AppController<ScriptedLane>, id: usize, verdict: Verdict) {
        controller
            .compute
            .drained
            .push(ComputeMessage::Collision(Ok(CollisionResult {
                toolpath_id: ToolpathId::from_raw(id),
                report: report_for(verdict),
                positions: Vec::new(),
            })));
        controller.drain_compute_results();
    }

    fn answer(rx: &mut oneshot::Receiver<McpResponse>) -> serde_json::Value {
        let text = rx
            .try_recv()
            .expect("the caller has an answer")
            .result
            .expect("the answer is a JSON reply");
        serde_json::from_str(&text).expect("the reply parses")
    }

    #[test]
    fn the_check_examines_the_toolpath_the_caller_names() {
        let mut controller = job();
        let second = motion_of(&controller, ToolpathId::from_raw(1));
        let mut rx = ask(&mut controller, 1);
        let submitted = &controller.compute.collision_requests;
        assert_eq!(submitted.len(), 1, "one ask, one submit");
        assert!(
            Arc::ptr_eq(&submitted[0].annotated, &second),
            "index 1 checks the motion of operation 2"
        );
        land(&mut controller, 1, Verdict::Colliding);
        let reply = answer(&mut rx);
        assert_eq!(reply["toolpath_index"], 1);
        assert_eq!(reply["toolpath_name"], "Op 1");
        assert_eq!(reply["is_clear"], false);
        assert_eq!(
            controller.state.simulation.checks.checked_scope.position,
            Some(2),
            "the GUI row names the same operation"
        );
    }

    #[test]
    fn a_verdict_of_another_toolpath_does_not_answer_the_caller() {
        let mut controller = job();
        let mut rx = ask(&mut controller, 1);
        land(&mut controller, 0, Verdict::Clear);
        let reply = answer(&mut rx);
        assert!(reply["error"].is_string(), "{reply}");
        assert!(reply.get("is_clear").is_none(), "no verdict: {reply}");
    }

    #[test]
    fn a_check_that_cannot_start_answers_at_once() {
        let mut controller = job();
        let reply = answer(&mut ask(&mut controller, 9));
        assert_eq!(
            reply["error"],
            "Collision check refused: no toolpath at index 9"
        );
        controller
            .state
            .gui
            .toolpath_rt
            .remove(&ToolpathId::from_raw(1));
        let reply = answer(&mut ask(&mut controller, 1));
        assert_eq!(
            reply["error"],
            "Collision check refused: toolpath 1 'Op 1' has no result. Generate it first."
        );
        assert_eq!(controller.compute.collision_submits, 0, "nothing ran");
    }
}

#[path = "../../../rs_cam_core/tests/common/holder_strike_project.rs"]
mod holder_strike_project;

mod a_mesh_holder_strike_is_in_the_header_g_holderheld {
    //! G-HOLDERHELD (row 6c, stage S2), the GUI door and the MCP door. The core
    //! file `rs_cam_core/tests/a_mesh_holder_strike_is_in_the_header_g_holderheld.rs`
    //! holds the rules of the record and the CLI door.
    //!
    //! One op whose holder meets the model, and no simulation. Each door runs
    //! its own check: the "Re-check" button of the GUI and the MCP
    //! `collision_check`. The reply of the lane is the real answer of the core
    //! check on the same path (`ProjectSession::collision_check`), and it
    //! arrives through the real drain arm. Then the program of the GUI export
    //! (the export that MCP and the browser call too) names the strike.

    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use rs_cam_core::diagnostics::ids;
    use rs_cam_core::gcode::ExportWarning;

    use super::super::holder_clearance_staleness_g_holderstale::ScriptedLane;
    use crate::compute::{CollisionResult, ComputeError, ComputeMessage};
    use crate::controller::AppController;
    use crate::io::export::preflight_warnings;
    use crate::state::toolpath::ToolpathId;
    use crate::ui::AppEvent;
    use crate::ui::preflight::export_asks_a_click;

    use super::holder_strike_project::{LONG_STICKOUT, SHORT_STICKOUT, generated, project};

    /// The project with its real path in the GUI and in the session, and the
    /// answer that the lane gives for that path.
    fn job(stickout_mm: f64) -> (AppController<ScriptedLane>, CollisionResult) {
        let source = generated(stickout_mm);
        let result = source.result_at(0).expect("the op is generated");
        let toolpath_id = source.toolpath_configs()[0].id;
        let check = source
            .collision_check(0, &AtomicBool::new(false))
            .expect("the check runs")
            .expect("the op has a mesh");

        let mut controller = AppController::with_backend(ScriptedLane::default());
        controller.state.replace_session(project(stickout_mm));
        controller
            .compute
            .drained
            .push(ComputeMessage::Toolpath(Box::new(
                crate::compute::worker::ComputeResult {
                    toolpath_id,
                    revision: None,
                    result: Ok(crate::state::toolpath::ToolpathResult {
                        annotated: Arc::clone(result.annotated()),
                        stats: Default::default(),
                        debug_trace: None,
                        semantic_trace: None,
                        debug_trace_path: None,
                        drill_op: None,
                        lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
                    }),
                    debug_trace: None,
                    semantic_trace: None,
                    debug_trace_path: None,
                },
            )));
        controller.drain_compute_results();
        assert!(controller.state.session().result_at(0).is_some());
        assert!(controller.state.session().simulation_result().is_none());
        (
            controller,
            CollisionResult {
                toolpath_id,
                report: check.collision_report,
                positions: Vec::new(),
            },
        )
    }

    fn land(
        controller: &mut AppController<ScriptedLane>,
        answer: Result<CollisionResult, ComputeError>,
    ) {
        controller
            .compute
            .drained
            .push(ComputeMessage::Collision(answer));
        controller.drain_compute_results();
    }

    /// The rows of `id` on the pre-flight card, after an assert that the
    /// exported program names the same rows.
    fn rows_and_header(controller: &AppController<ScriptedLane>, id: &str) -> Vec<ExportWarning> {
        let state = &controller.state;
        let rows: Vec<ExportWarning> =
            preflight_warnings(state.session(), &state.gui, &state.simulation)
                .into_iter()
                .filter(|w| w.id == id)
                .collect();
        let exported = controller
            .export_gcode_reporting()
            .expect("no finding refuses the export");
        let in_program = exported.gcode.lines().filter(|l| l.contains(id)).count();
        assert_eq!(in_program, rows.len(), "the program names each row");
        for row in &rows {
            assert!(exported.gcode.contains(&row.header_line()));
        }
        rows
    }

    /// The GUI door: "Re-check", then Export.
    #[test]
    fn the_gui_program_names_the_mesh_strike_g_holderheld() {
        let (mut controller, answer) = job(SHORT_STICKOUT);
        let hits = answer.report.collisions.len();
        assert!(hits > 0, "the holder meets the step");
        // The pre-flight list is read before the check, so its memo is filled.
        assert!(rows_and_header(&controller, ids::PROJECT_HOLDER_COLLISION).is_empty());

        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        assert_eq!(controller.compute.collision_submits, 1, "one submit");
        land(&mut controller, Ok(answer));

        let rows = rows_and_header(&controller, ids::PROJECT_HOLDER_COLLISION);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(
            rows[0]
                .detail
                .contains(&format!("{hits} holder contact(s)")),
            "{rows:?}"
        );
        assert!(export_asks_a_click(&rows), "a strike asks for the click");
    }

    /// A check that finds nothing gives no row and no line.
    #[test]
    fn a_clean_check_gives_no_line_g_holderheld() {
        let (mut controller, answer) = job(LONG_STICKOUT);
        assert!(answer.report.collisions.is_empty(), "the holder is clear");
        let toolpath = answer.toolpath_id;
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        land(&mut controller, Ok(answer));
        assert!(
            controller
                .state
                .session()
                .current_holder_check(toolpath)
                .is_some(),
            "the session holds the clean answer"
        );
        assert!(rows_and_header(&controller, ids::PROJECT_HOLDER_COLLISION).is_empty());
        assert!(rows_and_header(&controller, ids::PROJECT_HOLDER_CHECK_FAILED).is_empty());
    }

    /// A check that stops on an error is `project.holder_check_failed`.
    #[test]
    fn a_failed_check_is_named_g_holderheld() {
        let (mut controller, _) = job(SHORT_STICKOUT);
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        land(
            &mut controller,
            Err(ComputeError::Message("the check stopped".to_owned())),
        );
        let rows = rows_and_header(&controller, ids::PROJECT_HOLDER_CHECK_FAILED);
        assert_eq!(rows.len(), 1, "{rows:?}");
    }

    /// An answer about another toolpath is stored for neither.
    #[test]
    fn an_answer_of_another_toolpath_is_not_stored_g_holderheld() {
        let (mut controller, answer) = job(SHORT_STICKOUT);
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        land(
            &mut controller,
            Ok(CollisionResult {
                toolpath_id: ToolpathId::from_raw(7),
                ..answer
            }),
        );
        assert_eq!(controller.state.session().holder_check_stores(), 0);
    }

    /// The MCP door: `collision_check`, then the reply of `export_gcode`.
    #[cfg(feature = "mcp")]
    #[test]
    fn the_mcp_export_reply_names_the_mesh_strike_g_holderheld() {
        use crate::io::export::export_reply_text;
        use crate::mcp_bridge::PendingMcpCompute;

        let (mut controller, answer) = job(SHORT_STICKOUT);
        controller.pending_mcp = Some(PendingMcpCompute::new());
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        controller.request_collision_check_for_mcp(0, tx);
        assert_eq!(controller.compute.collision_submits, 1, "one submit");
        land(&mut controller, Ok(answer));
        assert!(rx.try_recv().is_ok(), "the caller has its answer");

        let rows = rows_and_header(&controller, ids::PROJECT_HOLDER_COLLISION);
        assert_eq!(rows.len(), 1, "{rows:?}");
        let exported = controller
            .export_gcode_reporting()
            .expect("no finding refuses the export");
        let reply = export_reply_text("G-code exported".to_owned(), &exported);
        assert!(reply.contains(&rows[0].header_line()), "{reply}");
    }
}

mod the_holder_check_reads_the_setup_frame_g_holderframe {
    //! G-HOLDERFRAME (row 45), the GUI door. The core file
    //! `rs_cam_core/tests/the_holder_check_reads_the_setup_frame_g_holderframe.rs`
    //! compares the core door with an independent check.
    //!
    //! Here the "Re-check" button submits, and the REAL worker runs the
    //! request that the button built. The GUI count must be the core count in
    //! each setup.

    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use rs_cam_core::session::ProjectSession;

    use super::super::holder_clearance_staleness_g_holderstale::ScriptedLane;
    use crate::compute::{
        CollisionRequest, ComputeBackend, ComputeMessage, ThreadedComputeBackend,
    };
    use crate::controller::AppController;
    use crate::ui::AppEvent;

    use super::holder_strike_project::{
        LONG_STICKOUT, SHORT_STICKOUT, TURNS, turned_generated, turned_project,
    };

    /// The request that "Re-check" builds when op `index` is the only op
    /// with a result in the GUI.
    fn submitted(source: &ProjectSession, index: usize, stickout_mm: f64) -> CollisionRequest {
        let result = source.result_at(index).expect("the op is generated");
        let mut controller = AppController::with_backend(ScriptedLane::default());
        controller
            .state
            .replace_session(turned_project(stickout_mm));
        controller
            .compute
            .drained
            .push(ComputeMessage::Toolpath(Box::new(
                crate::compute::worker::ComputeResult {
                    toolpath_id: source.toolpath_configs()[index].id,
                    revision: None,
                    result: Ok(crate::state::toolpath::ToolpathResult {
                        annotated: Arc::clone(result.annotated()),
                        stats: Default::default(),
                        debug_trace: None,
                        semantic_trace: None,
                        debug_trace_path: None,
                        drill_op: None,
                        lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
                    }),
                    debug_trace: None,
                    semantic_trace: None,
                    debug_trace_path: None,
                },
            )));
        controller.drain_compute_results();
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        let request = controller
            .compute
            .collision_requests
            .pop()
            .expect("the button submits a check");
        assert_eq!(request.toolpath_id, source.toolpath_configs()[index].id);
        request
    }

    /// The count that the real worker gives for `request`. `None`: no answer
    /// in 30 s.
    fn worked(request: CollisionRequest) -> Option<usize> {
        let mut backend = ThreadedComputeBackend::new();
        backend.submit_collision(request);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(30) {
            for message in backend.drain_results() {
                if let ComputeMessage::Collision(answer) = message {
                    let answer = answer.expect("the check runs to the end");
                    return Some(answer.report.collisions.len());
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn the_gui_check_gives_the_core_count_in_each_setup_g_holderframe() {
        for stickout_mm in [SHORT_STICKOUT, LONG_STICKOUT] {
            let source = turned_generated(stickout_mm);
            let core: Vec<usize> = (0..TURNS.len())
                .map(|index| {
                    source
                        .collision_check(index, &AtomicBool::new(false))
                        .expect("the check runs")
                        .expect("the op has a mesh")
                        .collision_report
                        .collisions
                        .len()
                })
                .collect();
            let gui: Vec<usize> = (0..TURNS.len())
                .map(|index| {
                    worked(submitted(&source, index, stickout_mm))
                        .expect("the worker gives an answer")
                })
                .collect();
            assert_eq!(gui, core, "stick-out {stickout_mm} mm, {TURNS:?}");
        }
    }
}

mod the_holder_check_refuses_an_old_path_g_holderstate {
    //! G-HOLDERSTATE (row 47). After a turn of its setup an op is out of
    //! date: the GUI still draws the old path, and the check gives the mesh
    //! of the NEW setup. The two are not in one frame, so the answer is wrong.
    //! The check refuses such an op. An answer that lands after the turn is
    //! not shown as an answer.

    use std::sync::Arc;

    use rs_cam_core::compute::transform::ZRotation;
    use rs_cam_core::session::{Command, ProjectSession, SetSetupRotationArgs};

    use super::super::holder_clearance_staleness_g_holderstale::{
        ScriptedLane, Verdict, report_for,
    };
    use super::holder_strike_project::{LONG_STICKOUT, turn, turned_generated, turned_project};
    use crate::compute::{CollisionResult, ComputeMessage};
    use crate::controller::AppController;
    use crate::ui::AppEvent;
    use crate::ui::readiness::{CheckStatus, holder_clearance_check};

    /// Setup 0 of the project: Top, 0 degrees.
    const OP: usize = 0;

    /// Land the path of op `OP` of `source`, as the lane does.
    fn land_path(controller: &mut AppController<ScriptedLane>, source: &ProjectSession) {
        let result = source.result_at(OP).expect("the op is generated");
        controller
            .compute
            .drained
            .push(ComputeMessage::Toolpath(Box::new(
                crate::compute::worker::ComputeResult {
                    toolpath_id: source.toolpath_configs()[OP].id,
                    revision: None,
                    result: Ok(crate::state::toolpath::ToolpathResult {
                        annotated: Arc::clone(result.annotated()),
                        stats: Default::default(),
                        debug_trace: None,
                        semantic_trace: None,
                        debug_trace_path: None,
                        drill_op: None,
                        lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
                    }),
                    debug_trace: None,
                    semantic_trace: None,
                    debug_trace_path: None,
                },
            )));
        controller.drain_compute_results();
    }

    fn generated() -> AppController<ScriptedLane> {
        let mut controller = AppController::with_backend(ScriptedLane::default());
        controller
            .state
            .replace_session(turned_project(LONG_STICKOUT));
        land_path(&mut controller, &turned_generated(LONG_STICKOUT));
        controller
    }

    fn turn_to_180(controller: &mut AppController<ScriptedLane>) {
        let _ = controller
            .apply(Command::SetSetupRotation(SetSetupRotationArgs {
                setup_index: OP,
                z_rotation: ZRotation::Deg180,
            }))
            .expect("the session takes the rotation");
    }

    /// The path of op `OP` with its setup at 180 degrees.
    fn generated_at_180() -> ProjectSession {
        let mut session = turned_project(LONG_STICKOUT);
        turn(&mut session, OP, ZRotation::Deg180);
        session
            .generate_toolpath(OP, &std::sync::atomic::AtomicBool::new(false))
            .expect("the turned op generates");
        session
    }

    fn land_strike(controller: &mut AppController<ScriptedLane>) {
        let toolpath_id = controller.state.session().toolpath_configs()[OP].id;
        controller
            .compute
            .drained
            .push(ComputeMessage::Collision(Ok(CollisionResult {
                toolpath_id,
                report: report_for(Verdict::Colliding),
                positions: vec![[1.0, 2.0, 3.0]],
            })));
        controller.drain_compute_results();
    }

    fn notices(controller: &AppController<ScriptedLane>) -> Vec<String> {
        controller
            .notifications()
            .iter()
            .map(|notice| notice.message.clone())
            .collect()
    }

    #[test]
    fn the_button_refuses_a_turned_op_until_it_is_generated_g_holderstate() {
        let mut controller = generated();
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        assert_eq!(controller.compute.collision_submits, 1, "the control");

        turn_to_180(&mut controller);
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        assert_eq!(
            controller.compute.collision_submits, 1,
            "the path is in the frame of 0 degrees and the mesh is not"
        );
        let shown = notices(&controller);
        assert!(
            shown.iter().any(|text| text.contains("Generate it first")),
            "{shown:?}"
        );

        land_path(&mut controller, &generated_at_180());
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        assert_eq!(controller.compute.collision_submits, 2, "it answers again");
    }

    /// A disabled op keeps its result, and the check still examines it. A turn
    /// makes that result old, and the word "disabled" must not hide it.
    #[test]
    fn a_turned_disabled_op_is_refused_too_g_holderstate() {
        let mut controller = generated();
        let id = controller.state.session().toolpath_configs()[OP].id;
        controller.handle_internal_event(AppEvent::ToggleToolpathEnabled(id));
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        assert_eq!(controller.compute.collision_submits, 1, "the control");
        turn_to_180(&mut controller);
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        assert_eq!(controller.compute.collision_submits, 1);
    }

    #[test]
    fn an_answer_that_lands_after_the_turn_is_not_shown_g_holderstate() {
        let mut control = generated();
        control.handle_internal_event(AppEvent::RunCollisionCheck);
        land_strike(&mut control);
        assert_eq!(control.holder_positions.len(), 1, "the control");
        assert!(
            notices(&control)
                .iter()
                .any(|text| text.contains("holder clearance issues"))
        );

        let mut controller = generated();
        controller.handle_internal_event(AppEvent::RunCollisionCheck);
        turn_to_180(&mut controller);
        land_strike(&mut controller);
        let shown = notices(&controller);
        assert!(
            !shown
                .iter()
                .any(|text| text.contains("holder clearance issues")),
            "{shown:?}"
        );
        assert!(
            shown
                .iter()
                .any(|text| text.contains("changed during the check")),
            "{shown:?}"
        );
        assert!(
            controller.holder_positions.is_empty(),
            "a marker is an answer"
        );
        assert_ne!(holder_clearance_check(&controller.state), CheckStatus::Pass);
    }

    #[cfg(feature = "mcp")]
    #[test]
    fn the_mcp_check_refuses_a_turned_op_and_a_late_answer_g_holderstate() {
        use crate::mcp_bridge::{McpResponse, PendingMcpCompute};
        use tokio::sync::oneshot;

        fn ask(controller: &mut AppController<ScriptedLane>) -> oneshot::Receiver<McpResponse> {
            let (tx, rx) = oneshot::channel();
            controller.request_collision_check_for_mcp(OP, tx);
            rx
        }
        fn answer(rx: &mut oneshot::Receiver<McpResponse>) -> serde_json::Value {
            let text = rx
                .try_recv()
                .expect("the caller has an answer")
                .result
                .expect("the answer is a JSON reply");
            serde_json::from_str(&text).expect("the reply parses")
        }

        let mut controller = generated();
        controller.pending_mcp = Some(PendingMcpCompute::new());

        let mut late = ask(&mut controller);
        turn_to_180(&mut controller);
        land_strike(&mut controller);
        let reply = answer(&mut late);
        assert!(reply["error"].is_string(), "{reply}");
        assert!(reply.get("collision_count").is_none(), "{reply}");

        let reply = answer(&mut ask(&mut controller));
        let error = reply["error"].as_str().unwrap_or_default();
        assert!(error.contains("Generate it first"), "{reply}");

        land_path(&mut controller, &generated_at_180());
        let mut fresh = ask(&mut controller);
        land_strike(&mut controller);
        let reply = answer(&mut fresh);
        assert_eq!(reply["collision_count"], 1, "{reply}");
    }
}
