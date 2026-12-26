//! Row 15e (2026-12-26) — a tool just under a printed size does not take a
//! larger chip than that size.
//!
//! In radiata pine two plain rows print the 3.175 mm size, and the lower one
//! ships there. At 3.0 mm the size rule of the vendor band admits neither, the
//! band is empty, and before row 15e the score winner shipped alone. So a
//! 3.0 mm bit in a 2D Adaptive took 0.1801 mm/tooth and a 3.175 mm bit took a
//! lower chip.
//!
//! The rule (`BandRule::NearSizeAbove`): the rows of the nearest printed size
//! above the tool cap the chip of the score winner. It holds for a flat end
//! mill in wood only.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::feeds_cells::{add_time_op, stock_ctx, tool_of, wood_materials};
use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::tool_config::ToolType;
use rs_cam_core::feeds::vendor_lookup::{BandRule, LookupResult, find_best_row_for_geometry};
use rs_cam_core::feeds::vendor_normalize::to_lookup_query;
use rs_cam_core::feeds::{
    ChiploadSource, EMBEDDED_LUT, FeedsInput, FeedsResult, SpindleStrategy, calculate,
};
use rs_cam_core::machine::MachineProfile;
use rs_cam_core::material::{Material, PlasticFamily, WoodSpecies};

const PINE: Material = Material::SolidWood {
    species: WoodSpecies::RadiataPine,
};

/// The printed size above the 3.0 mm bit (1/8 in), mm.
const NEAR_SIZE_MM: f64 = 3.175;

const OPS: [OperationType; 7] = [
    OperationType::Profile,
    OperationType::Pocket,
    OperationType::Adaptive,
    OperationType::Adaptive3d,
    OperationType::Zigzag,
    OperationType::Face,
    OperationType::Trace,
];

fn cell(
    kind: ToolType,
    diameter: f64,
    flutes: u32,
    op: OperationType,
    material: &Material,
) -> (FeedsResult, Option<LookupResult>) {
    let tool = tool_of(kind, diameter, flutes);
    let operation = add_time_op(op, &stock_ctx());
    let machine = MachineProfile::default();
    let input = FeedsInput::of_operation(
        &operation,
        &tool,
        material,
        &machine,
        &EMBEDDED_LUT,
        SpindleStrategy::MatchChart,
    );
    let row = to_lookup_query(&input)
        .and_then(|q| find_best_row_for_geometry(&EMBEDDED_LUT, &q, &input.tool_geometry()));
    (calculate(&input), row)
}

#[test]
fn a_3_mm_bit_in_pine_takes_no_larger_chip_than_a_3175_bit_row15e() {
    let adaptive = |d| cell(ToolType::EndMill, d, 2, OperationType::Adaptive, &PINE);
    let (small, small_row) = adaptive(3.0);
    let (printed, printed_row) = adaptive(NEAR_SIZE_MM);
    let small_row = small_row.expect("a row serves 3.0 mm");
    let printed_row = printed_row.expect("a row serves 3.175 mm");
    let text = format!(
        "3.0 mm: {} {:.4} mm/tooth, {:.0} rpm, {:.0} mm/min, {:?}\n\
         3.175 mm: {} {:.4} mm/tooth, {:.0} rpm, {:.0} mm/min, {:?}",
        small_row.observation_id,
        small_row.chip_load_mm,
        small.rpm,
        small.feed_rate_mm_min,
        small_row.size_basis,
        printed_row.observation_id,
        printed_row.chip_load_mm,
        printed.rpm,
        printed.feed_rate_mm_min,
        printed_row.size_basis,
    );
    assert!(
        matches!(&small.chipload_source, ChiploadSource::VendorLut { observation_id }
            if *observation_id == small_row.observation_id),
        "the calculator ships the row of the lookup"
    );
    assert_eq!(small_row.band.rule, BandRule::NearSizeAbove, "{text}");
    assert!(
        small_row.chip_load_mm <= printed_row.chip_load_mm + 1e-9,
        "{text}"
    );
    assert_eq!(
        small_row.observation_id, printed_row.observation_id,
        "the row of the printed size serves the smaller bit\n{text}"
    );
    assert_ne!(printed_row.band.rule, BandRule::NearSizeAbove, "{text}");
}

/// The sizes 3.0 to 18.0 mm in steps of 0.1 mm, and the printed size 3.175.
fn sizes() -> impl Iterator<Item = f64> {
    (30_u32..=180)
        .map(|tenths| f64::from(tenths) / 10.0)
        .chain([NEAR_SIZE_MM])
}

/// The rule moves a cell only when it is the band rule, so the cells that it
/// names are the cells that row 15e moved.
#[test]
fn the_rule_moves_no_size_above_3175_row15e() {
    let mut materials: Vec<(&str, Material)> = wood_materials().to_vec();
    materials.push(("radiata pine", PINE));
    let mut moved = Vec::new();
    let mut above = Vec::new();
    for (name, material) in &materials {
        for op in OPS {
            for flutes in [1, 2, 3] {
                for d in sizes() {
                    let (_, Some(row)) = cell(ToolType::EndMill, d, flutes, op, material) else {
                        continue;
                    };
                    if row.band.rule != BandRule::NearSizeAbove {
                        continue;
                    }
                    let winner = row
                        .band
                        .score_winner_chip_mm
                        .expect("the rule compares two chips");
                    let line = format!(
                        "{d:.3} mm {flutes}F {op:?} {name}: {} {winner:.4} -> {} {:.4}",
                        row.band.score_winner.id(),
                        row.observation_id,
                        row.chip_load_mm
                    );
                    assert!(row.chip_load_mm < winner, "a chip rises: {line}");
                    assert!(row.row_diameter_mm > d, "a smaller row serves: {line}");
                    if d > NEAR_SIZE_MM {
                        above.push(line);
                    } else {
                        moved.push(line);
                    }
                }
            }
        }
    }
    assert!(
        above.is_empty(),
        "above 3.175 mm:\n{}\nbelow:\n{}",
        above.join("\n"),
        moved.join("\n")
    );
    assert!(!moved.is_empty(), "non-vacuity: the rule moves a cell");
}

#[test]
fn outside_flat_end_mills_in_wood_the_rule_does_not_act_row15e() {
    let acrylic = Material::Plastic {
        family: PlasticFamily::Acrylic,
    };
    for (kind, material) in [
        (ToolType::EndMill, &acrylic),
        (ToolType::BallNose, &PINE),
        (ToolType::BullNose, &PINE),
        (ToolType::TaperedBallNose, &PINE),
    ] {
        for op in OPS {
            for d in sizes().step_by(5) {
                if let (_, Some(row)) = cell(kind, d, 2, op, material) {
                    assert_ne!(
                        row.band.rule,
                        BandRule::NearSizeAbove,
                        "{kind:?} {d} mm {op:?}"
                    );
                }
            }
        }
    }
}
