//! A/M9 sentry — standing material must have a diagnostic CHANNEL, not a
//! `tracing::warn!` nobody installs a subscriber for.
//!
//! Background (`planning/review_2026-07-29/TECH_DEBT_RESEARCH_AND_FIX_PLAN.md`
//! §A/M9; `MEASUREMENT_DOMAINS.md` rows 37-42 and X-19): the scallop ring
//! cascade has always measured the region interior it failed to reach
//! (`ScallopReport::uncut_core_mm2`), and `f9b54b9` carried that figure to
//! `ToolpathStats` plus the `geom.standing_material` diagnostic. Two gaps
//! remained, and this file pins both shut:
//!
//! 1. `narrate_toolpath` — the agent-facing surface — never mentioned it, so
//!    an agent narrating a truncated cascade saw nothing at all.
//! 2. `ToolpathStats::truncated_core_mm2` was a bare `f64` whose `0.0`
//!    meant BOTH "a cascade ran and left nothing" and "no cascade ran, so
//!    nothing was measured" (X-19, the silent-zero trap). Any "% left
//!    standing" a reader built on the second case was unfounded.
//!
//! Everything here runs the REAL production path — `ProjectSession::
//! generate_toolpath`, the entry point the GUI worker and the CLI share.
//!
//! G-RINGLIMIT (operator ruling 2026-12-07): a truncated cascade now
//! REFUSES (`OperationError::RingLimit`); it no longer gives a result. On a
//! result the cascade's figure is always a measured zero, and the "not
//! measured" half (X-19) stays as it was.
//!
//! G-RINGBUDGET (2026-12-21): the ring limit is a bound, so the corrugation
//! that this file truncated no longer truncates. Its relief case moved to
//! `a_relief_scallop_cascade_ends_inside_its_ring_bound_g_ringbudget`; the
//! refusal and its text to `a_truncated_scallop_cascade_refuses_g_ringlimit`.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::session::{
    generate, mesh_model, polygon_model, single_op_session, square_polygon, stock_over,
};
use common::tools::{ball_tool_config, endmill_tool_config, tapered_ball_tool_config};

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{PocketConfig, PocketPattern, ScallopConfig};
use rs_cam_core::compute::tool_config::ToolConfig;
use rs_cam_core::diagnostics::{Diagnostic, ids};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::mesh::make_test_flat;
use rs_cam_core::session::ProjectSession;

// ── Fixtures ────────────────────────────────────────────────────────────
//
// C6: the tools, the corrugation, the model/stock wrappers and the one-op
// session builder this file invented now live in `tests/common/` — this file
// was the accidental template every later wave copied, so it is the one that
// had to prove the shared version is the same fixture. The corrugation is
// pinned bit-for-bit against this file's original generator by
// `common_fixtures_smoke_c6::sawtooth_plate_reproduces_its_donor`.

fn ball_tool() -> ToolConfig {
    ball_tool_config(3.0)
}

/// Tapered ball: the class where `radius()` (shank) and `cusp_radius()`
/// (tip sphere) diverge. Used on the CONTROL fixture — the cheap half of
/// the ball/tapered pair — to prove the channel is wired for it too.
fn tapered_ball_tool() -> ToolConfig {
    tapered_ball_tool_config(1.0, 10.0, 6.0)
}

fn scallop_op(scallop_height: f64) -> OperationConfig {
    OperationConfig::Scallop(ScallopConfig {
        scallop_height,
        tolerance: 0.1,
        ..ScallopConfig::default()
    })
}

/// Control: the same operation on flat ground, where the cascade collapses
/// well inside its cap. Cheap, and the other half of the X-19 distinction.
fn collapsing_cascade_session(tool: ToolConfig) -> ProjectSession {
    single_op_session(
        stock_over(25.0, 1.0),
        tool,
        mesh_model(make_test_flat(50.0), "plate"),
        "Scallop",
        scallop_op(0.1),
    )
}

/// Control: an operation family that runs no ring cascade at all, so the
/// measure does not exist for it.
fn no_cascade_session() -> ProjectSession {
    let op = OperationConfig::Pocket(PocketConfig {
        ramp_feed_rate: None,
        stepover: Some(2.0),
        floor: rs_cam_core::compute::floor::Floor::top(2.0),
        depth_per_pass: Some(2.0),
        feed_rate: Some(800.0),
        plunge_rate: Some(400.0),
        climb: true,
        pattern: PocketPattern::Contour,
        angle: 0.0,
        finishing_passes: 0,
        spindle_rpm: Some(18_000),
        region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
        selection: rs_cam_core::selection::Selection::drawing(),
        open_paths: rs_cam_core::compute::operation_configs::OpenPaths::Skip,
        cut_past_open_sides: false,
    });
    single_op_session(
        stock_over(15.0, 10.0),
        endmill_tool_config(3.0),
        polygon_model(vec![square_polygon(10.0)], "square"),
        "Pocket",
        op,
    )
}

fn measured(session: &ProjectSession) -> Option<f64> {
    session
        .result_at(0)
        .expect("generated result")
        .stats
        .truncated_core_mm2
}

fn standing_diagnostic(diags: &[Diagnostic]) -> Option<&Diagnostic> {
    diags
        .iter()
        .find(|d| d.id.as_str() == ids::GEOM_STANDING_MATERIAL)
}

// ── Acceptance ──────────────────────────────────────────────────────────

/// X-19, half one: `Some(0.0)` means "measured, nothing standing". A
/// cascade that collapses inside its cap raises no diagnostic and narrates
/// as a measured none — not as silence.
#[test]
fn collapsing_cascade_reports_a_measured_zero() {
    let mut session = collapsing_cascade_session(ball_tool());
    generate(&mut session, 0);

    assert_eq!(
        measured(&session),
        Some(0.0),
        "a collapsing cascade MEASURED zero; `None` would claim it was never measured"
    );

    let narration = session.narrate_toolpath(0).expect("narrate");
    assert!(
        narration.contains("Standing material: none"),
        "a measured zero must read as a measurement:\n{narration}"
    );
    assert!(
        standing_diagnostic(
            &session
                .diagnose_toolpath_with_trace(0, None)
                .expect("diagnose")
        )
        .is_none(),
        "nothing is standing — the list stays quiet"
    );
}

/// The tapered-ball control. Cheap half of the ball/tapered pair: the tool
/// class whose cusp and envelope radii diverge must reach the same channel.
#[test]
fn tapered_ball_reaches_the_same_channel() {
    let mut session = collapsing_cascade_session(tapered_ball_tool());
    generate(&mut session, 0);

    assert_eq!(
        measured(&session),
        Some(0.0),
        "the tapered cascade ran and measured — the channel is not ball-only"
    );
    assert!(
        session
            .narrate_toolpath(0)
            .expect("narrate")
            .contains("Standing material: none")
    );
}

/// X-19, half two: an operation with no ring cascade reports `None` (not
/// measured), never `0.0`. Any ratio built on the latter is unfounded, and
/// narration must say so out loud rather than omitting the line.
#[test]
fn operation_without_a_cascade_reports_not_measured() {
    let mut session = no_cascade_session();
    generate(&mut session, 0);

    assert_eq!(
        measured(&session),
        None,
        "a pocket runs no ring cascade — the measure does not exist for it"
    );

    let narration = session.narrate_toolpath(0).expect("narrate");
    assert!(
        narration.contains("Standing material: not measured"),
        "narration must say the measure is absent rather than imply zero:\n{narration}"
    );
    assert!(
        standing_diagnostic(
            &session
                .diagnose_toolpath_with_trace(0, None)
                .expect("diagnose")
        )
        .is_none(),
        "an unmeasured cascade is not a defect claim"
    );

    let project = session.diagnostics();
    assert!(
        project
            .per_toolpath
            .iter()
            .all(|t| t.truncated_core_mm2.is_none()),
        "the MCP summary must serialise `null`, not 0.0, for an unmeasured op"
    );
}

// ── Wave 16 / Checkpoint E ──────────────────────────────────────────────

/// A6, closed by L5 — the wire now carries one name.
///
/// `ToolpathStats::standing_material_mm2` became `truncated_core_mm2` on
/// 2026-08-04 because the old name asserted the M4 oracle's *standing*
/// ("reached, left high") for a number that measures its *untouched*
/// ("never reached"). A6 kept the old key beside the new one so a reader
/// could migrate. L5 (2026-09-17) retired the duplicate: a reader who
/// trusted the old NAME read the wrong quantity, which is the defect the
/// rename was for.
///
/// `ToolpathStats` has never been serde, and every wire that carries the
/// value is `Serialize`-only, so the migration mechanism the ruling names —
/// `#[serde(alias)]` — runs on the CONSUMER side. A reader that adopts the
/// alias parses an old document AND the current wire into the new field
/// name. Before L5 it could not do the second: both keys arrived and serde
/// rejected the duplicate.
///
/// Gate, not characterisation. Fixed: the collapsing-cascade fixture and its
/// measured zero. Domain: XY-projected mm², generation stage.
#[test]
fn the_old_key_still_loads_and_the_wire_emits_one_name() {
    #[derive(serde::Deserialize)]
    struct LegacyReader {
        /// Exactly the migration a consumer performs.
        #[serde(alias = "standing_material_mm2")]
        truncated_core_mm2: Option<f64>,
    }

    // G-RINGLIMIT: a truncated cascade refuses, so the measured value on a
    // result is the collapsing cascade's measured zero.
    let mut session = collapsing_cascade_session(ball_tool());
    generate(&mut session, 0);
    let area = measured(&session).expect("a cascade measured its residual");

    // 1. A pre-rename document — only the old key exists — loads into the
    //    new name. This is the "old projects load" half of the ruling.
    //
    //    A hand-written literal, not the measured area: what is under test is
    //    the KEY mapping, and routing a 17-significant-digit `f64` out through
    //    JSON and back tests the parser's last ULP instead (it moved one, the
    //    first time this was written that way).
    let parsed: LegacyReader = serde_json::from_str(r#"{"standing_material_mm2": 13.75}"#)
        .expect("old key must still load");
    assert_eq!(
        parsed.truncated_core_mm2,
        Some(13.75),
        "a document written before the rename must deserialize unchanged"
    );

    // 2. The live wire emits ONE key, the honest one. L5 deleted the
    //    duplicate, so a reader cannot pick up the wrong quantity by
    //    trusting a name that says *standing*.
    let project = session.diagnostics();
    let summary = project
        .per_toolpath
        .iter()
        .find(|t| t.toolpath_id == ToolpathId::from_raw(0))
        .expect("per-toolpath summary");
    let json = serde_json::to_value(summary).expect("summary serialises");
    assert_eq!(
        json.get("truncated_core_mm2").and_then(|v| v.as_f64()),
        Some(area),
        "the new key must carry the measurement:\n{json}"
    );
    assert!(
        json.get("standing_material_mm2").is_none(),
        "L5 retired the pre-rename key; a name that says *standing* must \
         not carry the untouched core:\n{json}"
    );

    // 3. The payoff of (2): one alias reader now serves BOTH an old
    //    document and the current wire. While the wire carried both keys
    //    the same field arrived twice and serde rejected it.
    let via_alias: LegacyReader =
        serde_json::from_value(json).expect("one alias reader must serve both shapes");
    assert_eq!(
        via_alias.truncated_core_mm2,
        Some(area),
        "the alias reader must read the current wire into the new name"
    );
}
