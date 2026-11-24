//! Check 2b (2026-11-24, `planning/research_2026-11-24/DRILL_BURN.md`,
//! "Proposed metric" item 1): the axial chip of a drill feed, a peck and
//! a plunge, `h_a = v_z / (rpm x Z)`, against the vendor plunge chip.
//!
//! The vendor plunge chip is the G6 axial chip: the Amana Spektra plunge
//! chart prints "Ramp Down = Feed Rate IPM / # of flutes"
//! (`data/vendor_lut/sources/amana_spektra_spiral_plunge_v24.txt`), so the
//! plunge chip is the side chip over Z. For the 6 mm 2-flute bit the chart
//! prints 0.0050 in per tooth: 0.0050 x 25.4 / 2 = 0.0635 mm.
//!
//! The case is the pin drill of the operator's white-oak cut of
//! 2026-11-23: 6 mm 2-flute flat end mill, F1000 at 18 000 rpm. The axial
//! chip is 1000 / (18 000 x 2) = 0.0278 mm, 0.44 x the vendor chip. The row
//! is `Exceeds` with the advisory tone: no source prints a lower bound, so
//! the floor is a reference and never gates an export (K6). At the RPM of
//! the fix (7874, DRILL_BURN.md) the chip is the vendor chip.
//!
//! The limit sits beside exemption P28-20 (no radial chip on a drill
//! cycle): the drill group judges the axial chip, and the radial chip
//! limits stay not judged there.
//!
//! Red: make `PlungeChipPlanned::judge` give `NoClaim`. The drill row then
//! holds no number.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::k5_cases::{FLAT_6_STICKOUT_MM, flat_6, op3_pin_drill, v20, wanaka_stock};
use common::op_fixtures::{CaseSpec, Fixture, Frame, Prior, case_session};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::StockSource;
use rs_cam_core::limits::{BoundSide, CheckRow, CheckState, LimitId, Tone};
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{ProjectSession, ProjectSessionBuilder};

/// The Amana 6 mm 2-flute Wood/Plywood chip, 0.0050 in, over Z = 2.
const VENDOR_PLUNGE_CHIP_MM: f64 = 0.0050 * 25.4 / 2.0;

fn pin_drill(feed: f64, rpm: u32) -> ProjectSession {
    let mut stock = wanaka_stock();
    stock.material = Material::SolidWood {
        species: WoodSpecies::WhiteOak,
    };
    let mut builder = ProjectSessionBuilder::new()
        .stock(stock)
        .tool(flat_6(FLAT_6_STICKOUT_MM));
    let mut tp = op3_pin_drill();
    if let OperationConfig::AlignmentPinDrill(cfg) = &mut tp.operation {
        cfg.feed_rate = Some(feed);
        cfg.spindle_rpm = Some(rpm);
    }
    let _ = builder.add_toolpath(0, tp).expect("add the pin drill");
    let mut session = builder.build();
    let _ = session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the pin drill generates");
    session
}

fn plunge_chip_rows(session: &ProjectSession) -> Vec<CheckRow> {
    session
        .limit_rows(0, None)
        .expect("the rows door")
        .envelope()
        .expect("an envelope for the drill")
        .expect("the envelope builds")
        .into_iter()
        .filter(|r| r.check().limit == LimitId::PlungeChip && r.holds_a_number())
        .collect()
}

#[test]
fn the_wanaka_pin_drill_reads_044_of_the_vendor_chip_advisory() {
    let session = pin_drill(1000.0, 18_000);
    let rows = plunge_chip_rows(&session);
    assert!(!rows.is_empty(), "a plunge-chip row with a number");
    for row in &rows {
        let check = row.check();
        let value = check.value.expect("a value");
        let bound = check.bound.expect("a bound");
        assert!(
            (value - 1000.0 / (18_000.0 * 2.0)).abs() < 1e-9,
            "the axial chip: {value}"
        );
        assert!(
            (bound - VENDOR_PLUNGE_CHIP_MM).abs() < 1e-9,
            "the vendor plunge chip: {bound}"
        );
        assert!(((value / bound) - 0.4374).abs() < 1e-3, "0.44 x");
        assert_eq!(check.side, BoundSide::Floor);
        assert_eq!(check.state, CheckState::Exceeds);
        assert_eq!(
            row.tone(),
            Tone::ExceedsAdvisory,
            "no source gives a lower bound: {}",
            row.detail()
        );
    }
    // K6: an advisory row writes no export warning of a stated cut.
    let exported = session
        .export_gcode_checked(None)
        .expect("the export writes the program");
    assert!(
        !exported
            .warnings
            .iter()
            .any(|w| w.detail.contains("plunge chip")),
        "{:?}",
        exported.warnings
    );
}

#[test]
fn at_the_fix_rpm_the_chip_is_the_vendor_chip() {
    // DRILL_BURN.md: 1000 / (2 x 0.0635) = 7874 rpm.
    let session = pin_drill(1000.0, 7874);
    let rows = plunge_chip_rows(&session);
    assert!(!rows.is_empty());
    for row in &rows {
        let ratio = row.check().value.expect("a value") / row.check().bound.expect("a bound");
        assert!((ratio - 1.0).abs() < 1e-3, "about 1.0 x: {ratio}");
    }
}

/// The V-bit of the 2026-11-23 cut (V20, one flute) in a Project Curve:
/// its plunges feed at 381 mm/min at 24 000 rpm, an axial chip of
/// 381 / (24 000 x 1) = 0.0159 mm (the "0.0159" of CHIP_EVACUATION.md is
/// this plunge advance, not a thinned side chip). No G6 claim covers a
/// V-bit, so the plunge-chip row has no number: it is never `Within` by
/// default.
#[test]
fn a_tool_with_no_g6_claim_has_no_number() {
    let mut op = OperationConfig::new_default(OperationType::ProjectCurve);
    if let OperationConfig::ProjectCurve(cfg) = &mut op {
        cfg.depth = Some(2.24);
        cfg.feed_rate = Some(3048.0);
        cfg.plunge_rate = Some(381.0);
        cfg.spindle_rpm = Some(24_000);
    }
    let (mut session, index) = case_session(CaseSpec {
        name: "v rivers",
        op,
        prior: Prior::None,
        stock_source: StockSource::Fresh,
        frame: Frame::TopUp,
        fixture: Fixture::Standard,
        tool: Some(v20()),
    });
    let _ = session
        .generate_toolpath(index, &AtomicBool::new(false))
        .expect("the curve generates");
    let rows: Vec<CheckRow> = session
        .limit_rows(index, None)
        .expect("the rows door")
        .envelope()
        .expect("an envelope")
        .expect("the envelope builds")
        .into_iter()
        .filter(|r| r.check().limit == LimitId::PlungeChip)
        .collect();
    assert!(!rows.is_empty(), "plunge-chip rows exist");
    assert!(
        rows.iter()
            .all(|r| !matches!(r.check().state, CheckState::Within | CheckState::Exceeds)),
        "no G6 claim: no number on any row: {:?}",
        rows.iter().map(|r| r.detail()).collect::<Vec<_>>()
    );
}
