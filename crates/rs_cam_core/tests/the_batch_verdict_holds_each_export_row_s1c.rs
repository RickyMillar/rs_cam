//! S1C S4 (`planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` §2.3):
//! the batch verdict (`ProjectSession::batch_verdict_report`, the CLI
//! door) holds each row that the batch export
//! (`ProjectSession::export_gcode_checked`) names. A row of the program
//! header that the verdict does not show is a finding that the operator
//! reads only after the cut.
//!
//! The project is `common/k6_project.rs`: it gives export rows of its own
//! (`export.*`), so a verdict that drops the rows goes red here.
//!
//! `cargo test -p rs_cam_core -q --test the_batch_verdict_holds_each_export_row_s1c`

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

#[path = "common/k6_project.rs"]
mod k6_project;

use rs_cam_core::diagnostics::Danger;
use rs_cam_core::session::OpVerdict;

#[test]
fn the_batch_verdict_holds_each_export_row_s1c() {
    let session = k6_project::generated_and_simulated();
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone());
    let exported = session
        .export_gcode_checked(trace.as_deref())
        .expect("no finding refuses the export (K6)");
    // Non-vacuity: the export names rows, and at least one row has an id
    // that only the export gives.
    assert!(!exported.warnings.is_empty(), "the export names no row");
    assert!(
        exported
            .warnings
            .iter()
            .any(|w| w.id.starts_with("export.")),
        "no `export.*` row: {:?}",
        exported.warnings.iter().map(|w| w.id).collect::<Vec<_>>()
    );

    let report = session.batch_verdict_report(Vec::new());
    for warning in &exported.warnings {
        let held = report
            .findings
            .to_act_on
            .iter()
            .find(|f| f.id.as_str() == warning.id && f.op == warning.toolpath_id);
        let held = held.unwrap_or_else(|| {
            panic!(
                "the verdict does not hold the export row {} on {:?} ('{}'): {}",
                warning.id,
                warning.toolpath_id,
                warning.toolpath,
                report.headline()
            )
        });
        assert_eq!(
            held.danger,
            Some(warning.danger),
            "{}: the danger of the row",
            warning.id
        );
    }
    // An export row is a finding to act on, so the project verdict is
    // `ActOn` and the count is not zero.
    assert_eq!(report.project, OpVerdict::ActOn, "{}", report.headline());
    assert!(report.counts.to_act_on > 0, "{:?}", report.counts);
    assert_eq!(
        report.counts.by_danger.iter().sum::<usize>(),
        report.counts.to_act_on,
        "each counted finding has one danger ({:?})",
        Danger::ALL
    );
}
