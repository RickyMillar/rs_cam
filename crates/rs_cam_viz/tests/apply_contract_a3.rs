//! A-3/A-4 — the apply contract: characterized, then fixed.
//!
//! The operator's 2026-08-07 feeds/speeds architecture review raised a [high]
//! finding: the Feeds & Speeds *modal* and the properties *panel* were two
//! user-visible "apply the recommendation" surfaces with different validation
//! and different cut-geometry effects. A-3 censused every write path
//! (`planning/review_2026-08-08/APPLY_CONTRACT_CENSUS.md` — 20 paths, 13 GUI
//! apply affordances, 2 validated, 7 bypassing the invariant funnel entirely)
//! and pinned the behaviour with nine characterization tests. Checkpoint I
//! ruled on 2026-08-12; A-4 executed it and **inverted these tests in place**,
//! per I-6. The measured pre-fix numbers stay in the doc comments — they are
//! the permanent reproduction plan §0.1 requires, and the bars A-4 was
//! checked against.
//!
//! What the fix is, in one paragraph. `FeedsExplain` is an infallible chart
//! payload; it was never meant to be a write source, and it has no slot in
//! which to say "this tool cannot run this operation", so every surface
//! holding one could write a recipe the engine had refused. It is now wrapped
//! by `feeds::suggest::FeedsPreview`, which carries the refusal alongside the
//! numbers and hands out an `ApplicableRecommendation` — the sole input to the
//! sole write function, `feeds::suggest::apply` — only when validation
//! succeeded. The six per-field modal Apply buttons were deleted outright
//! (I-1); the batch paths and the explore apply were rerouted through the
//! funnel with explicit `ApplyScope`s and "changes the cut" attribution.
//!
//! Evidence class: controller-level integration, plus two source-level
//! sentries. These drive the production event handlers with a scripted compute
//! backend; they do not render egui. The button → `AppEvent` mapping is
//! therefore read from source (cited at each test) rather than clicked; the
//! rendered surfaces are captured as screenshots in
//! `planning/review_2026-08-08/artifacts/a4/`.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::{AddToolpathArgs, Command, ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::compute::{
    CollisionRequest, ComputeBackend, ComputeLane, ComputeMessage, ComputeRequest,
    GenerationControl, LaneSnapshot, SimulationRequest, ToolpathSubmitOutcome,
};
use rs_cam_viz::controller::AppController;
use rs_cam_viz::ui::AppEvent;

// ── harness ────────────────────────────────────────────────────────────────

/// A compute backend that accepts every submission and returns nothing. The
/// apply handlers only ever mark the toolpath stale; they never wait on a
/// lane, so a lane that is permanently idle is a faithful stand-in.
struct SilentBackend;

impl ComputeBackend for SilentBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        Vec::new()
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> GenerationControl {
        GenerationControl::detached()
    }
}

/// A toolpath of `op_type` bound to tool 1.
fn toolpath(id: usize, op_type: OperationType) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(id),
        name: format!("{op_type:?} fixture"),
        enabled: true,
        // S11: the fixture states the values before S11 (the 3 mm Pocket
        // floor the recipe fingerprint reads).
        operation: rs_cam_core::compute::fixture_values::fixture_op(op_type),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
        model_id: rs_cam_core::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        rest_analysis: Default::default(),
        stock_source: Default::default(),
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        planner_origin: None,
    }
}

/// One toolpath of `op_type` on a default Ø6.35 2-flute flat end mill —
/// `ToolType::EndMill` maps to `ToolGeometryHint::Flat` via
/// `ToolDefinition::to_geometry_hint`.
fn controller_with(op_type: OperationType) -> AppController<SilentBackend> {
    controller_with_config(toolpath(0, op_type))
}

/// The same controller, with the toolpath configuration the caller tuned.
///
/// A test that needs one operation dial set arranges it here, before the
/// session takes the configuration. The apply door is the subject of this
/// file, so the arrangement must not run through it.
fn controller_with_config(config: ToolpathConfig) -> AppController<SilentBackend> {
    let mut controller = AppController::with_backend(SilentBackend);
    let mut builder = ProjectSessionBuilder::new().tool(ToolConfig::test_default(
        ToolId::from_raw(1),
        ToolType::EndMill,
    ));
    let _ = builder.add_toolpath(0, config).expect("add toolpath");
    controller.state.replace_session(builder.build());
    controller
}

/// The id the session actually assigned to toolpath slot `idx`.
fn id_at(controller: &AppController<SilentBackend>, idx: usize) -> rs_cam_core::ToolpathId {
    controller.state.session().toolpath_configs()[idx].id
}

fn tool_of(controller: &AppController<SilentBackend>) -> ToolConfig {
    controller.state.session().tools()[0].clone()
}

fn op_of(controller: &AppController<SilentBackend>) -> OperationConfig {
    controller.state.session().toolpath_configs()[0]
        .operation
        .clone()
}

/// The panel's entry point — `ui/properties/mod.rs:1582`. `Err` here is the
/// refusal the panel renders as `Feeds unavailable: …` in place of the whole
/// feeds card, apply buttons included (`:1603-1646`).
fn panel_recipe(
    controller: &AppController<SilentBackend>,
) -> Result<rs_cam_core::feeds::FeedsResult, rs_cam_core::feeds::FeedsError> {
    let session = controller.state.session();
    let stock = session.stock_config();
    rs_cam_core::feeds::suggest::feeds_result_for_operation(
        &op_of(controller),
        &tool_of(controller),
        &stock.material,
        session.machine(),
        rs_cam_core::feeds::embedded_vendor_lut(),
        session.post_config().spindle_policy(),
    )
}

/// The modal's entry point since A-4 — `ui/feeds/compare.rs::compute_preview`,
/// and the same call the apply handlers make internally
/// (`controller/events/mod.rs::apply_feeds_through_funnel`). Pre-fix this was
/// `feeds_explain_for_operation`, which is infallible and therefore could not
/// tell the modal that the pairing had been refused.
fn modal_preview(
    controller: &AppController<SilentBackend>,
) -> rs_cam_core::feeds::suggest::FeedsPreview {
    let session = controller.state.session();
    let stock = session.stock_config();
    rs_cam_core::feeds::suggest::feeds_preview_for_operation(
        &op_of(controller),
        &tool_of(controller),
        &stock.material,
        session.machine(),
        rs_cam_core::feeds::embedded_vendor_lut(),
        session.post_config().spindle_policy(),
    )
}

/// Production sources these tests make source-level assertions against. Read
/// at compile time, so a reintroduction of a deleted affordance breaks the
/// build of this file rather than sliding past a runtime check.
const UI_MOD_SRC: &str = include_str!("../src/ui/mod.rs");
const COMPARE_SRC: &str = include_str!("../src/ui/components/compare.rs");
/// Every feeds surface, as ONE text.
///
/// DC5a split `ui/feeds_modal.rs` into one file per job under `ui/feeds/`,
/// and moved the project rollup out to `ui/readiness_panel.rs`. The
/// assertions below are about the feeds surface as a whole, and the important
/// one is NEGATIVE — no feeds surface may push a per-field apply — so the
/// scan must cover every file that surface now spans. A constant naming one
/// of them would turn the split into a hole in this contract.
const FEEDS_MODAL_SRCS: [&str; 9] = [
    include_str!("../src/ui/feeds/mod.rs"),
    // P5b (K2b): the envelope plot writes through `ApplyFeedsPick`.
    include_str!("../src/ui/feeds/envelope.rs"),
    // W3k: the chart label tests sit beside the chart.
    include_str!("../src/ui/feeds/explore_tests.rs"),
    include_str!("../src/ui/feeds/vendor.rs"),
    include_str!("../src/ui/feeds/shared.rs"),
    include_str!("../src/ui/feeds/compare.rs"),
    include_str!("../src/ui/feeds/why.rs"),
    include_str!("../src/ui/feeds/explore.rs"),
    // The project rollup left `ui/feeds/` for the Readiness workspace
    // (DC5a). It still writes through the funnel, so the contract still
    // covers it — from where it lives now.
    include_str!("../src/ui/readiness_panel.rs"),
];

/// True when ANY feeds file holds the needle.
fn any_feeds_src(needle: &str) -> bool {
    FEEDS_MODAL_SRCS.iter().any(|s| s.contains(needle))
}
const EVENTS_SRC: &str = include_str!("../src/controller/events/mod.rs");
/// The per-field ⚡ pill and the sites that feed it (G-PILLCLAMP, 2026-09-10).
const VALUE_ROW_SRC: &str = include_str!("../src/ui/components/value_row.rs");
const PILL_BUILDER_SRC: &str = include_str!("../src/ui/properties/pills.rs");
const PILL_SITE_SRCS: [(&str, &str); 6] = [
    (
        "operations/boundary_2d.rs",
        include_str!("../src/ui/properties/operations/boundary_2d.rs"),
    ),
    (
        "operations/surface_3d.rs",
        include_str!("../src/ui/properties/operations/surface_3d.rs"),
    ),
    (
        "operations/finishing.rs",
        include_str!("../src/ui/properties/operations/finishing.rs"),
    ),
    (
        "operations/drill.rs",
        include_str!("../src/ui/properties/operations/drill.rs"),
    ),
    (
        "operations/engrave.rs",
        include_str!("../src/ui/properties/operations/engrave.rs"),
    ),
    (
        "operations/project.rs",
        include_str!("../src/ui/properties/operations/project.rs"),
    ),
];

// ── the two surfaces now agree on a refused pairing ────────────────────────

/// The fixture the whole finding rested on: a flat end mill on a Scallop op.
/// `validate_tool_for_operation` (`feeds/mod.rs:702`) refuses it — a zero tip
/// radius makes the scallop-stepover formula `2·√(2·R·h − h²)` undefined.
///
/// **Pre-fix (measured 2026-08-12):** the panel got
/// `Err(WrongToolForOperation { operation: Scallop, actual_geometry: Flat, … })`
/// and rendered no apply affordance at all, while the modal — reading the
/// infallible `explain` payload — showed feed **2677.07 mm/min**, plunge
/// **793.75**, RPM **10025.5** with live Apply buttons beside them.
///
/// **Post-fix:** the numbers are still shown (Checkpoint I-3 keeps the
/// explanatory job: the modal opens, the charts draw), but the preview yields
/// **nothing writable**. That last assertion is the inversion — it is the
/// structural guarantee, and it is the one that did not exist before.
#[test]
fn panel_and_modal_agree_on_a_refused_pairing() {
    let controller = controller_with(OperationType::Scallop);

    let refusal = panel_recipe(&controller).expect_err(
        "flat end mill on Scallop must be refused by the validated panel path — if this \
         now succeeds the validator changed and the whole fixture needs rebasing",
    );
    assert!(
        matches!(
            refusal,
            rs_cam_core::feeds::FeedsError::WrongToolForOperation { .. }
        ),
        "unexpected refusal kind: {refusal:?}"
    );

    let preview = modal_preview(&controller);
    // The explanation survives — this is I-3, not a silent suppression.
    assert!(
        preview.recommended().feed_rate_mm_min > 0.0,
        "the preview stopped producing numbers on a refused pairing; I-3 requires the \
         charts to keep drawing so the operator can see WHY"
    );
    // …but it is not applicable, and the refusal is legible.
    assert!(
        preview.applicable().is_none(),
        "a refused preview handed out a writable recommendation — the funnel's only \
         structural guarantee has been lost"
    );
    assert!(
        matches!(
            preview.refusal(),
            Some(rs_cam_core::feeds::FeedsError::WrongToolForOperation { .. })
        ),
        "the preview did not carry the panel's refusal: {:?}",
        preview.refusal()
    );
}

/// `⚡ Apply all` (`ui/feeds/compare.rs::draw_apply_column` →
/// `AppEvent::ApplyFeedsAll`) on a pairing the panel refuses.
///
/// **Pre-fix (measured 2026-08-12):** it wrote the refused recipe straight in
/// — feed **1000 → 2677**, plunge **500 → 794**, RPM **None → Some(10026)** —
/// on a toolpath where the panel rendered `Feeds unavailable: …` and offered
/// no button at all.
///
/// **Post-fix:** nothing moves. The modal does not draw the button on a
/// refused pairing (I-3), and if the event arrives anyway — the project state
/// can change under an open modal — the handler refuses and notifies.
#[test]
fn modal_apply_all_refuses_the_pairing_the_panel_refuses() {
    let mut controller = controller_with(OperationType::Scallop);
    assert!(panel_recipe(&controller).is_err(), "fixture precondition");

    let before = op_of(&controller);
    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));
    let after = op_of(&controller);

    assert_eq!(
        before.feed_rate(),
        after.feed_rate(),
        "Apply all wrote feed on a pairing the panel refuses (pre-fix: 1000 → 2677)"
    );
    assert_eq!(
        before.plunge_rate(),
        after.plunge_rate(),
        "Apply all wrote plunge on a refused pairing (pre-fix: 500 → 794)"
    );
    assert_eq!(
        before.spindle_rpm(),
        after.spindle_rpm(),
        "Apply all wrote RPM on a refused pairing (pre-fix: None → Some(10026))"
    );
    // The user is told, rather than left with a button that did nothing.
    assert!(
        controller
            .active_notifications()
            .any(|n| n.message.contains("Feeds not applied")),
        "the refusal was silent — a no-op button is its own defect"
    );
}

/// The six per-field Apply buttons (census rows M1–M6) are **gone**, and their
/// absence is the fix for the sharpest number in the census.
///
/// **Pre-fix (measured 2026-08-12):** `ui/components/compare.rs:139-146`
/// rendered a `small_button("Apply")` in every comparison row, pushing
/// `AppEvent::ApplyFeedsField`, whose handler
/// (`controller/events/mod.rs:796-817`) wrote `explain.recommended.*` directly
/// — no `validate_tool_for_operation`, and none of the passes of
/// `enforce_invariants` (deleted in feeds contract P5)
/// passes: not `clamp_plunge_to_feed`, `clamp_stepover_to_diameter`,
/// `backoff_stepover_for_runtime`, `clamp_dpp_to_rigidity`,
/// `clamp_dpp_to_cutting_length`, `backoff_dpp_for_deflection`,
/// `recalibrate_feed_for_chipload`, nor `round_suggestion_value`. On the
/// Scallop fixture three of five wrote (RPM, Feed, Plunge) and the other two
/// wrote nothing only because `ScallopConfig` carries neither dial — an absent
/// dial, not a guard.
///
/// This test cannot dispatch the event any more, because the event does not
/// exist: that is the strongest form of the assertion and it is enforced by
/// the compiler. What is checked here is that nothing grew back — the enum,
/// the event, the builder and the handler are all absent from the production
/// sources.
#[test]
fn per_field_apply_affordance_no_longer_exists() {
    assert!(
        !UI_MOD_SRC.contains("ApplyFeedsField {\n        toolpath_id"),
        "AppEvent::ApplyFeedsField was reintroduced in ui/mod.rs"
    );
    assert!(
        !UI_MOD_SRC.contains("pub enum FeedsField"),
        "the viz-side FeedsField enum was reintroduced in ui/mod.rs"
    );
    assert!(
        !COMPARE_SRC.contains("small_button(\"Apply\")"),
        "a per-row Apply button was reintroduced in the compare component — it is the \
         affordance that wrote 4.445 mm of DOC where the funnel writes 1.27 mm"
    );
    assert!(
        !any_feeds_src("ApplyFeedsField"),
        "a feeds surface pushes a per-field apply event again"
    );
    assert!(
        !EVENTS_SRC.contains("fn apply_feeds_field"),
        "the per-field apply handler was reintroduced in the controller"
    );
    // And the surviving modal write is the funnel, not a setter.
    assert!(
        EVENTS_SRC.contains("fn apply_feeds_through_funnel"),
        "the funnel entry point is gone — every apply must route through it"
    );
}

/// A refused pairing that *does* carry a cut-geometry dial: `DropCutter` with
/// a scallop-height target on a flat end mill trips the **second** arm of
/// `validate_tool_for_operation` (`feeds/mod.rs:703-704`: family `Parallel`
/// plus `target_scallop_mm.is_some()`), and unlike Scallop it has a real
/// `stepover`.
///
/// **Pre-fix (measured 2026-08-12):** the per-field WOC Apply wrote
/// **1.0 → 0.1905 mm** and `⚡ Apply all` wrote **1.0 → 0.19 mm** — a 5.3×
/// finer raster, i.e. a runtime multiplier, written into the cut geometry of
/// an operation the engine says cannot be run at all.
///
/// **Post-fix:** the per-field button is gone and `⚡ Apply all` refuses, so
/// the cut geometry of a refused pairing is untouchable from the modal.
#[test]
fn refused_pairing_with_a_geometry_dial_takes_no_write() {
    let mut config = toolpath(0, OperationType::DropCutter);
    config.operation.set_scallop_height(0.01);
    let mut controller = controller_with_config(config);

    let refusal = panel_recipe(&controller)
        .expect_err("flat end mill + scallop-target DropCutter must be refused");
    assert!(
        matches!(
            refusal,
            rs_cam_core::feeds::FeedsError::WrongToolForOperation { .. }
        ),
        "unexpected refusal kind: {refusal:?}"
    );

    let before = op_of(&controller);
    assert!(
        before.stepover().is_some(),
        "fixture must carry a stepover dial for this to mean anything"
    );
    assert!(
        modal_preview(&controller).applicable().is_none(),
        "the preview is willing to write to a refused DropCutter"
    );

    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));
    assert_eq!(
        op_of(&controller).stepover(),
        before.stepover(),
        "Apply all rewrote the cut geometry of a refused pairing (pre-fix: 1.0 → 0.19 mm)"
    );
    assert_eq!(
        op_of(&controller).feed_rate(),
        before.feed_rate(),
        "Apply all rewrote the feed of a refused pairing (pre-fix: 1000 → 2450)"
    );
}

// ── the modal and the panel write the same numbers ─────────────────────────

/// Hazard (b) was that the modal's one button moved the cut where the panel's
/// speeds button promised not to, with no way for the user to tell.
///
/// **Pre-fix (measured 2026-08-12), Pocket fixture, one recommendation:**
///
/// | | feed | plunge | RPM | WOC | DOC |
/// |---|---|---|---|---|---|
/// | before | 1000 | 500 | None | 2.0 | 1.5 |
/// | panel `⚡⚡ Apply recommended speeds` | 3000 | 794 | 18000 | 2.0 | 1.5 |
/// | modal `⚡ Apply all` | 3000 | 794 | 18000 | **2.222** | **1.27** |
///
/// **Post-fix:** the numbers are unchanged — Checkpoint I-1 kept the combined
/// apply, it did not neuter it — but the divergence is no longer silent on two
/// counts. The button now reads `⚡ Apply all — changes the cut` and says so
/// again in its tooltip, and the values it writes are asserted here to be
/// **exactly** the panel's speeds-apply plus the panel's cut-geometry apply.
/// One recommendation, one funnel, two spellings of the same result.
///
/// **Feeds contract P5 (K2b, ruling Q4):** `⚡ Apply all` is the apply of
/// the envelope's proposal. The panel row it must equal is the ⚡ dry run of
/// that pick (`preview_field_applies`), the numbers the recommended column
/// prints; the speeds apply still writes no cut.
///
/// The plunge column of that table reads **793** from T-9 (`6a9330dc`)
/// onward, which floors the plunge instead of rounding it to the nearest;
/// `pocket_fixture_recipe_fingerprint_is_unmoved` carries the reason. This
/// test asserts that the two routes AGREE rather than asserting either
/// absolute value, so the change did not reach its assertions.
#[test]
fn modal_apply_all_writes_what_the_panel_writes() {
    let mut controller = controller_with(OperationType::Pocket);
    let recipe = panel_recipe(&controller).expect("flat end mill on Pocket is a valid pairing");
    let before = op_of(&controller);
    assert!(
        before.stepover().is_some() && before.depth_per_pass().is_some(),
        "fixture op must carry both cut-geometry dials"
    );

    // Feeds contract P5 (K2b): the panel's speeds apply writes no cut.
    let tool = tool_of(&controller);
    let session_machine = controller.state.session().machine().clone();
    let session_material = controller.state.session().stock_config().material.clone();
    let pass_role = before.feeds_style().1;
    let mut speeds_op = before.clone();
    let mut speeds_prov = rs_cam_core::feeds::FeedsProvenance::default();
    rs_cam_core::feeds::suggest::apply_speeds_to_op(
        &mut speeds_op,
        &mut speeds_prov,
        &recipe,
        &tool,
        &session_machine,
        &session_material,
        pass_role,
        rs_cam_core::feeds::suggest::SuggestContext::no_project(
            rs_cam_core::feeds::suggest::NoProject::NONE,
        ),
    );
    let speeds_only_woc = speeds_op.stepover();
    let speeds_only_doc = speeds_op.depth_per_pass();
    // The panel's speeds-apply still keeps its own promise.
    assert_eq!(
        speeds_only_woc,
        before.stepover(),
        "the panel's speeds-apply moved WOC — that contract is supposed to be speed-only"
    );
    assert_eq!(
        speeds_only_doc,
        before.depth_per_pass(),
        "the panel's speeds-apply moved DOC — that contract is supposed to be speed-only"
    );
    // The panel's `⚡ Apply all` row: the dry run of the proposal pick, the
    // numbers the recommended column prints (G-RECOMAPPLIED).
    let previews = rs_cam_core::feeds::suggest::preview_field_applies(
        &before,
        &tool,
        &session_machine,
        &session_material,
        rs_cam_core::feeds::embedded_vendor_lut(),
        controller.state.session().post_config().spindle_policy(),
        rs_cam_core::feeds::suggest::SuggestContext::no_project(
            rs_cam_core::feeds::suggest::NoProject::NONE,
        ),
    );
    let mut panel_op = before;
    for field in [
        rs_cam_core::feeds::FeedsField::FeedRate,
        rs_cam_core::feeds::FeedsField::PlungeRate,
        rs_cam_core::feeds::FeedsField::SpindleRpm,
        rs_cam_core::feeds::FeedsField::Stepover,
        rs_cam_core::feeds::FeedsField::DepthPerPass,
    ] {
        if let Some(p) = previews.get(field) {
            let mut scratch = rs_cam_core::feeds::FeedsProvenance::default();
            p.write_to(&mut panel_op, &mut scratch);
        }
    }

    // Modal: `⚡ Apply all` through the real handler.
    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));
    let modal_op = op_of(&controller);

    for (name, a, b) in [
        ("feed", modal_op.feed_rate(), panel_op.feed_rate()),
        ("plunge", modal_op.plunge_rate(), panel_op.plunge_rate()),
    ] {
        assert_eq!(a, b, "{name}: modal {a:?} vs panel {b:?}");
    }
    assert_eq!(modal_op.spindle_rpm(), panel_op.spindle_rpm(), "rpm");
    assert_eq!(modal_op.stepover(), panel_op.stepover(), "woc");
    assert_eq!(modal_op.depth_per_pass(), panel_op.depth_per_pass(), "doc");
    // And the attribution the divergence needed is on the button's face.
    assert!(
        any_feeds_src("⚡ Apply all — changes the cut"),
        "the combined apply lost its 'changes the cut' attribution; it moves DOC/WOC and \
         the operator has to be able to see that before clicking"
    );
}

// ── no surviving path writes the raw preview value ─────────────────────────

/// **Pre-fix (measured 2026-08-12):** `apply_feeds_field` wrote
/// `explain.recommended.*` bit-exactly into the operation — the clean
/// structural proof that no funnel stood between the preview and the write.
/// The same was true of the explore-chart apply, which set feed and RPM with
/// bare setters.
///
/// **Post-fix:** every surviving GUI apply goes through
/// `apply_feeds_through_funnel`, so the written value is the
/// *invariant-resolved, rounded* one. This test asserts the negative directly:
/// after `⚡ Apply all` on the Pocket fixture, the operation's DOC is **not**
/// the raw preview number, and it **is** the funnel's number.
///
/// **Feeds contract P11c (D13 item 6): the fixture states 2.0 mm.** The
/// hobby grade rigidity cap is 0.25 x 6.35 = 1.5875 mm, above the shared
/// fixture's stated 1.5 mm (it was 0.20 x 6.35 = 1.27 mm), so on that
/// fixture no clamp bites and the raw DOC is the funnel's DOC. A stated
/// 2.0 mm is above the cap again, so the funnel lowers it.
#[test]
fn no_apply_path_writes_the_raw_preview_value() {
    let mut config = toolpath(0, OperationType::Pocket);
    let _ = config.operation.set_depth_per_pass(2.0);
    let mut controller = controller_with_config(config);
    let raw = modal_preview(&controller).recommended().clone();

    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));
    let applied = op_of(&controller);

    assert_ne!(
        applied.depth_per_pass(),
        Some(raw.axial_depth_mm),
        "the raw preview DOC ({}) reached the operation — some path is still bypassing \
         the apply funnel",
        raw.axial_depth_mm
    );
    // Feed and WOC agree with the raw value to within rounding; DOC is where
    // the clamp chain bites. Assert the rounding grid rather than equality, so
    // this stays a statement about the funnel and not about one number.
    for (name, applied_v) in [
        ("woc", applied.stepover()),
        ("doc", applied.depth_per_pass()),
    ] {
        let v = applied_v.expect("pocket carries both dials");
        let rounded = rs_cam_core::feeds::suggest::round_suggestion_value(v, 0.001);
        assert!(
            (v - rounded).abs() < 1e-12,
            "applied {name} {v} is not on the funnel's 0.001 mm grid"
        );
    }
    // The controller source no longer contains a direct recommendation write.
    assert!(
        !EVENTS_SRC.contains("set_depth_per_pass(r.axial_depth_mm)"),
        "a direct DOC write from the recommendation was reintroduced"
    );
    assert!(
        !EVENTS_SRC.contains("set_stepover(r.radial_width_mm)"),
        "a direct WOC write from the recommendation was reintroduced"
    );
}

/// **The bar this wave was measured against.** A-3 §3.4 measured the modal's
/// per-field DOC Apply at **4.445 mm** against the panel's `⚡ Apply cut
/// geometry` at **1.27 mm** on the default Ø6.35 2-flute flat end mill in a
/// Pocket op — **3.50×**, the calculator's raw axial recommendation versus
/// what survives `clamp_dpp_to_rigidity`, `clamp_dpp_to_cutting_length` and
/// `backoff_dpp_for_deflection` at 45 mm stickout.
///
/// Checkpoint I's bar 3 is that the gap closes to **1.00×**: the surviving
/// modal write paths produce exactly what the panel produces. The affordance
/// that produced 4.445 no longer exists, so what is checkable — and what is
/// checked here — is that the modal's remaining DOC write is bit-equal to the
/// panel's.
#[test]
fn surviving_apply_paths_produce_the_funnelled_doc_exactly() {
    let mut controller = controller_with(OperationType::Pocket);
    let recipe = panel_recipe(&controller).expect("valid pairing");

    // Feeds contract P5 (K2b): the panel offers the DOC of the proposal
    // pick (the ⚡ pill dry run); `⚡ Apply all` writes it.
    let panel_op = op_of(&controller);
    let tool = tool_of(&controller);
    let machine = controller.state.session().machine().clone();
    let material = controller.state.session().stock_config().material.clone();
    let pill = rs_cam_core::feeds::suggest::preview_field_apply(
        &panel_op,
        &tool,
        &machine,
        &material,
        rs_cam_core::feeds::embedded_vendor_lut(),
        controller.state.session().post_config().spindle_policy(),
        rs_cam_core::feeds::suggest::SuggestContext::no_project(
            rs_cam_core::feeds::suggest::NoProject::NONE,
        ),
        rs_cam_core::feeds::FeedsField::DepthPerPass,
    )
    .expect("the funnel writes DOC on a Pocket");
    let _ = &recipe;

    // Modal: the only DOC write it still has.
    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));

    let modal_doc = op_of(&controller).depth_per_pass().expect("pocket has DOC");
    let panel_doc = pill.value;
    assert_eq!(
        modal_doc.to_bits(),
        panel_doc.to_bits(),
        "modal DOC {modal_doc} mm vs panel DOC {panel_doc} mm — the ratio is {:.3}×, and \
         Checkpoint I's bar 3 is exactly 1.000×",
        modal_doc / panel_doc
    );
}

/// The funnelled counterpart: the panel's geometry apply writes the rounded
/// value. Feeds contract P5 (K2b): the production geometry write is "Apply
/// all" (`AppEvent::ApplyFeedsAll`, the envelope proposal); before P5 this
/// arm ran the retired chain door (`apply_cut_geometry_to_op`).
#[test]
fn panel_cut_geometry_apply_goes_through_the_invariant_funnel() {
    let mut controller = controller_with(OperationType::Pocket);
    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));
    let op = op_of(&controller);

    let dpp = op.depth_per_pass().expect("pocket carries DOC");
    let rounded = rs_cam_core::feeds::suggest::round_suggestion_value(dpp, 0.001);
    assert!(
        (dpp - rounded).abs() < 1e-12,
        "panel-applied DOC {dpp} is not on the funnel's 0.001 mm grid"
    );
}

/// **Checkpoint I bar 2 — the fingerprint that must not move.** A-3 measured
/// the Pocket fixture's applied operating point as
/// **3000 / 794 / 18000 / 2.222 / 1.27** (feed / plunge / RPM / WOC / DOC)
/// through the panel's two buttons. A-4 rewrote the modal and the controller
/// but was forbidden from moving a recipe number; a moved fingerprint is a
/// STOP under plan §0.2, not a re-pin.
///
/// **The plunge moved once, with its cause: 794 → 793 at T-9
/// (`6a9330dc`, 2026-09-18).** `apply_feeds_subset` rounded the feed and the
/// plunge to the NEAREST whole mm/min after every clamp had bound them, so a
/// clamped value shipped up to +0.5 mm/min above the ceiling the clamp exists
/// to enforce. It now FLOORS both, and this fixture's unrounded plunge is
/// 793.75. The pin is re-derived from the fix, not widened to admit two
/// answers: it is still an equality on one value.
/// `arc_fit_disposition_a5` took the same repair on the same cause
/// (881 → 880 and 638 → 637).
///
/// The other four are unmoved, and that is the point of quoting all five: the
/// stepover and the depth keep the nearest rounding — their clamps run below
/// the quantisation — and the feed lands on a whole number, so only the one
/// value the cause touches moved.
///
/// **The feed moved once more, with its cause: 3000 → 4000 at R4 WP3
/// (2026-09-24).** The hidden ×0.75 safety factor left the calculator by the
/// operator's ruling; the machine aggressiveness dial (deleted in D9) was
/// the one margin then, and it scaled the engagement, never the feed. The fixture's feed now lands on
/// the 4000 mm/min cutting ceiling itself (4572 clamped, no factor), and the
/// plunge moved 793 → 1058 with it: the plunge carried the same factor and
/// now ships the material base (ruling Q5; 1058.33 floored). The dial acts
/// through this door too, with one common scale on the engagement: the
/// stepover 2.222 → 1.498 (×0.674) and the depth 1.27 → 0.75 (the same scale,
/// then snapped to the generator's pass staircase). Each moved value is on
/// the Feeds card as a line, per the operator's rule that no calculation is
/// invisible.
///
/// **The RPM and the feed moved with their cause: 18000 → 11248 and 4000 →
/// 3999, ruling R4 Q10 (2026-09-24).** The RPM follows the feed down to hold
/// the chip when the cutting ceiling binds. This fixture is the SOFTWOOD
/// demo pocket on the printed Amana ZrN row, so its calculator feed is
/// about 6400 mm/min at 18000 (0.1778 mm/tooth × 2 flutes): the chip per
/// rev is 4000 / 11248 = 0.3556 mm; the RPM target is floor(4000 / 0.3556)
/// = 11248 (measured); the feed is 0.3556 × 11248, floored to 3999. The
/// advance per tooth stays at the band value. The plunge and the depth do
/// not move; the stepover re-solves at the new RPM to 1.515 (measured; the
/// dial's power term reads the spindle at 11248 rpm).
///
/// **The stepover moved once more, with its cause: 1.515 → 1.525, ruling
/// B6 (2026-09-25).** The dial reads the force line. The Curti line for
/// generic softwood has Ks / F_edge = 12.73 per mm (the retired anchor line
/// had 9.42), so the slope term weighs more against the edge term and the
/// dial's solve lands 0.66 % wider (measured). Feed, plunge, RPM and depth
/// do not move.
///
/// **The plunge moved 1058 → 1999, ruling Q4 (G10, 2026-09-25).** The
/// Ø6.35 2F flat is inside the G10 flat claim (3.0-12.7 mm, 2-3 flutes), so
/// the plunge is floor(feed / 2) = floor(3999 / 2) = 1999.
///
/// **The RPM and the stepover moved with their cause: 11248 -> 15748 and
/// 1.525 -> 1.369, feeds contract P5 (K1/K2, 2026-11-03).** The calculator
/// reads the op's stated cut (`CutSpec::calc_inputs`: stepover 2.0, depth
/// 1.5) in place of the Pocket family default (DOC 4.445). The depth tier
/// of the stated depth is 1.0, so the chip per rev at the cutting ceiling is
/// smaller and the RPM follows the feed down to 15748 only (measured). The
/// chain door's dial re-solves the stepover at the new RPM to 1.369
/// (measured). Feed, plunge and depth do not move. P5 took the chain out of
/// every product door; these two test doors are the chain's own.
///
/// **Feeds contract P5 (K2b, 2026-11-03): the pin moved to the production
/// door.** The five values above were pinned through the chain test doors
/// (speeds, then the chain's geometry). P5 took the chain out of every
/// door, so this arm pins "Apply all" (`AppEvent::ApplyFeedsAll`, the
/// envelope proposal), the path the GUI button runs. The values are the
/// measured output of that door. Feed, plunge and RPM equal the chain
/// pin (3999 / 1999 / 15748). The stepover is the stated 2.0 (the chain's
/// dial gave 1.369; no product door runs the dial). The depth is the
/// proposal snapped once to the pass staircase: 1.0 (the chain gave 0.75).
///
/// **The RPM moved with its cause: 15748 -> 14629, feeds contract P11b
/// (decision L1, 2026-11-05).** The feed is sized so the PEAK chip is the
/// band chip (radial chip thinning, Garr). The stepover 2.0 on the Ø6.35
/// tool gives `cos psi = 1 - 2.0 / 3.175`, a lift of `1 / sin psi` (about
/// 1.08). The feed stays at the 3999 ceiling, so the RPM follows it down to
/// 14629 (measured). Feed, plunge, stepover and depth do not move.
///
/// **The depth moved with its cause: 1.0 -> 1.5, feeds contract P11c (D13
/// item 6, 2026-11-05).** The default rigidity is the hobby grade set, so
/// the cap is 0.25 x 6.35 = 1.5875 mm (it was 0.20 x 6.35 = 1.27 mm, which
/// lowered the stated 1.5 mm and snapped it to 1.0 on the 3 mm floor). The
/// stated 1.5 mm is now inside the cap: the proposal is the stated depth,
/// and two passes of 1.5 reach the 3 mm floor. Feed, plunge, RPM and
/// stepover do not move.
#[test]
fn pocket_fixture_recipe_fingerprint_is_unmoved() {
    /// The measured feed of "Apply all" (mm/min).
    const FP_FEED: f64 = 3999.0;
    /// The plunge without the printed straight limit (mm/min). Feeds contract
    /// P18 (review D14): the plunge reads the feed before the radial
    /// chip-thinning lift. At the 2.0 mm stepover on the 6.35 mm flat,
    /// cos psi = 1 - 2.0 / 3.175 and lift = 1 / sin psi = 1.0764, so
    /// floor(3999 / 1.0764 / 2) = 1857. The test derives it below.
    const FP_FRACTION: f64 = 1857.0;
    /// The plunge that ships (mm/min). Row 17 (2026-12-26): the Sienci
    /// LongMill chart prints 1100 mm/min at 12 000 rpm for a 1/4 in flat bit,
    /// so floor(1100 / 12 000 x 14 629) = 1340, below 1857.
    const FP_PLUNGE: f64 = 1340.0;
    /// The measured RPM.
    const FP_RPM: u32 = 14_629;
    /// The measured stepover (mm).
    const FP_WOC: f64 = 2.0;
    /// The measured depth per pass (mm).
    const FP_DOC: f64 = 1.5;
    let mut controller = controller_with(OperationType::Pocket);
    let id = id_at(&controller, 0);
    controller.handle_internal_event(AppEvent::ApplyFeedsAll(id));
    let op = op_of(&controller);

    assert_eq!(op.feed_rate(), Some(FP_FEED), "feed");
    let lift = rs_cam_core::feeds::geometry::peak_chip_thinning_lift(FP_WOC, 6.35);
    assert!(
        lift > 1.0,
        "non-vacuity: the 2.0 mm stepover lifts the feed"
    );
    assert_eq!(
        FP_FRACTION,
        (FP_FEED / lift / 2.0).floor(),
        "the pinned fraction is floor(F / lift / 2)"
    );
    assert_eq!(
        FP_PLUNGE,
        (1100.0 / 12_000.0 * f64::from(FP_RPM)).floor(),
        "the pinned plunge is the printed advance x rpm"
    );
    const { assert!(FP_PLUNGE < FP_FRACTION, "the printed limit binds") };
    assert_eq!(op.plunge_rate(), Some(FP_PLUNGE), "plunge");
    assert_eq!(op.spindle_rpm(), Some(FP_RPM), "rpm");
    let woc = op.stepover().expect("woc");
    assert!((woc - FP_WOC).abs() < 1e-9, "woc {woc}");
    assert_eq!(op.depth_per_pass(), Some(FP_DOC), "doc");
}

// ── the project batch is allowed to be partial, never quiet ────────────────

/// `⚡⚡ Apply all toolpaths` (`ui/feeds/project.rs`) fans `ApplyFeedsAll` over
/// every enabled toolpath.
///
/// **Pre-fix (measured 2026-08-12):** the loop called the infallible path per
/// id, so a refused pairing sitting anywhere in the project took the write
/// **silently**, inside a batch the user believed they understood — the second
/// toolpath's feed moved 1000 → 2677 with no row-level signal anywhere.
///
/// **Post-fix:** the refused row is skipped, and the batch says which rows it
/// skipped and why. A partial batch is fine; a quiet one is not.
#[test]
fn project_apply_all_skips_a_refused_toolpath_and_reports_it() {
    let mut controller = controller_with(OperationType::Pocket);
    let _ = controller
        .state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(toolpath(1, OperationType::Scallop)),
        }))
        .expect("add second toolpath");

    let before_valid = controller.state.session().toolpath_configs()[0]
        .operation
        .clone();
    let before_refused = controller.state.session().toolpath_configs()[1]
        .operation
        .clone();
    controller.handle_internal_event(AppEvent::ApplyFeedsProject);
    let after_valid = controller.state.session().toolpath_configs()[0]
        .operation
        .clone();
    let after_refused = controller.state.session().toolpath_configs()[1]
        .operation
        .clone();

    assert_eq!(
        before_refused.feed_rate(),
        after_refused.feed_rate(),
        "the project-wide apply wrote to the refused toolpath (pre-fix: 1000 → 2677)"
    );
    // The batch still does its job on the rows it can.
    assert_ne!(
        before_valid.feed_rate(),
        after_valid.feed_rate(),
        "the batch skipped the VALID row too — refusing everything is not the fix"
    );
    let reported = controller
        .active_notifications()
        .any(|n| n.message.contains("skipped") && n.message.contains("Scallop"));
    assert!(
        reported,
        "the batch skipped a row without naming it; messages were {:?}",
        controller
            .active_notifications()
            .map(|n| n.message.clone())
            .collect::<Vec<_>>()
    );
}

// ── the explore apply joins the funnel ─────────────────────────────────────

/// The drag-to-explore apply (census row M8) was the seventh raw write: it set
/// feed and RPM with bare setters, so a feed dragged below the operation's
/// plunge rate left the machine plunging faster than it cut.
///
/// Checkpoint I-1 routed it through the funnel with `ApplyScope::Speeds`. Two
/// properties have to hold together, and this test asserts both: the operator's
/// dragged numbers survive (a funnel that silently re-solves them would be a
/// new defect, not a fix), and the clamps run on top of them.
#[test]
fn explore_apply_takes_the_clamps_but_keeps_the_dragged_point() {
    let mut config = toolpath(0, OperationType::Pocket);
    config.operation.set_plunge_rate(900.0);
    let mut controller = controller_with_config(config);
    let id = id_at(&controller, 0);
    let before_geometry = (
        op_of(&controller).stepover(),
        op_of(&controller).depth_per_pass(),
    );

    controller.handle_internal_event(AppEvent::ApplyFeedsExplore {
        toolpath_id: id,
        feed_mm_min: 120.0,
        rpm: 14_000.0,
    });
    let after = op_of(&controller);

    assert_eq!(
        after.feed_rate(),
        Some(120.0),
        "the dragged feed was re-solved"
    );
    assert_eq!(after.spindle_rpm(), Some(14_000), "the dragged RPM moved");
    // G10 (2026-09-25): the funnel runs the plunge rule again at the
    // dragged feed. Feeds contract P18 (review D14): the rule reads the feed
    // before the radial chip-thinning lift. The kept stepover on the 6.35 mm
    // flat gives the lift (2.0 mm: cos psi = 1 - 2.0 / 3.175, lift = 1.0764),
    // so the Ø6.35 2F flat claim gives floor(120 / 1.0764 / 2) = 55 (it was
    // floor(120 / 2) = 60).
    let woc = before_geometry.0.expect("the pocket keeps a stepover");
    let lift = rs_cam_core::feeds::geometry::peak_chip_thinning_lift(woc, 6.35);
    assert!(lift > 1.0, "non-vacuity: the kept stepover lifts the feed");
    assert_eq!(
        after.plunge_rate(),
        Some((120.0_f64 / lift / 2.0).floor()),
        "plunge is not the G10 flat claim at the dragged feed before the lift \
         (floor(120 / lift / 2)) — pre-fix this left plunge at 900 mm/min under a \
         120 mm/min cut"
    );
    assert_eq!(after.plunge_rate(), Some(55.0), "floor(120 / 1.0764 / 2)");
    assert!(
        after.plunge_rate() <= after.feed_rate(),
        "the plunge {} is above the dragged feed {}",
        after.plunge_rate().expect("S11: the fixture sets it"),
        after.feed_rate().expect("S11: the fixture sets it")
    );
    assert_eq!(
        (after.stepover(), after.depth_per_pass()),
        before_geometry,
        "a Speeds-scoped apply moved the cut geometry"
    );
}

/// The explore apply is an apply, so it answers to the same refusal rule
/// (I-3): on a pairing the panel refuses, the modal draws the refusal in place
/// of the button, and the handler refuses if the event arrives anyway.
#[test]
fn explore_apply_refuses_a_refused_pairing() {
    let mut controller = controller_with(OperationType::Scallop);
    let id = id_at(&controller, 0);
    let before = op_of(&controller);

    controller.handle_internal_event(AppEvent::ApplyFeedsExplore {
        toolpath_id: id,
        feed_mm_min: 2500.0,
        rpm: 20_000.0,
    });
    let after = op_of(&controller);

    assert_eq!(before.feed_rate(), after.feed_rate(), "explore wrote feed");
    assert_eq!(
        before.spindle_rpm(),
        after.spindle_rpm(),
        "explore wrote RPM"
    );
    assert!(
        controller
            .active_notifications()
            .any(|n| n.message.contains("Explored values not applied")),
        "the explore refusal was silent"
    );
}

// ── the agent surface joins the funnel (Checkpoint I-5) ────────────────────

/// `AppController::apply_feeds_recommendation` is what the MCP `apply_feeds`
/// tool calls. A-3 §2f recorded that no MCP tool applied a recommendation at
/// all: the only agent write was `set_toolpath_param`, neither
/// feeds-validated nor invariant-funnelled — an agent had the old modal's
/// contract with none of its preview.
///
/// Feeds contract P5 (K2b, ruling Q4): the public scope is gone. With no
/// pick the apply writes the speeds and must not move the cut. With the
/// proposal pick ("Apply all") it writes the envelope proposal, which never
/// raises a stated value (K2), then the speeds at it.
#[test]
fn agent_apply_honours_its_declared_scope() {
    use rs_cam_core::feeds::envelope::PickRequest;

    let baseline = {
        let controller = controller_with(OperationType::Pocket);
        op_of(&controller)
    };

    let mut speeds = controller_with(OperationType::Pocket);
    let id = id_at(&speeds, 0);
    let _ = speeds
        .apply_feeds_recommendation(id, None)
        .expect("valid pairing");
    let speeds_op = op_of(&speeds);
    assert_ne!(speeds_op.feed_rate(), baseline.feed_rate(), "speeds: feed");
    assert_eq!(
        (speeds_op.stepover(), speeds_op.depth_per_pass()),
        (baseline.stepover(), baseline.depth_per_pass()),
        "an apply with no pick changed the cut — the tool's central promise"
    );

    let mut both = controller_with(OperationType::Pocket);
    let id = id_at(&both, 0);
    let _ = both
        .apply_feeds_recommendation(id, Some(PickRequest::Proposal))
        .expect("valid pairing");
    let both_op = op_of(&both);
    assert_ne!(both_op.feed_rate(), baseline.feed_rate(), "proposal: feed");
    let dpp = both_op.depth_per_pass().expect("a pocket holds a DOC");
    let stated_dpp = baseline.depth_per_pass().expect("a pocket holds a DOC");
    assert!(
        dpp <= stated_dpp + 1e-9,
        "the proposal raised the DOC: {stated_dpp} -> {dpp}"
    );
    let so = both_op.stepover().expect("a pocket holds a stepover");
    let stated_so = baseline.stepover().expect("a pocket holds a stepover");
    assert!(
        so <= stated_so + 1e-9,
        "the proposal raised the stepover: {stated_so} -> {so}"
    );
}

/// The agent gets the refusal as an `Err` carrying the engine's own words —
/// never as a successful no-op. An agent that cannot tell "applied" from
/// "declined" will re-simulate and conclude the recommendation did nothing.
#[test]
fn agent_apply_returns_the_refusal_rather_than_a_silent_no_op() {
    use rs_cam_core::feeds::envelope::PickRequest;

    let mut controller = controller_with(OperationType::Scallop);
    let id = id_at(&controller, 0);
    let before = op_of(&controller);
    let err = controller
        .apply_feeds_recommendation(id, Some(PickRequest::Proposal))
        .expect_err("a flat end mill on Scallop must be refused for an agent too");
    assert!(
        err.to_lowercase().contains("scallop") || err.to_lowercase().contains("tool"),
        "the refusal text does not say what is wrong: {err}"
    );
    assert_eq!(
        op_of(&controller).feed_rate(),
        before.feed_rate(),
        "the agent path wrote despite refusing"
    );
}

// ── the per-field ⚡ pill joins the funnel (G-PILLCLAMP, 2026-09-10) ────────

/// UX-R03-014. The one per-field affordance Checkpoint I-1 left standing was
/// the inline ⚡ pill (`ValueRow::suggest`, fed by `dv_pill` on the Geometry
/// tab and directly on the Feeds tab). It wrote
/// `round_suggestion_value(result.axial_depth_mm, 0.001)` — the raw calculator
/// value the deleted modal buttons wrote, on a different widget. On this
/// fixture (default Ø6.35 flat end mill, Pocket) that is **4.445 mm** where
/// the panel's `⚡ Apply cut geometry` writes **1.27 mm**: the exact number
/// the census measured for the deleted buttons, still reachable in one click.
///
/// Post-fix the pill reads `feeds::suggest::preview_field_applies`, a dry run
/// of the funnel, and writes that value verbatim. Asserted here against the
/// panel's own apply, bit for bit, on the census fixture. The demo-pocket
/// (Ø6) numbers are pinned core-side in
/// `pill_writes_clamped_value_g_pillclamp.rs`.
#[test]
fn per_field_pill_offers_the_funnelled_doc_exactly() {
    let controller = controller_with(OperationType::Pocket);
    let recipe = panel_recipe(&controller).expect("valid pairing");
    let op = op_of(&controller);
    let tool = tool_of(&controller);
    let machine = controller.state.session().machine().clone();
    let material = controller.state.session().stock_config().material.clone();
    let pass_role = op.feeds_style().1;

    // Feeds contract P5 (K2b): the panel's `⚡ Apply all` picks the
    // envelope proposal through the funnel; the pill is its dry run.
    let mut panel = controller_with(OperationType::Pocket);
    let id = id_at(&panel, 0);
    let _ = panel
        .apply_feeds_recommendation(
            id,
            Some(rs_cam_core::feeds::envelope::PickRequest::Proposal),
        )
        .expect("valid pairing");
    let panel_op = op_of(&panel);
    let panel_prov = panel.state.session().toolpath_configs()[0]
        .feeds_provenance
        .clone();
    let panel_doc = panel_op.depth_per_pass().expect("pocket has DOC");
    let _ = (&machine, &material, pass_role);

    let pill = rs_cam_core::feeds::suggest::preview_field_apply(
        &op,
        &tool,
        &machine,
        &material,
        rs_cam_core::feeds::embedded_vendor_lut(),
        controller.state.session().post_config().spindle_policy(),
        rs_cam_core::feeds::suggest::SuggestContext::no_project(
            rs_cam_core::feeds::suggest::NoProject::NONE,
        ),
        rs_cam_core::feeds::FeedsField::DepthPerPass,
    )
    .expect("the funnel writes DOC on a Pocket");

    assert_eq!(
        pill.value.to_bits(),
        panel_doc.to_bits(),
        "pill DOC {} mm vs panel DOC {panel_doc} mm — {:.3}×; the bar is 1.000×",
        pill.value,
        pill.value / panel_doc
    );
    // P5 (K2): the calculator reads the stated DOC, so the raw value is
    // the stated one; the pill never offers more than it.
    let stated = op.depth_per_pass().expect("pocket has DOC");
    assert!(
        pill.value <= stated + 1e-9,
        "the pill offers {} mm over the stated DOC {stated} mm (raw calculator {} mm)",
        pill.value,
        recipe.axial_depth_mm
    );
    assert_eq!(
        Some(&pill.provenance),
        panel_prov.depth_per_pass.as_ref(),
        "the pill's stamp is not the recommendation's"
    );
}

/// Source-level: no pill site hands the raw `FeedsResult` numbers to the
/// pill any more, and the pill itself no longer re-rounds what it is given
/// (the funnel's clamp output is not on the rounding grid — 0.20 × 6.0 is
/// 1.2000000000000002 — so a re-round would move the write off Apply's).
#[test]
fn no_pill_site_feeds_the_raw_recommendation_to_the_pill() {
    for (name, src) in PILL_SITE_SRCS {
        for raw in [
            "r.axial_depth_mm, &r.chipload_source",
            "r.radial_width_mm, &r.chipload_source",
            "r.feed_rate_mm_min, &r.chipload_source",
            "Option<&FeedsResult>",
        ] {
            assert!(
                !src.contains(raw),
                "{name} hands the raw recommendation to a pill again: `{raw}`"
            );
        }
        // Every draw fn that takes suggestions takes the funnel-backed kind.
        if src.contains("dv_pill(") {
            assert!(
                src.contains("PillSuggestions"),
                "{name} draws a pill without the funnel-backed PillSuggestions"
            );
        }
    }
    assert!(
        PILL_BUILDER_SRC.contains("preview_field_applies("),
        "the Geometry pill builder no longer dry-runs the funnel"
    );
    assert!(
        !VALUE_ROW_SRC.contains("round_suggestion_value("),
        "ValueRow re-rounds the suggestion on click; it must write the funnel value verbatim"
    );
    assert!(
        VALUE_ROW_SRC.contains("*self.value = s.recommended;"),
        "ValueRow no longer writes the suggestion verbatim"
    );
}
