use super::AppEvent;
use super::automation::{self, Recorded, WidgetKind};
use crate::app::file_dialog::{AfterPick, FileDialogRequest};
use crate::state::AppState;
use crate::state::selection::Selection;
use crate::ui_command::{NoArgs, UiCommand};

pub fn draw(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    let ctx = ui.ctx().clone();
    // Keyboard shortcuts
    let modifiers = ctx.input(|i| i.modifiers);
    ctx.input(|i| {
        if modifiers.ctrl && i.key_pressed(egui::Key::Z) {
            if modifiers.shift {
                events.push(AppEvent::Redo);
            } else {
                events.push(AppEvent::Undo);
            }
        }
        if modifiers.ctrl && i.key_pressed(egui::Key::S) {
            events.push(AppEvent::SaveJob);
        }
        if modifiers.ctrl && modifiers.shift && i.key_pressed(egui::Key::E) {
            events.push(AppEvent::Ui(UiCommand::OpenExportWizard(NoArgs)));
        }
        // Power-user escape hatch: Ctrl+Alt+E skips the wizard and jumps
        // straight to the legacy direct-export pre-flight + file dialog.
        if modifiers.ctrl && modifiers.alt && i.key_pressed(egui::Key::E) {
            events.push(AppEvent::Ui(UiCommand::ExportGcode(NoArgs)));
        }
        if modifiers.ctrl && !modifiers.shift && i.key_pressed(egui::Key::O) {
            events.push(AppEvent::OpenJob);
        }
    });

    egui::Panel::top("menu_bar").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            let _scope = automation::Scope::enter(ui.ctx(), "menu");
            automation::menu_button(ui, "", WidgetKind::Menu, "File", |ui| {
                if ui.button("Import STL...")
                    .recorded(WidgetKind::MenuItem, "Import STL...")
                    .clicked() {
                    ui.close();
                    events.push(
                        FileDialogRequest::pick_file()
                            .filter("STL Files", &["stl", "STL"])
                            .event(AfterPick::ImportModel),
                    );
                }
                if ui.button("Import SVG...")
                    .recorded(WidgetKind::MenuItem, "Import SVG...")
                    .clicked() {
                    ui.close();
                    events.push(
                        FileDialogRequest::pick_file()
                            .filter("SVG Files", &["svg", "SVG"])
                            .event(AfterPick::ImportModel),
                    );
                }
                if ui.button("Import DXF...")
                    .recorded(WidgetKind::MenuItem, "Import DXF...")
                    .clicked() {
                    ui.close();
                    events.push(
                        FileDialogRequest::pick_file()
                            .filter("DXF Files", &["dxf", "DXF"])
                            .event(AfterPick::ImportModel),
                    );
                }
                if ui.button("Import STEP...")
                    .recorded(WidgetKind::MenuItem, "Import STEP...")
                    .clicked() {
                    ui.close();
                    events.push(
                        FileDialogRequest::pick_file()
                            .filter("STEP Files", &["step", "stp", "STEP", "STP"])
                            .event(AfterPick::ImportModel),
                    );
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Open Job...  Ctrl+O"))
                    .recorded(WidgetKind::MenuItem, "Open Job...  Ctrl+O")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::OpenJob);
                }
                if ui
                    .add(egui::Button::new("Save Job").shortcut_text("Ctrl+S"))
                    .recorded(WidgetKind::MenuItem, "Save Job")
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::SaveJob);
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Export G-code...").shortcut_text("Ctrl+Shift+E"))
                    .recorded(WidgetKind::MenuItem, "Export G-code...")
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::OpenExportWizard(NoArgs)));
                }
                automation::menu_button(ui, "", WidgetKind::Menu, "Direct export (skip wizard)", |ui| {
                    if ui
                        .add(egui::Button::new("All toolpaths").shortcut_text("Ctrl+Alt+E"))
                        .recorded(WidgetKind::MenuItem, "All toolpaths")
                        .clicked()
                    {
                        ui.close();
                        events.push(AppEvent::Ui(UiCommand::ExportGcode(NoArgs)));
                    }
                    if state.session().list_setups().len() > 1 {
                        if ui.button("Combined (M0 pauses)")
                    .recorded(WidgetKind::MenuItem, "Combined (M0 pauses)")
                    .clicked() {
                            ui.close();
                            events.push(AppEvent::ExportCombinedGcode);
                        }
                        ui.separator();
                        for setup in state.session().list_setups() {
                            let label = format!("Setup: {}", setup.name);
                            if ui
                                .button(&label)
                                .recorded(WidgetKind::MenuItem, &label)
                                .clicked()
                            {
                                ui.close();
                                events.push(AppEvent::ExportSetupGcode(setup.id));
                            }
                        }
                    }
                });
                if ui.button("Export Setup Sheet...")
                    .recorded(WidgetKind::MenuItem, "Export Setup Sheet...")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::ExportSetupSheet);
                }
                if ui.button("Export SVG Preview...")
                    .recorded(WidgetKind::MenuItem, "Export SVG Preview...")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::ExportSvgPreview);
                }
                ui.separator();
                if ui
                    .button("Preferences...")
                    .recorded(WidgetKind::MenuItem, "Preferences...")
                    .on_hover_text("The memory budget of the app")
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::OpenPreferences);
                }
                ui.separator();
                if ui.button("Quit")
                    .recorded(WidgetKind::MenuItem, "Quit")
                    .clicked() {
                    events.push(AppEvent::Ui(UiCommand::Quit(NoArgs)));
                }
            });

            automation::menu_button(ui, "", WidgetKind::Menu, "Edit", |ui| {
                if ui
                    .add(egui::Button::new("Undo").shortcut_text("Ctrl+Z"))
                    .recorded(WidgetKind::MenuItem, "Undo")
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::Undo);
                }
                if ui
                    .add(egui::Button::new("Redo").shortcut_text("Ctrl+Shift+Z"))
                    .recorded(WidgetKind::MenuItem, "Redo")
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::Redo);
                }
                ui.separator();
                // W1.2/P6-001 — was a hardcoded add_enabled(false) advertising
                // a "Del" it never fired. Enable + wire it to the selection.
                #[expect(clippy::wildcard_enum_match_arm, reason = "projection: only the named variant(s) carry this (named: Selection::Toolpath, Selection::Tool)")]
                let delete_event = match *state.focus() {
                    Selection::Toolpath(id) => Some(AppEvent::RemoveToolpath(id)),
                    Selection::Tool(id) => Some(AppEvent::RemoveTool(id)),
                    _ => None,
                };
                if ui
                    .add_enabled(
                        delete_event.is_some(),
                        egui::Button::new("Delete Selected").shortcut_text("Del"),
                    )
                    .recorded(WidgetKind::MenuItem, "Delete Selected")
                    .clicked()
                {
                    ui.close();
                    if let Some(ev) = delete_event {
                        events.push(ev);
                    }
                }
            });

            automation::menu_button(ui, "", WidgetKind::Menu, "Toolpath", |ui| {
                if ui.button("Generate All")
                    .recorded(WidgetKind::MenuItem, "Generate All")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::GenerateAll);
                }
                // A whole-project proposal the operator inspects and then
                // accepts or rejects.
                let planner_enabled = state.session().tools().len() >= 2
                    && state.session().models().iter().any(|m| m.mesh.is_some())
                    && !state.is_job_running();
                if ui
                    .add_enabled(
                        planner_enabled,
                        egui::Button::new("Plan multi-tool finishing…"),
                    )
                    .recorded(WidgetKind::MenuItem, "Plan multi-tool finishing…")
                    .on_disabled_hover_text(
                        "Needs a 3D model and at least two tools in the drawer — the tier \
                         map is a drop-cutter residual between two cutters over a surface.",
                    )
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::OpenMultitoolPlanner(NoArgs)));
                }
            });

            automation::menu_button(ui, "", WidgetKind::Menu, "Tools", |ui| {
                if ui.button("Tool Library…")
                    .recorded(WidgetKind::MenuItem, "Tool Library…")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::OpenToolLibrary(NoArgs)));
                }
            });

            // Built from `Workspace::ALL`, the same list the switcher bar
            // reads, so a workspace cannot reach one surface and miss the
            // other. Readiness had been on the tab bar since W3.8 and
            // absent here because this menu listed three of four by hand
            // (G-WSMENU, 2026-09-10).
            automation::menu_button(ui, "", WidgetKind::Menu, "Workspace", |ui| {
                for target in crate::state::Workspace::ALL {
                    if ui
                        .button(target.label())
                        .recorded(WidgetKind::MenuItem, target.label())
                        .clicked()
                    {
                        ui.close();
                        events.push(AppEvent::Ui(UiCommand::SwitchWorkspace(target)));
                    }
                }
            });

            automation::menu_button(ui, "", WidgetKind::Menu, "Simulation", |ui| {
                // `ui/CLAUDE.md`: every Run Simulation button reads the one
                // buildable predicate, as the workspace primary does.
                let can_run = super::readiness::simulation_request_is_buildable(state.session());
                if ui
                    .add_enabled(can_run, egui::Button::new("Run Simulation"))
                    .recorded(WidgetKind::MenuItem, "Run Simulation")
                    .on_disabled_hover_text(
                        "Generate at least one enabled toolpath before simulation.",
                    )
                    .clicked()
                {
                    ui.close();
                    events.push(AppEvent::RunSimulation);
                }
                if ui.button("Reset Simulation")
                    .recorded(WidgetKind::MenuItem, "Reset Simulation")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::ResetSimulation(NoArgs)));
                }
                ui.separator();
                if ui.button("Check Holder Clearance")
                    .recorded(WidgetKind::MenuItem, "Check Holder Clearance")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::RunCollisionCheck);
                }
            });

            automation::menu_button(ui, "", WidgetKind::Menu, "View", |ui| {
                if ui.button("Reset View")
                    .recorded(WidgetKind::MenuItem, "Reset View")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::ResetView(NoArgs)));
                }
                if ui.button("Fit Selection")
                    .recorded(WidgetKind::MenuItem, "Fit Selection")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::FitSelection(NoArgs)));
                }
                ui.separator();
                if ui.button("Top")
                    .recorded(WidgetKind::MenuItem, "Top")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Top,
                    )));
                }
                if ui.button("Front")
                    .recorded(WidgetKind::MenuItem, "Front")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Front,
                    )));
                }
                if ui.button("Right")
                    .recorded(WidgetKind::MenuItem, "Right")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Right,
                    )));
                }
                if ui.button("Bottom")
                    .recorded(WidgetKind::MenuItem, "Bottom")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Bottom,
                    )));
                }
                if ui.button("Back")
                    .recorded(WidgetKind::MenuItem, "Back")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Back,
                    )));
                }
                if ui.button("Left")
                    .recorded(WidgetKind::MenuItem, "Left")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Left,
                    )));
                }
                if ui.button("Isometric")
                    .recorded(WidgetKind::MenuItem, "Isometric")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Isometric,
                    )));
                }
            });

            automation::menu_button(ui, "", WidgetKind::Menu, "Help", |ui| {
                if ui.button("Keyboard Shortcuts...")
                    .recorded(WidgetKind::MenuItem, "Keyboard Shortcuts...")
                    .clicked() {
                    ui.close();
                    events.push(AppEvent::Ui(UiCommand::ShowShortcuts(NoArgs)));
                }
            });
        });
    });
}
