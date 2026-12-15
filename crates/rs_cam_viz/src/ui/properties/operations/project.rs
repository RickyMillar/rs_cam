use super::super::pills::PillSuggestions;

use crate::state::job::ModelId;
use crate::state::toolpath::{
    ProjectCurveConfig, ProjectCurveDirection, ProjectCurveProjection, ProjectCurveSide,
};
use rs_cam_core::compute::operation_configs::PROJECT_CURVE_POINT_CAUTION;

use super::super::linking_dressup::{Fields, check_param, param_row, plain_row};
use super::super::{advanced, dv, dv_opt, p};
use crate::ui::components::{DropDown, choice};
use rs_cam_core::compute::catalog::OperationType;

/// The hover of the Direction row.
const DIRECTION_HOVER: &str = "From Above projects down (Z-down) and engraves the top surface. \
    From Below projects up (Z-up) and engraves the bottom surface.";

/// The hover of the Side row.
const SIDE_HOVER: &str = "Closed rings only. Open paths always trace on the line. \
    On Line puts the tool centre on the curve. Inside and Outside offset the path \
    by the tool radius, so the cut stays on that side of the line.";

pub(in crate::ui::properties) fn draw_project_curve_params(
    ui: &mut egui::Ui,
    cfg: &mut ProjectCurveConfig,
    models: &[(ModelId, String)],
    _pills: Option<&PillSuggestions>,
    fields: Fields<'_>,
) {
    // Project-curve is an engraving op (single-line tracing onto a 3D
    // surface). No stepover/DOC pills; feed/plunge are edited on the
    // Feeds & Speeds tab (W3.2).

    // IC1: every row is a `PropRow`, so the labels share one column. The
    // two sampling dials are in the Advanced section.
    // Surface model selector — lets the user pick a different model for
    // the 3D surface.
    let label = if let Some(surface_id) = cfg.surface_model_id {
        models
            .iter()
            .find(|(id, _)| *id == surface_id)
            .map(|(_, name)| name.as_str())
            .unwrap_or("(missing)")
    } else {
        "(same as input)"
    };
    let _ = DropDown::new("proj_surface_model", label)
        .in_row(plain_row(
            "Surface",
            Some("The model the curve projects onto. Empty: the input model."),
        ))
        .show_ui(ui, |ui| {
            // The first entry uses the input model.
            if crate::ui::automation::selectable_label(
                ui,
                cfg.surface_model_id.is_none(),
                "(same as input)",
            )
            .clicked()
            {
                cfg.surface_model_id = None;
            }
            for (id, name) in models {
                if crate::ui::automation::selectable_label(
                    ui,
                    cfg.surface_model_id == Some(*id),
                    name.as_str(),
                )
                .clicked()
                {
                    cfg.surface_model_id = Some(*id);
                }
            }
        });

    // Projection direction
    let _ = choice::pick(
        ui,
        plain_row("Direction", Some(DIRECTION_HOVER)),
        "proj_direction",
        &mut cfg.direction,
        &[
            (ProjectCurveDirection::FromAbove, "From Above"),
            (ProjectCurveDirection::FromBelow, "From Below"),
        ],
    );

    // Projection mode. Point is a deliberate choice: the row hover and
    // the static caution diagnostic carry the same sentence.
    let projection_hover = format!(
        "Cutter drops the real cutter on the surface. The tool body does not cut the surface. \
         Point: tip Z = the surface Z under the curve + the depth. {PROJECT_CURVE_POINT_CAUTION}"
    );
    let projection = p(OperationType::ProjectCurve, "projection", "Projection");
    let projection_state = fields.state(projection.name);
    let _ = choice::pick(
        ui,
        param_row(projection, &projection_state).hover(Some(&projection_hover)),
        "proj_projection",
        &mut cfg.projection,
        &[
            (ProjectCurveProjection::Cutter, "Cutter"),
            (ProjectCurveProjection::Point, "Point"),
        ],
    );

    // Tool radius compensation side (closed rings only)
    let _ = choice::pick(
        ui,
        plain_row("Side", Some(SIDE_HOVER)),
        "proj_side",
        &mut cfg.side,
        &[
            (ProjectCurveSide::Center, "On Line"),
            (ProjectCurveSide::Inside, "Inside"),
            (ProjectCurveSide::Outside, "Outside"),
        ],
    );

    dv_opt(
        ui,
        p(OperationType::ProjectCurve, "depth", "Depth"),
        &mut cfg.depth,
        " mm",
        0.1,
        None,
        fields,
    );
    // P33: an optional key. Empty cuts the full depth in one pass.
    dv_opt(
        ui,
        p(
            OperationType::ProjectCurve,
            "depth_per_pass",
            "Depth per pass",
        ),
        &mut cfg.depth_per_pass,
        " mm",
        0.1,
        Some("one pass"),
        fields,
    );
    advanced(ui, "proj_adv", |ui| {
        // P35 F: an optional key. Empty cuts on the curve.
        dv_opt(
            ui,
            p(
                OperationType::ProjectCurve,
                "lateral_offset",
                "Lateral offset",
            ),
            &mut cfg.lateral_offset,
            " mm",
            0.1,
            Some("on the curve"),
            fields,
        );
        // P35 G: a switch, off by default.
        let _ = check_param(
            ui,
            p(
                OperationType::ProjectCurve,
                "keep_within_flute_length",
                "Keep within flute length",
            ),
            &mut cfg.keep_within_flute_length,
            fields,
        );
        dv(
            ui,
            p(
                OperationType::ProjectCurve,
                "point_spacing",
                "Point spacing",
            ),
            &mut cfg.point_spacing,
            " mm",
            0.1,
            fields,
        );
        // Chaining is OFF at 0.0 and ships that way — the row's hover (the
        // registry help of `chain_distance_mm`) says so.
        dv(
            ui,
            p(
                OperationType::ProjectCurve,
                "chain_distance_mm",
                "Chain distance",
            ),
            &mut cfg.chain_distance_mm,
            " mm",
            0.1,
            fields,
        );
    });
}
