//! Sentry (run book, lead review 2026-11-23): **the export starts the run
//! book as a `write_run_book` job on the Job lane; the frame loop renders
//! nothing.** The job takes no progress row, so it neither waits behind
//! nor clears another GUI job, and the drain lands a notice with the page.

use super::*;
use rs_cam_core::session::JobHandle;

#[path = "../../../../rs_cam_core/tests/common/k6_project.rs"]
mod k6_project;

#[test]
fn the_run_book_runs_on_the_job_lane_runbook() {
    let mut controller = AppController::with_backend(ScriptedBackend::new());
    controller
        .state
        .replace_session(k6_project::generated_and_simulated());
    let exported = crate::io::export::export_gcode_from_session_reporting(
        controller.state.session(),
        &controller.state.gui,
        &controller.state.simulation,
    )
    .expect("the export");
    let program = temp_path("run_book_job", "nc");
    std::fs::write(&program, &exported.gcode).expect("the program");

    // Another GUI job holds the progress row.
    let other = crate::state::JobRun {
        kind: crate::state::JobRunKind::ModelFaces,
        job_id: crate::compute::JobRequestId(999),
        started_at: std::time::Instant::now(),
        cancel_requested: false,
    };
    controller.state.job_run = Some(other);

    let notes = controller.notifications.len();
    controller.submit_run_book(&exported, crate::io::export::RunBookScope::All, &program);
    assert_eq!(controller.compute.job_requests.len(), 1, "one job submit");
    let page = rs_cam_core::export::artifact_io::run_book_page_path(&program);
    assert!(
        !page.exists(),
        "the submit writes nothing on the frame loop"
    );
    assert_eq!(
        controller.state.job_run.as_ref().map(|r| r.job_id),
        Some(crate::compute::JobRequestId(999)),
        "the run book takes no progress row"
    );
    assert_eq!(
        controller.notifications.len(),
        notes + 1,
        "a notice: on its way"
    );

    // The worker step and the drain.
    let request = controller.compute.job_requests.remove(0);
    let JobHandle::WriteRunBook(handle) = &request.handle else {
        panic!("the export submits the write_run_book row");
    };
    let answer = rs_cam_core::session::execute_write_run_book(handle, &request.cancel)
        .map(|a| rs_cam_core::session::JobAnswer::WriteRunBook(Box::new(a)))
        .map_err(|e| crate::compute::ComputeError::Message(e.to_string()));
    controller
        .compute
        .drained
        .push(ComputeMessage::Job(Box::new(crate::compute::JobResult {
            id: request.id,
            answer,
        })));
    controller.drain_compute_results();
    assert!(page.exists(), "the job wrote the page");
    assert!(
        controller.state.job_run.is_some(),
        "the run book answer leaves the other job's row"
    );
    let last = controller.notifications.last().expect("a notice");
    assert!(
        last.message.starts_with("Wrote the run book"),
        "{}",
        last.message
    );
    let _ = std::fs::remove_file(&program);
    let _ = std::fs::remove_file(&page);
}
