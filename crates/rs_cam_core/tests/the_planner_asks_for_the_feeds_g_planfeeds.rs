//! G-PLANFEEDS — the multi-tool planner asks for the feeds of each tier
//! (operator ruling 2026-12-06: "The planner should ask if we take Suggest
//! or set ourselves").
//!
//! Three claims:
//!
//! 1. A plan with no `tier_feeds` refuses with the rule text and adds no op.
//!    A `Set` with a feed or an RPM that is not a positive number refuses
//!    too. No answer is pre-selected (no underived defaults).
//! 2. `Set` puts the stated feed and RPM on the emitted op, with the
//!    `Manual` stamp of a hand edit. The lineage shows the two values as
//!    stated by the operator.
//! 3. `Suggest` keeps the Suggest feeds: a `Suggest` tier is the same op as
//!    the same tier of an all-Suggest plan.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::session::plan_multitool;
use common::tools::ball_tool_config;
use rs_cam_core::feeds::ProvenanceSource;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::multitool::{MultitoolPlanSpec, TIER_FEEDS_RULE, TierFeeds};
use rs_cam_core::session::{ProjectSession, ProjectSessionBuilder, SessionError};
use rs_cam_core::trace::lineage::{STEP_STATED_BY_OPERATOR, StepQuantity, current_steps};

/// The stated feed (mm/min) of the `Set` tier. The wanaka R1 finish op.
const SET_FEED_MM_MIN: f64 = 3657.0;
/// The stated spindle speed (RPM) of the `Set` tier. The wanaka R1 finish op.
const SET_RPM: u32 = 24_000;

/// A shallow dome on a plate. Nothing here generates.
fn dome() -> TriangleMesh {
    common::meshes::height_field(8.0, 0.5, |x, y| {
        let r_sq = x * x + y * y;
        (25.0 - r_sq).max(0.0).sqrt() - 5.0
    })
}

/// One mesh model and a Ø4 / Ø3 ball pair.
fn session_with_ladder() -> (ProjectSession, usize, usize, usize) {
    let mut builder = ProjectSessionBuilder::new();
    builder = builder.stock(common::session::stock_over(9.0, 12.0));
    let coarse_idx = builder.add_tool(ball_tool_config(4.0));
    let fine_idx = builder.add_tool(ball_tool_config(3.0));
    let coarse_id = builder.tools()[coarse_idx].id.raw();
    let fine_id = builder.tools()[fine_idx].id.raw();
    let model_id = builder.add_model(common::session::mesh_model(dome(), "dome"));
    (builder.build(), coarse_id, fine_id, model_id.raw())
}

fn spec(
    coarse_id: usize,
    fine_id: usize,
    model_id: usize,
    feeds: Vec<TierFeeds>,
) -> MultitoolPlanSpec {
    MultitoolPlanSpec {
        setup_index: 0,
        model_id: rs_cam_core::ids::ModelId::from_raw(model_id),
        tool_ids: vec![
            rs_cam_core::ids::ToolId::from_raw(coarse_id),
            rs_cam_core::ids::ToolId::from_raw(fine_id),
        ],
        tier_feeds: feeds,
        ..MultitoolPlanSpec::default()
    }
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn assert_refuses_with_the_rule(session: &mut ProjectSession, spec: &MultitoolPlanSpec) {
    let err = plan_multitool(session, spec).expect_err("the plan must refuse");
    match err {
        SessionError::InvalidParam(msg) => {
            assert!(
                msg.contains(TIER_FEEDS_RULE),
                "the refusal names the rule: {msg}"
            );
        }
        other => panic!("expected InvalidParam, got {other:?}"),
    }
    assert_eq!(session.toolpath_count(), 0, "a refusal adds no op");
}

/// Claim 1.
#[test]
fn a_plan_with_no_tier_feeds_refuses_and_adds_no_op() {
    let (mut session, coarse_id, fine_id, model_id) = session_with_ladder();
    assert_refuses_with_the_rule(
        &mut session,
        &spec(coarse_id, fine_id, model_id, Vec::new()),
    );
    // One entry for a two-tier ladder.
    assert_refuses_with_the_rule(
        &mut session,
        &spec(coarse_id, fine_id, model_id, vec![TierFeeds::Suggest]),
    );
    // A Set with a feed or an RPM that is not a positive number.
    for bad in [
        TierFeeds::Set {
            feed_rate_mm_min: 0.0,
            spindle_rpm: SET_RPM,
        },
        TierFeeds::Set {
            feed_rate_mm_min: f64::NAN,
            spindle_rpm: SET_RPM,
        },
        TierFeeds::Set {
            feed_rate_mm_min: SET_FEED_MM_MIN,
            spindle_rpm: 0,
        },
    ] {
        assert_refuses_with_the_rule(
            &mut session,
            &spec(coarse_id, fine_id, model_id, vec![TierFeeds::Suggest, bad]),
        );
    }
}

/// Claims 2 and 3.
#[test]
fn set_writes_the_stated_feeds_and_suggest_keeps_the_suggest_feeds() {
    let (mut all_suggest, coarse_id, fine_id, model_id) = session_with_ladder();
    plan_multitool(
        &mut all_suggest,
        &spec(coarse_id, fine_id, model_id, vec![TierFeeds::Suggest; 2]),
    )
    .expect("an all-Suggest plan emits");

    let (mut mixed, coarse_id, fine_id, model_id) = session_with_ladder();
    plan_multitool(
        &mut mixed,
        &spec(
            coarse_id,
            fine_id,
            model_id,
            vec![
                TierFeeds::Suggest,
                TierFeeds::Set {
                    feed_rate_mm_min: SET_FEED_MM_MIN,
                    spindle_rpm: SET_RPM,
                },
            ],
        ),
    )
    .expect("a mixed plan emits");

    let reference = all_suggest.toolpath_configs();
    let tcs = mixed.toolpath_configs();
    assert_eq!(tcs.len(), 2);

    // Claim 3: the Suggest tier is the all-Suggest tier.
    assert_eq!(
        tcs[0].operation.feed_rate(),
        reference[0].operation.feed_rate()
    );
    assert_eq!(
        tcs[0].operation.spindle_rpm(),
        reference[0].operation.spindle_rpm()
    );
    assert_eq!(
        tcs[0].operation.plunge_rate(),
        reference[0].operation.plunge_rate()
    );
    assert_eq!(tcs[0].feeds_provenance, reference[0].feeds_provenance);
    let suggested = tcs[0]
        .feeds_provenance
        .feed_rate
        .as_ref()
        .expect("Suggest stamps the feed of a Suggest tier");
    assert!(suggested.is_suggested(), "{suggested:?}");

    // Claim 2: the Set tier carries the stated feed and RPM.
    let set = &tcs[1];
    assert_eq!(set.operation.feed_rate(), Some(SET_FEED_MM_MIN));
    assert_eq!(set.operation.spindle_rpm(), Some(SET_RPM));
    for (name, stamp) in [
        ("feed", set.feeds_provenance.feed_rate.as_ref()),
        ("rpm", set.feeds_provenance.spindle_rpm.as_ref()),
    ] {
        let stamp = stamp.unwrap_or_else(|| panic!("the stated {name} carries a stamp"));
        assert_eq!(stamp.source, ProvenanceSource::Manual, "{name}: {stamp:?}");
    }
    // Suggest still fills the other rates of a Set tier.
    assert_eq!(
        set.operation.plunge_rate(),
        reference[1].operation.plunge_rate(),
        "the plunge of a Set tier is the Suggest plunge"
    );
    assert_eq!(
        set.feeds_provenance.plunge_rate,
        reference[1].feeds_provenance.plunge_rate
    );

    // The lineage shows the stated values as the operator's.
    let steps = current_steps(
        set.feeds_provenance.steps.as_slice(),
        &set.operation,
        &set.feeds_provenance,
    );
    for q in [StepQuantity::Feed, StepQuantity::Rpm] {
        let last = steps
            .iter()
            .rev()
            .find(|r| r.quantity == q)
            .unwrap_or_else(|| panic!("Suggest records a {q:?} step"));
        assert_eq!(last.step, STEP_STATED_BY_OPERATOR, "{q:?}: {last:?}");
    }
}
