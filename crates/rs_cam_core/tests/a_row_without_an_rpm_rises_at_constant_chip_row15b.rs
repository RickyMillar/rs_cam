//! Row 15b (2026-12-24) — the RPM of a vendor row that prints no RPM.
//!
//! The Onsrud sheets print a chip and no RPM. Before row 15b such a cell ran
//! at the surface-speed RPM of the calculator, so a row with a larger chip
//! than its neighbour could still give a slow cut. The lead rule: the chip
//! holds, and the RPM rises to the first limit. The highest RPM that a
//! stored row prints for the same material and tool shape, at the size of
//! the tool or a larger one, is one of the limits
//! (`vendor_lookup::highest_printed_rpm`). The rule holds for a flat end mill
//! in a wood material.
//!
//! The arms:
//!
//! - in every cell of the table the advance per tooth is the one of the
//!   start RPM, and the RPM is not above the printed RPM (unless the start
//!   value is) nor above the operator's ceiling;
//! - a row that prints an RPM keeps it;
//! - when no stored row prints an RPM, the RPM does not rise and the basis
//!   says why;
//! - the basis names the row of the printed RPM;
//! - the row of the printed RPM is not smaller than the tool and does not
//!   belong to another bit type;
//! - a cut whose power has no figure rises on a constant-torque spindle to
//!   its rated RPM at most, and does not rise on a constant-power spindle;
//!   the basis says that the power is not measured;
//! - outside the scope (a plastic, another tool shape) the RPM is the one of
//!   the surface speed. A stated ceiling lowers it when it is above the
//!   ceiling (row 15c).

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::feeds_cells::{add_time_op, stock_ctx, tool_of};
use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::tool_config::{BitCutDirection, ToolConfig, ToolType};
use rs_cam_core::feeds::series::{OTHER_SPECIALTY_RANK, series_rank};
use rs_cam_core::feeds::vendor_lookup::{LookupQuery, highest_printed_rpm};
use rs_cam_core::feeds::vendor_lut::VendorLut;
use rs_cam_core::feeds::vendor_normalize::to_lookup_query;
use rs_cam_core::feeds::{
    EMBEDDED_LUT, FeedsInput, FeedsResult, SpindleScaleReason, SpindleStrategy, calculate,
};
use rs_cam_core::machine::{MachineProfile, PowerModel};
use rs_cam_core::material::{Material, PlasticFamily, PlywoodGrade, SheetGoodKind, WoodSpecies};

const FLUTES: u32 = 2;
/// An operator ceiling below the RPM that most cells rise to.
const CEILING: u32 = 9000;

fn materials() -> [(&'static str, Material); 4] {
    [
        (
            "white oak",
            Material::SolidWood {
                species: WoodSpecies::WhiteOak,
            },
        ),
        (
            "birch plywood",
            Material::Plywood {
                grade: PlywoodGrade::BalticBirch,
            },
        ),
        (
            "MDF",
            Material::SheetGood {
                kind: SheetGoodKind::Mdf,
            },
        ),
        (
            "ipe",
            Material::SolidWood {
                species: WoodSpecies::Ipe,
            },
        ),
    ]
}

/// One cell on the default machine: the result and the query of the tool.
fn cell(
    op: OperationType,
    diameter: f64,
    direction: BitCutDirection,
    material: &Material,
    lut: &VendorLut,
    strategy: SpindleStrategy,
) -> (FeedsResult, LookupQuery) {
    let mut tool = tool_of(ToolType::EndMill, diameter, FLUTES);
    tool.cut_direction = direction;
    cell_of(
        op,
        &tool,
        material,
        &MachineProfile::default(),
        lut,
        strategy,
    )
}

fn cell_of(
    op: OperationType,
    tool: &ToolConfig,
    material: &Material,
    machine: &MachineProfile,
    lut: &VendorLut,
    strategy: SpindleStrategy,
) -> (FeedsResult, LookupQuery) {
    let operation = add_time_op(op, &stock_ctx());
    let input = FeedsInput::of_operation(&operation, tool, material, machine, lut, strategy);
    let query = to_lookup_query(&input).expect("the routing answers");
    (calculate(&input), query)
}

/// The embedded store with no RPM on any row.
fn lut_without_rpm() -> VendorLut {
    VendorLut {
        observations: EMBEDDED_LUT
            .observations
            .iter()
            .cloned()
            .map(|mut o| {
                o.rpm_nominal = None;
                o.rpm_min = None;
                o.rpm_max = None;
                o
            })
            .collect(),
    }
}

fn advance(r: &FeedsResult) -> f64 {
    r.feed_rate_mm_min / (r.rpm * f64::from(FLUTES))
}

#[test]
fn the_rpm_rises_at_the_held_chip_to_the_first_limit_row15b() {
    let bare = lut_without_rpm();
    let (mut raised, mut at_printed, mut held) = (0_usize, 0_usize, 0_usize);
    let mut failures = Vec::new();
    for (label, material) in materials() {
        for diameter in [2.0, 3.175, 4.0, 6.0, 8.0, 12.7, 18.0] {
            for op in [
                OperationType::Profile,
                OperationType::Pocket,
                OperationType::Adaptive,
                OperationType::Trace,
            ] {
                for direction in [BitCutDirection::UpCut, BitCutDirection::Compression] {
                    let run =
                        |lut, strategy| cell(op, diameter, direction, &material, lut, strategy);
                    let (now, query) = run(&EMBEDDED_LUT, SpindleStrategy::MatchChart);
                    let Some(row) = now.matched_lut_row.clone() else {
                        continue;
                    };
                    if row.rpm_nominal.is_some() || row.rpm_max.is_some() || row.rpm_min.is_some() {
                        assert_ne!(
                            now.derates.spindle_scale_reason,
                            SpindleScaleReason::RowPrintsNoRpm,
                            "{label} {op:?} {diameter} mm: {} prints an RPM",
                            row.observation_id
                        );
                        continue;
                    }
                    // The start: the same row, and no printed RPM to rise to.
                    let (start, _) = run(&bare, SpindleStrategy::MatchChart);
                    if start.vendor_source != now.vendor_source {
                        continue;
                    }
                    let name = format!(
                        "{label} {op:?} {diameter} mm {direction:?}, {}",
                        row.observation_id
                    );
                    if (advance(&now) / advance(&start) - 1.0).abs() > 1e-9 {
                        failures.push(format!(
                            "{name}: the advance moves {} -> {}",
                            advance(&start),
                            advance(&now)
                        ));
                    }
                    let printed = highest_printed_rpm(&EMBEDDED_LUT, &row.observation_id, &query);
                    if let Some(printed) = &printed {
                        let source = EMBEDDED_LUT
                            .observations
                            .iter()
                            .find(|o| o.observation_id == printed.observation_id)
                            .expect("the printed RPM names a stored row");
                        // 1e-3 is the size tolerance of the lookup.
                        if source
                            .diameter_mm
                            .is_none_or(|d| d < diameter * (1.0 - 1e-3))
                            || series_rank(query.tool_subfamily.as_deref(), source)
                                == OTHER_SPECIALTY_RANK
                        {
                            failures.push(format!(
                                "{name}: the RPM of {} is not one for this tool",
                                source.observation_id
                            ));
                        }
                    }
                    let limit = printed.as_ref().map_or(start.rpm, |p| p.rpm.max(start.rpm));
                    if now.rpm > limit + 1e-9 {
                        failures.push(format!("{name}: {} rpm above {limit}", now.rpm));
                    }
                    if now.rpm > start.rpm + 1.0 {
                        raised += 1;
                        let printed = printed.expect("only a printed RPM lets the RPM rise");
                        at_printed += usize::from((now.rpm - printed.rpm).abs() < 1.0);
                        let text = now.bases.rpm.text_with_inputs();
                        if !text.contains(&printed.observation_id) {
                            failures.push(format!("{name}: the basis names no row: {text}"));
                        }
                    }
                    let (under, _) = run(
                        &EMBEDDED_LUT,
                        SpindleStrategy::MatchChartUnder {
                            rpm_ceiling: CEILING,
                        },
                    );
                    if under.rpm > f64::from(CEILING)
                        || (advance(&under) / advance(&now) - 1.0).abs() > 1e-9
                    {
                        failures.push(format!(
                            "{name}: {} rpm and advance {} under the ceiling",
                            under.rpm,
                            advance(&under)
                        ));
                    }
                    held += usize::from(now.rpm > f64::from(CEILING));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(raised > 0, "no cell rises");
    assert!(at_printed > 0, "no cell stops at a printed RPM");
    assert!(held > 0, "the ceiling holds no cell");
}

#[test]
fn a_row_that_prints_an_rpm_keeps_it_row15b() {
    let (label, oak) = &materials()[0];
    let (r, _) = cell(
        OperationType::Pocket,
        6.0,
        BitCutDirection::UpCut,
        oak,
        &EMBEDDED_LUT,
        SpindleStrategy::MatchChart,
    );
    let row = r.matched_lut_row.expect("a vendor row serves");
    let printed = row.rpm_nominal.expect("the row prints an RPM");
    assert!(
        r.rpm <= printed + 1e-9,
        "{label}: {} rpm above the {printed} of {}",
        r.rpm,
        row.observation_id
    );
}

#[test]
fn no_printed_rpm_means_no_rise_and_a_reason_row15b() {
    let (_, birch) = &materials()[1];
    let (r, _) = cell(
        OperationType::Profile,
        6.0,
        BitCutDirection::UpCut,
        birch,
        &lut_without_rpm(),
        SpindleStrategy::MatchChart,
    );
    assert_eq!(
        r.derates.spindle_scale_reason,
        SpindleScaleReason::Unchanged
    );
    let text = r.bases.rpm.text_with_inputs();
    assert!(text.contains("no stored row prints one"), "{text}");
}

const NOT_MEASURED: &str = "the power of this cut is not measured";

/// The default machine with another spindle.
fn machine_with(power: PowerModel) -> MachineProfile {
    MachineProfile {
        power,
        ..MachineProfile::default()
    }
}

#[test]
fn a_cut_with_no_power_figure_rises_only_on_a_constant_torque_spindle_row15b() {
    // A rated RPM below the printed RPM of most cells, so that it binds.
    const RATED_RPM: f64 = 12_000.0;
    let torque = machine_with(PowerModel::VfdConstantTorque {
        rated_power_kw: 1.5,
        rated_rpm: RATED_RPM,
    });
    let power = machine_with(PowerModel::ConstantPower { power_kw: 0.8 });
    let bare = lut_without_rpm();
    let (mut raised, mut at_rated) = (0_usize, 0_usize);
    let mut failures = Vec::new();
    for (label, material) in materials() {
        for diameter in [3.175, 6.0, 6.35, 12.7] {
            for op in [
                OperationType::Profile,
                OperationType::Pocket,
                OperationType::Adaptive,
                OperationType::Waterline,
                OperationType::ProjectCurve,
            ] {
                let tool = tool_of(ToolType::EndMill, diameter, FLUTES);
                let run = |machine, lut| {
                    cell_of(
                        op,
                        &tool,
                        &material,
                        machine,
                        lut,
                        SpindleStrategy::MatchChart,
                    )
                    .0
                };
                let on_power = run(&power, &EMBEDDED_LUT);
                if !on_power.bases.rpm.text_with_inputs().contains(NOT_MEASURED) {
                    continue;
                }
                let name = format!("{label} {op:?} {diameter} mm");
                let start = run(&power, &bare);
                if on_power.rpm > start.rpm {
                    failures.push(format!(
                        "{name}: {} > {} rpm on a constant-power spindle",
                        on_power.rpm, start.rpm
                    ));
                }
                let on_torque = run(&torque, &EMBEDDED_LUT);
                let start = run(&torque, &bare);
                if on_torque.rpm > start.rpm.max(RATED_RPM) {
                    failures.push(format!(
                        "{name}: {} rpm above the rated {RATED_RPM}",
                        on_torque.rpm
                    ));
                }
                if !on_torque
                    .bases
                    .rpm
                    .text_with_inputs()
                    .contains(NOT_MEASURED)
                {
                    failures.push(format!("{name}: the basis does not name the power"));
                }
                raised += usize::from(on_torque.rpm > start.rpm + 1.0);
                at_rated += usize::from((on_torque.rpm - RATED_RPM).abs() < 1.0);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(raised > 0, "no cell rises on the constant-torque spindle");
    assert!(at_rated > 0, "no cell stops at the rated RPM");
}

#[test]
fn outside_the_scope_the_surface_speed_rpm_stays_row15b() {
    let bare = lut_without_rpm();
    let machine = MachineProfile::default();
    let plastic = |family| Material::Plastic { family };
    let mut checked = 0_usize;
    for (kind, material) in [
        (ToolType::EndMill, plastic(PlasticFamily::Acrylic)),
        (ToolType::EndMill, plastic(PlasticFamily::Hdpe)),
        (ToolType::BullNose, plastic(PlasticFamily::Acrylic)),
    ]
    .into_iter()
    .chain(
        [ToolType::BullNose, ToolType::BallNose, ToolType::VBit]
            .into_iter()
            .flat_map(|kind| materials().map(|(_, material)| (kind, material))),
    ) {
        for diameter in [3.175, 6.0, 6.35, 12.7] {
            for op in [
                OperationType::Profile,
                OperationType::Pocket,
                OperationType::Adaptive,
            ] {
                let tool = tool_of(kind, diameter, FLUTES);
                let run = |lut, strategy| cell_of(op, &tool, &material, &machine, lut, strategy).0;
                let now = run(&EMBEDDED_LUT, SpindleStrategy::MatchChart);
                if now
                    .matched_lut_row
                    .as_ref()
                    .is_none_or(|r| r.rpm_nominal.is_some() || r.rpm_max.is_some())
                {
                    continue;
                }
                let start = run(&bare, SpindleStrategy::MatchChart);
                if start.vendor_source != now.vendor_source {
                    continue;
                }
                checked += 1;
                let under = run(
                    &EMBEDDED_LUT,
                    SpindleStrategy::MatchChartUnder {
                        rpm_ceiling: CEILING,
                    },
                );
                // Row 15c: the ceiling holds this row too.
                let held = if start.rpm > f64::from(CEILING) {
                    machine.next_rpm_at_or_below(f64::from(CEILING))
                } else {
                    start.rpm
                };
                for (r, want) in [(&now, start.rpm), (&under, held)] {
                    assert!(
                        (r.rpm - want).abs() < 1e-9
                            && r.derates.spindle_scale_reason != SpindleScaleReason::RowPrintsNoRpm,
                        "{op:?}, {diameter} mm {kind:?}, {material:?}: {} rpm, not {}",
                        r.rpm,
                        want
                    );
                }
            }
        }
    }
    assert!(
        checked > 0,
        "no cell outside the scope reads a row without an RPM"
    );
}
