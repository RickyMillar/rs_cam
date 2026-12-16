use super::PanelEdit;
use crate::state::job::{FaceUp, ModelId, SetupId, ZRotation};
use crate::ui::AppEvent;
use crate::ui::components::{
    DropDown, ItemRow, Lead, NumberSpec, OneLine, PanelTitle, PropRow, SectionHeader, choice,
    take_name_focus,
};
use crate::ui_command::UiCommand;
use rs_cam_core::session::{Corner, SetupData, XYDatum, ZDatum};

/// The four stock rotations, in degrees, for the Z Rotation row.
const Z_ROTATIONS: &[(ZRotation, &str)] = &[
    (ZRotation::Deg0, "0\u{00B0}"),
    (ZRotation::Deg90, "90\u{00B0}"),
    (ZRotation::Deg180, "180\u{00B0}"),
    (ZRotation::Deg270, "270\u{00B0}"),
];

/// The hover of the toggle of a model row.
const MODEL_HOVER: &str = "On: this setup reads this model. Off: it does not.";

/// Draw the setup overview panel: the name, the orientation, the datum and
/// the model scope. The caller draws the obstacle list (K2) and the stock
/// changes (S4) after it.
///
/// `pin_count` is the number of alignment pins on the stock (pins are now
/// stock-level, not per-setup). `all_models` lists every loaded model for
/// the model-scoping checkboxes.
///
/// WP6: `setup_data` is a SCRATCH copy the caller owns, not the session's
/// own record. The caller compares the draft against the stored setup and
/// applies one command per field group that moved. The panel therefore
/// pushes no `FixtureChanged` event of its own.
///
/// The rail row menu of the setup is the one Delete control (GUI fix plan
/// Stage 4 P5); this panel has none.
pub fn draw(
    ui: &mut egui::Ui,
    setup_id: SetupId,
    setup_data: &mut SetupData,
    pin_count: usize,
    all_models: &[(ModelId, String)],
    focus_name: &mut bool,
    events: &mut Vec<AppEvent>,
) -> PanelEdit {
    let _ = PanelTitle::new("Setup").show(ui);

    let mut edit = PanelEdit::default();

    let mut name = setup_data.name.clone();
    let name_row = PropRow::new("Name")
        .show_widget(ui, egui::TextEdit::singleline(&mut name))
        .inner;
    // A Rename in a row menu puts the keyboard focus in this field.
    take_name_focus(ui, &name_row, focus_name);
    if name_row.changed() {
        events.push(AppEvent::RenameSetup(setup_id, name));
    }

    SectionHeader::new("Orientation").show(ui);
    let _ = DropDown::new("face_up", setup_data.face_up.label())
        .in_row(PropRow::new("Face Up"))
        .show_ui(ui, |ui| {
            for &face in FaceUp::ALL {
                if crate::ui::automation::selectable_label(
                    ui,
                    setup_data.face_up == face,
                    face.label(),
                )
                .clicked()
                {
                    setup_data.face_up = face;
                    edit.commit();
                    events.push(AppEvent::Ui(UiCommand::PreviewOrientation(face)));
                }
            }
        });
    // IC1: the shared closed-choice row. The four buttons with "deg" words
    // painted past the 280-point panel.
    if choice::pick(
        ui,
        PropRow::new("Z Rotation").hover(Some(
            "The rotation of the stock about the vertical axis for this setup.",
        )),
        "z_rotation",
        &mut setup_data.z_rotation,
        Z_ROTATIONS,
    ) {
        edit.commit();
    }
    if setup_data.face_up != FaceUp::Top {
        // IC1: one line; the full instruction is on the hover.
        ui.add(
            OneLine::new(setup_data.face_up.flip_instruction()).color(crate::ui::tokens::CAUTION),
        );
        // Hint: suggest alignment pins when flipped setup has no pins configured
        if pin_count == 0 {
            ui.add_space(4.0);
            if ui
                .small_button("Add alignment pins for this flip")
                .clicked()
            {
                events.push(AppEvent::SetupTwoSided);
            }
        }
    }

    ui.add_space(8.0);

    SectionHeader::new("Datum / Alignment").show(ui);

    // M13 (rulings L7, L18): the closed text of a corner probe is the
    // corner alone, so it fits the well at 340; the open list keeps the
    // long labels. The row keeps its label, as "Z Method" below it does.
    let xy_label = match &setup_data.datum.xy_method {
        XYDatum::CornerProbe(corner) => corner.label().to_owned(),
        XYDatum::CenterOfStock => "Center of Stock".into(),
        XYDatum::AlignmentPins => "Alignment Pins".into(),
        XYDatum::Manual => "Manual".into(),
    };
    let _ = DropDown::new("xy_datum", &xy_label)
        .in_row(PropRow::new("XY Method"))
        .show_ui(ui, |ui| {
            for &corner in Corner::ALL {
                let label = format!("Corner Probe ({})", corner.label());
                if crate::ui::automation::selectable_label(
                    ui,
                    setup_data.datum.xy_method == XYDatum::CornerProbe(corner),
                    &label,
                )
                .clicked()
                {
                    setup_data.datum.xy_method = XYDatum::CornerProbe(corner);
                    edit.commit();
                }
            }
            if crate::ui::automation::selectable_label(
                ui,
                setup_data.datum.xy_method == XYDatum::CenterOfStock,
                "Center of Stock",
            )
            .clicked()
            {
                setup_data.datum.xy_method = XYDatum::CenterOfStock;
                edit.commit();
            }
            if crate::ui::automation::selectable_label(
                ui,
                setup_data.datum.xy_method == XYDatum::AlignmentPins,
                "Alignment Pins",
            )
            .clicked()
            {
                setup_data.datum.xy_method = XYDatum::AlignmentPins;
                edit.commit();
            }
            if crate::ui::automation::selectable_label(
                ui,
                setup_data.datum.xy_method == XYDatum::Manual,
                "Manual",
            )
            .clicked()
            {
                setup_data.datum.xy_method = XYDatum::Manual;
                edit.commit();
            }
        });

    let z_label = setup_data.datum.z_method.label();
    let _ = DropDown::new("z_datum", &z_label)
        .in_row(PropRow::new("Z Method"))
        .show_ui(ui, |ui| {
            if crate::ui::automation::selectable_label(
                ui,
                setup_data.datum.z_method == ZDatum::StockTop,
                "Stock Top",
            )
            .clicked()
            {
                setup_data.datum.z_method = ZDatum::StockTop;
                edit.commit();
            }
            if crate::ui::automation::selectable_label(
                ui,
                setup_data.datum.z_method == ZDatum::MachineTable,
                "Machine Table",
            )
            .clicked()
            {
                setup_data.datum.z_method = ZDatum::MachineTable;
                edit.commit();
            }
            if crate::ui::automation::selectable_label(
                ui,
                matches!(setup_data.datum.z_method, ZDatum::FixedOffset(_)),
                "Fixed Offset",
            )
            .clicked()
            {
                setup_data.datum.z_method = ZDatum::FixedOffset(0.0);
                edit.commit();
            }
            if crate::ui::automation::selectable_label(
                ui,
                setup_data.datum.z_method == ZDatum::Manual,
                "Manual",
            )
            .clicked()
            {
                setup_data.datum.z_method = ZDatum::Manual;
                edit.commit();
            }
        });
    if let ZDatum::FixedOffset(ref mut z) = setup_data.datum.z_method {
        let out = PropRow::new("Z Offset")
            .unit("mm")
            .number(ui, z, &NumberSpec::new(0.5));
        edit.drag(&out.inner);
    }

    edit.click(
        &PropRow::new("Notes")
            .show_widget(ui, egui::TextEdit::singleline(&mut setup_data.datum.notes))
            .inner,
    );

    ui.add_space(4.0);

    // Alignment pins are now defined on the stock (shared across setups).
    if pin_count > 0 {
        // OK, because this line is the pass arm of a verdict: its sibling
        // below is the CAUTION that says no pins are defined. Both wore the
        // same green before.
        ui.add(
            OneLine::new(format!("{pin_count} alignment pin(s) on stock"))
                .color(crate::ui::tokens::OK),
        );
    } else if setup_data.datum.xy_method == XYDatum::AlignmentPins {
        ui.add(
            OneLine::new("\u{26A0} No alignment pins")
                .color(crate::ui::tokens::CAUTION)
                .detail("The XY method reads alignment pins. Add them on the Stock panel."),
        );
    }

    // ── Models ──────────────────────────────────────────────────────
    ui.add_space(8.0);
    SectionHeader::new("Models").show(ui);
    if all_models.is_empty() {
        ui.add(OneLine::new("No models loaded"));
    } else {
        if setup_data.model_ids.is_empty() {
            // M13: a muted record, not a verdict and not a link colour. It
            // states what the selection IS. "Unconstrained" is on the hover.
            ui.add(OneLine::new("All models").detail(
                "Unconstrained: this setup reads every model. Clear a box to limit the set.",
            ));
        }
        for &(model_id, ref model_name) in all_models {
            let on = setup_data.model_ids.is_empty() || setup_data.model_ids.contains(&model_id);
            let row_id = format!("setup.models.{}", model_id.raw());
            let toggled = ItemRow::new(&row_id, model_name)
                .lead(Lead::Toggle {
                    on,
                    hover: MODEL_HOVER,
                })
                .menu_room(false)
                .click_toggles()
                .show(ui)
                .toggled;
            if let Some(checked) = toggled {
                if checked {
                    // When toggling on: if currently "all", start explicit list with this one.
                    if setup_data.model_ids.is_empty() {
                        // On check: if explicit list exists, add to it.
                        setup_data.model_ids.push(model_id);
                    } else if !setup_data.model_ids.contains(&model_id) {
                        setup_data.model_ids.push(model_id);
                    }
                    // If all models are now checked, revert to empty (= all).
                    if setup_data.model_ids.len() == all_models.len() {
                        setup_data.model_ids.clear();
                    }
                } else {
                    // When toggling off: if currently "all", materialise the full list first.
                    if setup_data.model_ids.is_empty() {
                        setup_data.model_ids = all_models.iter().map(|(id, _)| *id).collect();
                    }
                    setup_data.model_ids.retain(|id| *id != model_id);
                }
                // W9 / P-2: this toggle used to write a GUI overlay that
                // was never saved, so nothing marked the project dirty.
                // It now writes persisted project state, and an edit
                // that does not set the dirty flag is an edit the user
                // can lose by closing the window.
                edit.commit();
            }
        }
    }

    edit
}
