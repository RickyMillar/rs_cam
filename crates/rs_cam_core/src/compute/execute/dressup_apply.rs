//! The dressup pipeline that runs after an operation generates.
//!
//! [`apply_dressups`] drives entry moves, leads, arc fitting, conditioning and
//! feed optimisation; the generic rest analysis attaches its findings on the
//! same pass. Split out of `compute/execute.rs` (P4). F128: the run order is
//! [`DRESSUP_PIPELINE`], one [`DressupStep`] per position and one function
//! per step.
//!
//! # G-WANAKA-DRILL-RAMP: a drill cycle takes no entry dressup
//!
//! G-WANAKA-DRILL-RAMP (2026-08-19, severity high): auto-applied
//! dressups gave both of wanaka200's drill cycles `entry_style = ramp`,
//! and `apply_entry` duly rewrote every peck descent as a ramp — the
//! emitted pin-drill motion moved 19 mm laterally on its way down
//! (`G1 X15.708 Y16.271 Z28.000` then `G1 X2.500 Y2.500 Z27.000` for a
//! pin at X2.5 Y2.5). A ramped alignment-pin hole is an oval slot,
//! which destroys the flip registration that is the op's entire
//! purpose. Nothing flagged it; it was found by reading the G-code.
//!
//! The premise `apply_entry` is built on is that a straight plunge is a
//! bad way to ENTER a cut. For a drill cycle the vertical descent IS
//! the cut — end-cutting, which is exactly what a drill bit is for — so
//! there is no ramped form of it to prefer. The dressup is dropped
//! in the pipeline (`PipelineRun::effective_entry_style`), at the one place
//! it is applied, rather than corrected in the
//! config: `DressupConfig::normalize_for_op` already promises this for
//! `Drill` (K4: `EntryContract::DescentIsCut`) and the ramp reached the machine anyway,
//! because `ProjectSession::add_toolpath` takes a fully-built
//! `ToolpathConfig` and normalizes nothing. A guarantee that only holds
//! when someone remembers to route through the right setter is not a
//! guarantee.
//!
//! **Stripped, not refused.** A refusal would fire on the product's own
//! defaults — `AlignmentPinDrill` carries `LeadLinkPolicy::AS_CONFIGURED`
//! and the Roughing role's `Ramp`, so every freshly-added pin drill
//! would stop generating — and it would buy nothing: the dressup is a
//! request to REWRITE the emitted geometry, so declining it leaves the
//! commanded cycle whole and correct. Refusal is for the case where the
//! engine cannot produce the commanded geometry at all.
//!
//! The predicate is the toolpath's own `MoveIntent::Drilling`, the same
//! one `session::compute` uses to decide a result is a drill cycle.
//! Only `drill.rs` emits it, and it tags every fed descent of all four
//! cycles, so no drill-family plunge escapes and no milling op is
//! caught. A future generator that mixed drilling and milling in one
//! toolpath would lose entry styling for the whole op — none does, and
//! `narrate.rs` already names that hypothetical as the thing to watch.

use crate::compute::catalog::{EntryContract, OperationTransformCapabilities};
use crate::compute::config::{DressupConfig, DressupEntryStyle};
use crate::feeds::entry_rule::ResolvedEntry;
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::tool::{MillingCutter, ToolDefinition};
use crate::trace::debug_trace::{DebugSpanKind, ToolpathDebugContext};
use crate::trace::semantic_trace::{
    SemanticKey, ToolpathSemanticContext, ToolpathSemanticKind, ToolpathSemanticScope,
};
use crate::trace::toolpath_spans::AnnotatedToolpath;
use crate::trace::transform_provenance::{ReconcileSet, Transformed};

use super::{GeneratedToolpath, GenerationFindings};

/// THE map from the `rest_analysis` dials to the rest detector's params.
/// The generic rest analysis below and the Unified Finish claims pipeline
/// (`finish_3d.rs`) both read it.
///
/// - `cell_mm`, `min_valley_depth` and `region_margin_mm` are the dials.
/// - `num_offset_passes_cap` is the dial, else the detector default.
/// - `offset_stepover_mm` is the detector default. The generic stage sets
///   its own routing stepover; Unified Finish routes on its own fan.
/// - `min_cut_length` has no dial: the detector default.
pub(super) fn rest_field_params(
    cfg: &crate::compute::config::RestAnalysisConfig,
) -> crate::surface::rest_field::RestFieldParams {
    let defaults = crate::surface::rest_field::RestFieldParams::default();
    crate::surface::rest_field::RestFieldParams {
        cell_mm: cfg.cell_mm,
        min_valley_depth: cfg.min_valley_depth,
        region_margin_mm: cfg.region_margin_mm,
        num_offset_passes_cap: cfg
            .num_offset_passes
            .unwrap_or(defaults.num_offset_passes_cap),
        ..defaults
    }
}

/// P2.5: shared rest-analysis attach for any operation family. Runs the same
/// rest-depth detector `pencil::rest_depth_arm` uses
/// (`rest_field::detect_rest_valleys`), with THIS toolpath's own tool as the
/// fine cutter, and attaches `rest_grid` / `rest_regions` to `generated` —
/// no centerline toolpath is emitted, only the analysis artifacts. The rest
/// detector stage (`finish::rest_detector`, W6.4.1) resolves the reference:
/// the actual machined stock (`rest_reference`: the territory's stock after
/// the shared W2.1 guard, W6.2), else the configured real reference tool
/// (`reference_tool`, built upstream from
/// `RestAnalysisConfig::reference_tool_id` the same way pencil's own
/// `reference_tool_id` is resolved), else the stage's bare-surface probe.
/// Unlike `rest_depth_arm`, this pass has no nominal-ball tier.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
// post-generation attach point; every
// argument is a distinct upstream source (geometry, tool, reference, stock,
// dials, findings sink)
pub(super) fn attach_generic_rest_analysis(
    generated: &mut GeneratedToolpath,
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    tool_def: &ToolDefinition,
    reference_tool: Option<&ToolDefinition>,
    rest_reference: Option<&crate::dexel_stock::TriDexelStock>,
    cfg: &crate::compute::config::RestAnalysisConfig,
    findings: &std::cell::RefCell<GenerationFindings>,
) {
    // W6.4.1: this pass's POLICY is its tier list — the machined stock, else
    // the configured reference tool. It offers no nominal ball; the stage
    // falls back to its own probe.
    let choice = crate::finish::rest_detector::RestReferenceChoice {
        stock: rest_reference,
        tool: reference_tool.map(|t| t as &dyn MillingCutter),
    };
    // PR-7 (H2.5): the fan this pass ROUTES against is now a real one.
    //
    // Wave A left this taking `RestFieldParams::default()` — a literal
    // 0.5 mm stepover and a 0-pass cap — with the note that it is "fine for
    // a report-only pass, wrong the moment it emits paths". It was already
    // wrong before that: the regions this pass attaches are consumed as a
    // `derived_rest_regions` BOUNDARY by other operations, so a routing
    // verdict taken against a fan nobody would emit decides where a real
    // toolpath is allowed to cut. On the shipped Ø1-tip taper the literal
    // 0.5 quantises the coverage threshold `ceil(own_width/stepover) ×
    // stepover` a full third coarser than the policy value does.
    //
    // `None` on either dial = ask the policy / take the detector default;
    // no parallel formula lives here.
    let offset_stepover_mm = cfg.offset_stepover_mm.unwrap_or_else(|| {
        crate::surface::reach::suggested_offset_stepover_mm(tool_def, cfg.min_valley_depth)
    });
    let rf_params = crate::surface::rest_field::RestFieldParams {
        offset_stepover_mm,
        ..rest_field_params(cfg)
    };
    // Same audit trail as the `UnifiedFinish` claims pipeline (PR-6a): the
    // number steers a routing decision and appears in no dial the operator
    // set. Only when the policy sized it — an explicitly pinned stepover is
    // the operator's own number and needs no notice.
    if cfg.offset_stepover_mm.is_none() {
        findings
            .borrow_mut()
            .record(&crate::compute::toolpath_stats::DerivedStepoverFinding {
                site: "generic rest analysis routing",
                stepover_mm: offset_stepover_mm,
                reference_depth_mm: cfg.min_valley_depth,
                reference_depth_basis: GENERIC_REST_STEPOVER_DEPTH_BASIS,
                envelope_rule_mm: tool_def.envelope_radius_mm() * 0.5,
                slope_derate: None,
            });
    }
    let rf = crate::finish::rest_detector::detect_rest(mesh, index, tool_def, choice, &rf_params);
    let regions = rf
        .produced
        .rest_regions
        .as_deref()
        .map_or(&[][..], Vec::as_slice);
    // F3: the regions these artifacts carry are what a `DerivedRestRegions`
    // consumer will be confined to, and the MAX_REST_REGIONS cap can have
    // silently dropped some of them. Record the pre-cap count alongside —
    // always, so `Some` with nothing truncated reads as measured-clean.
    findings.borrow_mut().record(&rf.region_cap);
    // The region set is the tier-map / derived-boundary planning surface,
    // and no headless output carries its polygons — this line is the one
    // place the numbers are observable off the GUI (multitool Phase T).
    tracing::info!(
        regions = regions.len(),
        pre_cap = rf.region_cap.total_before_cap,
        total_area_mm2 = format!("{:.1}", regions.iter().map(|p| p.area().abs()).sum::<f64>()),
        cell_mm = rf_params.cell_mm,
        min_valley_depth = rf_params.min_valley_depth,
        "generic rest analysis attached region set"
    );
    generated.produced.rest_grid = rf.produced.rest_grid;
    // D44: an op that stated its own rest regions keeps them (one source of
    // truth per field); the generic regions fill only an empty slot.
    if generated.produced.rest_regions.is_none() {
        generated.produced.rest_regions = rf.produced.rest_regions;
    }
}

/// Why [`attach_generic_rest_analysis`] sizes the reach policy at
/// `min_valley_depth`. Shipped in the operator-facing diagnostic.
const GENERIC_REST_STEPOVER_DEPTH_BASIS: &str = "the configured min_valley_depth — the shallowest rest this pass will \
     report, where the cutter's engaged width is narrowest";

/// Not a depth basis: the shallow-raster derate is slope-keyed, not
/// depth-keyed, and its `reference_depth_mm` is a fixed 0.0.
pub(super) const SHALLOW_SLOPE_DERATE_BASIS: &str =
    "slope-keyed — cos(theta_max) of the region's covered cells, not a depth";

// ── Dressup tracing helper (Phase 4 / #44) ────────────────────────────

/// One stage of the dressup pipeline: the four identifiers it traces under.
///
/// CMP-20 / CUT-06: each stage used to write these four strings as a literal
/// at its own call site, and they existed nowhere else. Nothing could
/// enumerate the pipeline. They are named constants now, and
/// [`DressupStep::stage`] gives the one each pipeline position traces under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DressupStage {
    pub debug_kind: DebugSpanKind,
    pub debug_label: &'static str,
    pub kind: ToolpathSemanticKind,
    pub semantic_label: &'static str,
}

impl DressupStage {
    pub const RAPID_ORDER: Self = Self {
        debug_kind: DebugSpanKind::RapidOrder,
        debug_label: "Optimize rapid order",
        kind: ToolpathSemanticKind::Optimization,
        semantic_label: "Rapid ordering",
    };
    pub const RAMP_ENTRY: Self = Self {
        debug_kind: DebugSpanKind::EntryStyle,
        debug_label: "Ramp entry",
        kind: ToolpathSemanticKind::Entry,
        semantic_label: "Ramp entry",
    };
    pub const HELIX_ENTRY: Self = Self {
        debug_kind: DebugSpanKind::EntryStyle,
        debug_label: "Helix entry",
        kind: ToolpathSemanticKind::Entry,
        semantic_label: "Helix entry",
    };
    pub const PLUNGE_ENTRY: Self = Self {
        debug_kind: DebugSpanKind::EntryStyle,
        debug_label: "Stock-aware plunge entry",
        kind: ToolpathSemanticKind::Entry,
        semantic_label: "Stock-aware plunge entry",
    };
    pub const DOGBONES: Self = Self {
        debug_kind: DebugSpanKind::Dogbones,
        debug_label: "Apply dogbones",
        kind: ToolpathSemanticKind::Dressup,
        semantic_label: "Dogbones",
    };
    pub const LEAD_IN_OUT: Self = Self {
        debug_kind: DebugSpanKind::LeadInOut,
        debug_label: "Apply lead in/out",
        kind: ToolpathSemanticKind::Dressup,
        semantic_label: "Lead in/out",
    };
    pub const LINK_MOVES: Self = Self {
        debug_kind: DebugSpanKind::LinkMoves,
        debug_label: "Apply link moves",
        kind: ToolpathSemanticKind::Dressup,
        semantic_label: "Link moves",
    };
    pub const ARC_FIT: Self = Self {
        debug_kind: DebugSpanKind::ArcFit,
        debug_label: "Fit arcs",
        kind: ToolpathSemanticKind::Optimization,
        semantic_label: "Arc fitting",
    };
    pub const SEGMENT_MERGE: Self = Self {
        debug_kind: DebugSpanKind::SegmentMerge,
        debug_label: "Merge short segments",
        kind: ToolpathSemanticKind::Optimization,
        semantic_label: "Segment merge",
    };
    pub const AIR_CUT_FILTER: Self = Self {
        debug_kind: DebugSpanKind::AirCutFilter,
        debug_label: "Filter air cuts",
        kind: ToolpathSemanticKind::Optimization,
        semantic_label: "Air-cut filter",
    };
    pub const FEED_OPTIMIZATION: Self = Self {
        debug_kind: DebugSpanKind::FeedOptimization,
        debug_label: "Optimize feeds",
        kind: ToolpathSemanticKind::Optimization,
        semantic_label: "Feed optimization",
    };
}

/// One position of the dressup pipeline.
///
/// F128: the run order used to be the statement order of one long
/// `apply_dressups`. It is now [`DRESSUP_PIPELINE`], and `apply_dressups`
/// walks that list and matches each step with no wildcard arm. A new step is
/// a compile error until it has a place in the list (the `all_variants!`
/// proof), a stage ([`Self::stage`]) and an arm in `apply_dressups`.
///
/// The model is honest about the two irregular slots:
///
/// - The rapid-order stage has TWO positions, so it has two variants. The
///   barriered pass runs first, and only when the input has barriers. The
///   unbarriered pass runs after link moves, and only when the input has no
///   barriers. At most one of them runs.
/// - The entry slot is a three-way choice, so it has three variants. Each
///   runs only for its own entry style; at most one of them runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DressupStep {
    RapidOrderBarriered,
    RampEntry,
    HelixEntry,
    PlungeEntry,
    Dogbones,
    LeadInOut,
    LinkMoves,
    ArcFit,
    SegmentMerge,
    RapidOrderUnbarriered,
    AirCutFilter,
    FeedOptimization,
}

impl DressupStep {
    /// The stage this position traces under. Both rapid-order positions
    /// trace as [`DressupStage::RAPID_ORDER`]: one stage under two gates.
    #[must_use]
    pub const fn stage(self) -> DressupStage {
        match self {
            Self::RapidOrderBarriered | Self::RapidOrderUnbarriered => DressupStage::RAPID_ORDER,
            Self::RampEntry => DressupStage::RAMP_ENTRY,
            Self::HelixEntry => DressupStage::HELIX_ENTRY,
            Self::PlungeEntry => DressupStage::PLUNGE_ENTRY,
            Self::Dogbones => DressupStage::DOGBONES,
            Self::LeadInOut => DressupStage::LEAD_IN_OUT,
            Self::LinkMoves => DressupStage::LINK_MOVES,
            Self::ArcFit => DressupStage::ARC_FIT,
            Self::SegmentMerge => DressupStage::SEGMENT_MERGE,
            Self::AirCutFilter => DressupStage::AIR_CUT_FILTER,
            Self::FeedOptimization => DressupStage::FEED_OPTIMIZATION,
        }
    }
}

/// The dressup pipeline, in the order [`apply_dressups`] runs it.
///
/// ORDER IS LOAD-BEARING and this list states it: segment merge runs AFTER
/// arc fitting (curves are already G2/G3 by then, so the merge only cleans
/// up residual linears), and the unbarriered rapid-order pass runs AFTER
/// link moves.
///
/// `all_variants!` proves that every [`DressupStep`] is in the list. A step
/// written twice makes a duplicate arm in that proof, which the workspace
/// lint gate (`unreachable_patterns` under `-D warnings`) refuses. The
/// `dressup_pipeline_names_each_step_once` test holds the same claim.
///
/// Every step is GATED. A run emits a subsequence of this list, never a
/// different order and never a key that is not here.
/// `tests/dressup_span_invariants.rs` is the guard.
pub const DRESSUP_PIPELINE: [DressupStep; 12] = crate::all_variants!(DressupStep:
    RapidOrderBarriered,
    RampEntry,
    HelixEntry,
    PlungeEntry,
    Dogbones,
    LeadInOut,
    LinkMoves,
    ArcFit,
    SegmentMerge,
    RapidOrderUnbarriered,
    AirCutFilter,
    FeedOptimization,
);

/// Run one dressup step with optional debug + semantic tracing scopes.
///
/// The `transform` closure must return a [`Transformed`] — that signature
/// IS the C1 contract at this boundary. A new dressup step cannot be added
/// to the pipeline without reporting how it moved the move indices, and
/// this helper is the only thing that can turn that report back into a
/// usable toolpath, which it does by reconciling `channels`.
///
/// `channels` is independent of `semantic_ctx`: it records nothing, it
/// carries the move links of items recorded EARLIER (at generation time, or
/// by a previous dressup step) through this step's move-index changes. The
/// session path registers its generation recorder there while passing
/// `None` for `semantic_ctx` — it wants the links kept honest without
/// adding per-dressup items to the trace.
fn apply_dressup_traced(
    annotated: AnnotatedToolpath,
    debug_ctx: Option<&ToolpathDebugContext>,
    semantic_ctx: Option<&ToolpathSemanticContext>,
    channels: &mut ReconcileSet<'_>,
    info: DressupStage,
    set_params: impl FnOnce(&ToolpathSemanticScope),
    transform: impl FnOnce(AnnotatedToolpath) -> Transformed,
) -> AnnotatedToolpath {
    let debug_scope = debug_ctx.map(|ctx| ctx.start_span(info.debug_kind, info.debug_label));
    let debug_span_id = debug_scope.as_ref().map(|s| s.id());
    // Started BEFORE the transform (so its params are recorded even if the
    // transform is the last thing this scope sees) but bound to a move
    // range only AFTER the reconcile — an item with no link yet carries no
    // move indices, so it is never double-remapped.
    let semantic_scope = semantic_ctx.map(|ctx| {
        let scope = ctx.start_item(info.kind, info.semantic_label);
        if let Some(span_id) = debug_span_id {
            scope.set_debug_span_id(span_id);
        }
        set_params(&scope);
        scope
    });

    let (result, provenance) = transform(annotated).reconcile(channels).into_parts();
    let n = result.toolpath.moves.len();

    if let Some(scope) = semantic_scope.as_ref() {
        // C1 item 4a: every per-dressup item used to bind `0..len`, so each
        // one claimed the whole toolpath and per-step attribution said
        // nothing. The provenance knows which moves the step actually
        // restructured; where it does not (a step that rewrote move CONTENT
        // without moving an index, i.e. feed optimisation), the whole-path
        // claim is still made but is now LABELLED as such instead of being
        // indistinguishable from a precise one.
        match provenance.touched_new_range(n) {
            Some(range) => {
                scope.set_param(SemanticKey::MoveScope, "touched_moves");
                scope.bind_to_toolpath(&result.toolpath, range.start, range.end);
            }
            None => {
                scope.set_param(SemanticKey::MoveScope, "whole_path");
                scope.bind_to_toolpath(&result.toolpath, 0, n);
            }
        }
    }
    if let Some(scope) = debug_scope.as_ref()
        && n > 0
    {
        scope.set_move_range(0, n - 1);
    }
    result
}

/// The height below which THIS operation's rapids are its own internal
/// linking rather than group framing — the per-op value C1 threads into
/// [`crate::dressup::tsp::optimize_rapid_order`], where it stops
/// the reorder from taking a canned cycle apart.
///
/// Returns `None` for every family whose rapids already live at `safe_z`,
/// which keeps their emitted motion byte-identical: with `None` the
/// reorder splits at every rapid exactly as it always has.
///
/// # Why the drills, and why detected this way
///
/// Drill is the one shipped family that deliberately puts rapids *below*
/// `safe_z`: `generate_drill` sets `retract_z` to
/// `effective_safe_z(cfg.retract_z, stock_top)` — the R-plane, at least
/// `stock_top + SAFE_Z_CLEARANCE_MM` — and `drill::fed_descents` roots the
/// whole peck schedule there (Fanuc G83). Every one of those rapids was
/// discarded by the reorder and re-planted at `safe_z`, which deleted the
/// R-plane approach and turned each peck re-entry into a `G1` feed from
/// full safe-Z. Nothing reported it: `DrillToolpathSummary::feed_time_s`
/// is computed from the config, not the moves. See
/// `planning/perf_review_2026-08-19/RESEARCH_drill_intent_erasure.md`.
///
/// The predicate is the presence of a `MoveIntent::Drilling` move, which
/// is the same structural test the session's drill entry-strip uses, and
/// it is read off the toolpath **as the reorder will see it** — after the
/// dressups that run ahead of the unbarriered arm. An op config is not
/// available here (`apply_dressups` is called from three crates and takes
/// no `OperationConfig`), and inventing one would have meant a signature
/// change in files this lane may not touch; more to the point, the
/// question really is about the motion, not about the label on it.
///
/// The value returned is `safe_z` itself: "anything below the plane the
/// group is framed at is the operation's own business". It is a ceiling
/// on internal linking, never a height anything is emitted at.
fn internal_link_ceiling_z(annotated: &AnnotatedToolpath, safe_z: f64) -> Option<f64> {
    toolpath_is_drill_cycle(annotated).then_some(safe_z)
}

/// Does this toolpath's emitted motion make it a drill cycle?
///
/// ONE construction site for the predicate two independent decisions in
/// this pipeline now depend on — the entry-dressup strip
/// (G-WANAKA-DRILL-RAMP, see the module doc) and the C1 internal-link
/// ceiling above. They were written days apart
/// and would otherwise be two identical `any(...)` scans free to drift;
/// the same predicate also lives in `session::compute`.
///
/// It reads emitted motion rather than the op type on purpose: both
/// decisions are about what the moves DO. Only `drill.rs` tags
/// `MoveIntent::Drilling`, and it tags every fed descent of all four
/// cycles, so no drill-family plunge escapes and no milling op is caught.
fn toolpath_is_drill_cycle(annotated: &AnnotatedToolpath) -> bool {
    annotated
        .toolpath
        .moves
        .iter()
        .any(|m| matches!(m.intent, crate::toolpath::MoveIntent::Drilling))
}

/// Everything one generation's dressup pipeline needs besides the toolpath
/// and the reconcile channels.
///
/// CMP-20 / CUT-11: `apply_dressups` took 15 positional arguments and
/// carried its own `#[allow(clippy::too_many_arguments)]`. Nine of them are
/// per-generation constants, so a new dressup that needed one more input
/// widened a 15-argument signature in three crates. They travel together
/// now.
///
/// `channels` stays OUTSIDE this struct. It is the one `&mut` the pipeline
/// reconciles against at every step, and folding it in would hold the whole
/// context mutably borrowed while each stage reads its constants.
pub struct DressupContext<'a> {
    pub cfg: &'a DressupConfig,
    /// The stock material. The ramp angle rule reads its class (P29-8 8b,
    /// `feeds::entry_rule::RampAngle`).
    pub material: &'a crate::material::Material,
    pub nominal_feed_rate: f64,
    /// The OPERATION's own plunge rate (mm/min). Required: P29-8 8c
    /// (operator ruling O1, `PlungeFeedRule::OpPlungeRate`) feeds the air
    /// lead, the stock-aware plunge and the fallback plunge of the entry
    /// dressup at it, as the 3D Rough door does.
    pub plunge_rate_mm_min: f64,
    /// The operation's helix and ramp entry feed through material
    /// (mm/min). `None` keeps the entry dressup's own feed (the plunge
    /// feed it derives), which was the behaviour before the field.
    pub ramp_feed_rate_mm_min: Option<f64>,
    /// The entry feed rule of the op (`EntryFeedRule::of_op`), the one
    /// owner of the entry feed. The feed optimiser lowers each move to its
    /// limit before the smoothing. `None`: no op with a usable plunge rate,
    /// and the optimiser applies no entry limit.
    pub entry_feed: Option<crate::feeds::entry_rule::EntryFeedRule>,
    pub tool_diameter: f64,
    pub safe_z: f64,
    pub stock_top: f64,
    /// The machined stock before this op. The session passes `Some` only
    /// for a `FromRemainingStock` op (B19); a `Fresh` op reads only the
    /// board, so the air-cut filter and the entry replay see `None`.
    pub prior_stock: Option<&'a crate::dexel_stock::TriDexelStock>,
    /// The machine envelope (`MachineProfile::link_kinematics`) the
    /// air-cut filter times a bridge with. `None` skips the filter, as a
    /// missing cutter does: nothing becomes a rapid.
    pub link_kinematics: Option<&'a crate::machine::kinematics::LinkKinematics>,
    /// P20e: THE cutting ceiling of this op,
    /// `MachineProfile::op_cutting_ceiling(cfg.feed_max_rate)` (the cap the
    /// post-sim modulator reads). The feed optimiser caps at it. `None`
    /// names a caller with no machine in scope; the optimiser then does
    /// not run.
    pub op_cutting_ceiling: Option<crate::machine::CuttingCeilingMmMin>,
    /// The block that the feed optimiser starts from, as full wood
    /// (`dressup::feedopt`). The pass builds its own grid over the part that
    /// the op touches. `None`: the optimiser does not run.
    pub feed_opt_stock: Option<&'a crate::geo::BoundingBox3>,
    pub cutter: Option<&'a dyn MillingCutter>,
    /// G-RAMPTERRAIN: drop-cutter surface probe for stock-aware entry
    /// moves. `None` only for operations with no mesh surface.
    pub entry_surface: Option<crate::dressup::EntrySurfaceProbe<'a>>,
    pub transform_capabilities: OperationTransformCapabilities,
    /// CONTRACT K4 (feeds contract P3): the entry contract of the op's
    /// registry row (`OpRegistryEntry::entry`). The pipeline gives a
    /// dressup entry only under `EntryContract::Dressup`.
    pub entry: EntryContract,
    pub debug_ctx: Option<&'a ToolpathDebugContext>,
    pub semantic_ctx: Option<&'a ToolpathSemanticContext>,
    /// The region every helix entry circle must stay inside (the part
    /// inset by the tool radius), or `None`. Set for 2D Adaptive only
    /// (G-ADAPTPASSLOAD round 3; the other ops keep their entries).
    pub entry_containment: Option<&'a [crate::polygon::Polygon2]>,
}

/// Apply the standard dressup pipeline to a toolpath.
///
/// The steps run in [`DRESSUP_PIPELINE`] order; each step is one function
/// below. Move-order/link transforms are gated by operation capabilities.
///
/// TSP barriers are derived from the input [`AnnotatedToolpath`]'s spans
/// (`RapidOrderBarrier` + `DepthPass` span starts) — see
/// [`AnnotatedToolpath::rapid_order_barriers`].
///
/// `prior_stock` + `cutter` + `link_kinematics` enable the air-cut filter
/// step (S3: the filter judges air for the whole cutter, so it refuses to
/// run without one; it times a bridge with the envelope — see
/// [`crate::dressup::filter_air_cuts`]). `feed_opt_stock` + `cutter`
/// enable feed optimization. Both `debug_ctx` and `semantic_ctx` are optional
/// per-step tracing scopes — the GUI passes them through to populate the
/// sim-tree view; CLI / session callers pass `None` and pay zero overhead.
///
/// All dressups in this pipeline are span-aware (Phase 3 sub-tasks
/// #50–#58); spans on the input are remapped through each step.
///
/// `channels` (C1) is the registry of index-carrying channels the CALLER
/// owns — today the semantic trace's move links. Every step reconciles
/// against it, so the item ranges cannot drift away from the moves they
/// name (and cannot end up past the end of the move list, which is a
/// consumer-panic class). It is orthogonal to `semantic_ctx`, which only
/// controls whether each step records an item of its own; a caller with no
/// channels passes [`ReconcileSet::empty`] and says so.
pub fn apply_dressups(
    annotated: AnnotatedToolpath,
    ctx: DressupContext<'_>,
    channels: &mut ReconcileSet<'_>,
) -> AnnotatedToolpath {
    apply_dressups_with_entry(annotated, ctx, channels).0
}

/// P29-8e: the entry the dressup pipeline resolved for one op, for the
/// entry step after the clips ([`enter_clip_reentries`]): the effective
/// entry style (after the K4 contract, the drill-cycle strip and the
/// G-CENTRECUT ramp) and THE entry rule, its plunge feed included. Only
/// [`apply_dressups_with_entry`] builds it, so the step reads the values
/// the pipeline used and works no style or feed out again (lead ruling Q6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineEntry {
    style: DressupEntryStyle,
    resolved: ResolvedEntry,
}

impl PipelineEntry {
    /// The effective entry style of the pipeline.
    #[must_use]
    pub fn style(&self) -> DressupEntryStyle {
        self.style
    }

    /// THE entry rule of the op.
    #[must_use]
    pub fn resolved(&self) -> &ResolvedEntry {
        &self.resolved
    }

    /// The plunge feed of the entry rule, for the re-entry descent of the
    /// clips; `None` when the op states no usable plunge rate.
    #[must_use]
    pub fn plunge_feed(&self) -> Option<crate::feeds::entry_rule::EntryPlungeFeed> {
        self.resolved.plunge_feed().ok()
    }
}

/// [`apply_dressups`], and the entry it resolved ([`PipelineEntry`]). The
/// session reads the entry for the clips and the entry step after them.
pub fn apply_dressups_with_entry(
    annotated: AnnotatedToolpath,
    ctx: DressupContext<'_>,
    channels: &mut ReconcileSet<'_>,
) -> (AnnotatedToolpath, PipelineEntry) {
    let mut run = PipelineRun {
        // Capability gate: barriered TSP only fires when the input has
        // barriers. The count is read from the INPUT, once.
        barrier_count: annotated.rapid_order_barriers().len(),
        tool_radius: ctx.tool_diameter / 2.0,
        entry_style: None,
        entry: ResolvedEntry::of_dressup(
            ctx.cfg,
            ctx.cutter,
            ctx.tool_diameter,
            ctx.material,
            Some(ctx.plunge_rate_mm_min),
        ),
        ctx,
        sites: None,
    };
    let input_valid = annotated.spans_valid;
    let mut current = annotated;

    for step in DRESSUP_PIPELINE {
        current = match step {
            DressupStep::RapidOrderBarriered => run.rapid_order_barriered(current, channels),
            DressupStep::RampEntry => run.ramp_entry(current, channels),
            DressupStep::HelixEntry => run.helix_entry(current, channels),
            DressupStep::PlungeEntry => run.plunge_entry(current, channels),
            DressupStep::Dogbones => run.dogbones(current, channels),
            DressupStep::LeadInOut => run.lead_in_out(current, channels),
            DressupStep::LinkMoves => run.link_moves(current, channels),
            DressupStep::ArcFit => run.arc_fit(current, channels),
            DressupStep::SegmentMerge => run.segment_merge(current, channels),
            DressupStep::RapidOrderUnbarriered => run.rapid_order_unbarriered(current, channels),
            DressupStep::AirCutFilter => run.air_cut_filter(current, channels),
            DressupStep::FeedOptimization => run.feed_optimization(current, channels),
        };
    }

    let entry = PipelineEntry {
        style: run.effective_entry_style(&current),
        resolved: run.entry,
    };
    (
        AnnotatedToolpath {
            toolpath: current.toolpath,
            spans: current.spans,
            spans_valid: input_valid && current.spans_valid,
            produced: current.produced,
        },
        entry,
    )
}

/// P29-8e: THE entry step after the clips. It sends every re-entry descent
/// of the boundary clip and the obstacle clip through the shared entry
/// pass (`dressup::apply_entry_at`) with the entry that
/// `ResolvedEntry::clip_reentry` gives for the style the pipeline ran
/// (this step holds no style rule of its own):
///
/// - style Ramp, and style Helix by lead ruling Q9: the ramp of the entry
///   rule, folded along the kept cut (never a helix: the site is on the
///   clip edge);
/// - style None: the descent stays the straight plunge the operator asked
///   for, at the plunge feed of the entry rule (the clip wrote it).
///
/// A toolpath with no re-entry comes back as it came in. The rest arm
/// (a rest-driven surface pass) is the caller's: the entry-descent split
/// (`RestEntryRamp`) owns those descents.
pub fn enter_clip_reentries(
    clipped: crate::geometry::boundary::Reentering,
    entry: &PipelineEntry,
    ctx: DressupContext<'_>,
    channels: &mut ReconcileSet<'_>,
) -> AnnotatedToolpath {
    let (annotated, reentries) = clipped.into_parts();
    if reentries.is_empty() {
        return annotated;
    }
    // Lead ruling Q10: the step emits only the fold ramp along the kept
    // cut. With a surface probe `emit_ramp` would walk straight legs that
    // only a Z clip holds, and no clip runs after this step; the caller
    // keeps a surface-riding op's re-entries as plunges.
    debug_assert!(
        ctx.entry_surface.is_none(),
        "the entry step after the clips runs with no surface probe (Q10)"
    );
    let run = PipelineRun {
        barrier_count: 0,
        tool_radius: ctx.tool_diameter / 2.0,
        entry_style: Some(entry.style),
        entry: entry.resolved,
        ctx,
        sites: Some(&reentries),
    };
    match entry.resolved.clip_reentry(entry.style) {
        crate::feeds::entry_rule::ClipReentryEntry::Ramp { max_angle_deg } => {
            run.clip_reentry_ramp(annotated, max_angle_deg, channels)
        }
        crate::feeds::entry_rule::ClipReentryEntry::StatedPlunge => annotated,
    }
}

/// The state of one `apply_dressups` run: the context and the facts the
/// steps share.
struct PipelineRun<'a> {
    ctx: DressupContext<'a>,
    /// The number of rapid-order barriers on the INPUT toolpath.
    barrier_count: usize,
    tool_radius: f64,
    /// The entry style after the drill-cycle strip. The first entry step
    /// fills it from the toolpath as that step sees it.
    entry_style: Option<DressupEntryStyle>,
    /// P29-8: THE entry rule of this op. The entry steps read every entry
    /// number from it and from nothing else.
    entry: ResolvedEntry,
    /// P29-8e: the descents the entry steps convert: `None` is every
    /// vertical descent (the pipeline); `Some` the clip re-entries (the
    /// entry step after the clips).
    sites: Option<&'a crate::geometry::boundary::ClipReentries>,
}

impl<'a> PipelineRun<'a> {
    /// Run `transform` under `stage`, with this run's tracing scopes.
    fn traced(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
        stage: DressupStage,
        set_params: impl FnOnce(&ToolpathSemanticScope),
        transform: impl FnOnce(AnnotatedToolpath) -> Transformed,
    ) -> AnnotatedToolpath {
        apply_dressup_traced(
            current,
            self.ctx.debug_ctx,
            self.ctx.semantic_ctx,
            channels,
            stage,
            set_params,
            transform,
        )
    }

    /// The entry style after the K4 contract and the G-WANAKA-DRILL-RAMP
    /// strip (module doc). The first entry step reads it from `current`
    /// and logs the strip once.
    ///
    /// K4 (feeds contract P3): a contract that is not
    /// [`EntryContract::Dressup`] gives None before the two overrides. K5
    /// (P7 C): the G-CENTRECUT fallback ramp fires only on a `Dressup`
    /// contract; a `StraightPlunge` op keeps its plunges, and the
    /// feasibility stage warns on each one deeper than the protrusion.
    fn effective_entry_style(&mut self, current: &AnnotatedToolpath) -> DressupEntryStyle {
        if let Some(style) = self.entry_style {
            return style;
        }
        let cfg = self.ctx.cfg;
        let contract_style = match self.ctx.entry {
            EntryContract::Dressup { .. } => cfg.entry_style,
            EntryContract::Planner { .. }
            | EntryContract::DescentIsCut
            | EntryContract::StraightPlunge { .. } => DressupEntryStyle::None,
        };
        let is_drill_cycle = toolpath_is_drill_cycle(current);
        if is_drill_cycle && cfg.entry_style != DressupEntryStyle::None {
            tracing::warn!(
                entry_style = ?cfg.entry_style,
                "Entry dressup dropped: a drill cycle's descent is the cut, and \
                 ramping it would cut an oval slot instead of a round hole"
            );
        }
        // G-CENTRECUT: a tool that does not cut at its centre takes no
        // straight plunge. With no entry style its entries go through the
        // shared ramp, which clamps the angle to the tool's limit. A planner
        // that made its own entries (a 3D Rough: ramp or helix moves) already
        // took the same shared emitters with the tool's limits.
        let planner_made_entries = current.toolpath.moves.iter().any(|m| {
            matches!(
                m.intent,
                crate::toolpath::MoveIntent::EntryRamp | crate::toolpath::MoveIntent::EntryHelix
            )
        });
        let non_centre_cutting = !planner_made_entries
            && self
                .ctx
                .cutter
                .is_some_and(|cutter| crate::tool::body::core_of(cutter).is_some());
        // K5 CentreCut (P7 C): only a `Dressup` contract takes the fallback
        // ramp. A `StraightPlunge` contract forbids a ramp (K4); its
        // descents keep the plunge, and the feasibility stage records each
        // one deeper than the protrusion as the G-CENTRECUT warning.
        let dressup_contract = matches!(self.ctx.entry, EntryContract::Dressup { .. });
        let style = if is_drill_cycle {
            DressupEntryStyle::None
        } else if non_centre_cutting
            && dressup_contract
            && contract_style == DressupEntryStyle::None
        {
            DressupEntryStyle::Ramp
        } else {
            contract_style
        };
        self.entry_style = Some(style);
        style
    }

    /// The guards every entry move and the lead-in read.
    fn entry_safety(&self) -> crate::dressup::EntrySafety<'_> {
        let ctx = &self.ctx;
        crate::dressup::EntrySafety {
            stock_top: ctx.stock_top,
            surface: ctx.entry_surface,
            // P40: each entry chord holds the model plus the leave.
            chord_lift: ctx
                .entry_surface
                .map(|_| crate::dressup::ChordLift::SURFACE_OP),
            fold_lap_cap: ctx.transform_capabilities.ramp_fold_lap_cap,
            helix_floor_lap: ctx.transform_capabilities.helix_floor_lap,
            helix_containment: ctx.entry_containment,
            ramp_feed: ctx.ramp_feed_rate_mm_min,
            stock_top_measured: false,
            contact_clearance: ctx.cfg.entry_clearance_mm,
            contact_top: None,
            core_top: None,
            // G-CENTRECUT: the tool owns its limits.
            core: ctx.cutter.and_then(crate::tool::body::core_of),
            // Operator ruling 2026-09-24: a helix or ramp takes the full material
            // depth, so it reads the op's own replayed stock for its start.
            own_stock: ctx.cutter.map(|cutter| crate::dressup::EntryStockReplay {
                cutter,
                prior: ctx.prior_stock,
            }),
        }
    }

    /// The entry dressup's plunge feed: the plunge feed of THE entry rule
    /// (P29-8 8c, the one plunge rule `PlungeFeedRule::OpPlungeRate`; P29-8e:
    /// `ResolvedEntry::plunge_feed`, one value for the pipeline and the
    /// step after the clips). The emitters take the `min` with the feed of
    /// the plunge move they replace, so an op with no usable plunge rate
    /// keeps the feed of that move (`f64::INFINITY` is no bound).
    fn entry_plunge_rate(&self) -> f64 {
        self.entry.plunge_feed().map_or(
            f64::INFINITY,
            crate::feeds::entry_rule::EntryPlungeFeed::mm_min,
        )
    }

    /// The sites of the entry steps of this run.
    fn entry_sites(&self) -> crate::dressup::EntrySites<'a> {
        match self.sites {
            Some(list) => crate::dressup::EntrySites::ClipReentries(list),
            None => crate::dressup::EntrySites::EveryVerticalDescent,
        }
    }

    /// The barriered rapid-order pass: the input has barriers and the op
    /// allows a barriered reorder.
    fn rapid_order_barriered(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let ctx = &self.ctx;
        if !(ctx.cfg.optimize_rapid_order
            && self.barrier_count > 0
            && ctx.transform_capabilities.allows_barriered_rapid_reorder())
        {
            return current;
        }
        let safe_z = ctx.safe_z;
        let barrier_count = self.barrier_count;
        let link_ceiling = internal_link_ceiling_z(&current, safe_z);
        self.traced(
            current,
            channels,
            DressupStep::RapidOrderBarriered.stage(),
            |scope| {
                scope.set_param(SemanticKey::SafeZ, safe_z);
                scope.set_param(SemanticKey::BarrierCount, barrier_count);
            },
            |at| crate::dressup::tsp::optimize_rapid_order(at, safe_z, link_ceiling),
        )
    }

    /// The ramp entry: the effective entry style is Ramp.
    fn ramp_entry(
        &mut self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        if self.effective_entry_style(&current) != DressupEntryStyle::Ramp {
            return current;
        }
        let ramp = self.entry.dressup_ramp();
        let ramp_angle = self.entry.ramp_angle_deg();
        let plunge_rate = self.entry_plunge_rate();
        let sites = self.entry_sites();
        let entry_safety = self.entry_safety();
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::RampEntry.stage(),
            |scope| {
                scope.set_param(SemanticKey::Kind, "ramp");
                scope.set_param(SemanticKey::MaxAngleDeg, ramp_angle);
            },
            |at| {
                crate::dressup::apply_entry_at(
                    at,
                    ramp,
                    plunge_rate,
                    entry_safety,
                    tool_radius,
                    sites,
                )
            },
        )
    }

    /// P29-8e: the ramp of a clip re-entry (`ResolvedEntry::clip_reentry`),
    /// on the recorded sites only.
    fn clip_reentry_ramp(
        &self,
        current: AnnotatedToolpath,
        ramp_angle: f64,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let ramp = crate::dressup::EntryStyle::Ramp {
            max_angle_deg: ramp_angle,
        };
        let plunge_rate = self.entry_plunge_rate();
        let sites = self.entry_sites();
        let entry_safety = self.entry_safety();
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::RampEntry.stage(),
            |scope| {
                scope.set_param(SemanticKey::Kind, "ramp");
                scope.set_param(SemanticKey::MaxAngleDeg, ramp_angle);
            },
            |at| {
                crate::dressup::apply_entry_at(
                    at,
                    ramp,
                    plunge_rate,
                    entry_safety,
                    tool_radius,
                    sites,
                )
            },
        )
    }

    /// The helix entry: the effective entry style is Helix.
    fn helix_entry(
        &mut self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        if self.effective_entry_style(&current) != DressupEntryStyle::Helix {
            return current;
        }
        // G10 Q6 and D2: the radius is the operator value or the rule
        // 0.3 x D, capped at the flat bottom so the helix leaves no core
        // (`ResolvedEntry::of_dressup`). The trace records the radius that
        // is emitted.
        let helix = self.entry.dressup_helix();
        let helix_radius = self.entry.helix_radius().emitted_mm;
        let helix_pitch = self.entry.helix_pitch_mm();
        let plunge_rate = self.entry_plunge_rate();
        let sites = self.entry_sites();
        let entry_safety = self.entry_safety();
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::HelixEntry.stage(),
            |scope| {
                scope.set_param(SemanticKey::Kind, "helix");
                scope.set_param(SemanticKey::Radius, helix_radius);
                scope.set_param(SemanticKey::Pitch, helix_pitch);
            },
            |at| {
                crate::dressup::apply_entry_at(
                    at,
                    helix,
                    plunge_rate,
                    entry_safety,
                    tool_radius,
                    sites,
                )
            },
        )
    }

    /// The stock-aware plunge entry. G-ADAPTPASSLOAD round 4: a plunge on
    /// an op that asks for it goes down through air by rapid, as a helix's
    /// first half does. It runs when the effective entry style is None and
    /// the op sets `stock_aware_plunge`.
    fn plunge_entry(
        &mut self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        if !(self.effective_entry_style(&current) == DressupEntryStyle::None
            && self.ctx.transform_capabilities.stock_aware_plunge)
        {
            return current;
        }
        let plunge_rate = self.entry_plunge_rate();
        let entry_safety = self.entry_safety();
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::PlungeEntry.stage(),
            |scope| {
                scope.set_param(SemanticKey::Kind, "plunge");
            },
            |at| {
                crate::dressup::apply_entry(
                    at,
                    crate::dressup::EntryStyle::Plunge,
                    plunge_rate,
                    entry_safety,
                    tool_radius,
                )
            },
        )
    }

    /// Dogbones: the dressup is on.
    fn dogbones(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let Some(dogbone) = self.ctx.cfg.dogbone else {
            return current;
        };
        let angle = dogbone.angle;
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::Dogbones.stage(),
            |scope| {
                scope.set_param(SemanticKey::AngleDeg, angle);
            },
            |at| crate::dressup::apply_dogbones(at, tool_radius, angle),
        )
    }

    /// Lead in/out: the dressup is on.
    fn lead_in_out(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let Some(lead) = self.ctx.cfg.lead_in_out else {
            return current;
        };
        let radius = lead.radius;
        let li_feed = lead.in_feed_rate;
        let lo_feed = lead.out_feed_rate;
        let surface = self.ctx.entry_surface;
        let safe_z = self.ctx.safe_z;
        let lead_scope = self.ctx.transform_capabilities.lead_scope();
        self.traced(
            current,
            channels,
            DressupStep::LeadInOut.stage(),
            |scope| {
                scope.set_param(SemanticKey::Radius, radius);
                if let Some(f) = li_feed {
                    scope.set_param(SemanticKey::LeadInFeedRate, f);
                }
                if let Some(f) = lo_feed {
                    scope.set_param(SemanticKey::LeadOutFeedRate, f);
                }
            },
            |at| {
                crate::dressup::apply_lead_in_out(
                    at,
                    radius,
                    li_feed,
                    lo_feed,
                    surface.as_ref(),
                    // G-ISOCLIPRAPID: the lead-in's pre-position rapid
                    // travels in XY, so it goes to the operation's retract
                    // plane, never to whatever height the move before the
                    // plunge stopped at.
                    Some(safe_z),
                    // P1b: Trace leaves an open path without leads.
                    lead_scope,
                )
            },
        )
    }

    /// Link moves: the dressup is on and the op allows link moves.
    fn link_moves(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let Some(link) = self
            .ctx
            .cfg
            .link_moves
            .filter(|_| self.ctx.transform_capabilities.allows_link_moves())
        else {
            return current;
        };
        let max_dist = link.max_distance_for(self.tool_radius * 2.0);
        let link_feed = link.feed_rate;
        let safe_z = self.ctx.safe_z;
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::LinkMoves.stage(),
            |scope| {
                scope.set_param(SemanticKey::MaxLinkDistance, max_dist);
                scope.set_param(SemanticKey::LinkFeedRate, link_feed);
            },
            |at| {
                crate::dressup::apply_link_moves(
                    at,
                    &crate::dressup::LinkMoveParams {
                        max_link_distance: max_dist,
                        link_feed_rate: link_feed,
                        safe_z_threshold: safe_z * 0.9,
                        tool_radius,
                    },
                )
            },
        )
    }

    /// Arc fitting: the dressup is on.
    fn arc_fit(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let Some(arc) = self.ctx.cfg.arc_fitting else {
            return current;
        };
        let tolerance = arc.tolerance;
        let tool_radius = self.tool_radius;
        let containment = self.ctx.entry_containment;
        self.traced(
            current,
            channels,
            DressupStep::ArcFit.stage(),
            |scope| {
                scope.set_param(SemanticKey::Tolerance, tolerance);
            },
            |at| crate::dressup::arcfit::fit_arcs_within(at, tolerance, tool_radius, containment),
        )
    }

    /// Segment merge (accel-friendly): collapse dense same-feed linear cut
    /// runs so a low-acceleration controller can ramp to feed. Runs after
    /// arc fitting (curves are already G2/G3; this cleans up residual
    /// linears).
    ///
    /// G-PLANSIMGAP (2026-09-26): an operation whose planner applies the
    /// merge (the 3D Rough) already cut its path at this tolerance before
    /// it stamped each cut into its own stock. A second merge here would
    /// move cuts the planner stock already holds, and the entries read that
    /// stock. The stage stays in the trace with its tolerance and the kind
    /// "applied_by_planner", and moves nothing.
    ///
    /// P6.0b (SAFETY): on an op with a finished edge the merge runs at
    /// most at `FlattenPolicy::UNTOLERANCED_MM`
    /// (`OperationTransformCapabilities::segment_merge_tolerance`). The
    /// trace then holds that tolerance and the kind "finished_edge_cap".
    fn segment_merge(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let Some(merge) = self.ctx.cfg.segment_merge else {
            return current;
        };
        let capabilities = self.ctx.transform_capabilities;
        let by_planner = capabilities.planner_applies_segment_merge;
        // A planner merge is the planner's own; the cap is this stage's.
        let merge_tol = if by_planner {
            merge.tolerance
        } else {
            capabilities.segment_merge_tolerance(merge.tolerance)
        };
        let capped = merge_tol < merge.tolerance;
        self.traced(
            current,
            channels,
            DressupStep::SegmentMerge.stage(),
            |scope| {
                scope.set_param(SemanticKey::Tolerance, merge_tol);
                if by_planner {
                    scope.set_param(SemanticKey::Kind, "applied_by_planner");
                } else if capped {
                    scope.set_param(SemanticKey::Kind, "finished_edge_cap");
                }
            },
            |at| {
                if by_planner {
                    Transformed::index_preserving(at)
                } else {
                    crate::dressup::condition::merge_linear_runs(at, merge_tol)
                }
            },
        )
    }

    /// The unbarriered rapid-order fallback: the input has no barriers and
    /// the op allows an unbarriered reorder.
    fn rapid_order_unbarriered(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let ctx = &self.ctx;
        if !(ctx.cfg.optimize_rapid_order
            && self.barrier_count == 0
            && ctx
                .transform_capabilities
                .allows_unbarriered_rapid_reorder())
        {
            return current;
        }
        let safe_z = ctx.safe_z;
        let link_ceiling = internal_link_ceiling_z(&current, safe_z);
        self.traced(
            current,
            channels,
            DressupStep::RapidOrderUnbarriered.stage(),
            |scope| {
                scope.set_param(SemanticKey::SafeZ, safe_z);
            },
            |at| crate::dressup::tsp::optimize_rapid_order(at, safe_z, link_ceiling),
        )
    }

    /// The air-cut filter. S3: the filter classifies each sample for the
    /// whole cutter, so it needs the cutter; it times each bridge against
    /// the feed with the machine envelope (operator ruling 2026-10-15). A
    /// `prior_stock` without both cannot be served. Skipping is the
    /// conservative arm (nothing becomes a rapid that was not one), and it
    /// is unreachable from the session, which passes both.
    fn air_cut_filter(
        &self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let ctx = &self.ctx;
        let (Some(stock), Some(cut), Some(link)) =
            (ctx.prior_stock, ctx.cutter, ctx.link_kinematics)
        else {
            if ctx.prior_stock.is_some() {
                tracing::warn!(
                    "air-cut filter skipped: prior stock present but no cutter or no \
                     machine envelope was supplied to apply_dressups"
                );
            }
            return current;
        };
        let timing = crate::dressup::AirBridgeTiming {
            feed_rate_mm_min: ctx.nominal_feed_rate,
            link,
        };
        let safe_z = ctx.safe_z;
        let tool_radius = self.tool_radius;
        self.traced(
            current,
            channels,
            DressupStep::AirCutFilter.stage(),
            |scope| {
                scope.set_param(SemanticKey::ToolRadius, tool_radius);
                scope.set_param(SemanticKey::SafeZ, safe_z);
            },
            |at| {
                crate::dressup::filter_air_cuts(
                    at,
                    stock,
                    cut,
                    safe_z,
                    crate::dressup::AIR_CUT_CLEARANCE_MM,
                    timing,
                )
            },
        )
    }

    /// Feed rate optimization: the dressup is on, with a stock and a
    /// cutter. It rewrites feed rates only — move count/order and spans
    /// pass through unchanged.
    fn feed_optimization(
        &mut self,
        current: AnnotatedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> AnnotatedToolpath {
        let cfg = self.ctx.cfg;
        if !cfg.feed_optimization {
            return current;
        }
        let (Some(stock), Some(cut)) = (self.ctx.feed_opt_stock, self.ctx.cutter) else {
            return current;
        };
        let nominal = self.ctx.nominal_feed_rate;
        // P20e: THE op ceiling, `min(machine cutting ceiling,
        // feed_max_rate)` (`MachineProfile::op_cutting_ceiling`), the cap
        // the post-sim modulator reads. With no machine in scope there is
        // no ceiling, so the pass does not run.
        let Some(max_rate) = self.ctx.op_cutting_ceiling.map(|c| c.mm_min()) else {
            return current;
        };
        let ramp_rate = cfg.feed_ramp_rate;
        let params = crate::dressup::feedopt::FeedOptParams {
            nominal_feed_rate: nominal,
            max_feed_rate: max_rate,
            // WP21: the ceiling is the operator's own dial and the floor is
            // DERIVED from a second, independent dial. A nominal feed above
            // twice the ceiling therefore puts the floor above the ceiling.
            // The ceiling is the hard limit and the floor is a preference,
            // so the floor takes the ceiling's value. Before WP21 the
            // inverted pair reached `f64::clamp`, which panics on it.
            min_feed_rate: (nominal * 0.5).min(max_rate),
            ramp_rate,
            entry_feed: self.ctx.entry_feed,
        };
        self.traced(
            current,
            channels,
            DressupStep::FeedOptimization.stage(),
            |scope| {
                scope.set_param(SemanticKey::NominalFeedRate, nominal);
                scope.set_param(SemanticKey::MaxFeedRate, max_rate);
                scope.set_param(SemanticKey::RampRate, ramp_rate);
            },
            // Feed optimisation rewrites feed rates only — move count, order and
            // spans pass through untouched. The claim is made explicitly rather
            // than by omission.
            |at| {
                Transformed::index_preserving(crate::dressup::feedopt::optimize_feed_rates(
                    at, cut, stock, &params,
                ))
            },
        )
    }
}

#[cfg(test)]
mod pipeline_tests {
    use super::{DRESSUP_PIPELINE, DebugSpanKind, DressupStep};

    /// F128: the pipeline names each step exactly once. `all_variants!`
    /// proves that every step is present; this test also refuses a step
    /// that is written twice.
    #[test]
    fn dressup_pipeline_names_each_step_once() {
        for (i, step) in DRESSUP_PIPELINE.iter().enumerate() {
            let later = DRESSUP_PIPELINE.iter().skip(i + 1);
            assert!(
                later.copied().all(|other| other != *step),
                "{step:?} appears twice in DRESSUP_PIPELINE"
            );
        }
    }

    /// The two rapid-order positions trace under one stage, and the
    /// barriered position runs before every other step.
    #[test]
    fn the_rapid_order_stage_has_two_positions() {
        let rapid: Vec<usize> = DRESSUP_PIPELINE
            .iter()
            .enumerate()
            .filter(|(_, s)| s.stage().debug_kind == DebugSpanKind::RapidOrder)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(rapid.len(), 2, "rapid order has {rapid:?} positions");
        assert_eq!(
            DRESSUP_PIPELINE.first(),
            Some(&DressupStep::RapidOrderBarriered)
        );
    }
}
