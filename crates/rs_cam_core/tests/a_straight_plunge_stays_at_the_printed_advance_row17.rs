//! Row 17 (operator decision, 2026-12-26) — a straight plunge and a drill
//! feed of a flat end mill stay at or below the printed straight plunge.
//!
//! The Sienci LongMill chart, setting "Regular Speed", prints a plunge
//! beside the spindle speed of three flat bits
//! (`planning/extrapolation_2026-09-24/fetch/G10/sources/
//! sienci_feeds_speeds_metric.txt`). The advance per turn is linear in the
//! diameter between two cells. The Amana "Ramp Down" is the vertical rate of
//! a ramp: a ramp does not read the straight limit.
//!
//! Red on: no straight limit in `step9c_drill`; the lowered plunge given to
//! `resolve_ramp_feed`; an RPM that follows the straight limit down; the
//! straight limit after the RPM follow-down only; the "Ramp Down" chip as the
//! reference of a drill.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::feeds_cells::{add_time_op, stock_ctx, suggest, tool_of, wood_materials};
use common::k5_cases::{FLAT_6_STICKOUT_MM, flat_6, op3_pin_drill, wanaka_stock};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::tool_config::ToolType;
use rs_cam_core::feeds::extrapolation::{StraightPlungeRefusal, straight_plunge_rule};
use rs_cam_core::feeds::plunge::resolve_plunge_at;
use rs_cam_core::feeds::ramp::RampFeed;
use rs_cam_core::feeds::suggest::{SuggestWarning, SuggestedParams};
use rs_cam_core::feeds::vendor_lut::{MaterialFamily, ToolFamily};
use rs_cam_core::feeds::{FeedsWarning, PlungeBasis, PlungeBinding, StraightPlungeLimit};
use rs_cam_core::limits::{CheckRow, CheckState, LimitId, Tone};
use rs_cam_core::machine::kinematics::MachineKinematics;
use rs_cam_core::machine::{MachineProfile, SpindleConfig};
use rs_cam_core::material::{Material, SheetGoodKind, WoodSpecies};
use rs_cam_core::session::{ProjectSession, ProjectSessionBuilder};

/// The three printed cells: diameter (mm), plunge (mm/min), rpm.
const CELLS: [(f64, f64, f64); 3] = [
    (25.4 / 16.0, 540.0, 17_000.0),
    (25.4 / 8.0, 1080.0, 17_000.0),
    (25.4 / 4.0, 1100.0, 12_000.0),
];

const SIZES_MM: [f64; 4] = [3.0, 3.175, 6.0, 6.35];

const MILLING: [OperationType; 5] = [
    OperationType::Pocket,
    OperationType::Profile,
    OperationType::Adaptive,
    OperationType::Adaptive3d,
    OperationType::Trace,
];

/// The advance per turn at `diameter`, computed from [`CELLS`].
fn advance_mm(diameter: f64) -> f64 {
    let [a, b, c] = CELLS;
    let (lo, hi) = if diameter <= b.0 { (a, b) } else { (b, c) };
    let (at_lo, at_hi) = (lo.1 / lo.2, hi.1 / hi.2);
    at_lo + (diameter - lo.0) / (hi.0 - lo.0) * (at_hi - at_lo)
}

fn cell(op: OperationType, kind: ToolType, d: f64, material: &Material) -> Option<SuggestedParams> {
    cell_on(op, kind, d, material, &MachineProfile::default())
}

fn cell_on(
    op: OperationType,
    kind: ToolType,
    d: f64,
    material: &Material,
    machine: &MachineProfile,
) -> Option<SuggestedParams> {
    let operation = add_time_op(op, &stock_ctx());
    suggest(&operation, op, &tool_of(kind, d, 2), machine, material)
}

/// `machine` with a stated Z axis rate. X and Y take the travel rate, so the
/// cutting ceiling does not move.
fn with_z(mut machine: MachineProfile, z_mm_min: f64) -> MachineProfile {
    let xy = machine.max_feed_mm_min;
    let mut k = MachineKinematics::generic_wood_router();
    k.max_rate_xyz_mm_min = Some([xy, xy, z_mm_min]);
    machine.kinematics = Some(k);
    machine
}

/// The `DrillFeedAtZAxisRate` record: requested, feed, RPM before, RPM after.
fn z_record(s: &SuggestedParams) -> Option<(f64, f64, f64, f64)> {
    s.feeds_result.warnings.iter().find_map(|w| {
        if let FeedsWarning::DrillFeedAtZAxisRate {
            requested,
            z_rate_mm_min,
            rpm_from,
            rpm_to,
        } = w
        {
            Some((*requested, *z_rate_mm_min, *rpm_from, *rpm_to))
        } else {
            None
        }
    })
}

/// The factors of the derates multiply to the feed that ships.
fn assert_the_chain_gives_the_feed(s: &SuggestedParams, label: &str) {
    let r = &s.feeds_result;
    let chain = r.derates.effective_chip_load_mm() * r.rpm * 2.0;
    assert!(
        (chain - r.feed_rate_mm_min).abs() < 1e-6,
        "{label}: the chain gives {chain}, the feed is {}",
        r.feed_rate_mm_min
    );
}

fn shipped_rpm(s: &SuggestedParams) -> f64 {
    s.operation
        .spindle_rpm()
        .map_or(s.feeds_result.rpm, f64::from)
}

fn ramp_record(s: &SuggestedParams) -> Option<&RampFeed> {
    s.warnings.iter().find_map(|w| {
        if let SuggestWarning::RampFeed { record, .. } = w {
            Some(record)
        } else {
            None
        }
    })
}

/// The same basis with no straight claim.
fn without_straight(basis: &PlungeBasis) -> PlungeBasis {
    let mut basis = basis.clone();
    match &mut basis {
        PlungeBasis::Claimed { straight, .. }
        | PlungeBasis::MaterialBase { straight, .. }
        | PlungeBasis::DrillCycle { straight, .. } => {
            *straight = StraightPlungeLimit::NoCell(StraightPlungeRefusal::Flutes(4));
        }
    }
    basis
}

#[test]
fn a_plunge_and_a_drill_feed_stay_at_the_printed_advance_row17() {
    let mut binds = 0;
    for (label, material) in wood_materials() {
        for d in SIZES_MM {
            for op in MILLING {
                let Some(s) = cell(op, ToolType::EndMill, d, &material) else {
                    continue;
                };
                let rpm = shipped_rpm(&s);
                let limit = advance_mm(d) * rpm;
                let plunge = s.operation.plunge_rate().expect("a plunge");
                assert!(
                    plunge <= limit + 1e-6,
                    "{d} mm {op:?} {label}: plunge {plunge} above {limit:.1} at {rpm:.0} rpm"
                );
                let resolved =
                    resolve_plunge_at(&s.feeds_result.plunge, s.feeds_result.unlifted_feed(), rpm)
                        .expect("a plunge");
                if resolved.binding == PlungeBinding::PrintedStraight {
                    binds += 1;
                    assert_eq!(resolved.mm_min, limit.floor(), "{d} mm {op:?} {label}");
                    assert!(resolved.before_straight_mm_min >= resolved.mm_min);
                }
            }
            for op in [OperationType::Drill, OperationType::AlignmentPinDrill] {
                let Some(s) = cell(op, ToolType::EndMill, d, &material) else {
                    continue;
                };
                let rpm = shipped_rpm(&s);
                let limit = advance_mm(d) * rpm;
                let feed = s.operation.feed_rate().expect("a drill feed");
                assert!(
                    feed <= limit + 1e-6,
                    "{d} mm {op:?} {label}: feed {feed} above {limit:.1} at {rpm:.0} rpm"
                );
                let headline = s.feeds_result.plunge.card_text().0;
                assert!(
                    headline.contains(&format!("at most {:.4} x rpm", advance_mm(d))),
                    "{headline}"
                );
            }
        }
    }
    assert!(binds > 0, "non-vacuity: the straight limit binds somewhere");
}

/// The straight limit is an advance per turn. An RPM that follows it lowers
/// it again, so the drill RPM stays as it was: 6 mm and 3 mm at 18 000 rpm.
#[test]
fn the_drill_rpm_does_not_follow_the_straight_limit_row17() {
    let softwood = Material::SolidWood {
        species: WoodSpecies::GenericSoftwood,
    };
    // 0.0885652 x 18 000 = 1594.17; 0.0600 x 18 000 = 1080.02.
    for (d, feed) in [(6.0, 1594.0), (3.0, 1080.0)] {
        let s = cell(OperationType::Drill, ToolType::EndMill, d, &softwood).expect("a drill");
        assert_eq!(shipped_rpm(&s), 18_000.0, "{d} mm");
        assert_eq!(
            (advance_mm(d) * 18_000.0).floor(),
            feed,
            "{d} mm: the hand value"
        );
        assert_eq!(s.operation.feed_rate(), Some(feed), "{d} mm");
    }
}

/// Lead ruling, 2026-12-26: the straight limit acts at the RPM that enters
/// Step 9c, before the Z axis rate. The RPM then follows the Z axis rate
/// alone and holds the printed advance.
#[test]
fn the_z_rate_acts_on_the_feed_that_the_straight_limit_gives_row17() {
    let mdf = Material::SheetGood {
        kind: SheetGoodKind::Mdf,
    };
    // The chart drill feed in MDF is 0.0762 x 18 000 x 2 = 2743 mm/min.
    // 0.0885652 x 18 000 = 1594.17. A Z rate of 2500 is above 1594. A Z rate
    // of 1000 gives 18 000 x 1000 / 1594 = 11 292.3 rpm, and
    // 0.0885652 x 11 292 = 1000.08.
    for (z, rpm, feed, z_binds) in [
        (Some(2500.0), 18_000.0, 1594.0, false),
        (Some(1000.0), 11_292.0, 1000.0, true),
        (None, 18_000.0, 1594.0, false),
    ] {
        let machine = MachineProfile::default();
        let machine = match z {
            Some(z) => with_z(machine, z),
            None => machine,
        };
        let label = format!("Z rate {z:?}");
        let s =
            cell_on(OperationType::Drill, ToolType::EndMill, 6.0, &mdf, &machine).expect("a drill");
        assert_eq!(
            (shipped_rpm(&s), s.operation.feed_rate()),
            (rpm, Some(feed)),
            "{label}"
        );
        let record = z_record(&s);
        assert_eq!(record.is_some(), z_binds, "{label}: {record:?}");
        if let Some(record) = record {
            assert_eq!(
                record,
                (1594.0, feed, 18_000.0, s.feeds_result.rpm),
                "{label}"
            );
        }
        assert_the_chain_gives_the_feed(&s, &label);
    }
}

/// A spindle with fixed speeds snaps the RPM of the Z axis rate, here down.
/// The feed comes down to the printed advance at the speed that ships.
#[test]
fn a_fixed_speed_spindle_holds_the_straight_limit_at_its_speed_row17() {
    let softwood = Material::SolidWood {
        species: WoodSpecies::GenericSoftwood,
    };
    let mut machine = with_z(MachineProfile::default(), 1000.0);
    machine.spindle = SpindleConfig::Discrete {
        speeds: vec![10_000.0, 18_000.0],
    };
    let s = cell_on(
        OperationType::Drill,
        ToolType::EndMill,
        6.0,
        &softwood,
        &machine,
    )
    .expect("a drill");
    // The nearest speed to 11 292 rpm is 10 000; 0.0885652 x 10 000 = 885.65.
    assert_eq!(shipped_rpm(&s), 10_000.0);
    assert_eq!(s.operation.feed_rate(), Some(885.0));
    assert_eq!(z_record(&s), Some((1594.0, 885.0, 18_000.0, 10_000.0)));
    assert_the_chain_gives_the_feed(&s, "fixed speeds");
}

/// The size tolerance is relative (`EXACT_DIAMETER_TOLERANCE`, 0.1 %):
/// 6.35 x 1.001 = 6.35635 mm and 1.5875 x 0.999 = 1.58591 mm.
#[test]
fn the_size_tolerance_of_the_printed_cells_is_relative_row17() {
    let rule = |d| straight_plunge_rule(ToolFamily::FlatEnd, d, 2, MaterialFamily::Softwood);
    for (d, cell) in [(6.355, CELLS[2]), (1.586, CELLS[0])] {
        let claim = rule(d).unwrap_or_else(|e| panic!("{d} mm: {}", e.text()));
        assert!(
            (claim.advance_mm_per_rev() - cell.1 / cell.2).abs() < 1e-12,
            "{d} mm"
        );
    }
    assert!(matches!(
        rule(6.357),
        Err(StraightPlungeRefusal::AboveRange { .. })
    ));
    assert!(matches!(
        rule(1.5855),
        Err(StraightPlungeRefusal::BelowRange { .. })
    ));
}

#[test]
fn a_ramp_does_not_read_the_straight_limit_row17() {
    let hardwood = Material::SolidWood {
        species: WoodSpecies::GenericHardwood,
    };
    let (mut slopes, mut lowered) = (0, 0);
    for d in SIZES_MM {
        for op in MILLING {
            let Some(s) = cell(op, ToolType::EndMill, d, &hardwood) else {
                continue;
            };
            let Some(RampFeed::PlungeSlope(ramp)) = ramp_record(&s) else {
                continue;
            };
            slopes += 1;
            let before = resolve_plunge_at(
                &without_straight(&s.feeds_result.plunge),
                s.feeds_result.unlifted_feed(),
                shipped_rpm(&s),
            )
            .expect("a plunge")
            .mm_min;
            let plunge = s.operation.plunge_rate().expect("a plunge");
            if plunge < before {
                lowered += 1;
            }
            assert_eq!(ramp.plunge_mm_min, before, "{d} mm {op:?}");
            assert_eq!(ramp.shipped_plunge_mm_min, plunge, "{d} mm {op:?}");
            let want = ramp.cut_feed_mm_min.min(before / ramp.tan_theta).floor();
            assert_eq!(
                s.operation.ramp_feed_rate(),
                Some(want),
                "{d} mm {op:?}: the ramp feed with no straight claim"
            );
        }
    }
    assert!(slopes > 0, "non-vacuity: a PlungeSlope cell");
    assert!(
        lowered > 0,
        "non-vacuity: the straight limit lowers a plunge"
    );
}

#[test]
fn a_tool_with_no_printed_cell_keeps_its_plunge_and_names_the_reason_row17() {
    let hardwood = Material::SolidWood {
        species: WoodSpecies::GenericHardwood,
    };
    for (op, kind, d, reason) in [
        (
            OperationType::Pocket,
            ToolType::EndMill,
            8.0,
            "above 6.35 mm",
        ),
        (
            OperationType::DropCutter,
            ToolType::BallNose,
            6.0,
            "keeps its own plunge rule",
        ),
        (
            OperationType::Adaptive,
            ToolType::BullNose,
            6.0,
            "no source prints a straight plunge of a",
        ),
    ] {
        let s = cell(op, kind, d, &hardwood).unwrap_or_else(|| panic!("{kind:?} {d}"));
        let basis = &s.feeds_result.plunge;
        assert!(basis.straight().claim().is_none(), "{kind:?} {d}");
        let same = resolve_plunge_at(
            &without_straight(basis),
            s.feeds_result.unlifted_feed(),
            shipped_rpm(&s),
        );
        assert_eq!(
            s.operation.plunge_rate(),
            same.map(|p| p.mm_min),
            "{kind:?} {d}"
        );
        let detail = basis.card_text().1;
        assert!(detail.contains(reason), "{kind:?} {d}: {detail}");
    }
}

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

fn chip_rows(session: &ProjectSession) -> Vec<CheckRow> {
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
fn a_suggested_drill_shows_no_plunge_chip_advisory_row17() {
    let oak = Material::SolidWood {
        species: WoodSpecies::WhiteOak,
    };
    let operation = op3_pin_drill().operation;
    let s = suggest(
        &operation,
        OperationType::AlignmentPinDrill,
        &flat_6(FLAT_6_STICKOUT_MM),
        &MachineProfile::default(),
        &oak,
    )
    .expect("Suggest serves the pin drill");
    let feed = s.operation.feed_rate().expect("a feed");
    let rpm = s.operation.spindle_rpm().expect("a speed");
    let rows = chip_rows(&pin_drill(feed, rpm));
    assert!(!rows.is_empty(), "a plunge-chip row with a number");
    for row in &rows {
        assert_eq!(
            row.check().state,
            CheckState::Within,
            "F{feed} at {rpm} rpm: {}",
            row.detail()
        );
    }

    // The burned recipe of 2026-11-23: 1000 / (18 000 x 2) = 0.0278 mm
    // against floor(0.0885652 x 18 000) / (18 000 x 2) = 0.0443 mm.
    let rows = chip_rows(&pin_drill(1000.0, 18_000));
    assert!(!rows.is_empty(), "a plunge-chip row with a number");
    for row in &rows {
        assert_eq!(row.check().state, CheckState::Exceeds, "{}", row.detail());
        assert_eq!(row.tone(), Tone::ExceedsAdvisory, "{}", row.detail());
    }
}
