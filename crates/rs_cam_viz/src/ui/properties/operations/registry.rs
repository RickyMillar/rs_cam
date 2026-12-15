//! One declarative row per operation: its editor, its shape diagram and its
//! extra validation.
//!
//! # What the finding was (UI-05)
//!
//! `OperationConfig` was re-matched in five UI places beside the core
//! `for_each_op!` list: the editor dispatch and the diagram fallback in
//! `toolpath_panel.rs`, two identical arms in `validate.rs`,
//! `shape_diagrams.rs` and `pills.rs`. Four of those are exhaustive, so the
//! compiler catches a new operation. The diagram fallback was not: it ended
//! `_ => {}`, so a new operation drew NO diagram and nothing said so.
//!
//! # What this module is
//!
//! Core solved the same problem once. `for_each_op!` generates
//! `OperationType`, `ALL`, `category()`, `name()` and the rest from one
//! 25-row list, and `registry_entry()` will not compile without a row. That
//! macro is not exported, so the viz side states its own table — and
//! `operations_registry` holds it against `OperationType::ALL`, the way
//! `overlays_registry` holds the overlay list.
//!
//! An operation that shows no diagram now SAYS SO in its row, with the
//! reason, in [`OpDiagram::None`]. That is the silent arm made visible to
//! the reader of the code. On screen, no diagram is no box at all (F12):
//! no empty box and no sentence.
//!
//! # The row is selected by the operation's own type
//!
//! [`row`] looks the row up by `OperationConfig::op_type()`, so the
//! single-variant match inside each adapter below always takes its arm. The
//! adapters exist because the editors take the CONFIG, not the enum; they
//! are the same shape as core's `GenerateFn` adapters.

use rs_cam_core::compute::toolpath_stats::ClaimsReferenceFinding;

use super::validate::{DepthBeyondStock, ThroughCut};
use super::{
    StepoverPattern, draw_adaptive_params, draw_adaptive3d_entry_rows, draw_adaptive3d_params,
    draw_alignment_pin_drill_params, draw_bore_params, draw_chamfer_params, draw_drill_params,
    draw_dropcutter_params, draw_face_params, draw_hole_diagram, draw_horizontal_finish_params,
    draw_inlay_diagram, draw_inlay_params, draw_inlay_plug_params, draw_outline_diagram,
    draw_pencil_diagram, draw_pencil_params, draw_pocket_params, draw_profile_params,
    draw_project_curve_params, draw_radial_diagram, draw_radial_finish_params,
    draw_ramp_finish_diagram, draw_ramp_finish_params, draw_scallop_params, draw_spiral_diagram,
    draw_spiral_finish_params, draw_steep_shallow_diagram, draw_steep_shallow_params,
    draw_stepover_diagram, draw_trace_params, draw_unified_finish_params, draw_vcarve_params,
    draw_waterline_params, draw_zigzag_params,
};
use crate::state::job::{ModelId, ToolId};
use crate::state::toolpath::{
    ChamferSide, OperationConfig, OperationType, ProfileSide, StockSource,
};
use crate::ui::properties::pills::PillSuggestions;

/// Everything a per-operation editor may read or write, in one place.
///
/// UI-05: the editors took between 3 and 6 arguments each, and Pencil and
/// UnifiedFinish took arguments no other editor did, so the dispatch could
/// not be a table. One context makes the signature uniform; a field only
/// that operation reads is still only read by that operation.
pub(in crate::ui::properties) struct OpDrawCtx<'a> {
    pub tools: &'a [(ToolId, String, f64)],
    pub models: &'a [(ModelId, String)],
    /// The holes of a drill op as generation resolves them (geometry
    /// selection P2.3c); `None` for every other op.
    pub holes: Option<&'a rs_cam_core::session::HoleSelection>,
    /// W5 (F12): the hole centres a Pin Drill drills (core
    /// `ProjectSession::pin_drill_holes`); empty for every other op.
    pub pin_holes: &'a [[f64; 2]],
    pub pills: Option<&'a PillSuggestions<'a>>,
    pub depth_caution: Option<&'a DepthBeyondStock>,
    pub through_cut: Option<&'a ThroughCut>,
    /// What the LAST generation resolved `claims_reference` to.
    pub resolved_claims_reference: Option<ClaimsReferenceFinding>,
    /// READ ONLY. The Geometry tab's one "Start from" row writes this
    /// field (W2, G-STARTFROM); an editor only reads it. Pencil gates its
    /// analytic reference picker on it, Unified Finish gates its claims
    /// block.
    pub stock_source: StockSource,
    /// The toolpath on screen. The Profile Tabs row turns its viewport tab
    /// editor on and off (geometry selection P4.6).
    pub toolpath_id: crate::state::toolpath::ToolpathId,
    /// The viewport mode state (`SelectionUi`): the tab editor is one of its
    /// modes (L-3). Only the Profile editor writes it.
    pub selection_ui: &'a mut crate::state::pick::SelectionUi,
    /// "Cut past open sides" (operator ruling 2026-10-23): true when the op
    /// selection holds a model face or ring (core
    /// `SelectionReport::holds_a_model_area`). The Pocket editor shows the
    /// setting only then, or while it is on.
    pub model_areas: bool,
    /// G-D (§3): the clearing strategy that the Suggest run recommends and
    /// did not apply (`SuggestWarning::StrategyRecommendedNotApplied`).
    /// The 3D Rough editor draws a ⚡ chip for it beside the Strategy combo.
    pub strategy_suggestion: Option<crate::state::toolpath::ClearingStrategy>,
    /// C4: the machining boundary of the draft is on. With a rest source
    /// (`stock_source`), the 3D Rough offers "Contour each level".
    pub boundary_enabled: bool,
    /// W3b: the field state of each parameter row, from
    /// `placement::place(..).by_field`. Every editor passes it to its rows.
    pub fields: crate::ui::properties::linking_dressup::Fields<'a>,
}

/// What shape diagram an operation shows above its parameter rows.
///
/// F12: a diagram draws the op's real data or the op draws none. A
/// picture that does not change with the op's parameters, or that shows
/// another op's pattern, misleads, so its row is [`OpDiagram::None`].
pub enum OpDiagram {
    /// The stepover-pattern diagram, from `StepoverPattern::from_operation`.
    Stepover,
    /// A drawing of this operation's own, from its parameters. It returns
    /// false when it drew nothing (an unset parameter): then no box shows.
    Draw(fn(&OperationConfig, &mut egui::Ui) -> bool),
    /// The holes the op drills: a Drill reads `OpDrawCtx::holes`, a Pin
    /// Drill reads `OpDrawCtx::pin_holes` (both the resolution that
    /// generation reads). With no hole, no box shows.
    Holes,
    /// This operation shows no diagram. The reason is for the reader of the
    /// code; the screen shows no box and no sentence.
    ///
    /// The reason is the point: the old `_ => {}` fallback could not tell a
    /// deliberate blank from a forgotten arm.
    None(&'static str),
}

impl OpDiagram {
    /// The stated reason this operation shows no diagram, or `None` when it
    /// shows one. `operations_registry` asserts the reason is never empty.
    pub fn none_reason(&self) -> Option<&'static str> {
        match self {
            Self::None(reason) => Some(reason),
            Self::Stepover | Self::Draw(_) | Self::Holes => None,
        }
    }
}

/// The extra validation one operation adds beyond the shared geometry and
/// tool checks, or `None` when it adds none.
type ValidateFn = fn(&OperationConfig, &OpValidateCtx<'_>, &mut Vec<String>);

/// The entry rows of one operation in the Linking tab ([`OpUiRow::entry`]).
type EntryRowsFn = fn(
    &mut egui::Ui,
    &mut OperationConfig,
    &rs_cam_core::material::Material,
    crate::ui::properties::linking_dressup::Fields<'_>,
);

/// What a per-operation validation arm reads.
pub(in crate::ui::properties) struct OpValidateCtx<'a> {
    /// The chosen tool, as the validation context models it.
    pub tool: &'a super::validate::ValidationTool,
    pub ctx: &'a super::validate::ToolpathValidationContext,
    pub toolpath_id: rs_cam_core::ids::ToolpathId,
}

/// One operation's UI row.
pub struct OpUiRow {
    pub op: OperationType,
    /// The editor. Its context type is crate-internal, so the field is too;
    /// the struct literal still cannot be written without it, which is what
    /// the completeness sentry relies on.
    pub(in crate::ui::properties) draw: fn(&mut egui::Ui, &mut OperationConfig, &mut OpDrawCtx<'_>),
    pub diagram: OpDiagram,
    pub(in crate::ui::properties) validate: Option<ValidateFn>,
    /// F25 (GUI fix plan Stage 5 P4): the entry rows of an op that plans
    /// its own entries (core `EntryContract::Planner`) and has the
    /// parameter `entry_style`. The "Entry & exit" section of the Linking
    /// tab draws them. `None` for every other op: a dressup entry op draws
    /// the dressup rows there, and an op with no entry choice draws none.
    pub(in crate::ui::properties) entry: Option<EntryRowsFn>,
}

/// The row for one operation. The `match` has no wildcard: a new
/// operation does not compile until it has a row.
pub fn row(op: OperationType) -> &'static OpUiRow {
    match op {
        OperationType::Face => &ROW_FACE,
        OperationType::Pocket => &ROW_POCKET,
        OperationType::Profile => &ROW_PROFILE,
        OperationType::Adaptive => &ROW_ADAPTIVE,
        OperationType::VCarve => &ROW_V_CARVE,
        OperationType::Inlay => &ROW_INLAY,
        OperationType::InlayPlug => &ROW_INLAY_PLUG,
        OperationType::Zigzag => &ROW_ZIGZAG,
        OperationType::Trace => &ROW_TRACE,
        OperationType::Drill => &ROW_DRILL,
        OperationType::Bore => &ROW_BORE,
        OperationType::Chamfer => &ROW_CHAMFER,
        OperationType::DropCutter => &ROW_DROP_CUTTER,
        OperationType::Adaptive3d => &ROW_ADAPTIVE3D,
        OperationType::Waterline => &ROW_WATERLINE,
        OperationType::Pencil => &ROW_PENCIL,
        OperationType::Scallop => &ROW_SCALLOP,
        OperationType::UnifiedFinish => &ROW_UNIFIED_FINISH,
        OperationType::SteepShallow => &ROW_STEEP_SHALLOW,
        OperationType::RampFinish => &ROW_RAMP_FINISH,
        OperationType::SpiralFinish => &ROW_SPIRAL_FINISH,
        OperationType::RadialFinish => &ROW_RADIAL_FINISH,
        OperationType::HorizontalFinish => &ROW_HORIZONTAL_FINISH,
        OperationType::ProjectCurve => &ROW_PROJECT_CURVE,
        OperationType::AlignmentPinDrill => &ROW_ALIGNMENT_PIN_DRILL,
    }
}

/// Draw the operation's editor, then its diagram.
pub(in crate::ui::properties) fn draw_editor_and_diagram(
    ui: &mut egui::Ui,
    op: &mut OperationConfig,
    cx: &mut OpDrawCtx<'_>,
) {
    let entry = row(op.op_type());
    // IC1: the diagram summarises the operation's shape, so it comes first
    // and the parameter rows follow it.
    let drew = match &entry.diagram {
        OpDiagram::Stepover => match StepoverPattern::from_operation(op) {
            Some(pattern) => {
                draw_stepover_diagram(ui, &pattern);
                true
            }
            None => false,
        },
        OpDiagram::Draw(f) => f(op, ui),
        OpDiagram::Holes => draw_hole_diagram(ui, &drilled_holes(op, cx)),
        OpDiagram::None(_) => false,
    };
    if drew {
        ui.add_space(6.0);
    }
    (entry.draw)(ui, op, cx);
}

/// The centres and diameters of the holes the op drills, for
/// [`OpDiagram::Holes`]. A Drill hole has the size of its item (a point has
/// none); a Pin Drill drills each hole at its pin diameter.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: OperationConfig::AlignmentPinDrill)"
)]
fn drilled_holes(op: &OperationConfig, cx: &OpDrawCtx<'_>) -> Vec<([f64; 2], Option<f64>)> {
    match op {
        OperationConfig::AlignmentPinDrill(cfg) => cx
            .pin_holes
            .iter()
            .map(|&xy| (xy, Some(cfg.diameter)))
            .collect(),
        _ => cx.holes.map_or_else(Vec::new, |holes| {
            holes
                .holes
                .iter()
                .map(|h| ([h.xy.x, h.xy.y], h.diameter))
                .collect()
        }),
    }
}

/// The per-operation errors both validation entry points collect.
/// The Generate refusal for a stepover wider than the tool (F117).
pub(in crate::ui::properties) const STEPOVER_EXCEEDS_DIAMETER_REFUSAL: &str =
    "Stepover must not exceed the tool diameter";

pub(in crate::ui::properties) fn op_errors(
    op: &OperationConfig,
    cx: &OpValidateCtx<'_>,
    errs: &mut Vec<String>,
) {
    // W2.2: the tool kind is checked for every operation, from the core
    // registry row, with the text the generator refuses with.
    if let Some(text) = op.op_type().tool_refusal(cx.tool.tool_type.cutter_kind()) {
        errs.push(text);
    }
    // F117: core's one stepover rule, on every operation with a stepover,
    // as core's static check reads it. This gate refused
    // `stepover >= diameter` on Pocket and Adaptive alone, while core
    // flagged `>` on every op and the CLI generated.
    if rs_cam_core::diagnostics::adapters::from_static_checks::stepover_exceeds_diameter(
        op,
        cx.tool.diameter,
    )
    .is_some()
    {
        errs.push(STEPOVER_EXCEEDS_DIAMETER_REFUSAL.to_owned());
    }
    if let Some(check) = row(op.op_type()).validate {
        check(op, cx, errs);
    }
}

// ── The editor adapters ─────────────────────────────────────────────────
//
// Each one binds the config out of the enum and calls the editor with the
// arguments that editor reads. `row` selects by `op_type()`, so the `if
// let` always takes its arm.

macro_rules! editor {
    ($name:ident, $variant:ident, |$ui:ident, $cfg:ident, $cx:ident| $body:expr) => {
        fn $name($ui: &mut egui::Ui, op: &mut OperationConfig, $cx: &mut OpDrawCtx<'_>) {
            if let OperationConfig::$variant($cfg) = op {
                $body;
            }
        }
    };
}

editor!(ed_face, Face, |ui, cfg, cx| draw_face_params(
    ui,
    cfg,
    cx.pills,
    cx.depth_caution,
    cx.fields
));
editor!(ed_pocket, Pocket, |ui, cfg, cx| draw_pocket_params(
    ui,
    cfg,
    cx.pills,
    cx.model_areas,
    cx.fields
));
editor!(ed_profile, Profile, |ui, cfg, cx| draw_profile_params(
    ui,
    cfg,
    cx.pills,
    cx.through_cut,
    (cx.toolpath_id, &mut *cx.selection_ui),
    cx.fields
));
editor!(ed_adaptive, Adaptive, |ui, cfg, cx| draw_adaptive_params(
    ui, cfg, cx.pills, cx.fields
));
editor!(ed_vcarve, VCarve, |ui, cfg, cx| draw_vcarve_params(
    ui,
    cfg,
    cx.pills,
    cx.depth_caution,
    cx.fields
));
editor!(ed_inlay, Inlay, |ui, cfg, cx| draw_inlay_params(
    ui,
    cfg,
    cx.pills,
    cx.depth_caution,
    cx.fields
));
editor!(ed_inlay_plug, InlayPlug, |ui, cfg, cx| {
    draw_inlay_plug_params(ui, cfg, cx.pills, cx.depth_caution, cx.fields);
});
editor!(ed_zigzag, Zigzag, |ui, cfg, cx| draw_zigzag_params(
    ui, cfg, cx.pills, cx.fields
));
editor!(ed_trace, Trace, |ui, cfg, cx| draw_trace_params(
    ui,
    cfg,
    cx.pills,
    cx.depth_caution,
    cx.fields
));
editor!(ed_drill, Drill, |ui, cfg, cx| draw_drill_params(
    ui, cfg, cx.holes, cx.pills, cx.fields
));
editor!(ed_bore, Bore, |ui, cfg, cx| draw_bore_params(
    ui, cfg, cx.holes, cx.fields
));
editor!(ed_chamfer, Chamfer, |ui, cfg, cx| draw_chamfer_params(
    ui,
    cfg,
    cx.pills,
    cx.depth_caution,
    cx.fields
));
editor!(ed_dropcutter, DropCutter, |ui, cfg, cx| {
    draw_dropcutter_params(ui, cfg, cx.pills, cx.fields);
});
editor!(ed_adaptive3d, Adaptive3d, |ui, cfg, cx| {
    draw_adaptive3d_params(
        ui,
        cfg,
        cx.pills,
        cx.strategy_suggestion,
        cx.stock_source == StockSource::FromRemainingStock && cx.boundary_enabled,
        cx.stock_source == StockSource::FromRemainingStock,
        cx.fields,
    );
});
editor!(
    ed_waterline,
    Waterline,
    |ui, cfg, cx| draw_waterline_params(ui, cfg, cx.pills, cx.fields)
);
editor!(ed_pencil, Pencil, |ui, cfg, cx| draw_pencil_params(
    ui,
    cfg,
    cx.tools,
    cx.pills,
    cx.stock_source,
    cx.fields
));
editor!(ed_scallop, Scallop, |ui, cfg, cx| draw_scallop_params(
    ui, cfg, cx.pills, cx.fields
));
editor!(ed_unified_finish, UnifiedFinish, |ui, cfg, cx| {
    draw_unified_finish_params(
        ui,
        cfg,
        cx.pills,
        cx.resolved_claims_reference,
        cx.stock_source,
        cx.fields,
    );
});
editor!(ed_steep_shallow, SteepShallow, |ui, cfg, cx| {
    draw_steep_shallow_params(ui, cfg, cx.pills, cx.fields);
});
editor!(ed_ramp_finish, RampFinish, |ui, cfg, cx| {
    draw_ramp_finish_params(ui, cfg, cx.pills, cx.fields);
});
editor!(ed_spiral_finish, SpiralFinish, |ui, cfg, cx| {
    draw_spiral_finish_params(ui, cfg, cx.pills, cx.fields);
});
editor!(ed_radial_finish, RadialFinish, |ui, cfg, cx| {
    draw_radial_finish_params(ui, cfg, cx.pills, cx.fields);
});
editor!(ed_horizontal_finish, HorizontalFinish, |ui, cfg, cx| {
    draw_horizontal_finish_params(ui, cfg, cx.pills, cx.fields);
});
editor!(ed_project_curve, ProjectCurve, |ui, cfg, cx| {
    draw_project_curve_params(ui, cfg, cx.models, cx.pills, cx.fields);
});
editor!(ed_alignment_pin_drill, AlignmentPinDrill, |ui, cfg, cx| {
    draw_alignment_pin_drill_params(ui, cfg, cx.holes, cx.pills, cx.fields);
});

// ── The bespoke diagrams ────────────────────────────────────────────────
//
// Each one reads the op's own fields and returns true when it drew. F12:
// Adaptive, 3D Rough (an adaptive or contour-parallel clear is not an
// Archimedean spiral) and Project Curve (a fixed rectangle read no field)
// drew a picture that did not depend on the op; they draw none now.

fn dia_profile(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::Profile(cfg) = op else {
        return false;
    };
    // P6.1: On cuts on the line, so the diagram draws no offset (as
    // Trace with compensation None).
    let (label, offset) = match cfg.side {
        ProfileSide::Outside => ("Outside", Some("Outside")),
        ProfileSide::Inside => ("Inside", Some("Inside")),
        ProfileSide::On => ("On the line", None),
    };
    draw_outline_diagram(ui, &format!("Profile ({label})"), offset);
    true
}

fn dia_chamfer(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::Chamfer(cfg) = op else {
        return false;
    };
    let side = match cfg.side {
        ChamferSide::Outside => "Outside",
        ChamferSide::Inside => "Inside",
    };
    draw_outline_diagram(ui, &format!("Chamfer ({side})"), Some(side));
    true
}

/// P6.7 (O-1): Left and Right are sides of the drawn direction, not inside
/// and outside of a loop, so the Trace diagram draws an open line, its
/// direction and the tool on its side.
fn dia_trace(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    use super::shape_diagrams::{TraceDiagramSide, draw_trace_diagram};
    use crate::state::toolpath::TraceCompensation;
    let OperationConfig::Trace(cfg) = op else {
        return false;
    };
    let side = match cfg.compensation {
        TraceCompensation::None => TraceDiagramSide::On,
        TraceCompensation::Left => TraceDiagramSide::Left,
        TraceCompensation::Right => TraceDiagramSide::Right,
    };
    let label = super::engrave::trace_compensation_label(cfg.compensation);
    draw_trace_diagram(ui, &format!("Trace ({label})"), side);
    true
}

fn dia_spiral_finish(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::SpiralFinish(cfg) = op else {
        return false;
    };
    let outward = cfg.direction == crate::state::toolpath::SpiralDirection::InsideOut;
    // P10: no stepover (no tool), no diagram.
    let Some(stepover) = cfg.stepover else {
        return false;
    };
    draw_spiral_diagram(ui, stepover, outward);
    true
}

fn dia_radial_finish(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::RadialFinish(cfg) = op else {
        return false;
    };
    draw_radial_diagram(ui, cfg.angular_step);
    true
}

fn dia_pencil(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::Pencil(cfg) = op else {
        return false;
    };
    // P10: no offset stepover (no tool), no diagram.
    let Some(offset_stepover) = cfg.offset_stepover else {
        return false;
    };
    draw_pencil_diagram(ui, cfg.num_offset_passes, offset_stepover);
    true
}

fn dia_steep_shallow(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::SteepShallow(cfg) = op else {
        return false;
    };
    draw_steep_shallow_diagram(ui, cfg.threshold_angle);
    true
}

fn dia_ramp_finish(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::RampFinish(cfg) = op else {
        return false;
    };
    // P10: no step (no tool), no diagram.
    let Some(max_stepdown) = cfg.max_stepdown else {
        return false;
    };
    draw_ramp_finish_diagram(ui, max_stepdown);
    true
}

/// S11: an unset depth has no diagram. F12: and no sentence in its place.
fn dia_inlay(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::Inlay(cfg) = op else {
        return false;
    };
    let Some(depth) = cfg.pocket_depth else {
        return false;
    };
    draw_inlay_diagram(ui, depth, None);
    true
}

/// S11: an unset depth has no diagram. F12: and no sentence in its place.
fn dia_inlay_plug(op: &OperationConfig, ui: &mut egui::Ui) -> bool {
    let OperationConfig::InlayPlug(cfg) = op else {
        return false;
    };
    let Some(depth) = cfg.pocket_depth else {
        return false;
    };
    draw_inlay_diagram(ui, depth, Some(cfg.glue_gap));
    true
}

// ── The validation arms ─────────────────────────────────────────────────
//
// `validate_toolpath` and `validate_toolpath_config` each carried a copy of
// this match — byte for byte, including the messages. One table, two
// callers.

fn val_drill(op: &OperationConfig, cx: &OpValidateCtx<'_>, errs: &mut Vec<String>) {
    let OperationConfig::Drill(_) = op else {
        return;
    };
    if let Some(msg) = super::validate::hole_refusal(cx.ctx, cx.toolpath_id) {
        errs.push(msg.to_owned());
    }
}

// ── The table ───────────────────────────────────────────────────────────

/// One row per operation, each a named constant. [`row`] matches every
/// `OperationType` with no wildcard, so a new operation does not compile
/// without its row.
const ROW_FACE: OpUiRow = OpUiRow {
    op: OperationType::Face,
    draw: ed_face,
    diagram: OpDiagram::Stepover,
    validate: None,
    entry: None,
};
const ROW_POCKET: OpUiRow = OpUiRow {
    op: OperationType::Pocket,
    draw: ed_pocket,
    diagram: OpDiagram::Stepover,
    validate: None,
    entry: None,
};
const ROW_PROFILE: OpUiRow = OpUiRow {
    op: OperationType::Profile,
    draw: ed_profile,
    diagram: OpDiagram::Draw(dia_profile),
    validate: None,
    entry: None,
};
const ROW_ADAPTIVE: OpUiRow = OpUiRow {
    op: OperationType::Adaptive,
    draw: ed_adaptive,
    diagram: OpDiagram::None(
        "an adaptive clear follows the material, not an Archimedean spiral; the \
         viewport shows the real path",
    ),
    validate: None,
    entry: None,
};
const ROW_V_CARVE: OpUiRow = OpUiRow {
    op: OperationType::VCarve,
    draw: ed_vcarve,
    diagram: OpDiagram::Stepover,
    validate: None,
    entry: None,
};
const ROW_INLAY: OpUiRow = OpUiRow {
    op: OperationType::Inlay,
    draw: ed_inlay,
    diagram: OpDiagram::Draw(dia_inlay),
    validate: None,
    entry: None,
};
const ROW_INLAY_PLUG: OpUiRow = OpUiRow {
    op: OperationType::InlayPlug,
    draw: ed_inlay_plug,
    diagram: OpDiagram::Draw(dia_inlay_plug),
    validate: None,
    entry: None,
};
const ROW_ZIGZAG: OpUiRow = OpUiRow {
    op: OperationType::Zigzag,
    draw: ed_zigzag,
    diagram: OpDiagram::Stepover,
    validate: None,
    entry: None,
};
const ROW_TRACE: OpUiRow = OpUiRow {
    op: OperationType::Trace,
    draw: ed_trace,
    diagram: OpDiagram::Draw(dia_trace),
    validate: None,
    entry: None,
};
const ROW_DRILL: OpUiRow = OpUiRow {
    op: OperationType::Drill,
    draw: ed_drill,
    diagram: OpDiagram::Holes,
    validate: Some(val_drill),
    entry: None,
};
const ROW_BORE: OpUiRow = OpUiRow {
    op: OperationType::Bore,
    draw: ed_bore,
    diagram: OpDiagram::None(
        "A Bore cuts one helix in each circle; the viewport shows the circles and the helix.",
    ),
    validate: None,
    entry: None,
};
const ROW_CHAMFER: OpUiRow = OpUiRow {
    op: OperationType::Chamfer,
    draw: ed_chamfer,
    diagram: OpDiagram::Draw(dia_chamfer),
    validate: None,
    entry: None,
};
const ROW_DROP_CUTTER: OpUiRow = OpUiRow {
    op: OperationType::DropCutter,
    draw: ed_dropcutter,
    diagram: OpDiagram::Stepover,
    validate: None,
    entry: None,
};
const ROW_ADAPTIVE3D: OpUiRow = OpUiRow {
    op: OperationType::Adaptive3d,
    draw: ed_adaptive3d,
    diagram: OpDiagram::None(
        "a 3D rough clears each level by contour-parallel or geodesic offsets, \
         not an Archimedean spiral; the viewport shows the real path",
    ),
    validate: None,
    entry: Some(draw_adaptive3d_entry_rows),
};
const ROW_WATERLINE: OpUiRow = OpUiRow {
    op: OperationType::Waterline,
    draw: ed_waterline,
    diagram: OpDiagram::None(
        "the Z step is a vertical step; a plan view of inset rings drew it as an \
         XY stepover",
    ),
    validate: None,
    entry: None,
};
const ROW_PENCIL: OpUiRow = OpUiRow {
    op: OperationType::Pencil,
    draw: ed_pencil,
    diagram: OpDiagram::Draw(dia_pencil),
    validate: None,
    entry: None,
};
const ROW_SCALLOP: OpUiRow = OpUiRow {
    op: OperationType::Scallop,
    draw: ed_scallop,
    diagram: OpDiagram::None(
        "the scallop step follows the surface slope and the tool tip; the Pocket \
         contour picture with a fixed step misreported it",
    ),
    validate: None,
    entry: None,
};
const ROW_UNIFIED_FINISH: OpUiRow = OpUiRow {
    op: OperationType::UnifiedFinish,
    draw: ed_unified_finish,
    // UI-05: this operation drew NO diagram before the table, through
    // the `_ => {}` fallback. It plans three bands at once, so no one
    // stepover picture is honest about what it cuts.
    diagram: OpDiagram::None(
        "the unified planner runs three bands; one stepover picture would \
         misreport two of them",
    ),
    validate: None,
    entry: None,
};
const ROW_STEEP_SHALLOW: OpUiRow = OpUiRow {
    op: OperationType::SteepShallow,
    draw: ed_steep_shallow,
    diagram: OpDiagram::Draw(dia_steep_shallow),
    validate: None,
    entry: None,
};
const ROW_RAMP_FINISH: OpUiRow = OpUiRow {
    op: OperationType::RampFinish,
    draw: ed_ramp_finish,
    diagram: OpDiagram::Draw(dia_ramp_finish),
    validate: None,
    entry: None,
};
const ROW_SPIRAL_FINISH: OpUiRow = OpUiRow {
    op: OperationType::SpiralFinish,
    draw: ed_spiral_finish,
    diagram: OpDiagram::Draw(dia_spiral_finish),
    validate: None,
    entry: None,
};
const ROW_RADIAL_FINISH: OpUiRow = OpUiRow {
    op: OperationType::RadialFinish,
    draw: ed_radial_finish,
    diagram: OpDiagram::Draw(dia_radial_finish),
    validate: None,
    entry: None,
};
const ROW_HORIZONTAL_FINISH: OpUiRow = OpUiRow {
    op: OperationType::HorizontalFinish,
    draw: ed_horizontal_finish,
    diagram: OpDiagram::Stepover,
    validate: None,
    entry: None,
};
const ROW_PROJECT_CURVE: OpUiRow = OpUiRow {
    op: OperationType::ProjectCurve,
    draw: ed_project_curve,
    diagram: OpDiagram::None(
        "the curves are the picked drawing items; a fixed rectangle read no field \
         of the op",
    ),
    validate: None,
    entry: None,
};
const ROW_ALIGNMENT_PIN_DRILL: OpUiRow = OpUiRow {
    op: OperationType::AlignmentPinDrill,
    draw: ed_alignment_pin_drill,
    diagram: OpDiagram::Holes,
    validate: None,
    entry: None,
};

/// Every row, in catalogue order. `operations_registry` holds it against
/// `OperationType::ALL`.
pub static OP_UI_ROWS: &[&OpUiRow] = &[
    &ROW_FACE,
    &ROW_POCKET,
    &ROW_PROFILE,
    &ROW_ADAPTIVE,
    &ROW_V_CARVE,
    &ROW_INLAY,
    &ROW_INLAY_PLUG,
    &ROW_ZIGZAG,
    &ROW_TRACE,
    &ROW_DRILL,
    &ROW_BORE,
    &ROW_CHAMFER,
    &ROW_DROP_CUTTER,
    &ROW_ADAPTIVE3D,
    &ROW_WATERLINE,
    &ROW_PENCIL,
    &ROW_SCALLOP,
    &ROW_UNIFIED_FINISH,
    &ROW_STEEP_SHALLOW,
    &ROW_RAMP_FINISH,
    &ROW_SPIRAL_FINISH,
    &ROW_RADIAL_FINISH,
    &ROW_HORIZONTAL_FINISH,
    &ROW_PROJECT_CURVE,
    &ROW_ALIGNMENT_PIN_DRILL,
];

#[cfg(test)]
mod tests {
    use rs_cam_core::compute::catalog::EntryContract;

    /// F25 (GUI fix plan Stage 5 P4): a row has entry rows exactly when
    /// core says that the op plans its own entries (K4
    /// `EntryContract::Planner`) AND the op has the parameter `entry_style`.
    /// Such an op draws its entry choice in "Entry & exit" on Linking; a
    /// Planner op with no `entry_style` (it has no entry choice) draws none.
    ///
    /// Red proof: set `entry: None` in `ROW_ADAPTIVE3D`.
    #[test]
    fn the_entry_rows_follow_the_planner_contract_f25() {
        let mut with_rows = 0_usize;
        let mut planner = 0_usize;
        for row in super::OP_UI_ROWS {
            let core = row.op.registry_entry();
            let plans = match core.entry {
                EntryContract::Planner { .. } => true,
                EntryContract::Dressup { .. }
                | EntryContract::DescentIsCut
                | EntryContract::StraightPlunge { .. } => false,
            };
            let has_style = core.params.defs.iter().any(|d| d.name == "entry_style");
            planner += usize::from(plans);
            with_rows += usize::from(row.entry.is_some());
            assert_eq!(
                row.entry.is_some(),
                plans && has_style,
                "{:?}: entry rows {}, planner {plans}, entry_style {has_style}",
                row.op,
                row.entry.is_some()
            );
        }
        // Non-vacuity: core has a Planner op, and one row draws entry rows.
        assert!(planner > 0, "core has no Planner op");
        assert!(with_rows > 0, "no row draws entry rows");
    }
}
