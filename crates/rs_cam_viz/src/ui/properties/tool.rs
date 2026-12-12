use crate::state::job::{BitCutDirection, ToolConfig, ToolMaterial, ToolType};
use crate::ui::components::{DropDown, NumberSpec, OneLine, PropRow, choice};
use crate::ui::theme;
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, SizeUnits, ToolDimension, ToolFact,
};
use rs_cam_core::tool::size_units;

/// The "Size in" choices, in the order the selector shows them.
const SIZE_UNIT_CHOICES: &[(SizeUnits, &str)] = &[
    (SizeUnits::Metric, SizeUnits::Metric.label()),
    (SizeUnits::Imperial, SizeUnits::Imperial.label()),
];

/// TOO-003 — what the operator asked the tool editor to do this frame.
/// The properties panel edits a draft clone; the caller commits or
/// discards based on this.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolEditAction {
    /// No commit action this frame (the draft may still have been edited).
    None,
    /// Commit the draft to the session.
    Apply,
    /// Discard the draft and restore the committed tool.
    Revert,
}

/// Draw the tool editor for `draft` (a clone of the committed tool).
/// `modified` is whether the draft differs from the committed tool; when
/// true a "● modified — Apply / Revert" affordance is shown so the
/// pending-until-committed state is legible (matching the Tool Library
/// modal's draft-then-Save model — TOO-003). Returns the operator action.
pub fn draw(
    ui: &mut egui::Ui,
    tool: &mut ToolConfig,
    modified: bool,
    panels: &mut crate::state::panels::PanelDrafts,
    head: &rs_cam_core::machine::head::MachineHead,
) -> ToolEditAction {
    ui.heading(&tool.name);
    ui.label(egui::RichText::new(tool.label()).color(crate::ui::tokens::TEXT_FAINT));
    ui.separator();

    draw_tool_fields(ui, tool, Some(head), Some(&mut panels.focus_name));

    // TOO-003 — commit affordance. Edits are pending until Apply (or until
    // the user navigates away, which auto-commits); Revert discards them.
    ui.add_space(8.0);
    ui.separator();
    let mut action = ToolEditAction::None;
    // F029: the editor commits only a draft inside its domain. The core
    // door refuses the rest too; this line says why before the click.
    let refusal = tool.validate().err();
    if let Some(e) = &refusal {
        ui.label(egui::RichText::new(format!("Cannot apply: {e}")).color(theme::ERROR));
    }
    ui.horizontal(|ui| {
        if modified {
            ui.label(
                egui::RichText::new("\u{25CF} modified")
                    .small()
                    .color(theme::WARNING),
            );
            if ui
                .add_enabled(refusal.is_none(), egui::Button::new("Apply"))
                .on_hover_text("Commit these edits to the project tool.")
                .clicked()
            {
                action = ToolEditAction::Apply;
            }
            if ui
                .button("Revert")
                .on_hover_text("Discard these edits and restore the saved values.")
                .clicked()
            {
                action = ToolEditAction::Revert;
            }
        } else {
            ui.label(
                egui::RichText::new("\u{2713} saved")
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        }
    });

    ui.add_space(8.0);
    ui.separator();
    // Save this tool into a reusable library catalog. Importing it later
    // (Add Tool ▸ From library) copies a fresh snapshot into a project.
    // TOO-004: add-or-replace by geometry signature, so re-saving an edited
    // tool overwrites its catalog entry instead of silently piling up
    // duplicates that only the modal's Dedupe button could clean.
    // UI-09: the catalog name and the status line are typed state on
    // `AppState`, not egui temporary memory.
    let save_row = PropRow::new("Save to library")
        .action("Save")
        .action_hover("Add to the catalog, or overwrite the matching entry if one exists.")
        .show(ui, |ui| {
            ui.add_sized(
                ui.available_size(),
                egui::TextEdit::singleline(&mut panels.tool_catalog_name)
                    .hint_text("catalog e.g. endmills"),
            )
        });
    let trimmed = panels.tool_catalog_name.trim().to_owned();
    // The kit action has no disabled state: a click with no catalog name
    // saves nothing.
    let save_clicked = save_row.action_clicked && !trimmed.is_empty();
    if save_clicked {
        match rs_cam_core::io::tool_library::add_or_replace_tool(&trimmed, tool.clone()) {
            // F176: a replace names the entry it overwrote, so a Save
            // that hits another tool with the same geometry is visible.
            Ok((path, Some(old))) => {
                panels.tool_catalog_status = format!(
                    "Replaced '{}' with '{}' in {}",
                    old.name,
                    tool.name,
                    path.display()
                );
            }
            Ok((path, None)) => {
                panels.tool_catalog_status = format!("Saved '{}' in {}", tool.name, path.display());
            }
            Err(e) => {
                tracing::error!("tool library save failed: {e}");
                panels.tool_catalog_status = format!("Save failed: {e}");
            }
        }
    }
    if !panels.tool_catalog_status.is_empty() {
        ui.label(
            egui::RichText::new(&panels.tool_catalog_status)
                .small()
                .weak(),
        );
    }

    action
}

/// Draw the editable tool fields (name, type, params, preview, holder).
/// Shared by the properties panel and the Tool Library modal's edit form.
///
/// `head` is the project machine head the preview draws above the holder
/// face (H2). `None` draws the head a project without a `head` table reads.
///
/// `focus_name` is the Rename flag of a row menu (`PanelDrafts::focus_name`):
/// when set, the Name row takes the keyboard focus once. The Tool Library
/// modal has no row menu and gives `None`.
pub(crate) fn draw_tool_fields(
    ui: &mut egui::Ui,
    tool: &mut ToolConfig,
    head: Option<&rs_cam_core::machine::head::MachineHead>,
    focus_name: Option<&mut bool>,
) {
    // Editable name
    let name_row = PropRow::new("Name").show_widget(ui, egui::TextEdit::singleline(&mut tool.name));
    if let Some(flag) = focus_name {
        crate::ui::components::take_name_focus(ui, &name_row.inner, flag);
    }

    ui.add_space(4.0);

    // Tool type selector.
    //
    // Switching type IN PLACE has to fix up geometry, or it builds a tool
    // the cutter constructors reject. `ToolConfig::new_default` normalises
    // (cross-type geometry zeroed), so a tool switched EndMill -> VBit
    // arrives with `included_angle = 0.0`, which `VBitEndmill::new` refuses
    // (F029; it used to assert, a panic reached from a combo box). Tapered
    // ball needs both `taper_half_angle` and `shaft_diameter >= diameter`.
    //
    // So on a change: drop the geometry the OLD type owned, then refill
    // whatever the NEW type requires from that type's own defaults. Both
    // halves live in core so this stays free of per-type knowledge.
    let previous_type = tool.tool_type;
    let types: Vec<(ToolType, &str)> = ToolType::ALL.iter().map(|&t| (t, t.label())).collect();
    let _ = choice::pick(
        ui,
        PropRow::new("Type"),
        "tool_type",
        &mut tool.tool_type,
        &types,
    );
    if tool.tool_type != previous_type {
        tool.normalize_geometry();
        let defaults = ToolConfig::new_default(tool.id, tool.tool_type);
        for field in tool.missing_defining_geometry() {
            field.set_on(tool, field.value_of(&defaults));
        }
    }

    ui.add_space(8.0);

    // The name names a tip size the geometry does not have (for example
    // "2mm tip" on a Ø1.00 tool). Advisory: the name is free text.
    if let Some(caution) = tool.name_tip_size_mismatch().and_then(|m| m.caution_line()) {
        ui.label(
            egui::RichText::new(format!("{} {caution}", crate::ui::tokens::GLYPH_CAUTION))
                .color(crate::ui::tokens::CAUTION),
        );
        ui.add_space(4.0);
    }

    // The unit the size is shown and typed in. A display and entry
    // convention only: the draft keeps every length in mm, and the edit
    // reaches the session through the same Apply as every other field.
    // Until the operator picks one, the unit follows the name (a `1/4"`
    // name reads in inches).
    let mut units = tool.effective_size_units();
    if choice::pick(
        ui,
        PropRow::new("Size in").hover(Some(
            "The unit the tool size is shown and typed in. Lengths stay in mm.",
        )),
        "tool_size_units",
        &mut units,
        SIZE_UNIT_CHOICES,
    ) {
        tool.size_units = Some(units);
    }

    // F210: every drag range below is `ToolDimension::ui_range`, a GUI
    // convenience. The domain that refuses a tool is
    // `ToolDimension::domain`, which `ToolConfig::validate` reads.
    let flute_range = ToolDimension::FluteCount.ui_range(tool.diameter);

    // One convention: `Ø` is a diameter, `R` a radius. A tapered ball's
    // `diameter` is the TIP, so its label says "Tip Ø", and a ball tip
    // shows its radius under the field so the operator can compare it with
    // an "R1.0" vendor name. The field shows and accepts the size in
    // `units` (`1/4`, `1/4"`, `0.25in`, `6mm`). The kit numeric field has
    // no entry formatter, so this row keeps its own DragValue (the size
    // entry text and parser of `size_units`).
    let diameter_label = tool.diameter_field_label();
    let tip_radius = tool.derived_tip_radius_text();
    let diameter_range = ToolDimension::Diameter.ui_range(tool.diameter);
    let diameter_unit = match units {
        SizeUnits::Metric => "mm",
        SizeUnits::Imperial => "",
    };
    let _ = PropRow::new(diameter_label)
        .unit(diameter_unit)
        .numeric()
        .show(ui, |ui| {
            let drag = egui::DragValue::new(&mut tool.diameter)
                .speed(0.1)
                .range(diameter_range)
                .clamp_existing_to_range(false)
                .custom_parser(move |text| size_units::parse_length_entry(text, units));
            let drag = match units {
                SizeUnits::Imperial => {
                    drag.custom_formatter(move |mm, _| size_units::entry_text(mm, units))
                }
                SizeUnits::Metric => drag,
            };
            ui.add_sized(ui.available_size(), drag)
        });
    if let Some(tip_radius) = tip_radius {
        let _ = PropRow::note(
            ui,
            OneLine::new(tip_radius).color(crate::ui::tokens::TEXT_FAINT),
        );
    }

    // K3 (feeds contract P6): the row edits a copy; a change writes
    // `ToolFact::Stated`, and a frame with no change writes nothing.
    let mut cutting_length = tool.cutting_length_planning_mm();
    let _ = PropRow::new("Cutting Length").unit("mm").number(
        ui,
        &mut cutting_length,
        &NumberSpec::new(0.5)
            .range(ToolDimension::CuttingLength.ui_range(tool.diameter))
            .keep_out_of_range(),
    );
    if cutting_length.to_bits() != tool.cutting_length_planning_mm().to_bits() {
        tool.set_cutting_length(ToolFact::Stated(cutting_length));
    }

    // Flute count (critical for feeds calculation): an integer field. The
    // drag speed 1.0 is the egui `DragValue` default that the raw field
    // used.
    let mut flutes_i = tool.flute_count_planning() as i32;
    if PropRow::new("Flutes")
        .number(
            ui,
            &mut flutes_i,
            &NumberSpec::new(1.0)
                .range(
                    f64::from(*flute_range.start() as i32)..=f64::from(*flute_range.end() as i32),
                )
                .keep_out_of_range(),
        )
        .inner
        .changed()
    {
        tool.set_flute_count(ToolFact::Stated(flutes_i.max(1) as u32));
    }

    // P24a: a straight flute has no helix. The row shows 0 and takes no
    // edit; the Cut Dir choice is the control.
    let straight = tool.cut_direction == BitCutDirection::Straight;
    let helix_range = ToolDimension::HelixDeg.ui_range(tool.diameter);
    let _ = ui.add_enabled_ui(!straight, |ui| {
        PropRow::new("Helix").unit("deg").number(
            ui,
            &mut tool.helix_deg,
            &NumberSpec::new(1.0).range(helix_range).keep_out_of_range(),
        )
    });

    if matches!(tool.tool_type, ToolType::EndMill) {
        let _ = PropRow::new("Corner Radius").unit("mm").number(
            ui,
            &mut tool.corner_radius_mm,
            &NumberSpec::new(0.01)
                .range(ToolDimension::CornerRadiusMm.ui_range(tool.diameter))
                .keep_out_of_range(),
        );
    }

    // Tool material
    let materials: Vec<(ToolMaterial, &str)> =
        ToolMaterial::ALL.iter().map(|&m| (m, m.label())).collect();
    let _ = choice::pick(
        ui,
        PropRow::new("Material"),
        "tool_material",
        &mut tool.tool_material,
        &materials,
    );

    // Cut direction
    let directions: Vec<(BitCutDirection, &str)> = BitCutDirection::ALL
        .iter()
        .map(|&d| (d, d.label()))
        .collect();
    let _ = choice::pick(
        ui,
        PropRow::new("Cut Dir"),
        "cut_direction",
        &mut tool.cut_direction,
        &directions,
    );
    // P24a: "Straight" writes helix 0 in the same edit.
    let _ = tool.hold_flute_form();

    // Type-specific parameters
    match tool.tool_type {
        ToolType::BullNose => {
            let _ = PropRow::new("Corner Radius").unit("mm").number(
                ui,
                &mut tool.corner_radius,
                &NumberSpec::new(0.05)
                    .range(ToolDimension::CornerRadius.ui_range(tool.diameter))
                    .keep_out_of_range(),
            );
        }
        ToolType::VBit => {
            let _ = PropRow::new("Included Angle").unit("deg").number(
                ui,
                &mut tool.included_angle,
                &NumberSpec::new(1.0)
                    .range(ToolDimension::IncludedAngle.ui_range(tool.diameter))
                    .keep_out_of_range(),
            );
            // D12: the flat tip is a required fact of a V-bit. Empty
            // until the operator states it (0 for a sharp point); an
            // estimate shows empty too, because it does not count.
            let stated_tip = tool.v_tip_diameter_fact().known().copied();
            let mut tip = stated_tip;
            let clear_hover = format!("Clear: {}", rs_cam_core::compute::not_set::SET_A_VALUE_HINT);
            let mut row = PropRow::new("Tip \u{00D8}").unit("mm");
            if tip.is_some() {
                row = row.action("Clear").action_hover(&clear_hover);
            }
            let out = row.optional_number(
                ui,
                &mut tip,
                &NumberSpec::new(0.05)
                    .range(ToolDimension::VTipDiameter.ui_range(tool.diameter))
                    .empty(rs_cam_core::compute::not_set::SET_A_VALUE_HINT),
            );
            if out.action_clicked {
                tip = None;
            }
            if tip != stated_tip {
                tool.set_v_tip_diameter(tip.map_or(ToolFact::Unknown, ToolFact::Stated));
            }
        }
        ToolType::TaperedBallNose => {
            let mut taper_half_angle = tool.taper_half_angle_planning_deg();
            let _ = PropRow::new("Taper Half-Angle").unit("deg").number(
                ui,
                &mut taper_half_angle,
                &NumberSpec::new(0.5)
                    .range(ToolDimension::TaperHalfAngle.ui_range(tool.diameter))
                    .keep_out_of_range(),
            );
            if taper_half_angle.to_bits() != tool.taper_half_angle_planning_deg().to_bits() {
                tool.set_taper_half_angle(ToolFact::Stated(taper_half_angle));
            }
            // TOO-005: the tapered "shaft diameter" (taper top) used to
            // sit here next to the holder "shank diameter", two near-
            // identical names for different geometry. It now lives in its
            // own "Cutter geometry" group below, distinct from Holder/Shank.
        }
        ToolType::EndMill | ToolType::BallNose => {}
    }

    // TOO-005 — "Cutter geometry" group: the tapered ball-nose upper-shaft
    // diameter (taper top), separated from the holder "Shank Ø (in collet)"
    // so the two diameters live under distinct headers, not as sibling rows.
    if matches!(tool.tool_type, ToolType::TaperedBallNose) {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Cutter geometry").strong());
        let _ = PropRow::new("Upper shaft \u{00D8} (taper top)")
            .unit("mm")
            .number(
                ui,
                &mut tool.shaft_diameter,
                &NumberSpec::new(0.1)
                    .range(ToolDimension::ShaftDiameter.ui_range(tool.diameter))
                    .keep_out_of_range(),
            );
    }

    ui.add_space(12.0);
    // K3 (feeds contract P6): a three-way choice, yes / no / not known. A
    // change writes `ToolFact::Stated`; "Not known" writes `Unknown`. "No"
    // starts from the stored measurement, else an empty one for the rows
    // below. D12: only a stated or catalogue fact counts, so an estimate
    // shows "Not known".
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Centre {
        Yes,
        No,
        Unknown,
    }
    const CENTRE_CHOICES: &[(Centre, &str)] = &[
        (Centre::Yes, "Yes"),
        (Centre::No, "No"),
        (Centre::Unknown, "Not known"),
    ];
    let stored = tool.centre_cutting_fact().known().copied();
    let before = match stored {
        Some(CentreCutting::Yes) => Centre::Yes,
        Some(CentreCutting::No(_)) => Centre::No,
        None => Centre::Unknown,
    };
    let mut centre = before;
    // IC1: the three segments do not fit beside the label at the rail
    // width, so a segmented row breaks onto a second line. The drop-down
    // keeps the choice on one row.
    let selected = CENTRE_CHOICES
        .iter()
        .find(|(value, _)| *value == centre)
        .map_or("", |(_, text)| *text);
    let _ = DropDown::new("tool_centre_cutting", selected)
        .in_row(PropRow::new("Cuts at centre"))
        .items(ui, &mut centre, CENTRE_CHOICES);
    if centre != before {
        tool.set_centre_cutting(match centre {
            Centre::Yes => ToolFact::Stated(CentreCutting::Yes),
            Centre::No => ToolFact::Stated(CentreCutting::No(
                tool.non_centre_cutting_geometry()
                    .unwrap_or(NonCentreCuttingGeometry {
                        centre_core_diameter_mm: 0.0,
                        blade_protrusion_mm: 0.0,
                    }),
            )),
            Centre::Unknown => ToolFact::Unknown,
        });
    }
    if let Some(stored) = tool.non_centre_cutting_geometry() {
        let mut geometry = stored;
        let _ = PropRow::new("Centre core Ø").unit("mm").number(
            ui,
            &mut geometry.centre_core_diameter_mm,
            &NumberSpec::new(0.1)
                .range(0.0..=tool.diameter)
                .keep_out_of_range(),
        );
        let _ = PropRow::new("Blade protrusion").unit("mm").number(
            ui,
            &mut geometry.blade_protrusion_mm,
            &NumberSpec::new(0.1)
                .range(0.0..=tool.diameter)
                .keep_out_of_range(),
        );
        if geometry != stored {
            tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(geometry)));
        }
    }

    // Cross-section preview
    ui.add_space(12.0);
    ui.label("Cross-Section Preview");
    draw_tool_preview(ui, tool, head);

    ui.add_space(12.0);
    // H1: the holder is the machine head, one for every tool, so the tool
    // panel holds the shank only. H2: the head editor is the Machine panel.
    let section =
        egui::CollapsingHeader::new(egui::RichText::new("Shank").color(theme::TEXT_HEADING))
            .id_salt("tool_holder_shank")
            .show(ui, |ui| {
                // TOO-005: role-bearing label, distinct from the tapered
                // "Upper shaft Ø" in the Cutter geometry group above.
                let mut shank_diameter = tool.shank_diameter_planning_mm();
                let _ = PropRow::new("Shank \u{00D8} (in collet)")
                    .unit("mm")
                    .number(
                        ui,
                        &mut shank_diameter,
                        &NumberSpec::new(rs_cam_core::tool::domain::SHANK_DRAG_STEP_MM)
                            .range(ToolDimension::ShankDiameter.ui_range(tool.diameter))
                            .keep_out_of_range(),
                    );
                if shank_diameter.to_bits() != tool.shank_diameter_planning_mm().to_bits() {
                    tool.set_shank_diameter(ToolFact::Stated(shank_diameter));
                }

                let stickout_range = ToolDimension::Stickout.ui_range(tool.diameter);
                let mut stickout = tool.stickout_planning_mm();
                let _ = PropRow::new("Stickout").unit("mm").number(
                    ui,
                    &mut stickout,
                    &NumberSpec::new(0.5)
                        .range(stickout_range)
                        .keep_out_of_range(),
                );
                if stickout.to_bits() != tool.stickout_planning_mm().to_bits() {
                    tool.set_stickout(ToolFact::Stated(stickout));
                }
            });
    crate::ui::automation::drawer(ui, "Shank", &section);

    // TOO-004 — Catalog metadata: vendor / product-id are now editable (they
    // previously rendered read-only in the library modal and were absent from
    // this shared editor), so a tool can carry correctable source provenance.
    ui.add_space(12.0);
    ui.collapsing("Catalog metadata", |ui| {
        let _ =
            PropRow::new("Vendor").show_widget(ui, egui::TextEdit::singleline(&mut tool.vendor));
        let _ = PropRow::new("Product ID")
            .show_widget(ui, egui::TextEdit::singleline(&mut tool.product_id));
    });
}

/// Draw a 2D cross-section preview of the full tool assembly.
///
/// Uses `profile_points()` from the `MillingCutter` trait so the preview
/// automatically matches the actual cutting geometry for any tool type.
///
/// H2: above the holder face it draws the machine `head`: the fixed parts,
/// then the dust shoe at its normal gap (the tool has no toolpath, so no
/// solved gap). A soft part draws lighter; a shelf has no width limit, so
/// it draws across the canvas. `None` draws the head a project without a
/// `head` table reads.
pub(crate) fn draw_tool_preview(
    ui: &mut egui::Ui,
    tool: &ToolConfig,
    head: Option<&rs_cam_core::machine::head::MachineHead>,
) {
    use rs_cam_core::tool::MillingCutter;

    let desired_size = egui::vec2(ui.available_width().min(240.0), 180.0);
    let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, crate::ui::tokens::DIAGRAM_CANVAS);

    let cx = rect.center().x;
    let bottom = rect.bottom() - 10.0;
    let draw_h = desired_size.y - 20.0; // vertical pixels available

    // F029: a draft outside its domain builds no cutter. The preview names
    // the refusal instead of a panic on the GUI thread.
    let tool_def = match crate::compute::worker::helpers::build_cutter(tool) {
        Ok(tool_def) => tool_def,
        Err(e) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("No preview: {e}"),
                egui::FontId::proportional(11.0),
                crate::ui::tokens::CAUTION,
            );
            return;
        }
    };
    let cutter_r = tool_def.radius() as f32;
    let cutting_len = tool_def.length() as f32;
    let unmodelled = rs_cam_core::machine::head::MachineHead::unmodelled();
    let head = head.unwrap_or(&unmodelled);
    let shoe = head
        .shoe
        .as_ref()
        .map_or(rs_cam_core::machine::head::ShoePosition::Clear, |shoe| {
            rs_cam_core::machine::head::ShoePosition::At {
                gap_mm: shoe.normal_gap_mm,
            }
        });
    // P22-0c-5 (design D7): the shank, the holder face and the head parts
    // are the zones of the mounted body (`ToolBodyDraw`, the one builder of
    // both drawings). The holder has no top in the model; the preview draws
    // it `HOLDER_DRAW_LENGTH_OVER_DIAMETER` diameters tall.
    let drawn = crate::render::sim_render::ToolBodyDraw::of(&tool_def, head, shoe);
    let shank_r = drawn.shank.map_or(0.0, |shank| shank.radius);
    let holder_face = drawn.holder_face;
    let parts = &drawn.head;
    let parts_top = parts.iter().map(|part| part.top).fold(0.0_f32, f32::max);
    let parts_r = parts.iter().map(|part| part.radius).fold(0.0_f32, f32::max);

    // Total height to display; clamp so preview isn't squished
    let total_h = holder_face
        .max(cutting_len)
        .max(parts_top)
        .max(cutting_len * 1.2);
    let max_r = cutter_r.max(shank_r).max(parts_r).max(0.1);

    // Scale: fit both width and height with padding
    let scale_x = (desired_size.x * 0.4) / max_r;
    let scale_y = draw_h / total_h.max(0.1);
    let scale = scale_x.min(scale_y);

    // The cutter is the subject of the drawing; the shank and the holder are
    // the geometry around it. Three greys became two tokens: the palette
    // carries one tool tone and one construction tone, so the shank joins the
    // holder rather than inventing a rung between them.
    let cutter_stroke = egui::Stroke::new(1.5_f32, crate::ui::tokens::DIAGRAM_TOOL);
    let shank_stroke = egui::Stroke::new(1.0_f32, crate::ui::tokens::DIAGRAM_DIM);
    let holder_stroke = egui::Stroke::new(1.0_f32, crate::ui::tokens::DIAGRAM_DIM);
    let soft_stroke = egui::Stroke::new(1.0_f32, crate::ui::tokens::DIAGRAM_DIM_SOFT);

    // --- Cutter cross-section from profile_points ---
    let profile = tool_def.profile_points(32);
    let n = profile.len();

    // Right side: trace profile from tip (bottom) upward, then vertical to cutting_length
    let mut right_pts: Vec<egui::Pos2> = Vec::with_capacity(n + 2);
    for &(r, h) in &profile {
        right_pts.push(egui::pos2(
            cx + (r as f32) * scale,
            bottom - (h as f32) * scale,
        ));
    }
    // Extend vertically from the last profile point to cutting_length
    if let Some(&last) = right_pts.last() {
        let top_y = bottom - cutting_len * scale;
        if last.y > top_y + 0.5 {
            right_pts.push(egui::pos2(cx + cutter_r * scale, top_y));
        }
    }

    // Build closed outline: right side down (reversed) → left side up
    let mut outline: Vec<egui::Pos2> = Vec::with_capacity(n * 2 + 4);
    // Right side (top to tip)
    for pt in right_pts.iter().rev() {
        outline.push(*pt);
    }
    // Left side (tip to top) — mirror X
    for pt in &right_pts {
        outline.push(egui::pos2(2.0 * cx - pt.x, pt.y));
    }
    // Close
    if let Some(&first) = outline.first() {
        outline.push(first);
    }
    painter.add(egui::Shape::line(outline, cutter_stroke));

    // --- Shank rectangle (the `Shank` zone) ---
    if let Some(shank) = drawn.shank
        && shank.top - shank.bottom > 0.01
        && shank.radius > 0.01
    {
        let cutter_top_y = bottom - shank.bottom * scale;
        let shank_top_y = bottom - shank.top * scale;
        let sr = shank.radius * scale;
        painter.add(egui::Shape::line(
            vec![
                egui::pos2(cx - sr, cutter_top_y),
                egui::pos2(cx + sr, cutter_top_y),
                egui::pos2(cx + sr, shank_top_y),
                egui::pos2(cx - sr, shank_top_y),
                egui::pos2(cx - sr, cutter_top_y),
            ],
            shank_stroke,
        ));
    }

    // --- Head parts (H2) ---
    for part in parts {
        let stroke = if part.soft {
            soft_stroke
        } else {
            holder_stroke
        };
        let bottom_y = bottom - part.bottom * scale;
        if part.shelf {
            // No width limit: a line across the canvas.
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 4.0, bottom_y),
                    egui::pos2(rect.right() - 4.0, bottom_y),
                ],
                stroke,
            );
            continue;
        }
        let top_y = bottom - part.top * scale;
        let r = part.radius * scale;
        if r <= 0.01 {
            continue;
        }
        painter.add(egui::Shape::line(
            vec![
                egui::pos2(cx - r, bottom_y),
                egui::pos2(cx + r, bottom_y),
                egui::pos2(cx + r, top_y),
                egui::pos2(cx - r, top_y),
                egui::pos2(cx - r, bottom_y),
            ],
            stroke,
        ));
    }

    // Center line
    painter.line_segment(
        [egui::pos2(cx, rect.top() + 5.0), egui::pos2(cx, bottom)],
        egui::Stroke::new(
            0.5_f32,
            // A construction line, so DIAGRAM_DIM at its original alpha.
            egui::Color32::from_rgba_unmultiplied(
                crate::ui::tokens::DIAGRAM_DIM.r(),
                crate::ui::tokens::DIAGRAM_DIM.g(),
                crate::ui::tokens::DIAGRAM_DIM.b(),
                100,
            ),
        ),
    );
}
