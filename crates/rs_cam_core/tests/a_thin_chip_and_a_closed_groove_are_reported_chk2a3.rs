//! **Check 2a and 3 (chip evacuation, 2026-11-24): the rubbing gate states
//! the shares below the rubbing floor and the groove reading, and it never
//! gates an export.**
//!
//! Pre-registration: `planning/research_2026-11-24/CHIP_EVACUATION.md`,
//! metrics 1 to 3.
//!
//! # The claims
//!
//! 1. A sample set with peak chips below the floor gives the sample share
//!    and the volume share below the floor, computed here from the gate's
//!    own chip (`display::peak_chip_per_tooth`) and the reading's floor. The
//!    state is `Exceeds` exactly when the median peak chip is below the
//!    floor. The floor is at or under the repo constant.
//! 2. A narrow closed slot (both sides cut, the depth 1.5 x the width) gives
//!    a groove ratio of 1.5 and a chip ejection rate equal to the section
//!    times the feed times the cited bulking factors 2 and 6.
//! 3. An open-side cut (a radial width of 0.1) gives no sample that cuts on
//!    both sides, so no groove ratio and no ejection rate.
//! 4. The gate is report-only: it is not a criterion, its row of each group
//!    reaches `limits::rows_of_verdict` with the advisory tone, and the row
//!    detail names the shares and the source status of the floor.
//!
//! Non-vacuity: each population counts every hand-built sample.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::BTreeMap;

mod common;

use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::feeds::geometry::RadialThinning;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::limits::{CutGroup, LimitId, Tone};
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::stock::simulation_cut::{
    CutKinematics, Engagement, SimulationCutSample, SimulationCutTrace, SimulationProvenance,
};
use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
use rs_cam_core::tool_load::rubbing::{BULKING_COMPACTED_OAK, BULKING_FREE_OAK, RubbingVerdict};
use rs_cam_core::tool_load::verdict::CriterionKind;
use rs_cam_core::tool_load::{ToleranceBands, ToolpathLoadContext, evaluate_toolpath};

const TP: ToolpathId = ToolpathId::from_raw(5);
const RPM: u32 = 18_000;
const FLUTES: u32 = 2;
const D: f64 = 6.0;
const CELL: f64 = 0.25;

fn tool() -> ToolDefinition {
    ToolDefinition::new(
        Box::new(FlatEndmill::new(D, 30.0)),
        D,
        40.0,
        FLUTES,
        ToolMaterial::Carbide,
    )
}

fn oak() -> Material {
    Material::SolidWood {
        species: WoodSpecies::WhiteOak,
    }
}

/// One cutting sample at depth `ap`, radial width `radial` (a share of D),
/// feed `feed` (mm/min), over `time_s`. The removed volume is the section
/// `ap x radial D` times the feed over the time.
fn sample(idx: usize, ap: f64, radial: f64, feed: f64, time_s: f64) -> SimulationCutSample {
    let arc = (1.0 - 2.0 * radial).clamp(-1.0, 1.0).acos();
    let fz = feed / (f64::from(RPM) * f64::from(FLUTES));
    let volume = ap * radial * D * feed / 60.0 * time_s;
    SimulationCutSample {
        toolpath_id: TP,
        move_index: idx,
        sample_index: idx,
        position: [0.0, 0.0, -ap],
        cumulative_time_s: time_s * idx as f64,
        segment_time_s: time_s,
        is_cutting: true,
        cut_kinematics: CutKinematics::Linear,
        feed_rate_mm_min: feed,
        spindle_rpm: RPM,
        flute_count: FLUTES,
        axial_doc_mm: ap,
        axial_engagement_mm: ap,
        arc_engagement_radians: Some(arc),
        chipload_mm_per_tooth: fz,
        effective_chip_thickness_mm: Some(fz),
        engagement: Engagement::with_radial_woc(radial),
        removed_volume_est_mm3: volume,
        mrr_mm3_s: volume / time_s,
        ..SimulationCutSample::test_fixture()
    }
}

fn trace(samples: Vec<SimulationCutSample>) -> SimulationCutTrace {
    SimulationCutTrace {
        sample_step_mm: CELL,
        samples,
        provenance: Some(SimulationProvenance {
            trace_schema_version: 0,
            captured_arc_engagement: true,
            toolpath_hashes: BTreeMap::new(),
            operation_config_hashes: BTreeMap::new(),
            machine_hash: 0,
            column_grid_cell_mm: Some(CELL),
        }),
        ..SimulationCutTrace::test_fixture()
    }
}

fn ctx<'a>(tool: &'a ToolDefinition, material: &'a Material) -> ToolpathLoadContext<'a> {
    ToolpathLoadContext::of_operation(
        TP,
        &rs_cam_core::compute::catalog::OperationConfig::new_default(OperationType::Pocket),
        tool,
        material,
        rs_cam_core::machine::SteadyFeedMmMin::op_feed_only(1500.0),
        None,
        rs_cam_core::limits::CapTable::empty(),
        None,
    )
}

fn body_verdict(trace: &SimulationCutTrace) -> RubbingVerdict {
    let tool = tool();
    let material = oak();
    let ctx = ctx(&tool, &material);
    assert_eq!(ctx.headline_group(), CutGroup::Body, "a Pocket body cut");
    evaluate_toolpath(&ctx, Some(trace), None, &ToleranceBands::default()).rubbing
}

/// Claim 1: the shares below the floor, from the gate's own chip.
#[test]
fn a_sample_set_below_the_floor_gives_the_right_shares() {
    // Three light samples (a low feed) and two heavy ones, at a quarter
    // immersion, with different volumes.
    let samples = vec![
        sample(0, 2.0, 0.25, 150.0, 0.2),
        sample(1, 2.0, 0.25, 150.0, 0.1),
        sample(2, 2.0, 0.25, 200.0, 0.1),
        sample(3, 2.0, 0.25, 3000.0, 0.1),
        sample(4, 2.0, 0.25, 3000.0, 0.3),
    ];
    let trace = trace(samples);
    let verdict = body_verdict(&trace);
    let reading = verdict.reading().expect("a reading").clone();
    assert!(
        reading.floor_mm_per_tooth > 0.0
            && reading.floor_mm_per_tooth <= rs_cam_core::feeds::RUBBING_FLOOR_MM_TOOTH,
        "the floor is at or under the repo constant: {}",
        reading.floor_mm_per_tooth
    );
    assert_eq!(
        reading.population.contributing, 5,
        "every sample has a chip"
    );
    assert_eq!(reading.population.offered, 5);

    let tool = tool();
    let chips: Vec<(f64, f64)> = trace
        .samples
        .iter()
        .map(|s| {
            let chip = rs_cam_core::tool_load::display::peak_chip_per_tooth(
                s,
                &trace.predicted_feeds,
                &tool,
                RadialThinning::Applied,
            )
            .expect("a chip")
            .peak_chip_mm;
            (chip, s.removed_volume_est_mm3)
        })
        .collect();
    let floor = reading.floor_mm_per_tooth;
    let below: Vec<&(f64, f64)> = chips.iter().filter(|c| c.0 < floor).collect();
    assert_eq!(
        below.len(),
        3,
        "the three light samples rub: {chips:?} at {floor}"
    );
    assert_eq!(reading.samples_below, 3);
    assert!((reading.sample_share_below - 0.6).abs() < 1e-12);
    let v_below: f64 = below.iter().map(|c| c.1).sum();
    let v_all: f64 = chips.iter().map(|c| c.1).sum();
    assert!(
        (reading.volume_share_below - v_below / v_all).abs() < 1e-12,
        "volume share {} != {}",
        reading.volume_share_below,
        v_below / v_all
    );
    assert!(
        reading.volume_share_below < reading.sample_share_below,
        "the light samples remove less volume than their count share"
    );
    // The median is the third chip, below the floor.
    assert!(matches!(verdict, RubbingVerdict::Exceeds { .. }));

    // Two light samples of five: the median is a heavy chip, so `Within`.
    let trace2 = self::trace(vec![
        sample(0, 2.0, 0.25, 150.0, 0.1),
        sample(1, 2.0, 0.25, 150.0, 0.1),
        sample(2, 2.0, 0.25, 3000.0, 0.1),
        sample(3, 2.0, 0.25, 3000.0, 0.1),
        sample(4, 2.0, 0.25, 3000.0, 0.1),
    ]);
    let within = body_verdict(&trace2);
    assert!(matches!(within, RubbingVerdict::Within { .. }));
    assert_eq!(within.reading().unwrap().samples_below, 2);
}

/// Claim 2: a narrow closed slot gives a high groove ratio and an ejection
/// rate of section x feed x B.
#[test]
fn a_narrow_closed_slot_gives_a_high_ratio_and_an_ejection_rate() {
    let feed = 1200.0;
    let ap = 1.5 * D;
    // The grid censors a full slot short of 1 (the dexel test reads about
    // 0.95 at a 0.25 mm cell); 0.9 is inside the shortfall bound
    // 2 sqrt(2) x 0.25 / 6 = 0.118 of a Ø6.
    let radial = 0.9;
    let trace = trace(vec![
        sample(0, ap, radial, feed, 0.1),
        sample(1, ap, radial, feed, 0.1),
        sample(2, ap, radial, feed, 0.2),
    ]);
    let groove = body_verdict(&trace)
        .reading()
        .expect("a reading")
        .groove
        .clone();
    assert_eq!(groove.cell_mm, Some(CELL));
    assert_eq!(groove.classified_samples, 3);
    assert_eq!(
        groove.both_sides_samples, 3,
        "a full slot cuts on both sides"
    );
    assert!((groove.both_sides_volume_share - 1.0).abs() < 1e-12);
    let peak = groove.peak_ratio.expect("a groove ratio");
    // The groove reads the full cutter width, not the censored width.
    assert!((peak.ratio - 1.5).abs() < 1e-9, "ratio {}", peak.ratio);
    assert!((peak.top_width_mm - D).abs() < 1e-9);
    assert!((groove.peak_depth_over_diameter.unwrap() - 1.5).abs() < 1e-9);
    assert!(
        (groove.volume_share_past_amana - 1.0).abs() < 1e-12,
        "every sample is deeper than 1 x D"
    );
    // The solid rate is the measured section times the feed:
    // ap x (radial D) x feed / 60.
    let section_rate = ap * radial * D * feed / 60.0;
    let q = groove.solid_rate_mm3_s.expect("a solid rate");
    assert!((q - section_rate).abs() < 1e-9, "{q} != {section_rate}");
    let [lo, hi] = groove.ejection_rate_mm3_s.expect("an ejection rate");
    assert!(lo > 0.0);
    assert!((lo - section_rate * BULKING_COMPACTED_OAK.value).abs() < 1e-9);
    assert!((hi - section_rate * BULKING_FREE_OAK.value).abs() < 1e-9);
    assert_eq!(BULKING_COMPACTED_OAK.value, 2.0);
    assert_eq!(BULKING_FREE_OAK.value, 6.0);
}

/// Claim 3: an open-side cut gives no groove.
#[test]
fn an_open_side_cut_gives_no_groove_ratio() {
    let trace = trace(vec![
        sample(0, 4.0, 0.1, 2000.0, 0.1),
        sample(1, 4.0, 0.1, 2000.0, 0.1),
    ]);
    let groove = body_verdict(&trace)
        .reading()
        .expect("a reading")
        .groove
        .clone();
    assert_eq!(groove.classified_samples, 2, "both samples are classified");
    assert_eq!(groove.both_sides_samples, 0);
    assert_eq!(groove.peak_ratio, None);
    assert_eq!(groove.ejection_rate_mm3_s, None);
    assert!(groove.both_sides_volume_share.abs() < 1e-12);
}

/// Claim 4: report-only; one advisory row per group through the one door.
#[test]
fn the_gate_is_report_only_and_reaches_the_rows() {
    let tool = tool();
    let material = oak();
    let ctx = ctx(&tool, &material);
    let trace = trace(vec![
        sample(0, 2.0, 0.25, 150.0, 0.1),
        sample(1, 2.0, 0.25, 150.0, 0.1),
        sample(2, 2.0, 0.25, 150.0, 0.1),
    ]);
    let verdict = evaluate_toolpath(&ctx, Some(&trace), None, &ToleranceBands::default());
    assert!(matches!(verdict.rubbing, RubbingVerdict::Exceeds { .. }));
    assert!(
        verdict
            .criteria()
            .iter()
            .all(|s| s.kind != CriterionKind::RubbingFloor),
        "the rubbing gate is not a criterion"
    );
    assert!(
        verdict.exceeded_criteria().is_empty()
            || verdict
                .exceeded_criteria()
                .iter()
                .all(|e| e.kind != CriterionKind::RubbingFloor)
    );
    let rows: Vec<_> = rs_cam_core::limits::rows_of_verdict(&verdict)
        .into_iter()
        .filter(|r| r.check().limit == LimitId::RubbingFloor)
        .collect();
    assert_eq!(rows.len(), CutGroup::ALL.len(), "one row per group");
    let body = rows
        .iter()
        .find(|r| r.is_headline())
        .expect("the headline row");
    assert_eq!(body.tone(), Tone::ExceedsAdvisory, "{}", body.detail());
    assert!(
        body.detail().contains("below the rubbing floor"),
        "{}",
        body.detail()
    );
    assert!(body.detail().contains("groove"), "{}", body.detail());
    assert!(
        body.check().value.unwrap() < body.check().bound.unwrap(),
        "the row compares the median chip with the floor"
    );
}

/// Claim 5 (simulated): the cell of a real run reaches the reading, an
/// outside Profile in fresh stock (a slot of the tool width) cuts on both
/// sides, and a 2D Adaptive at its default step-over holds a smaller
/// both-sides share. On the contour Pocket the gate's floor is the floor of
/// the stated rubbing row of the body cut.
#[test]
fn a_simulated_slot_cuts_on_both_sides_and_an_adaptive_less() {
    use common::kind_fixtures::{FLAT_CELL, adaptive_session, pocket_session, profile_session};
    let headline = |session: &rs_cam_core::session::ProjectSession| {
        let report = session.tool_load_report();
        report
            .per_toolpath
            .first()
            .expect("one toolpath")
            .rubbing
            .reading()
            .expect("a reading")
            .clone()
    };
    let profile = headline(&profile_session());
    assert_eq!(
        profile.groove.cell_mm,
        Some(FLAT_CELL),
        "the run states its cell"
    );
    assert!(
        profile.groove.both_sides_samples > 0,
        "the profile slot cuts on both sides: {:?}",
        profile.groove
    );
    let adaptive = headline(&adaptive_session());
    assert!(
        adaptive.groove.classified_samples > 0,
        "non-vacuity: {:?}",
        adaptive.groove
    );
    assert!(
        adaptive.groove.both_sides_volume_share < profile.groove.both_sides_volume_share,
        "adaptive {:?} against profile {:?}",
        adaptive.groove,
        profile.groove
    );

    let pocket = pocket_session(false);
    let reading = headline(&pocket);
    let rows = pocket
        .limit_rows(0, None)
        .expect("the op")
        .envelope()
        .expect("a tool")
        .expect("the envelope builds");
    let stated = rows
        .iter()
        .find(|r| {
            r.is_stated()
                && r.check().limit == LimitId::RubbingFloor
                && r.cut() == Some(rs_cam_core::limits::CutKind::Body)
        })
        .expect("the stated rubbing row of the body cut");
    let bound = stated.check().bound.expect("a floor");
    assert!(
        (bound - reading.floor_mm_per_tooth).abs() < 1e-12,
        "the gate floor {} equals the stated floor {bound}",
        reading.floor_mm_per_tooth
    );
}
