//! F-040 — Lead-in / lead-out feed rate breakout.
//!
//! Acceptance bar:
//!
//! 1. **`lead_in_feed_rate = Some(500)` is honoured.** Lead-in arc moves
//!    carry F500; cutting moves carry the original feed.
//! 2. **`lead_in_feed_rate = None` falls back to cutting feed.** Pre-F-040
//!    behaviour byte-identical (modulo the `MoveIntent` tag change, which
//!    doesn't affect emitted G-code).
//! 3. **F-039 modulator skips `MoveIntent::{LeadIn, LeadOut}`.** Operator's
//!    explicit lead-in feed survives modulation.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::dressup::apply_lead_in_out;
use rs_cam_core::dressup::without_provenance;
use rs_cam_core::geo::P3;
use rs_cam_core::toolpath::{ClosedPassSide, MoveIntent, MoveType, RingMaterial, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

/// Build a minimal profile-style toolpath: rapid to start, plunge, a closed
/// 20 mm square at depth that starts in the middle of its bottom edge,
/// retract. apply_lead_in_out reads this pattern and inserts lead-in /
/// lead-out arcs. P6.0c: the pass states its material side (a part inside
/// the ring), as a Profile Outside pass does, so the dressup knows the
/// side of each arc.
fn minimal_profile_toolpath(cut_feed: f64, plunge_feed: f64) -> AnnotatedToolpath {
    let start = P3::new(10.0, 0.0, -2.0);
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(start.x, start.y, 5.0));
    tp.feed_to(start, plunge_feed); // plunge
    for (x, y) in [
        (20.0, 0.0),
        (20.0, 20.0),
        (0.0, 20.0),
        (0.0, 0.0),
        (10.0, 0.0),
    ] {
        tp.feed_to(P3::new(x, y, -2.0), cut_feed); // cut
    }
    tp.rapid_to(P3::new(start.x, start.y, 5.0)); // retract
    let mut annotated = AnnotatedToolpath::new(tp);
    annotated.produced.closed_passes = vec![ClosedPassSide {
        start,
        material: RingMaterial::Inside,
    }];
    annotated
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn lead_in_geometry_is_pre_position_then_pure_z_plunge_then_arc() {
    // F-040a: classic lead-in shape. The first move in the lead-in is a
    // rapid that pre-positions the cutter above lead_start at safe Z. The
    // second move is a pure-Z plunge feed (same XY, descending Z). Only
    // after the cutter is at cut Z does the tangent arc begin.
    //
    // Pre-F-040a (the buggy shape) emitted a diagonal feed from
    // `(cut_start.xy, safe_z)` straight to `(lead_start.xy, cut_z)` —
    // that's a slanted plunge, not a tangent entry, which is what the
    // 2026-05-27 bench observed.
    let cut_feed = 1500.0;
    let plunge_feed = 300.0;
    let annotated = minimal_profile_toolpath(cut_feed, plunge_feed);
    let result = without_provenance(apply_lead_in_out(
        annotated,
        2.0,
        rs_cam_core::dressup::LeadFeeds {
            lead_in: None,
            lead_out: None,
            plunge_rate: f64::INFINITY,
        },
        None,
        None,
        rs_cam_core::dressup::LeadScope::EveryPass,
    ))
    .toolpath;

    // The first lead-in move should be a Rapid (pre-position over lead_start).
    let lead_in_idx = result
        .moves
        .iter()
        .position(|m| m.intent == MoveIntent::LeadIn)
        .expect("expected ≥1 LeadIn-tagged move");
    let first = &result.moves[lead_in_idx];
    assert!(
        matches!(first.move_type, MoveType::Rapid),
        "first LeadIn move should be a Rapid (pre-position above lead_start at safe_z); got {:?}",
        first.move_type
    );

    // The next move should be a pure-Z plunge: same XY as `first`, Z descending.
    let plunge = &result.moves[lead_in_idx + 1];
    assert!(
        matches!(plunge.move_type, MoveType::Linear { .. }),
        "move after pre-position should be Linear plunge; got {:?}",
        plunge.move_type
    );
    assert!(
        (plunge.target.x - first.target.x).abs() < 1e-6
            && (plunge.target.y - first.target.y).abs() < 1e-6,
        "plunge XY ({}, {}) must equal pre-position XY ({}, {}) — pure-Z descent",
        plunge.target.x,
        plunge.target.y,
        first.target.x,
        first.target.y,
    );
    assert!(
        plunge.target.z < first.target.z,
        "plunge Z {} must be below pre-position Z {} (descending)",
        plunge.target.z,
        first.target.z,
    );

    // The plunge should carry the plunge feed (not the cut feed and not the lead-in feed).
    match plunge.move_type {
        MoveType::Linear { feed_rate } => assert!(
            (feed_rate - plunge_feed).abs() < 1.0,
            "plunge feed should be {plunge_feed}, got {feed_rate}"
        ),
        _ => unreachable!(),
    }

    // The arc moves come next: all LeadIn-tagged, all at cut Z, all Linear.
    let cut_z = plunge.target.z;
    let arcs: Vec<_> = result
        .moves
        .iter()
        .skip(lead_in_idx + 2)
        .take_while(|m| m.intent == MoveIntent::LeadIn)
        .collect();
    assert!(
        !arcs.is_empty(),
        "expected ≥1 LeadIn-tagged arc move after the plunge"
    );
    for m in &arcs {
        assert!(
            matches!(m.move_type, MoveType::Linear { .. }),
            "arc move should be Linear; got {:?}",
            m.move_type
        );
        assert!(
            (m.target.z - cut_z).abs() < 1e-6,
            "arc move Z {} must equal cut Z {}",
            m.target.z,
            cut_z,
        );
    }
}

#[test]
fn lead_in_feed_rate_applied_when_set() {
    let cut_feed = 1500.0;
    let li_feed = 500.0;
    let annotated = minimal_profile_toolpath(cut_feed, 300.0);
    let result = without_provenance(apply_lead_in_out(
        annotated,
        2.0,
        rs_cam_core::dressup::LeadFeeds {
            lead_in: Some(li_feed),
            lead_out: None,
            plunge_rate: f64::INFINITY,
        },
        None,
        None,
        rs_cam_core::dressup::LeadScope::EveryPass,
    ))
    .toolpath;

    // F-040a: LeadIn-tagged set includes both the pre-position Rapid and
    // the tangent-arc Linear moves. Verify the Linear arc moves carry the
    // override feed.
    let lead_in_arc_feeds: Vec<f64> = result
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadIn)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .collect();
    assert!(
        !lead_in_arc_feeds.is_empty(),
        "expected ≥1 LeadIn Linear arc move; got 0"
    );
    for &fr in &lead_in_arc_feeds {
        assert!(
            (fr - li_feed).abs() < 1.0,
            "lead-in arc feed should be {li_feed}, got {fr}"
        );
    }

    // Cutting moves keep their original feed.
    let cutting: Vec<_> = result
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::Unknown)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .filter(|&f| (f - cut_feed).abs() < 1.0)
        .collect();
    assert!(
        !cutting.is_empty(),
        "cutting moves should still carry F1500"
    );
}

#[test]
fn lead_in_falls_back_to_pre_f040_feed_when_none() {
    // Pre-F-040 behaviour: lead-in arc moves used the feed_rate of the
    // *plunge* move that they replace (since the original plunge is what
    // gets re-routed into the lead-in arc). To keep F-040's default
    // behaviour byte-identical, `None` must reproduce that — i.e. the
    // plunge feed, not the cut feed.
    let cut_feed = 1500.0;
    let plunge_feed = 300.0;
    let annotated = minimal_profile_toolpath(cut_feed, plunge_feed);
    let result = without_provenance(apply_lead_in_out(
        annotated,
        2.0,
        rs_cam_core::dressup::LeadFeeds {
            lead_in: None,
            lead_out: None,
            plunge_rate: f64::INFINITY,
        },
        None,
        None,
        rs_cam_core::dressup::LeadScope::EveryPass,
    ))
    .toolpath;

    // F-040a: LeadIn set includes both the pre-position Rapid and the
    // tangent-arc Linear moves. With `None` default, the Linear arc moves
    // fall back to the plunge feed (pre-F-040 behaviour).
    let lead_in_arc_feeds: Vec<f64> = result
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadIn)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .collect();
    assert!(
        !lead_in_arc_feeds.is_empty(),
        "expected ≥1 LeadIn Linear arc move with default feed"
    );
    for &fr in &lead_in_arc_feeds {
        assert!(
            (fr - plunge_feed).abs() < 1.0,
            "lead-in arc feed should fall back to plunge feed {plunge_feed}, got {fr}"
        );
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn lead_out_feed_rate_applied_when_set() {
    let cut_feed = 1500.0;
    let lo_feed = 4500.0;
    let annotated = minimal_profile_toolpath(cut_feed, 300.0);
    let result = without_provenance(apply_lead_in_out(
        annotated,
        2.0,
        rs_cam_core::dressup::LeadFeeds {
            lead_in: None,
            lead_out: Some(lo_feed),
            plunge_rate: f64::INFINITY,
        },
        None,
        None,
        rs_cam_core::dressup::LeadScope::EveryPass,
    ))
    .toolpath;

    let lead_out_moves: Vec<_> = result
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadOut)
        .collect();
    assert!(
        !lead_out_moves.is_empty(),
        "expected ≥1 lead-out-tagged move"
    );
    for m in &lead_out_moves {
        match m.move_type {
            MoveType::Linear { feed_rate } => assert!(
                (feed_rate - lo_feed).abs() < 1.0,
                "lead-out feed should be {lo_feed}, got {feed_rate}"
            ),
            _ => panic!("lead-out move should be Linear"),
        }
    }
}

#[test]
fn modulation_skips_lead_in_lead_out_moves() {
    use rs_cam_core::dressup::feed_modulation::{
        ChiploadBand, ModulationContext, ModulationStrategy, PerMoveEngagement,
        adaptive_feed_modulate,
    };
    use rs_cam_core::machine::kinematics::MachineKinematics;

    let cut_feed = 1500.0;
    let li_feed = 500.0;
    let lo_feed = 4500.0;
    let annotated = minimal_profile_toolpath(cut_feed, 300.0);
    let mut tp = without_provenance(apply_lead_in_out(
        annotated,
        2.0,
        rs_cam_core::dressup::LeadFeeds {
            lead_in: Some(li_feed),
            lead_out: Some(lo_feed),
            plunge_rate: f64::INFINITY,
        },
        None,
        None,
        rs_cam_core::dressup::LeadScope::EveryPass,
    ))
    .toolpath;

    // Capture lead-in / lead-out feeds before modulation.
    let pre_lead_in_feeds: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadIn)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .collect();
    let pre_lead_out_feeds: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadOut)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .collect();

    let engagements: Vec<PerMoveEngagement> = (0..tp.moves.len())
        .map(|_| PerMoveEngagement {
            radial_woc_fraction: 0.5,
            axial_doc_fraction: 0.5,
            // T-11: both caps are `None` here, so the depth is never read.
            // `1.0` is what the pre-T-11 `nominal 2.0 x fraction 0.5`
            // returned, kept so this lead-in test cannot shift.
            mean_axial_mm: 1.0,
            thinning_lift: None,
        })
        .collect();
    let kinematics = MachineKinematics::generic_wood_router();
    let band = ChiploadBand::new(0.03, 0.08).unwrap();
    let ctx = ModulationContext {
        spindle_rpm: 18_000.0,
        flute_count: 2,
        cutting_ceiling: cutting_ceiling(5000.0),
        rapid_feed_mm_min: 5000.0,
        chipload_band: Some(band),
        radial_thinning: rs_cam_core::dressup::feed_modulation::RadialThinning::Applied,
        kinematics: &kinematics,
        strategy: ModulationStrategy::ConstrainedMax,
        mode: rs_cam_core::dressup::feed_modulation::ModulationMode::Full,
        feed_scale: 1.0,
        deflection_inputs: None,
        power_inputs: None,
        force_budget_inputs: None,
        sample_engagements: &[],
        nominal_axial_doc_mm: 2.0,
        // Phase 3 (2026-09-07): the operation's plunge rate. The F-040
        // claim is about the INTENT skip, which the geometric plunge guard
        // does not touch — a tagged LeadIn / LeadOut move never reaches it.
        entry_feed: entry_rule_of_plunge(300.0),
    };
    let _ = adaptive_feed_modulate(&mut tp, &engagements, &ctx).unwrap();

    // Post-modulation: lead-in / lead-out feeds untouched.
    let post_lead_in_feeds: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadIn)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .collect();
    let post_lead_out_feeds: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| m.intent == MoveIntent::LeadOut)
        .filter_map(|m| match m.move_type {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => None,
        })
        .collect();

    assert_eq!(
        pre_lead_in_feeds, post_lead_in_feeds,
        "modulator must skip MoveIntent::LeadIn"
    );
    assert_eq!(
        pre_lead_out_feeds, post_lead_out_feeds,
        "modulator must skip MoveIntent::LeadOut"
    );
}

/// F002: a cutting ceiling of `mm_min`, made the one way, by a machine
/// profile whose travel rate and explicit cutting cap are both `mm_min`.
fn cutting_ceiling(mm_min: f64) -> rs_cam_core::machine::CuttingCeilingMmMin {
    rs_cam_core::machine::MachineProfile {
        max_feed_mm_min: mm_min,
        max_cutting_feed_mm_min: Some(mm_min),
        ..rs_cam_core::machine::MachineProfile::default()
    }
    .cutting_ceiling()
}

/// The entry feed rule of a Pocket op with plunge rate `plunge` and no
/// ramp feed (the ramp feed of the rule is then the plunge rate).
fn entry_rule_of_plunge(plunge: f64) -> Option<rs_cam_core::feeds::entry_rule::EntryFeedRule> {
    rs_cam_core::feeds::entry_rule::EntryFeedRule::of_op_for_tests(
        &rs_cam_core::compute::catalog::OperationConfig::Pocket(
            rs_cam_core::compute::operation_configs::PocketConfig {
                feed_rate: None,
                plunge_rate: Some(plunge),
                ramp_feed_rate: None,
                ..rs_cam_core::compute::operation_configs::PocketConfig::default()
            },
        ),
    )
    .ok()
}
