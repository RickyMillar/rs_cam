//! Row 15 (2026-12-24) — a plain bit takes the chip of a plain bit.
//!
//! The operator ruling of 2026-10-31 (`feeds::series`): "a generic tool uses
//! standard rows first and falls back to a specialty row only when no
//! standard row exists." Before row 15 the series only broke a tie of
//! material and size, and the store held no plain Onsrud row. So the 6 mm
//! plain bit read the 60-100MW compression row for a Profile in birch
//! plywood, and the 18 mm plain bit read a 3-flute hogger for a 2D Adaptive
//! in oak.
//!
//! The arms:
//!
//! - the examples of the review read the plain series 52-200 and ship a chip
//!   inside the printed range of the row, and the chip of a white oak
//!   Profile does not jump between 3.5 and 4 mm;
//! - no plain flat end mill in a wood material reads a specialty row where a
//!   plain row of that material gives a chip, for the Suggest resolver and
//!   for the gate resolver;
//! - one exception: a tool more than one printed step under the smallest size
//!   of the plain chart reads the row with the lower chip, so the 2 mm oak
//!   and maple Profile keep the Amana 1/8 in compression row (grade c), and
//!   3 mm reads 52-200;
//! - a compression bit and a down-cut bit read a row of their own series
//!   where one is printed for the material and the size of the tool;
//! - where only a specialty row serves, the row still ships and the card
//!   names its bit type;
//! - outside the scope (a plastic, a bull nose) the score decides: an
//!   acrylic bit keeps the row that is printed for its size;
//! - a cell that the size rule refuses stays refused, and a cell with an
//!   answer keeps one.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::feeds_cells::{add_time_op, stock_ctx, suggest, tool_of};
use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::tool_config::{BitCutDirection, ToolConfig, ToolType};
use rs_cam_core::feeds::extrapolation::SizeForm;
use rs_cam_core::feeds::series::{ToolSeries, is_standard, row_series};
use rs_cam_core::feeds::vendor_lookup::{
    LookupQuery, LookupResult, find_best_chip_envelope_row, find_best_row_for_geometry,
};
use rs_cam_core::feeds::vendor_lut::{VendorLut, VendorObservation};
use rs_cam_core::feeds::vendor_normalize::to_lookup_query;
use rs_cam_core::feeds::{EMBEDDED_LUT, FeedsInput, SpindleStrategy, ToolGeometryHint};
use rs_cam_core::machine::MachineProfile;
use rs_cam_core::material::{Material, PlasticFamily, PlywoodGrade, SheetGoodKind, WoodSpecies};

/// The subfamily of the plain up-cut spiral rows (Onsrud 52-200).
const PLAIN_ONSRUD: &str = "52_200_upcut_spiral";

/// The sizes of the row 15 table, mm.
const SIZES: [f64; 13] = [
    2.0, 3.0, 3.175, 3.5, 4.0, 5.0, 6.0, 6.35, 8.0, 9.525, 12.0, 12.7, 18.0,
];

const OPS: [OperationType; 7] = [
    OperationType::Profile,
    OperationType::Pocket,
    OperationType::Adaptive,
    OperationType::Adaptive3d,
    OperationType::Zigzag,
    OperationType::Face,
    OperationType::Trace,
];

type Resolver = fn(&VendorLut, &LookupQuery, &ToolGeometryHint) -> Option<LookupResult>;
const RESOLVERS: [(&str, Resolver); 2] = [
    ("suggest", find_best_row_for_geometry),
    ("gate", find_best_chip_envelope_row),
];

const OAK: Material = Material::SolidWood {
    species: WoodSpecies::WhiteOak,
};
const BIRCH_PLY: Material = Material::Plywood {
    grade: PlywoodGrade::BalticBirch,
};

fn materials() -> [(&'static str, Material); 7] {
    let wood = |species| Material::SolidWood { species };
    [
        ("white oak", OAK),
        ("hard maple", wood(WoodSpecies::HardMaple)),
        ("radiata pine", wood(WoodSpecies::RadiataPine)),
        ("birch plywood", BIRCH_PLY),
        (
            "softwood plywood",
            Material::Plywood {
                grade: PlywoodGrade::Softwood,
            },
        ),
        (
            "MDF",
            Material::SheetGood {
                kind: SheetGoodKind::Mdf,
            },
        ),
        ("ipe", wood(WoodSpecies::Ipe)),
    ]
}

fn end_mill(diameter: f64, direction: BitCutDirection) -> ToolConfig {
    let mut tool = tool_of(ToolType::EndMill, diameter, 2);
    tool.cut_direction = direction;
    tool
}

fn obs(id: &str) -> &'static VendorObservation {
    EMBEDDED_LUT
        .observations
        .iter()
        .find(|o| o.observation_id == id)
        .unwrap_or_else(|| panic!("row {id} is in the embedded LUT"))
}

fn lut_where(keep: impl Fn(&VendorObservation) -> bool) -> VendorLut {
    VendorLut {
        observations: EMBEDDED_LUT
            .observations
            .iter()
            .filter(|o| keep(o))
            .cloned()
            .collect(),
    }
}

/// The tool is more than one printed step under the smallest size of the
/// chart of `row`: the size law has only its generic form there.
fn under_the_chart(row: &LookupResult, diameter: f64) -> bool {
    obs(&row.observation_id)
        .diameter_mm
        .is_some_and(|d| diameter < d)
        && row
            .size_basis
            .claim()
            .is_some_and(|c| matches!(c.form, SizeForm::GenericFallback { .. }))
}

fn gives_a_chip(row: &LookupResult) -> bool {
    row.chip_load_mm > 0.0 && !row.size_basis.is_refused()
}

/// The row that Suggest reads and the chip per tooth that it ships, with the
/// chip-thinning lift of the stepover taken out.
fn shipped(op: OperationType, diameter: f64, material: &Material) -> (LookupResult, f64) {
    let operation = add_time_op(op, &stock_ctx());
    let tool = end_mill(diameter, BitCutDirection::UpCut);
    let s = suggest(&operation, op, &tool, &MachineProfile::default(), material)
        .unwrap_or_else(|| panic!("Suggest answers {op:?} at {diameter} mm"));
    let rpm = s
        .operation
        .spindle_rpm()
        .map_or(s.feeds_result.rpm, f64::from);
    let feed = s.operation.feed_rate().expect("Suggest writes the feed");
    let lift = if op == OperationType::Adaptive {
        rs_cam_core::feeds::geometry::peak_chip_thinning_lift(
            s.operation.stepover().expect("the clear has a stepover"),
            diameter,
        )
    } else {
        1.0
    };
    let row = s.feeds_result.matched_lut_row.expect("a vendor row serves");
    (row, feed / (rpm * 2.0) / lift)
}

#[test]
fn the_review_examples_read_the_plain_series_row15() {
    for (op, diameter, label, material) in [
        (OperationType::Profile, 6.0, "birch plywood", BIRCH_PLY),
        (OperationType::Profile, 3.5, "white oak", OAK),
        (OperationType::Profile, 4.0, "white oak", OAK),
        (OperationType::Adaptive, 18.0, "white oak", OAK),
    ] {
        let (row, chip) = shipped(op, diameter, &material);
        let printed = obs(&row.observation_id);
        assert_eq!(
            printed.tool_subfamily.as_deref(),
            Some(PLAIN_ONSRUD),
            "{op:?}, {diameter} mm, {label}: a plain bit reads {}",
            row.observation_id
        );
        let max = printed
            .chipload_max_mm_tooth
            .expect("the row prints a chip");
        assert!(
            chip <= max + 1e-9,
            "{op:?}, {diameter} mm, {label}: ships {chip} mm/tooth above the printed {max} of {}",
            row.observation_id
        );
    }
}

#[test]
fn the_oak_profile_chip_does_not_jump_between_neighbour_sizes_row15() {
    let (small_row, small) = shipped(OperationType::Profile, 3.5, &OAK);
    let (large_row, large) = shipped(OperationType::Profile, 4.0, &OAK);
    let step = (large / small).max(small / large);
    assert!(
        step <= 2.0,
        "3.5 mm ships {small} ({}) and 4 mm ships {large} ({}): a factor {step}",
        small_row.observation_id,
        large_row.observation_id
    );
}

/// Every cell of the table for one cut direction: a `wanted` row wins where
/// one of the job's material gives a chip (`exact`: and is printed for the
/// size of the tool). Returns the checked count and the failures.
fn cells_where_wanted_rows_lose(
    direction: BitCutDirection,
    exact: bool,
    wanted: impl Fn(&VendorObservation) -> bool,
) -> (usize, Vec<String>) {
    let machine = MachineProfile::default();
    let mut checked = 0_usize;
    let mut failures = Vec::new();
    for (label, material) in materials() {
        for diameter in SIZES {
            for op in OPS {
                let operation = add_time_op(op, &stock_ctx());
                let tool = end_mill(diameter, direction);
                let input = FeedsInput::of_operation(
                    &operation,
                    &tool,
                    &material,
                    &machine,
                    &EMBEDDED_LUT,
                    SpindleStrategy::default(),
                );
                let query = to_lookup_query(&input).expect("the routing answers");
                let geometry = input.tool_geometry();
                let wanted_lut = lut_where(|o| {
                    wanted(o)
                        && o.material_family == query.material_family
                        && (!exact
                            || o.diameter_mm
                                .is_some_and(|d| (d - query.diameter_mm).abs() < 1e-9))
                });
                for (door, resolve) in RESOLVERS {
                    let Some(best) = resolve(&wanted_lut, &query, &geometry).filter(gives_a_chip)
                    else {
                        continue;
                    };
                    checked += 1;
                    let read = resolve(&EMBEDDED_LUT, &query, &geometry);
                    // The lower chip serves under the sizes of the chart.
                    if read.as_ref().is_some_and(|r| {
                        under_the_chart(&best, query.diameter_mm)
                            && r.chip_load_mm < best.chip_load_mm
                    }) {
                        continue;
                    }
                    if !read
                        .as_ref()
                        .is_some_and(|r| wanted(obs(&r.observation_id)))
                    {
                        failures.push(format!(
                            "{door}: {op:?} {diameter} mm {label} ({direction:?}) reads {:?} \
                             while {} serves",
                            read.map(|r| r.observation_id),
                            best.observation_id
                        ));
                    }
                }
            }
        }
    }
    (checked, failures)
}

fn assert_no_failure(checked: usize, failures: &[String]) {
    assert!(checked > 0, "no cell has a wanted row");
    assert!(
        failures.is_empty(),
        "{} of {checked} lookups:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn no_plain_bit_reads_a_specialty_row_where_a_plain_row_serves_row15() {
    let (checked, failures) =
        cells_where_wanted_rows_lose(BitCutDirection::UpCut, false, is_standard);
    assert_no_failure(checked, &failures);
}

#[test]
fn a_row_printed_for_the_bit_the_size_and_the_material_keeps_its_place_row15() {
    for (direction, series) in [
        (BitCutDirection::Compression, ToolSeries::Compression),
        (BitCutDirection::DownCut, ToolSeries::Downcut),
    ] {
        let (checked, failures) =
            cells_where_wanted_rows_lose(direction, true, |o| row_series(o) == Some(series));
        assert_no_failure(checked, &failures);
    }
}

/// Under the smallest size of the plain chart the lower chip serves (lead
/// ruling 2026-12-24). The 1/8 in cell of 52-200 is printed for 3.175 mm.
/// `AMANA` is a compression row of evidence grade c, not a plain row.
#[test]
fn the_lower_chip_serves_under_the_sizes_of_the_plain_chart_row15() {
    const AMANA: &str = "amana-flat-hardwood-contour-3175-2f";
    let maple = Material::SolidWood {
        species: WoodSpecies::HardMaple,
    };
    let read = |diameter, material: &Material| {
        read_row(
            OperationType::Profile,
            ToolType::EndMill,
            diameter,
            2,
            material,
        )
        .expect("a row gives a chip")
    };
    for (label, material) in [("white oak", OAK), ("hard maple", maple)] {
        let small = read(2.0, &material);
        assert_eq!(small.observation_id, AMANA, "2 mm, {label}");
        for diameter in [3.0, 3.175, 3.5] {
            let row = read(diameter, &material);
            assert_eq!(
                obs(&row.observation_id).tool_subfamily.as_deref(),
                Some(PLAIN_ONSRUD),
                "{diameter} mm, {label}: reads {}",
                row.observation_id
            );
        }
    }
    // Here the plain row gives the lower chip, so it serves.
    for (label, material) in [
        (
            "radiata pine",
            Material::SolidWood {
                species: WoodSpecies::RadiataPine,
            },
        ),
        ("birch plywood", BIRCH_PLY),
        (
            "MDF",
            Material::SheetGood {
                kind: SheetGoodKind::Mdf,
            },
        ),
    ] {
        let row = read(2.0, &material);
        assert!(
            is_standard(obs(&row.observation_id)),
            "2 mm, {label}: reads {}",
            row.observation_id
        );
    }
}

/// The lower chip displaces a plain row only. A compression bit keeps the row
/// of its own series under the smallest size of that series.
#[test]
fn a_small_compression_bit_keeps_its_own_series_row15() {
    let ipe = Material::SolidWood {
        species: WoodSpecies::Ipe,
    };
    for (label, material) in [("birch plywood", BIRCH_PLY), ("ipe", ipe)] {
        let operation = add_time_op(OperationType::Profile, &stock_ctx());
        let tool = end_mill(2.0, BitCutDirection::Compression);
        let machine = MachineProfile::default();
        let input = FeedsInput::of_operation(
            &operation,
            &tool,
            &material,
            &machine,
            &EMBEDDED_LUT,
            SpindleStrategy::default(),
        );
        let query = to_lookup_query(&input).expect("the routing answers");
        let row = find_best_row_for_geometry(&EMBEDDED_LUT, &query, &input.tool_geometry())
            .expect("a row serves");
        assert!(
            row.observation_id.contains("60-100mw-1_8"),
            "2 mm compression bit, {label}: reads {}",
            row.observation_id
        );
    }
}

#[test]
fn a_specialty_row_that_serves_a_plain_bit_names_its_bit_type_row15() {
    // No plain row gives a chip for an 18 mm 2D Adaptive in birch plywood.
    let (row, _) = shipped(OperationType::Adaptive, 18.0, &BIRCH_PLY);
    let series = row_series(obs(&row.observation_id));
    assert_eq!(
        series,
        Some(ToolSeries::Rougher),
        "the cell reads {}",
        row.observation_id
    );
    assert_eq!(
        row.band.to_json().get("series_fallback"),
        Some(&serde_json::json!(ToolSeries::Rougher.key()))
    );
    let card = row.band.card_text().expect("the card names the bit type");
    assert!(
        card.contains("no plain row serves this size; a chipbreaker roughing bit row serves"),
        "{card}"
    );
    // A plain row carries no such note.
    let (plain, _) = shipped(OperationType::Profile, 6.0, &BIRCH_PLY);
    assert_eq!(
        plain.band.to_json().get("series_fallback"),
        Some(&serde_json::Value::Null)
    );
}

const ACRYLIC: Material = Material::Plastic {
    family: PlasticFamily::Acrylic,
};
const HDPE: Material = Material::Plastic {
    family: PlasticFamily::Hdpe,
};
const SOFT_PLY: Material = Material::Plywood {
    grade: PlywoodGrade::Softwood,
};

/// The row that the Suggest resolver reads, or `None` when none gives a chip.
fn read_row(
    op: OperationType,
    kind: ToolType,
    diameter: f64,
    flutes: u32,
    material: &Material,
) -> Option<LookupResult> {
    let operation = add_time_op(op, &stock_ctx());
    let tool = tool_of(kind, diameter, flutes);
    let machine = MachineProfile::default();
    let input = FeedsInput::of_operation(
        &operation,
        &tool,
        material,
        &machine,
        &EMBEDDED_LUT,
        SpindleStrategy::default(),
    );
    let query = to_lookup_query(&input).expect("the routing answers");
    find_best_row_for_geometry(&EMBEDDED_LUT, &query, &input.tool_geometry()).filter(gives_a_chip)
}

/// Fault 1: a plain 1/4 in row took the place of the row that is printed for
/// the size of the tool, and the acrylic chip rose.
#[test]
fn an_acrylic_bit_keeps_the_row_of_its_size_row15() {
    for kind in [ToolType::EndMill, ToolType::BullNose] {
        for diameter in [3.175, 6.0] {
            for op in [
                OperationType::Pocket,
                OperationType::Adaptive3d,
                OperationType::Zigzag,
                OperationType::Face,
            ] {
                let row = read_row(op, kind, diameter, 2, &ACRYLIC)
                    .unwrap_or_else(|| panic!("{op:?}, {diameter} mm {kind:?}: no row"));
                assert_eq!(
                    obs(&row.observation_id).diameter_mm,
                    Some(diameter),
                    "{op:?}, {diameter} mm {kind:?} in acrylic reads {}",
                    row.observation_id
                );
            }
        }
    }
}

/// Outside the scope (a bull nose, a plastic) the score decides, so these
/// cells keep the row that they read before row 15. The series rule gives
/// each bull nose cell another row.
#[test]
fn outside_the_scope_the_score_decides_row15() {
    let bull = ToolType::BullNose;
    for (op, kind, diameter, label, material, expected) in [
        (
            OperationType::Adaptive,
            bull,
            12.7,
            "birch plywood",
            BIRCH_PLY,
            "onsrud-plywood-hardwood-60-000lh-1_2-roughing",
        ),
        (
            OperationType::Adaptive,
            bull,
            12.7,
            "softwood plywood",
            SOFT_PLY,
            "onsrud-plywood-softwood-60-000lh-1_2-roughing",
        ),
        (
            OperationType::Profile,
            ToolType::EndMill,
            3.175,
            "HDPE",
            HDPE,
            "amana-flat-acrylic-contour-3175-2f",
        ),
    ] {
        let row = read_row(op, kind, diameter, 2, &material).expect("a row gives a chip");
        assert_eq!(
            row.observation_id, expected,
            "{op:?}, {diameter} mm {kind:?}, {label}"
        );
    }
}

/// One bull nose cell had no answer before row 15 and has one now (lead
/// ruling 2026-12-25): 2 mm, softwood plywood, Profile. It reads the plain
/// row that the flat bit of that size reads, at the same chip.
#[test]
fn the_small_bull_nose_in_softwood_plywood_reads_the_row_of_the_flat_bit_row15() {
    let read = |kind| {
        read_row(OperationType::Profile, kind, 2.0, 2, &SOFT_PLY).expect("a row gives a chip")
    };
    let (bull, flat) = (read(ToolType::BullNose), read(ToolType::EndMill));
    assert_eq!(
        obs(&bull.observation_id).tool_subfamily.as_deref(),
        Some(PLAIN_ONSRUD),
        "reads {}",
        bull.observation_id
    );
    assert_eq!(bull.observation_id, flat.observation_id);
    assert!(
        (bull.chip_load_mm - flat.chip_load_mm).abs() < 1e-12,
        "bull nose {} mm, flat {} mm",
        bull.chip_load_mm,
        flat.chip_load_mm
    );
}

/// Fault 2: a cell that the size rule refuses stays refused.
#[test]
fn a_refused_cell_stays_refused_row15() {
    for (op, kind, diameter, flutes, label, material) in [
        (
            OperationType::Pocket,
            ToolType::BullNose,
            2.0,
            2,
            "white oak",
            OAK,
        ),
        (
            OperationType::Profile,
            ToolType::BullNose,
            2.0,
            2,
            "white oak",
            OAK,
        ),
        (
            OperationType::Pocket,
            ToolType::BullNose,
            12.7,
            2,
            "HDPE",
            HDPE,
        ),
        (
            OperationType::Adaptive,
            ToolType::EndMill,
            3.175,
            1,
            "HDPE",
            HDPE,
        ),
    ] {
        let row = read_row(op, kind, diameter, flutes, &material);
        assert!(
            row.is_none(),
            "{op:?}, {diameter} mm {kind:?}, {flutes} flutes, {label}: reads {:?}",
            row.map(|r| r.observation_id)
        );
    }
}

/// Fault 3: a cell with an answer keeps one. The last cell had none before
/// the plain rows of row 15.
#[test]
fn a_served_cell_keeps_an_answer_row15() {
    for (op, diameter, flutes, label, material) in [
        (OperationType::Adaptive, 12.7, 1, "acrylic", ACRYLIC),
        (OperationType::Adaptive, 18.0, 2, "birch plywood", BIRCH_PLY),
        (OperationType::Profile, 2.0, 2, "softwood plywood", SOFT_PLY),
    ] {
        assert!(
            read_row(op, ToolType::EndMill, diameter, flutes, &material).is_some(),
            "{op:?}, {diameter} mm, {flutes} flutes, {label}: no row gives a chip"
        );
    }
}
