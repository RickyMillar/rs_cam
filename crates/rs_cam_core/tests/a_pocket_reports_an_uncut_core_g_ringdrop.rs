//! G-RINGDROP, the report: a contour Pocket that leaves a reachable part
//! uncut says so in its finding and in the diagnostics, and a ring cascade
//! (Pocket, Scallop) counts each offset that fails
//! (`planning/cut_safety_review_2026-12-23/fix_ringdrop_report.md`).
//!
//! The report warns. It refuses neither the generation nor the export.
//!
//! No known input loses an offset loop on each attempt of the offset door, so
//! the loss comes from the test door `polygon::offset_fault`.

#![cfg(feature = "test-support")]
#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::op_fixtures::tool_for;
use common::session::{
    generate, mesh_model, polygon_model, single_op_session, square_polygon, stock_under,
};
use common::tools::endmill_tool_config;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::operation_configs::{PocketConfig, PocketPattern};
use rs_cam_core::diagnostics::adapters::from_generation::diagnostics_from_generation;
use rs_cam_core::diagnostics::ids;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::interrupt::NeverCancel;
use rs_cam_core::mesh::make_test_flat;
use rs_cam_core::ops::pocket::{PocketCascadeReport, pocket_contours_reported_with_cancel};
use rs_cam_core::polygon::offset_fault::{self, Fault};
use rs_cam_core::polygon::offset_polygon_reported;
use rs_cam_core::session::ProjectSession;

const HALF: f64 = 20.0;
const TOOL_DIAMETER: f64 = 6.0;
const STEPOVER: f64 = 2.0;

fn cascade(stepover: f64) -> (usize, PocketCascadeReport) {
    let (rings, report) = pocket_contours_reported_with_cancel(
        &square_polygon(HALF),
        TOOL_DIAMETER / 2.0,
        stepover,
        &NeverCancel,
    )
    .expect("a never-cancel pocket cascade ends");
    (rings.len(), report)
}

fn generated(stepover: f64) -> ProjectSession {
    let op = OperationConfig::Pocket(PocketConfig {
        ramp_feed_rate: None,
        stepover: Some(stepover),
        floor: rs_cam_core::compute::floor::Floor::top(2.0),
        depth_per_pass: Some(2.0),
        feed_rate: Some(800.0),
        plunge_rate: Some(400.0),
        climb: true,
        pattern: PocketPattern::Contour,
        angle: 0.0,
        finishing_passes: 0,
        spindle_rpm: Some(18_000),
        region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
        selection: rs_cam_core::selection::Selection::drawing(),
        open_paths: rs_cam_core::compute::operation_configs::OpenPaths::Skip,
        cut_past_open_sides: false,
    });
    let mut session = single_op_session(
        stock_under(HALF, 10.0),
        endmill_tool_config(TOOL_DIAMETER),
        polygon_model(vec![square_polygon(HALF)], "square"),
        "Pocket",
        op,
    );
    generate(&mut session, 0);
    session
}

/// The message of the diagnostic `id` of the only toolpath, if there is one.
fn diagnostic(session: &ProjectSession, id: &str) -> Option<String> {
    let result = session.result_at(0).expect("the toolpath generates");
    diagnostics_from_generation(ToolpathId::from_raw(0), &result.stats)
        .into_iter()
        .find(|d| d.id.as_str() == id)
        .map(|d| d.message)
}

/// A scallop with a ring cascade on a flat board. The board holds no slope,
/// so each ring step is the flat stepover.
fn scallop() -> ProjectSession {
    let mut op = OperationConfig::new_default(OperationType::Scallop);
    if let OperationConfig::Scallop(config) = &mut op {
        config.iso_field = false;
        config.scallop_height = 0.1;
    }
    let mut session = single_op_session(
        stock_under(HALF, 10.0),
        tool_for(OperationType::Scallop),
        mesh_model(make_test_flat(2.0 * HALF), "flat"),
        "Scallop",
        op,
    );
    generate(&mut session, 0);
    session
}

/// The cascade loses ring 3 and each later one. The rings that it keeps are
/// squares of half side 17, 15 and 13. The last one clears down to 10, so a
/// square of 20 by 20 mm stays.
#[test]
fn a_lost_ring_gives_the_area_that_stays_uncut() {
    let (rings, report) = offset_fault::with(Fault::LoseEachAttempt, 3, || cascade(STEPOVER));
    assert_eq!(rings, 3, "non-vacuity: the cascade ended early");
    assert_eq!(report.offset_failures, 1);
    let area = report
        .truncated_core_mm2
        .expect("the pocket states the area");
    assert!((area - 400.0).abs() < 10.0, "{area}");
}

/// The control: the same pocket with no fault.
#[test]
fn a_complete_pocket_reports_nothing() {
    let (rings, report) = cascade(STEPOVER);
    assert!(rings > 3);
    assert_eq!(report.offset_failures, 0);
    assert_eq!(report.truncated_core_mm2, None);
    let session = generated(STEPOVER);
    assert_eq!(diagnostic(&session, ids::GEOM_STANDING_MATERIAL), None);
    assert_eq!(diagnostic(&session, ids::GEOM_OFFSET_LIBRARY_FAILURE), None);
}

/// Through the session: the finding and its diagnostic hold the area.
#[test]
fn the_diagnostics_name_an_uncut_core_with_its_area() {
    let session = offset_fault::with(Fault::LoseEachAttempt, 3, || generated(STEPOVER));
    let area = session
        .result_at(0)
        .expect("the pocket generates")
        .stats
        .truncated_core_mm2
        .expect("the finding holds the area");
    assert!((area - 400.0).abs() < 10.0, "{area}");
    let message = diagnostic(&session, ids::GEOM_STANDING_MATERIAL).expect("the area is named");
    assert!(message.contains(&format!("{area:.0}")), "{area}: {message}");
    assert!(diagnostic(&session, ids::GEOM_OFFSET_LIBRARY_FAILURE).is_some());
}

/// Rule 5: a Scallop cascade counts its failed offsets too. A clean one
/// states a measured zero.
#[test]
fn a_scallop_cascade_reports_a_lost_ring() {
    let failures = |s: &ProjectSession| {
        s.result_at(0)
            .expect("the scallop generates")
            .stats
            .offset_library_failures
    };
    let clean = scallop();
    assert_eq!(failures(&clean), Some(0));
    assert_eq!(diagnostic(&clean, ids::GEOM_OFFSET_LIBRARY_FAILURE), None);

    let lost = offset_fault::with(Fault::LoseEachAttempt, 6, scallop);
    assert_eq!(failures(&lost), Some(1));
    assert!(diagnostic(&lost, ids::GEOM_OFFSET_LIBRARY_FAILURE).is_some());
    let moves = |s: &ProjectSession| s.result_at(0).map(|r| r.toolpath().moves.len());
    assert!(
        moves(&lost) < moves(&clean),
        "non-vacuity: rings are missing"
    );
}

/// No fault: a stepover over the tool radius leaves a core by geometry. The
/// first ring is a square of half side 17. The third is at 17 - 2 * 5.9 =
/// 5.2, and the next offset is empty. The tool clears 3 mm inside the third
/// ring, so a square of half side 2.2 stays.
#[test]
fn a_stepover_over_the_tool_radius_reports_its_core() {
    let (_, report) = cascade(5.9);
    assert_eq!(report.offset_failures, 0);
    let area = report
        .truncated_core_mm2
        .expect("the pocket states the area");
    // The strips and the corners between the rings add to the core.
    assert!(area >= (2.0 * 2.2_f64).powi(2) - 2.0, "{area}");
}

/// A retry that gives a loop too near to the wall does not come back. The
/// loop has the correct orientation and more area than the offset, so only
/// the distance check of the offset door finds it.
#[test]
fn a_retry_at_a_wrong_distance_is_not_used() {
    let square = square_polygon(HALF);
    let (loops, failure) = offset_fault::with(Fault::RetryTooNear, 0, || {
        offset_polygon_reported(&square, 3.0)
    });
    assert!(loops.is_empty(), "{} loops came back", loops.len());
    assert!(failure.is_some(), "the loss is reported");
    let (rings, report) = offset_fault::with(Fault::RetryTooNear, 3, || cascade(STEPOVER));
    assert_eq!((rings, report.offset_failures), (3, 1));
}
