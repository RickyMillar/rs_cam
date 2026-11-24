//! Check 1 (2026-11-24, `planning/research_2026-11-24/DRILL_BURN.md`,
//! "Proposed metric" items 2 and 3): a drill op measures the reach rules on
//! each hole.
//!
//! The operator's white-oak cut of 2026-11-23 burned the pin holes. The
//! case is op 3 of nz-wanaka-21 (`common::k5_cases`): the 6 mm flat end
//! mill, flute 25 mm, stick-out 30 mm, drills the flip pins 30 mm deep
//! (stock 25.5 + spoilboard 4.5).
//!
//! - Depth past the flute = hole depth - flute = 30 - 25 = 5 mm: the
//!   `tool.reach_past_flute` row states it.
//! - Holder clearance = stick-out - hole depth = 30 - 30 = 0 mm: the
//!   `tool.reach_to_holder` row states it.
//!
//! Both rows read the holes of the drill-op view (`DrillHole::top_z -
//! DrillHole::bottom_z`), not the stock box, so they are `Severe`, and each
//! text names the hole depth, the flute, the stick-out and the fix. The
//! light holes of the job (about 11 mm deep, same tool) give neither row.
//!
//! Red: make `FeasibilityInputs::reach_per_hole` return `None`. The pin
//! rows fall back to the stock box ("by the stock box", `Caution`).

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::Arc;

use common::k5_cases::{FLAT_6_STICKOUT_MM, export, export_names, flat_6, op3_generated};
use common::session::{
    TestHole, drawing_items, generate, polygon_model, single_op_session, single_op_session_with,
};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::HeightMode;
use rs_cam_core::compute::feasibility::{DrillHoleReach, RuleMeasure, RuleResult};
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::{DrillConfig, DrillCycleType};
use rs_cam_core::diagnostics::{Severity, ids};
use rs_cam_core::session::ProjectSession;

/// The pin hole depth: stock 25.5 + spoilboard 4.5 (DRILL_BURN.md).
const PIN_HOLE_MM: f64 = 25.5 + 4.5;
/// The flute of tool 0 (`k5_cases::flat_6`).
const FLUTE_MM: f64 = 25.0;
/// The light holes of the job: about 11 mm deep (DRILL_BURN.md, trigger).
const LIGHT_HOLE_MM: f64 = 11.0;

fn rows(session: &ProjectSession, index: usize, id: &str) -> Vec<RuleResult> {
    session
        .result_at(index)
        .expect("a result")
        .stats
        .feasibility
        .as_ref()
        .expect("the feasibility stage ran")
        .rows()
        .iter()
        .filter(|row| row.id() == id)
        .cloned()
        .collect()
}

#[test]
fn the_pin_hole_states_five_mm_past_the_flute_and_zero_holder_clearance() {
    let session = op3_generated(FLAT_6_STICKOUT_MM);

    let flute = rows(&session, 0, ids::TOOL_REACH_PAST_FLUTE);
    assert_eq!(flute.len(), 1, "one flute row: {flute:?}");
    let flute = &flute[0];
    assert_eq!(flute.measure(), RuleMeasure::PerHole);
    assert_eq!(flute.measured(), PIN_HOLE_MM, "the hole depth");
    assert_eq!(flute.limit(), Some(FLUTE_MM));
    let reach = DrillHoleReach {
        depth_mm: flute.measured(),
        flute_mm: FLUTE_MM,
        stickout_mm: FLAT_6_STICKOUT_MM,
    };
    assert_eq!(reach.past_flute_mm(), 5.0, "depth past the flute");
    assert_eq!(reach.holder_clearance_mm(), 0.0, "holder clearance");
    for needle in [
        "measured per hole",
        "hole 30 mm deep",
        "flute 25 mm, estimated",
        "stickout 30 mm, estimated",
        "5 mm past the flute",
        "Fix: use a tool with a flute longer than 30 mm",
    ] {
        assert!(
            flute.text().contains(needle),
            "{needle:?} in {}",
            flute.text()
        );
    }

    let holder = rows(&session, 0, ids::TOOL_REACH_TO_HOLDER);
    assert_eq!(holder.len(), 1, "one holder row at equality: {holder:?}");
    let holder = &holder[0];
    assert_eq!(holder.measure(), RuleMeasure::PerHole);
    for needle in [
        "hole 30 mm deep",
        "flute 25 mm, estimated",
        "stickout 30 mm, estimated",
        "holder clearance 0 mm",
        "Fix: set a stick-out longer than 30 mm",
    ] {
        assert!(
            holder.text().contains(needle),
            "{needle:?} in {}",
            holder.text()
        );
    }

    // The diagnostics: a row per hole cannot over-read, so it is Severe.
    let diagnostics = session.diagnose_toolpath(0).expect("the diagnostics");
    for id in [ids::TOOL_REACH_PAST_FLUTE, ids::TOOL_REACH_TO_HOLDER] {
        let d = diagnostics
            .iter()
            .find(|d| d.id.0 == id)
            .expect("the diagnostic");
        assert_eq!(d.severity, Severity::Severe, "{id}");
    }

    // K6: the export warns (no refusal) and names both rows.
    let exported = export(&session);
    assert!(!exported.gcode.is_empty(), "the export writes a program");
    assert!(export_names(&exported, ids::TOOL_REACH_PAST_FLUTE));
    assert!(export_names(&exported, ids::TOOL_REACH_TO_HOLDER));
}

#[test]
fn one_more_mm_of_stickout_clears_the_holder_only() {
    let session = op3_generated(FLAT_6_STICKOUT_MM + 1.0);
    assert!(rows(&session, 0, ids::TOOL_REACH_TO_HOLDER).is_empty());
    assert_eq!(rows(&session, 0, ids::TOOL_REACH_PAST_FLUTE).len(), 1);
}

/// A peck Drill to `depth` below its Top Z, peck 6 mm, at one hole.
fn one_hole_drill(depth: f64) -> (OperationConfig, rs_cam_core::session::LoadedModel) {
    let mut op = OperationConfig::Drill(DrillConfig {
        floor: Floor::Top { depth },
        cycle: DrillCycleType::Peck,
        peck_depth: Some(6.0),
        ..DrillConfig::default()
    });
    rs_cam_core::compute::fixture_values::fill_unset_geometry(&mut op);
    let mut model = polygon_model(Vec::new(), "holes");
    model.items = Arc::new(drawing_items(
        Vec::new(),
        &[TestHole {
            x: 5.0,
            y: 5.0,
            layer: "holes".to_owned(),
            diameter: None,
        }],
    ));
    (op, model)
}

#[test]
fn a_light_hole_gives_neither_row() {
    let (op, model) = one_hole_drill(LIGHT_HOLE_MM);
    let mut session = single_op_session(
        common::session::stock_over(40.0, 25.5),
        flat_6(FLAT_6_STICKOUT_MM),
        model,
        "light holes",
        op,
    );
    generate(&mut session, 0);
    let view = session
        .result_at(0)
        .and_then(|r| r.drill_op())
        .expect("a drill-op view");
    assert_eq!(view.holes.len(), 1, "the light hole is drilled");
    let depth = view.holes[0].top_z - view.holes[0].bottom_z;
    assert!(
        (depth - LIGHT_HOLE_MM).abs() < 1e-9,
        "the hole is {LIGHT_HOLE_MM} mm deep: {depth}"
    );
    assert!(rows(&session, 0, ids::TOOL_REACH_PAST_FLUTE).is_empty());
    assert!(rows(&session, 0, ids::TOOL_REACH_TO_HOLDER).is_empty());
}

/// P36 A1: a Top Z pinned below the wood. The cut starts 20 mm above the
/// floor, but the tool goes down through the 15 mm of wood above the
/// pinned top too: the wood depth is 35 mm, past the 25 mm flute and the
/// 30 mm stick-out. The row reads the standing top, not the cut start.
#[test]
fn a_top_pinned_under_the_wood_reads_the_standing_top() {
    const STOCK_TOP: f64 = 40.0;
    const PINNED_TOP: f64 = 25.0;
    const DEPTH: f64 = 20.0;
    let (op, model) = one_hole_drill(DEPTH);
    let mut session = single_op_session_with(
        common::session::stock_over(40.0, STOCK_TOP),
        flat_6(FLAT_6_STICKOUT_MM),
        model,
        "pinned top",
        op,
        |tc| tc.heights.top_z = HeightMode::Manual(PINNED_TOP),
    );
    generate(&mut session, 0);
    let view = session
        .result_at(0)
        .and_then(|r| r.drill_op())
        .expect("a drill-op view");
    assert_eq!(view.holes[0].top_z, PINNED_TOP, "the cut start");
    let wood = STOCK_TOP - (PINNED_TOP - DEPTH);
    for id in [ids::TOOL_REACH_PAST_FLUTE, ids::TOOL_REACH_TO_HOLDER] {
        let found = rows(&session, 0, id);
        assert_eq!(found.len(), 1, "{id}: {found:?}");
        assert_eq!(found[0].measure(), RuleMeasure::PerHole);
        assert_eq!(found[0].measured(), wood, "{id}: the wood depth");
    }
}
