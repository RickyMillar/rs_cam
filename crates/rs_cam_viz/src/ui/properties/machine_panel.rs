//! The Machine tab: the one Machine list, the three panel dials, the kinematics
//! editor and the GRBL `$$` import.
//!
//! Every write goes through `super::panel_apply`, which owns the command
//! door.

use super::PanelEdit;
use super::panel_apply::{
    apply_head, apply_machine, apply_machine_collet, apply_machine_import,
    apply_machine_kinematics, machine_panel_fields_moved,
};
use crate::state::AppState;
use crate::ui::AppEvent;
use crate::ui::components::drop_down::group_header;
use crate::ui::components::{DataRow, DataTable, DropDown, NumberSpec, PropRow, Source};
use crate::ui_command::{NoArgs, UiCommand};
use rs_cam_core::machine::domain::MachineDimension;

/// Stage 4 P2: the one Machine list. The closed face is the preset name,
/// or "{name} (edited)" for a machine that matches no preset (R6:
/// identity is structural). The open list holds the presets, the machine
/// library and "Manage…".
///
/// The library is a SNAPSHOT model, as the tool library: a library item
/// copies the file into the inline machine through the controller door
/// `AppEvent::ImportMachineFromLibrary`, with no live link. The panel
/// reads the library folder only while the list is open. The list item
/// "Save as…" opens the Name row; its "Save" sends
/// `UiCommand::SaveMachineToLibrary`. The controller status line is the
/// one result message of an import or a save.
fn draw_machine_list(ui: &mut egui::Ui, state: &mut AppState, events: &mut Vec<AppEvent>) {
    let presets = rs_cam_core::machine::MachineProfile::presets();
    let selected_idx = state.session().machine().matching_preset_index();
    let face = match selected_idx.and_then(|i| presets.get(i)) {
        Some((label, _)) => (*label).to_owned(),
        None => format!("{} (edited)", state.session().machine().name),
    };

    let mut preset_pick: Option<rs_cam_core::machine::MachineProfile> = None;
    // Lead ruling L10: "Save as…" is an item of the list, not a row action.
    // An action beside the box left two letters of the machine name.
    let mut save_as = false;
    PropRow::new("Machine").show(ui, |ui| {
        DropDown::new("machine_list", &face)
            .automation("list")
            .show_ui(ui, |ui| {
                group_header(ui, "Presets");
                for (i, (label, profile)) in presets.iter().enumerate() {
                    if crate::ui::automation::selectable_label(ui, selected_idx == Some(i), *label)
                        .clicked()
                    {
                        // Snapshot: copy the preset into the inline machine.
                        preset_pick = Some(profile.clone());
                    }
                }
                // The list is open: read the library folder now.
                let machines = rs_cam_core::io::machine_library::list();
                if !machines.is_empty() {
                    group_header(ui, "Library");
                    for name in machines {
                        if crate::ui::automation::selectable_label(ui, false, &name).clicked() {
                            events.push(AppEvent::ImportMachineFromLibrary(name));
                        }
                    }
                }
                ui.separator();
                if crate::ui::automation::selectable_label(ui, false, "Save as\u{2026}")
                    .on_hover_text("Save this machine to the machine library.")
                    .clicked()
                {
                    save_as = true;
                }
                if crate::ui::automation::selectable_label(ui, false, "Manage\u{2026}").clicked() {
                    events.push(AppEvent::Ui(UiCommand::OpenMachineLibrary(NoArgs)));
                }
            })
    });
    if let Some(profile) = preset_pick {
        apply_machine(state, profile);
    }

    // The item opens the Name row, and a second click closes it.
    if save_as {
        state.panels.machine_save_name = match state.panels.machine_save_name.take() {
            Some(_) => None,
            None => Some(String::new()),
        };
    }
    let mut save: Option<String> = None;
    if let Some(name) = state.panels.machine_save_name.as_mut() {
        let row = PropRow::new("Name")
            .action("Save")
            .action_hover("Save this machine to the machine library under this name.")
            .show_widget(
                ui,
                egui::TextEdit::singleline(name).hint_text("machine name"),
            );
        let trimmed = name.trim();
        // A click with no name does nothing.
        if row.action_clicked && !trimmed.is_empty() {
            save = Some(trimmed.to_owned());
        }
    }
    if let Some(name) = save {
        events.push(AppEvent::Ui(UiCommand::SaveMachineToLibrary(name)));
        state.panels.machine_save_name = None;
    }
}

pub(super) fn draw_machine_panel(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
) {
    let _ = crate::ui::components::PanelTitle::new("Machine").show(ui);

    draw_machine_list(ui, state, events);

    ui.add_space(8.0);

    // Machine specs — RPM/Power stay read-only (preset/spindle-driven);
    // Max Feed (travel rate, $110-class) and Max Shank are editable.
    // WP6: the widgets below write a DRAFT profile, not the session.
    // The draft survives the frame, so a `DragValue` release applies one
    // command instead of one per frame of the drag.
    let mut draft = match state.history.machine_draft.take() {
        Some(draft) => draft,
        None => state.session().machine().clone(),
    };
    let mut edit = PanelEdit::default();
    let mut collet_pick: Option<Option<rs_cam_core::machine::collet::ColletSpec>> = None;
    {
        let (min_rpm, max_rpm) = state.session().machine().rpm_range();
        let _ = PropRow::new("RPM Range")
            .show_read_only(ui, format!("{:.0} - {:.0}", min_rpm, max_rpm));

        let max_power = match state.session().machine().power {
            rs_cam_core::machine::PowerModel::VfdConstantTorque { rated_power_kw, .. } => {
                rated_power_kw
            }
            rs_cam_core::machine::PowerModel::ConstantPower { power_kw } => power_kw,
        };
        let _ = PropRow::new("Power").show_read_only(ui, format!("{:.2} kW", max_power));

        let out = PropRow::new("Max Feed")
            .unit("mm/min")
            .hover(Some(
                "Travel/rapid rate ($110-class). Cutting feeds are capped separately.",
            ))
            .number(
                ui,
                &mut draft.max_feed_mm_min,
                &NumberSpec::new(50.0)
                    .range(MachineDimension::MaxFeed.ui_range())
                    .keep_out_of_range(),
            );
        edit.drag(&out.inner);

        let out = PropRow::new("Max Shank").unit("mm").number(
            ui,
            &mut draft.max_shank_mm,
            &NumberSpec::new(0.1)
                .range(MachineDimension::MaxShank.ui_range())
                .keep_out_of_range(),
        );
        edit.drag(&out.inner);

        if let Some(collet) = draw_collet_row(ui, state.session().machine().collet) {
            collet_pick = Some(collet);
        }
    }
    if let Some(collet) = collet_pick {
        apply_machine_collet(state, collet);
    }

    ui.add_space(8.0);
    draw_rigidity_section(ui, state.session().machine());

    ui.add_space(8.0);
    // The kinematics grid keeps its own edit record: its row is
    // `SetMachineKinematics`, which also drops the library link, and the
    // whole-profile row must not be applied for it.
    let mut kinematics_edit = PanelEdit::default();
    draw_machine_kinematics(ui, state, &mut draft, &mut kinematics_edit, events);
    if kinematics_edit.committed && draft.kinematics != state.session().machine().kinematics {
        apply_machine_kinematics(state, draft.kinematics);
    }
    edit.in_flight |= kinematics_edit.in_flight;

    ui.add_space(8.0);

    // One `SetMachine` for the whole profile. `set_machine` writes the
    // profile alone.
    if edit.committed && machine_panel_fields_moved(&draft, state.session().machine()) {
        apply_machine(state, draft.clone());
    }
    if edit.in_flight {
        state.history.machine_draft = Some(draft);
    }

    // Ruling R4 Q8 (2026-09-24): the workholding rigidity selector is
    // gone. D9 (2026-11-04): the aggressiveness slider is gone too.

    draw_head_section(ui, state);
}

/// The hover of the Collet row.
pub(crate) const COLLET_HOVER: &str = "The spindle collet system and its nut. The run book \
     prints the nut torque for each tool shank from it (PreciseBits ER torque chart). Empty: \
     not stated.";

/// The Collet row: one combo of "Not stated" and each system with each
/// nut. It returns the pick when the operator picks a different value.
fn draw_collet_row(
    ui: &mut egui::Ui,
    stored: Option<rs_cam_core::machine::collet::ColletSpec>,
) -> Option<Option<rs_cam_core::machine::collet::ColletSpec>> {
    use rs_cam_core::machine::collet::{ColletNut, ColletSpec, ColletSystem};
    let mut pick = None;
    let selected = stored.map_or_else(|| "Not stated".to_owned(), ColletSpec::label);
    let _ = DropDown::new("machine_collet", &selected)
        .in_row(PropRow::new("Collet").hover(Some(COLLET_HOVER)))
        .show_ui(ui, |ui| {
            if crate::ui::automation::selectable_label(ui, stored.is_none(), "Not stated").clicked()
                && stored.is_some()
            {
                pick = Some(None);
            }
            for system in ColletSystem::ALL {
                for nut in ColletNut::ALL {
                    let spec = ColletSpec { system, nut };
                    if crate::ui::automation::selectable_label(
                        ui,
                        stored == Some(spec),
                        spec.label(),
                    )
                    .clicked()
                        && stored != Some(spec)
                    {
                        pick = Some(Some(spec));
                    }
                }
            }
        });
    pick
}

/// P11c (D13 item 6): the rigidity values, read-only, with the machine
/// class beside each value. The header names how the values are known in
/// a short face (core `RigidityBasis::short`); its hover is the full text
/// (`RigidityBasis::text`, the text MCP `inspect_machine` and the lineage
/// print), IC1. The values come from the machine file; the panel does not
/// edit them. Closed by default (a rare read). Core owns each label and
/// the rounding (`RigidityValue::label`, `RigidityValue::display`); the
/// panel formats no number (Stage 4 P3).
fn draw_rigidity_section(ui: &mut egui::Ui, machine: &rs_cam_core::machine::MachineProfile) {
    let basis = machine.rigidity_basis();
    let section = egui::CollapsingHeader::new(
        egui::RichText::new(rigidity_title(machine)).color(crate::ui::tokens::TEXT_STRONG),
    )
    .id_salt("machine_rigidity_section")
    .default_open(false)
    .show(ui, |ui| {
        let rows = machine.rigidity.values().into_iter().map(|row| {
            DataRow::measured(row.label, row.display(), row.unit)
                .source(Source::Setting(basis.class().label().to_owned()))
                .hover(basis.text())
        });
        let _ = DataTable::new("machine_rigidity").rows(rows).show(ui);
    });
    crate::ui::automation::drawer(ui, "Rigidity", &section);
    let _ = section.header_response.on_hover_text(basis.text());
}

/// The header of the rigidity section: "Rigidity: " and the short face of
/// the basis.
pub(crate) fn rigidity_title(machine: &rs_cam_core::machine::MachineProfile) -> String {
    format!("Rigidity: {}", machine.rigidity_basis().short())
}

/// H2: the Head section. The draft lives in `state.panels.head_editor`
/// while it differs from the stored head or holds a refusal; otherwise the
/// section reads the stored head, so an MCP edit shows on the next frame.
fn draw_head_section(ui: &mut egui::Ui, state: &mut AppState) {
    use super::head::{HeadAction, draw_head};
    let stored = state.session().machine().head.clone();
    let mut editor =
        state
            .panels
            .head_editor
            .take()
            .unwrap_or_else(|| crate::state::panels::HeadEditor {
                draft: stored.clone(),
                refusal: None,
            });
    let mut open = state.panels.head_part_open.take();
    // IC1: the head is a rare edit, so the section is closed by default and
    // its header names the head. The open state is a view toggle in egui
    // memory.
    ui.add_space(8.0);
    let title = if editor.draft == stored {
        format!("Head: {}", stored.name)
    } else {
        format!("Head: {} (not applied)", editor.draft.name)
    };
    let section = egui::CollapsingHeader::new(
        egui::RichText::new(title).color(crate::ui::tokens::TEXT_STRONG),
    )
    .id_salt("machine_head_section")
    .default_open(false)
    .show(ui, |ui| draw_head(ui, &stored, &mut editor, &mut open));
    crate::ui::automation::drawer(ui, "Head", &section);
    let _ = section
        .header_response
        .on_hover_text(super::head::SECTION_HOVER);
    let action = section.body_returned.unwrap_or(HeadAction::None);
    state.panels.head_part_open = open;
    let keep = match action {
        HeadAction::None => true,
        HeadAction::Preset(name) => {
            match rs_cam_core::machine::head::MachineHead::preset(name)
                .map(|h| apply_head(state, h))
            {
                Some(Ok(())) => {
                    state.panels.head_part_open = None;
                    false
                }
                Some(Err(text)) => {
                    editor.refusal = Some(text);
                    true
                }
                None => true,
            }
        }
        HeadAction::Apply => match apply_head(state, editor.draft.clone()) {
            Ok(()) => false,
            Err(text) => {
                editor.refusal = Some(text);
                true
            }
        },
        HeadAction::Cancel => {
            state.panels.head_part_open = None;
            false
        }
    };
    if keep && (editor.draft != stored || editor.refusal.is_some()) {
        state.panels.head_editor = Some(editor);
    }
}

/// Kinematics editor (per-axis accel + junction deviation + optional
/// jerk) plus the GRBL `$$` import. Editing a value or applying an import
/// materializes the machine's `kinematics: Some(..)`, which opts the live
/// sim into the acceleration-aware cycle-time model (the `None` default
/// is the F-034 feature flag that keeps runtime byte-identical).
pub(super) fn draw_machine_kinematics(
    ui: &mut egui::Ui,
    state: &mut AppState,
    draft: &mut rs_cam_core::machine::MachineProfile,
    edit: &mut PanelEdit,
    events: &mut Vec<AppEvent>,
) {
    crate::ui::components::SectionHeader::new("Kinematics (cycle-time model)").show(ui);

    if state.session().machine().kinematics.is_none() {
        ui.add(
            crate::ui::components::OneLine::new("Not set: these are defaults")
                .color(crate::ui::tokens::CAUTION)
                .detail(
                    "Edit a value or import $$ to use the acceleration-aware \
                     cycle-time model for this machine.",
                ),
        );
    }

    // WP6: the block comes off the DRAFT, so a value typed on a
    // previous frame is not re-read from the unchanged session.
    let mut kin = draft
        .kinematics
        .unwrap_or_else(|| state.session().machine().effective_kinematics());
    let scalar = kin.acceleration_mm_s2.max(1.0);
    let mut axes = kin
        .acceleration_xyz_mm_s2
        .unwrap_or([scalar, scalar, scalar]);
    let mut delta = kin.junction_deviation_mm;
    let mut jerk_enabled = kin.jerk_mm_s3.is_some();
    let mut jerk_val = kin.jerk_mm_s3.unwrap_or(500.0);
    let mut changed = false;

    let accel_row = |ui: &mut egui::Ui, label: &str, v: &mut f64, hint: &str| -> egui::Response {
        PropRow::new(label)
            .unit("mm/s\u{00B2}")
            .hover(Some(hint))
            .number(
                ui,
                v,
                &NumberSpec::new(5.0)
                    .range(MachineDimension::AxisAcceleration.ui_range())
                    .keep_out_of_range(),
            )
            .inner
    };

    {
        for (label, index, hint) in [
            ("Accel X", 0_usize, "GRBL $120"),
            ("Accel Y", 1, "GRBL $121"),
            ("Accel Z", 2, "GRBL $122"),
        ] {
            #[expect(
                clippy::indexing_slicing,
                reason = "the three indices are literals into a [f64; 3]"
            )]
            let response = accel_row(ui, label, &mut axes[index], hint);
            changed |= response.changed();
            edit.drag(&response);
        }

        // UI-10: `max_decimals(4)` is the reason this row keeps its own
        // DragValue. `NumberSpec::decimals` fixes the printed decimals, and
        // a junction deviation reads in thousandths of a millimetre.
        let response = PropRow::new("Junction dev")
            .unit("mm")
            .hover(Some(
                "GRBL $11 \u{2014} how far the cornering arc may bow from the vertex",
            ))
            .numeric()
            .show(ui, |ui| {
                ui.add(
                    egui::DragValue::new(&mut delta)
                        .speed(0.001)
                        .range(MachineDimension::JunctionDeviation.ui_range())
                        .clamp_existing_to_range(false)
                        .max_decimals(4),
                )
            })
            .inner;
        changed |= response.changed();
        edit.drag(&response);

        // The jerk limit is an on/off row; the value row shows while it
        // is on.
        let text = if jerk_enabled {
            ""
        } else {
            "off (trapezoidal)"
        };
        let response = PropRow::new("Jerk limit")
            .checkbox(ui, &mut jerk_enabled, text)
            .inner;
        changed |= response.changed();
        edit.click(&response);
        if jerk_enabled {
            let response = PropRow::new("Jerk")
                .unit("mm/s\u{00B3}")
                .number(
                    ui,
                    &mut jerk_val,
                    &NumberSpec::new(10.0)
                        .range(MachineDimension::Jerk.ui_range())
                        .keep_out_of_range(),
                )
                .inner;
            changed |= response.changed();
            edit.drag(&response);
        }
    }

    if changed {
        kin.acceleration_xyz_mm_s2 = Some(axes);
        kin.acceleration_mm_s2 = (axes[0] + axes[1] + axes[2]) / 3.0;
        kin.junction_deviation_mm = delta;
        kin.jerk_mm_s3 = if jerk_enabled { Some(jerk_val) } else { None };
        draft.kinematics = Some(kin);
    }

    ui.add_space(4.0);
    draw_grbl_import(ui, state, draft, edit, events);
}

/// "Import GRBL `$$`" — paste or load a settings dump, preview the mapped
/// values, then Apply (the confirm step; reversible via the machine undo
/// snapshot). Applying sets kinematics + Max Feed and breaks any library
/// link, since the values are now inline.
pub(super) fn draw_grbl_import(
    ui: &mut egui::Ui,
    state: &mut AppState,
    draft: &mut rs_cam_core::machine::MachineProfile,
    edit: &mut PanelEdit,
    events: &mut Vec<AppEvent>,
) {
    // UI-09: the buffer, the status line and the PARSE are typed state.
    // `from_grbl_settings` used to run unconditionally inside this draw, so
    // the whole pasted dump was re-parsed on every frame the disclosure was
    // open. `GrblImportDraft::parsed` parses only when the text changed.
    ui.collapsing("Import GRBL $$", |ui| {
        ui.horizontal(|ui| {
            // F218: the dialog runs off the frame. The app reads the file
            // after the pick (`AfterPick::LoadGrblSettings`), not this draw.
            if ui.button("Load from file\u{2026}").clicked() {
                events.push(
                    crate::app::file_dialog::FileDialogRequest::pick_file()
                        .filter("GRBL settings", &["txt", "nc", "gcode", "cfg"])
                        .event(crate::app::file_dialog::AfterPick::LoadGrblSettings),
                );
            }
            if ui.button("Clear").clicked() {
                state.panels.grbl.clear();
                state.panels.grbl.status.clear();
            }
        });

        ui.add(
            egui::TextEdit::multiline(&mut state.panels.grbl.buffer)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Paste $$ output here ($11=\u{2026}, $120=\u{2026}, \u{2026})"),
        );

        let current_max_feed = state.session().machine().max_feed_mm_min;
        // The parse is read once and copied out, so the draft's borrow ends
        // before the Apply arm writes the session.
        let preview = state.panels.grbl.parsed().cloned();
        let Some(imp) = preview else {
            if !state.panels.grbl.status.is_empty() {
                ui.label(
                    egui::RichText::new(&state.panels.grbl.status)
                        .small()
                        .weak(),
                );
            }
            return;
        };

        let recognized = imp.is_recognized();

        if !recognized {
            ui.label(
                egui::RichText::new("No GRBL settings recognised in this text.")
                    .small()
                    .color(crate::ui::tokens::DANGER),
            );
        } else {
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Will apply:").small().strong());
            if let Some(a) = imp.acceleration_xyz_mm_s2 {
                ui.label(
                    egui::RichText::new(format!(
                        "\u{2022} Accel X/Y/Z = {:.0}/{:.0}/{:.0} mm/s\u{b2}",
                        a[0], a[1], a[2]
                    ))
                    .small(),
                );
            }
            if let Some(jd) = imp.junction_deviation_mm {
                ui.label(
                    egui::RichText::new(format!("\u{2022} Junction dev ($11) = {jd:.3} mm"))
                        .small(),
                );
            }
            if let Some(r) = imp.max_rate_xyz_mm_min {
                ui.label(
                    egui::RichText::new(format!(
                        "\u{2022} Max rate X/Y/Z = {:.0}/{:.0}/{:.0} mm/min",
                        r[0], r[1], r[2]
                    ))
                    .small(),
                );
            }
            if let Some(mf) = imp.max_feed_mm_min {
                ui.label(
                    egui::RichText::new(format!(
                        "\u{2022} Max Feed: {current_max_feed:.0} \u{2192} {mf:.0} mm/min"
                    ))
                    .small(),
                );
            }
            if let Some(at) = imp.arc_tolerance_mm {
                ui.label(
                    egui::RichText::new(format!("\u{2022} Arc tol ($12) = {at:.3} mm (advisory)"))
                        .small()
                        .weak(),
                );
            }
            // G10: the controller facts, and the dialect they select.
            let c = &imp.controller;
            if c.firmware == rs_cam_core::machine::ControllerFirmware::GrblHal {
                ui.label(
                    egui::RichText::new("\u{2022} Controller: grblHAL (post dialect follows)")
                        .small(),
                )
                .on_hover_text(
                    "The text names grblHAL (the welcome line or $I). The project \
                         exports with the grblHAL post.",
                );
            }
            if let Some((lo, hi)) = c.rpm_range() {
                ui.label(
                    egui::RichText::new(format!("\u{2022} S range ($31/$30) = {lo:.0}..{hi:.0}"))
                        .small(),
                )
                .on_hover_text("The export clamps every S word into this range, with a warning.");
            } else if let Some(hi) = c.rpm_max {
                ui.label(
                    egui::RichText::new(format!("\u{2022} $30 = {hi:.0} (info only)"))
                        .small()
                        .weak(),
                )
                .on_hover_text(
                    "$30/$31 are the PWM spindle range. A spindle plugin (VFD) can \
                     override them. $I shows a spindle plugin, or no $I was pasted, so the \
                     export does not clamp S to them.",
                );
            }
            if let Some(mode) = c.tool_change_mode {
                let row = ui.label(
                    egui::RichText::new(format!("\u{2022} Tool change ($341) = {mode}")).small(),
                );
                if c.ignores_m6() {
                    row.on_hover_text(
                        "$341=4: the board ignores M6. A multi-tool file will not stop for \
                         the change. The export warns.",
                    );
                }
            }
            if let Some(d) = c.spindle_on_delay_s {
                ui.label(
                    egui::RichText::new(format!("\u{2022} Spindle delay ($394) = {d:.1} s"))
                        .small(),
                );
            }
            if let Some(m) = c.mist_output {
                ui.label(
                    egui::RichText::new(format!(
                        "\u{2022} Mist output: {}",
                        if m { "yes" } else { "no" }
                    ))
                    .small(),
                );
            }
            if imp.ignored_count > 0 {
                ui.label(
                    egui::RichText::new(format!(
                        "({} unrelated $ settings ignored)",
                        imp.ignored_count
                    ))
                    .small()
                    .weak(),
                );
            }

            if ui.button("Apply import").clicked() {
                // B6: the draft takes the same merge the core row applies,
                // so the panel does not put the pre-import numbers back on
                // the next commit. Only the stated fields change. The
                // import is its own row, and the row drops the library
                // link because the numbers are inline now.
                imp.apply_to(draft);
                apply_machine_import(state, imp);
                edit.changed = true;
                state.panels.grbl.clear();
                state.panels.grbl.status = "Imported $$ settings".to_owned();
            }
        }

        if !state.panels.grbl.status.is_empty() {
            ui.label(
                egui::RichText::new(&state.panels.grbl.status)
                    .small()
                    .weak(),
            );
        }
    });
}
