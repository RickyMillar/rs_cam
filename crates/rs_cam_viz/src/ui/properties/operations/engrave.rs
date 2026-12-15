use super::super::pills::PillSuggestions;

use crate::state::toolpath::{ChamferConfig, ChamferSide, TraceCompensation, TraceConfig};

use super::super::linking_dressup::{Fields, pick_param, plain_row};
use super::super::{dv, dv_opt, p};
use super::DepthBeyondStock;
use crate::ui::components::choice;
use rs_cam_core::compute::catalog::OperationType;

/// The label of a Trace compensation (P6.7, O-1): the tool on the line,
/// or on one side of the drawn direction.
pub(super) fn trace_compensation_label(compensation: TraceCompensation) -> &'static str {
    match compensation {
        TraceCompensation::None => "On the line",
        TraceCompensation::Left => "Left of the drawn direction",
        TraceCompensation::Right => "Right of the drawn direction",
    }
}

/// The hover of the Trace Compensation row.
const TRACE_COMPENSATION_HOVER: &str =
    "Left and Right are relative to the drawn direction of each line, closed loops included.";

pub(in crate::ui::properties) fn draw_trace_params(
    ui: &mut egui::Ui,
    cfg: &mut TraceConfig,
    _pills: Option<&PillSuggestions>,
    depth_caution: Option<&DepthBeyondStock>,
    fields: Fields<'_>,
) {
    // G-DEPTHSTOCK: the caution is the outline of the Depth row.
    let fields = fields.with_depth_caution("depth", depth_caution);
    // Spec: trace doesn't get stepover/DOC pills (engraving op — LUT
    // axial/radial recommendations don't speak to single-line tracing).
    // Feed/plunge are edited on the Feeds & Speeds tab (W3.2).
    // P6.7 (O-1): Left and Right are relative to the drawn direction
    // of each line, closed loops included.
    let _ = choice::pick(
        ui,
        plain_row("Compensation", Some(TRACE_COMPENSATION_HOVER)),
        "trace_comp",
        &mut cfg.compensation,
        &[
            TraceCompensation::None,
            TraceCompensation::Left,
            TraceCompensation::Right,
        ]
        .map(|c| (c, trace_compensation_label(c))),
    );
    dv_opt(
        ui,
        p(OperationType::Trace, "depth", "Depth"),
        &mut cfg.depth,
        " mm",
        0.1,
        None,
        fields,
    );
    dv_opt(
        ui,
        p(OperationType::Trace, "depth_per_pass", "Depth/pass"),
        &mut cfg.depth_per_pass,
        " mm",
        0.1,
        None,
        fields,
    );
    super::boundary_2d::region_ordering_row(ui, "trace_ord", &mut cfg.region_ordering);
}

pub(in crate::ui::properties) fn draw_chamfer_params(
    ui: &mut egui::Ui,
    cfg: &mut ChamferConfig,
    _pills: Option<&PillSuggestions>,
    depth_caution: Option<&DepthBeyondStock>,
    fields: Fields<'_>,
) {
    // G-DEPTHSTOCK: the chamfer depth comes from the width, so the caution
    // is the outline of the Chamfer width row.
    let fields = fields.with_depth_caution("chamfer_width", depth_caution);
    // Chamfer width/tip offset are geometry-driven, not feeds-driven; feed/
    // plunge are edited on the Feeds & Speeds tab (W3.2).
    // W1.3b: the side says where the material is; the bevel goes into it
    // at every ring of the outline, holes included.
    let _ = pick_param(
        ui,
        p(OperationType::Chamfer, "side", "Side"),
        &mut cfg.side,
        &[
            (ChamferSide::Outside, "Outside"),
            (ChamferSide::Inside, "Inside"),
        ],
        fields,
    );
    dv(
        ui,
        p(OperationType::Chamfer, "chamfer_width", "Chamfer width"),
        &mut cfg.chamfer_width,
        " mm",
        0.1,
        fields,
    );
    dv(
        ui,
        p(OperationType::Chamfer, "tip_offset", "Tip offset"),
        &mut cfg.tip_offset,
        " mm",
        0.01,
        fields,
    );
}
