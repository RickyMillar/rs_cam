//! G-HOLDERHELD (row 6c, stage S2 of
//! `planning/cut_safety_review_2026-12-23/design_21_missing_warnings.md`):
//! a holder strike that the mesh check found is in the exported header,
//! also with no simulation.
//!
//! Before S2 the export named a strike only when a fresh simulation
//! measured it. The CLI printed the strike in `summary.json` and wrote a
//! program with no word of it. The session now holds the check
//! (`session/holder_checks.rs`).
//!
//! The CLI is a binary crate. Its door is the two core calls that
//! `rs_cam_cli` `report_session` makes: `run_holder_checks`, then
//! `export_gcode_checked`. The GUI door and the MCP door are in the viz twin
//! the module of the same name in `rs_cam_viz/src/controller/holder_clearance_scope_g_holderscope.rs`.
//!
//! `cargo test -p rs_cam_core -q --test a_mesh_holder_strike_is_in_the_header_g_holderheld`

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

#[path = "common/holder_strike_project.rs"]
mod holder_strike_project;

use std::sync::atomic::AtomicBool;

use holder_strike_project::{
    LONG_STICKOUT, NAME, SHORT_STICKOUT, generated, project, replace_stickout,
};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::gcode::ExportWarning;
use rs_cam_core::session::{
    AdoptHolderCheckArgs, Command, HolderCheckOutcome, HolderCheckStamp, ProjectSession,
    SessionError,
};
use rs_cam_core::stock::collision::HolderCollisionCheck;

fn check(session: &mut ProjectSession) {
    let rows = session
        .run_holder_checks(&AtomicBool::new(false))
        .expect("the answers fit the session");
    assert_eq!(rows.len(), 1, "one op with a result, one row");
}

/// The rows of `id` in the pre-flight answer (the memo of `export_memo.rs`).
fn preflight(session: &ProjectSession, id: &str) -> Vec<ExportWarning> {
    let scope = session.batch_export_scope();
    let report = session.tool_load_report_for(None);
    session
        .export_warnings(&scope.emitted, &scope.left_out, &report, None)
        .iter()
        .filter(|w| w.id == id)
        .cloned()
        .collect()
}

/// The header comment lines of the program that name `id`.
fn header(session: &ProjectSession, id: &str) -> Vec<String> {
    session
        .export_gcode_checked(None)
        .expect("no finding refuses the export (K6)")
        .gcode
        .lines()
        .filter(|line| line.contains(id))
        .map(str::to_owned)
        .collect()
}

/// The workpiece hits that the session holds for the op.
fn held_hits(session: &ProjectSession) -> Option<usize> {
    let id = session.toolpath_configs().first().expect("one op").id;
    match session.current_holder_check(id)?.check() {
        HolderCollisionCheck::Measured(n) => Some(n),
        other @ (HolderCollisionCheck::MeasuredOnStock(_)
        | HolderCollisionCheck::NotApplicable
        | HolderCollisionCheck::Failed) => panic!("the check ran on a mesh: {other:?}"),
    }
}

/// THE sentry: a strike and no simulation. The line is in the pre-flight
/// rows and in the program, and the pre-flight list moves with the check.
#[test]
fn a_mesh_strike_is_in_the_header_with_no_simulation_g_holderheld() {
    let mut session = generated(SHORT_STICKOUT);
    assert!(session.simulation_result().is_none(), "no simulation ran");

    // Before the check: not checked, and the pre-flight memo is filled.
    assert_eq!(held_hits(&session), None);
    assert!(preflight(&session, ids::PROJECT_HOLDER_COLLISION).is_empty());

    check(&mut session);
    let hits = held_hits(&session).expect("the session holds the check");
    assert!(hits > 0, "the holder meets the step");

    let rows = preflight(&session, ids::PROJECT_HOLDER_COLLISION);
    assert_eq!(rows.len(), 1, "one row for the op: {rows:?}");
    let expected = format!("Toolpath '{NAME}': {hits} holder contact(s)");
    for row in &rows {
        assert_eq!(row.detail, expected);
        assert_eq!(row.toolpath, NAME);
    }

    let lines = header(&session, ids::PROJECT_HOLDER_COLLISION);
    assert_eq!(lines.len(), 1, "one header line: {lines:?}");
    let named: Vec<String> = rows.iter().map(ExportWarning::header_line).collect();
    assert!(
        lines.iter().all(|l| named.iter().any(|n| l.contains(n))),
        "the header line is the line of the row: {lines:?}"
    );

    // The other readers read the same record.
    let diag = session.diagnostics();
    assert_eq!(
        diag.per_toolpath.first().and_then(|tp| tp.collision_count),
        Some(hits)
    );
    assert!(
        session
            .batch_verdict_report()
            .findings
            .to_act_on
            .iter()
            .any(|f| f.id.as_str() == ids::PROJECT_HOLDER_COLLISION),
        "the verdict holds the strike"
    );
}

/// The stamp names the tool. A longer stick-out keeps the path, and the old
/// strike is then no answer: the op reads as not checked. The old tool back
/// brings the answer back.
#[test]
fn a_longer_stickout_makes_the_op_not_checked_g_holderheld() {
    let mut session = generated(SHORT_STICKOUT);
    check(&mut session);
    let hits = held_hits(&session).expect("checked");
    assert!(hits > 0);

    replace_stickout(&mut session, LONG_STICKOUT);
    assert!(session.result_at(0).is_some(), "the edit keeps the result");
    assert_eq!(held_hits(&session), None, "the strike is of another tool");
    assert!(header(&session, ids::PROJECT_HOLDER_COLLISION).is_empty());

    // The new check is of the new tool, and it is clear: no line.
    check(&mut session);
    assert_eq!(held_hits(&session), Some(0));
    assert!(header(&session, ids::PROJECT_HOLDER_COLLISION).is_empty());
    assert!(header(&session, ids::PROJECT_HOLDER_CHECK_FAILED).is_empty());
}

/// A check that could not finish is `project.holder_check_failed`, and
/// never "clear".
#[test]
fn a_failed_check_is_named_g_holderheld() {
    let mut session = generated(SHORT_STICKOUT);
    let rows = session
        .run_holder_checks(&AtomicBool::new(true))
        .expect("a failed check is a row");
    assert!(
        rows.iter().all(|(_, _, answer)| answer.is_err()),
        "the cancel flag stops the check"
    );
    let failed = preflight(&session, ids::PROJECT_HOLDER_CHECK_FAILED);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(header(&session, ids::PROJECT_HOLDER_CHECK_FAILED).len(), 1);
    assert!(header(&session, ids::PROJECT_HOLDER_COLLISION).is_empty());
}

/// A stamp that no longer fits is refused, so a late answer of a lane never
/// lands on another project state.
#[test]
fn a_late_answer_is_refused_g_holderheld() {
    let mut session = generated(SHORT_STICKOUT);
    let toolpath = session.toolpath_configs().first().expect("one op").id;
    let stamp = HolderCheckStamp::capture(&session, toolpath).expect("the op has a result");
    replace_stickout(&mut session, LONG_STICKOUT);
    let stores = session.holder_check_stores();
    let refused = session.apply(Command::AdoptHolderCheck(AdoptHolderCheckArgs {
        toolpath,
        stamp: Box::new(stamp),
        outcome: HolderCheckOutcome::Measured {
            workpiece: 3,
            obstacle: 0,
            stock_box: 0,
        },
    }));
    assert!(
        matches!(refused, Err(SessionError::StaleHolderCheck { .. })),
        "{refused:?}"
    );
    assert_eq!(session.holder_check_stores(), stores, "nothing is stored");
    assert_eq!(held_hits(&session), None);
    // An op with no result has nothing to check.
    assert!(HolderCheckStamp::capture(&project(SHORT_STICKOUT), toolpath).is_none());
}
