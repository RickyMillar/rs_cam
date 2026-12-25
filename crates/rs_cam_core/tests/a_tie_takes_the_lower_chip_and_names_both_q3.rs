//! Ruling Q3 (feeds contract P5, lead decision D2): a score tie between
//! vendor rows takes the lower printed chip, and the result names both
//! rows.
//!
//! The case is op 5 of the blind review (report 02 (a),
//! `planning/feeds_blind_review_2026-11-03/rootcause/02_op5_op18_slot_profile.md`):
//! a 6 mm 2-flute flat end mill in hardwood on a Profile (Contour,
//! Roughing). The two 6.35 mm Onsrud Contour rows tie on the score, the
//! diameter, the transfer and the series (both specialty). Until P5 the id
//! decided, and the compression row 60-100MW (0.3556-0.4064 mm/tooth) won
//! over the downcut row 60-200 (0.127-0.1778) on the string order only.
//!
//! The order is: the series rule, then the lower chip, then the id (D2).
//!
//! Red before P5 (shown in the P5 report).
//!
//! Feeds contract P16 item 8: `LookupResult::tied_with` is now the vendor
//! band (`LookupResult::band`). The Q3 order still picks the score winner.
//! The downcut series 60-200 (`onsrud_ocr.json`) prints 1/4 in (6.35 mm)
//! and up, so the 6 mm query is below the chart: the G1 claim extrapolates
//! (form B or C), and such a row is not a band member (band rule 4). The
//! compression series 60-100MW prints 3/16 in (4.7625 mm) and 1/4 in, which
//! bracket 6 mm: a form A member. Its chip (0.3704 mm in the FM1 walk of
//! 2026-11-06) is above the winner's chip (0.1492 mm), so the no-rise rule
//! ships the winner (`BandRule::WinnerShips`) and the band names the
//! compression row.
//!
//! Row 15 (2026-12-24): the store holds the plain series 52-200, and the
//! cell reads its 1/4 in row by the series rule, before any tie. The first
//! test holds that row. The second test holds the tie rule. The embedded
//! store has no such tie for this cell now, for two reasons, and the test
//! takes both away in a copy of the store:
//!
//! - it removes the plain series;
//! - it gives the 60-200 row the two flutes of the 60-100MW row. The
//!   catalogue prints three (`sources/onsrud_pct19_catalog.txt`, page 54), and
//!   row 15 corrected the stored count from two, so the scores differ now.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::tool_config::ToolFact;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::feeds::suggest::feeds_result_for_operation;
use rs_cam_core::feeds::vendor_lookup::{BandExclusion, BandRule, LookupResult};
use rs_cam_core::feeds::vendor_lut::VendorLut;
use rs_cam_core::feeds::{SpindleStrategy, embedded_vendor_lut};
use rs_cam_core::machine::MachineProfile;
use rs_cam_core::material::{Material, WoodSpecies};

const COMPRESSION_ROW: &str = "onsrud-hardwood-60-100mw-1_4-finish";
const DOWNCUT_ROW: &str = "onsrud-hardwood-60-200-1_4-finish";

const PLAIN_ROW: &str = "onsrud-hardwood-52-200-1_4-singlepass";
const PLAIN_SERIES: &str = "52_200_upcut_spiral";

/// The row that a 6 mm end mill reads on a hardwood Profile.
fn row_of(lut: &VendorLut) -> LookupResult {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = 6.0;
    tool.set_flute_count(ToolFact::Stated(2));
    let op = rs_cam_core::compute::fixture_values::fixture_op(OperationType::Profile);
    let result = feeds_result_for_operation(
        &op,
        &tool,
        &Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        },
        &MachineProfile::default(),
        lut,
        SpindleStrategy::default(),
    )
    .expect("a 6 mm end mill on a Profile is backed");
    result.matched_lut_row.expect("a vendor row matches")
}

#[test]
fn the_plain_row_goes_before_the_tie_of_two_specialty_rows_q3() {
    let row = row_of(embedded_vendor_lut());
    assert_eq!(row.observation_id, PLAIN_ROW);
}

#[test]
fn a_tie_takes_the_lower_chip_and_names_both_rows_q3() {
    let compression_flutes = embedded_vendor_lut()
        .observations
        .iter()
        .find(|o| o.observation_id == COMPRESSION_ROW)
        .expect("the compression row is stored")
        .flute_count;
    let with_a_tie = VendorLut {
        observations: embedded_vendor_lut()
            .observations
            .iter()
            .filter(|o| o.tool_subfamily.as_deref() != Some(PLAIN_SERIES))
            .cloned()
            .map(|mut o| {
                if o.observation_id == DOWNCUT_ROW {
                    o.flute_count = compression_flutes;
                }
                o
            })
            .collect(),
    };
    let row = row_of(&with_a_tie);
    assert_eq!(
        row.observation_id, DOWNCUT_ROW,
        "the lower printed chip does not win the tie"
    );
    let band = &row.band;
    assert_eq!(
        band.score_winner.id(),
        DOWNCUT_ROW,
        "the Q3 order picks the winner"
    );
    assert_eq!(
        band.rule,
        BandRule::WinnerShips,
        "every member is above the winner's chip: the winner ships"
    );
    assert_eq!(
        band.winner_outside,
        Some(BandExclusion::Size),
        "the downcut row is extrapolated, so it is not a member"
    );
    let ids: Vec<&str> = band.members.iter().map(|m| m.row.id()).collect();
    assert!(
        ids.contains(&COMPRESSION_ROW),
        "the band does not name the compression row: {ids:?}"
    );
    assert!(
        band.members
            .iter()
            .all(|m| m.chip_mid_mm > row.chip_load_mm),
        "a member at or below the winner's chip must ship"
    );
}
