use crate::state::Workspace;
use crate::state::selection::Selection;
use crate::ui::AppEvent;
use crate::ui_command::{NoArgs, SimJumpToMoveArgs, SimJumpToOpStartArgs, UiCommand};

use super::file_dialog::{AfterPick, Contents, FileDialogRequest};
use super::{RsCamApp, eased_camera_write};
use crate::state::camera::CameraWrite;

impl RsCamApp {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "pass-through: every other variant keeps its own value (named: UiCommand::SetViewPreset, UiCommand::ToggleProjection, UiCommand::PreviewOrientation, UiCommand::ResetView and 13 more); pass-through: every other variant keeps its own value (named: AppEvent::FileDialog, AppEvent::ImportStl, AppEvent::ImportDialogConfirm, AppEvent::ImportStep and 25 more)"
    )]
    pub(super) fn handle_events(&mut self, ctx: &egui::Context) {
        // F218: a file dialog that closed since the last frame posts its
        // pick here, so this frame runs it with the other events.
        self.post_file_dialog_pick();
        let events = self.controller.drain_events();

        for event in events {
            match event {
                AppEvent::FileDialog(event) => self.handle_file_dialog_event(ctx, event),
                AppEvent::ImportStl(path) => match self.controller.import_stl_path(&path) {
                    Ok(Some(bbox)) => {
                        let (min, max) = crate::state::camera::bbox_corners(&bbox);
                        self.controller
                            .state_mut()
                            .camera
                            .fit(min, max, CameraWrite::Instant);
                    }
                    Ok(None) => {}
                    Err(error) => self.controller.push_error(&error),
                },
                AppEvent::ImportDialogConfirm => match self.controller.confirm_import_dialog() {
                    Ok(Some(bbox)) => {
                        let (min, max) = crate::state::camera::bbox_corners(&bbox);
                        self.controller
                            .state_mut()
                            .camera
                            .fit(min, max, CameraWrite::Instant);
                    }
                    Ok(None) => {
                        crate::state::camera::fit_to_first_model(
                            self.controller.state_mut(),
                            CameraWrite::Instant,
                        );
                    }
                    Err(error) => self.controller.push_error(&error),
                },
                AppEvent::ImportStep(path) => match self.controller.import_step_path(&path) {
                    Ok(Some(bbox)) => {
                        let (min, max) = crate::state::camera::bbox_corners(&bbox);
                        self.controller
                            .state_mut()
                            .camera
                            .fit(min, max, CameraWrite::Instant);
                    }
                    Ok(None) => {}
                    Err(error) => self.controller.push_error(&error),
                },
                AppEvent::RescaleModel(model_id, new_units) => {
                    match self.controller.rescale_model(model_id, new_units) {
                        Ok(Some(bbox)) => {
                            let (min, max) = crate::state::camera::bbox_corners(&bbox);
                            self.controller
                                .state_mut()
                                .camera
                                .fit(min, max, CameraWrite::Instant);
                        }
                        Ok(None) => {}
                        Err(error) => self.controller.push_error(&error),
                    }
                }
                AppEvent::ExportGcodeConfirmed => {
                    self.export_gcode_with_summary();
                }
                AppEvent::WizardSetStep(step) => {
                    let clamped = step.min(crate::ui::export_wizard::STEP_COUNT - 1);
                    let s = self.controller.state_mut();
                    s.wizard_active_step = clamped;
                    if clamped > s.gui.wizard.last_step_visited {
                        s.gui.wizard.last_step_visited = clamped;
                    }
                }
                AppEvent::WizardSetWcsOverride(wcs) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.wcs_override = wcs;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetUnitsOverride(units) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.units_override = units;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetSafeZOverride(safe_z) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.safe_z_override = safe_z;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetDryRun(dry_run) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.dry_run = dry_run;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetSpindleWarmup(secs) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.spindle_warmup_secs = secs;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetToolChangeMode(mode) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.tool_change_override = mode;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetSetupPauseMessage { setup_id, message } => {
                    self.controller.set_setup_pause_message(setup_id, message);
                }
                AppEvent::WizardSetAllowValidatorErrors(allow) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.allow_validator_errors = allow;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSave => {
                    self.handle_wizard_save();
                }
                AppEvent::WizardSetOutputLayout(layout) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.output_layout = layout;
                    s.gui.wizard.layout_chosen = true;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetControllerOption(option, value) => {
                    // G11: project data, written through the post row, the
                    // same row MCP `export_gcode` writes.
                    let command = {
                        let s = self.controller.state_mut();
                        s.gui.mark_edited();
                        let mut post = s.session().post_config().clone();
                        option.write(&mut post, value);
                        rs_cam_core::session::Command::SetPostConfig(
                            rs_cam_core::session::SetPostConfigArgs {
                                post: Box::new(post),
                            },
                        )
                    };
                    // `AppController::apply` mirrors the `Effects`.
                    let applied = self.controller.apply(command);
                    if let Err(error) = applied {
                        tracing::warn!("the controller option write was refused: {error}");
                    }
                }
                AppEvent::WizardSetFilenameTemplate(template) => {
                    let s = self.controller.state_mut();
                    s.gui.wizard.filename_template = template;
                    s.gui.mark_edited();
                }
                AppEvent::WizardSetPost(format) => {
                    // WP19: the `Ok` arm did not exist here, so BOTH
                    // halves of the answer were dropped — the stale set
                    // and `simulation_cleared`. F096: `AppController::apply`
                    // mirrors both. It is a method on the controller, so
                    // the borrow of the state ends before the command runs.
                    let command = {
                        let s = self.controller.state_mut();
                        s.gui.mark_edited();
                        let mut post = s.session().post_config().clone();
                        post.format = format;
                        rs_cam_core::session::Command::SetPostConfig(
                            rs_cam_core::session::SetPostConfigArgs {
                                post: Box::new(post),
                            },
                        )
                    };
                    // `AppController::apply` mirrors the `Effects`.
                    let applied = self.controller.apply(command);
                    if let Err(error) = applied {
                        tracing::warn!("the post format write was refused: {error}");
                    }
                }
                AppEvent::ExportCombinedGcode => {
                    // W5: the `_reporting` door, so the load outcome, the
                    // machine-safety findings, the finding warnings (K6) and
                    // the feeds cautions reach the operator. The keyboard route has no pre-flight.
                    let state = self.controller.state();
                    let exported = crate::io::export::export_gcode_from_session_reporting(
                        state.session(),
                        &state.gui,
                        &state.simulation,
                    );
                    match exported.map(|e| self.notify_exported(e)) {
                        Ok(gcode) => {
                            let default_name =
                                format!("{}_combined.nc", self.controller.state().session().name())
                                    .replace(' ', "_")
                                    .to_lowercase();
                            let _ = self.open_file_dialog(
                                FileDialogRequest::save_file()
                                    .filter("G-code", &["nc", "gcode", "ngc"])
                                    .file_name(&default_name),
                                AfterPick::WriteCombinedGcode(Contents(gcode)),
                            );
                        }
                        Err(error) => self.controller.push_error(&error),
                    }
                }
                AppEvent::ExportSetupGcode(setup_id) => {
                    let setup_name = self
                        .controller
                        .state()
                        .session()
                        .list_setups()
                        .iter()
                        .find(|s| s.id == setup_id)
                        .map(|s| s.name.clone())
                        .unwrap_or_default();
                    // W5: the `_reporting` door, as the combined export.
                    let state = self.controller.state();
                    let exported = crate::io::export::export_setup_gcode_from_session_reporting(
                        state.session(),
                        &state.gui,
                        &state.simulation,
                        setup_id,
                    );
                    match exported.map(|e| self.notify_exported(e)) {
                        Ok(gcode) => {
                            let default_name = format!(
                                "{}_{}.nc",
                                self.controller.state().session().name(),
                                setup_name
                            )
                            .replace(' ', "_")
                            .to_lowercase();
                            let _ = self.open_file_dialog(
                                FileDialogRequest::save_file()
                                    .filter("G-code", &["nc", "gcode", "ngc"])
                                    .file_name(&default_name),
                                AfterPick::WriteSetupGcode {
                                    setup_name,
                                    gcode: Contents(gcode),
                                },
                            );
                        }
                        Err(error) => self.controller.push_error(&error),
                    }
                }
                AppEvent::ExportSvgPreview => self.export_svg_preview(),
                AppEvent::FrameModelItems { model_id, keys } => {
                    let _ = self.frame_model_items(model_id, &keys, eased_camera_write(ctx));
                }
                AppEvent::FrameSelectionItems { toolpath_id, keys } => {
                    let now = ctx.input(|i| i.time);
                    let _ =
                        self.frame_selection_items(toolpath_id, keys, now, eased_camera_write(ctx));
                    // The flash paints on the next frame's upload.
                    ctx.request_repaint();
                }

                AppEvent::ExportSetupSheet => {
                    let html = self.controller.export_setup_sheet_html();
                    let _ = self.open_file_dialog(
                        FileDialogRequest::save_file()
                            .filter("HTML", &["html"])
                            .file_name("setup_sheet.html"),
                        AfterPick::WriteSetupSheet(Contents(html)),
                    );
                }
                // Stage 3 P3: New project and Open recent ask through the
                // unsaved guard; Save project as always asks for a path.
                // `project_file_step` decides; the dialog's routine runs.
                event @ (AppEvent::NewProject
                | AppEvent::OpenRecentProject(_)
                | AppEvent::SaveProjectAs) => {
                    if let Some(step) = super::project_file_step(self.controller.state(), &event) {
                        self.run_project_file_step(ctx, step);
                    }
                }
                AppEvent::SaveJob => {
                    // F218: a project with a path saves now; one without
                    // asks for a path off the frame and saves on the pick.
                    match self.controller.state().gui.file_path.clone() {
                        Some(path) => self.save_job_to_picked(&path),
                        None => {
                            let _ = self.open_file_dialog(
                                super::project_save_request(None),
                                AfterPick::SaveJob,
                            );
                        }
                    }
                }
                AppEvent::OpenJob => {
                    // G-OPENGUARD (F1.12): opening another project replaces
                    // this one, so an unsaved project asks the SAME question
                    // quitting asks, through the same dialog. The check sits
                    // ahead of the file picker and the load, so a cancelled
                    // answer moves nothing — not the project, not the camera.
                    if self.controller.state().gui.dirty {
                        self.unsaved_guard = Some(super::UnsavedGuard::OpenJob);
                    } else {
                        self.open_job_interactive();
                    }
                }

                // --- View commands (WP13) ---
                //
                // These arms run in the application and not in the
                // controller. The camera arms keep the app clock for the
                // eased move (design A, Q2); the others write the window or
                // a file dialog. Every other view command falls through to
                // the controller's own `Ui` arm.
                AppEvent::Ui(cmd) => match cmd {
                    UiCommand::SetViewPreset(preset) => {
                        self.controller
                            .state_mut()
                            .camera
                            .preset(preset, eased_camera_write(ctx));
                    }
                    UiCommand::ToggleProjection(NoArgs) => {
                        self.controller.state_mut().camera.toggle_projection();
                    }
                    UiCommand::PreviewOrientation(face_up) => {
                        let how = eased_camera_write(ctx);
                        let camera = &mut self.controller.state_mut().camera;
                        let (yaw, pitch) =
                            crate::state::camera::face_up_orientation(face_up, camera.pose().yaw);
                        camera.orientation(yaw, pitch, how);
                    }
                    UiCommand::ResetView(NoArgs) => {
                        crate::state::camera::fit_to_first_model(
                            self.controller.state_mut(),
                            eased_camera_write(ctx),
                        );
                    }
                    UiCommand::FitSelection(NoArgs) => {
                        crate::state::camera::fit_selection(
                            self.controller.state_mut(),
                            eased_camera_write(ctx),
                        );
                    }
                    // Workspace transitions (need camera/viewport changes in app)
                    UiCommand::SwitchWorkspace(target) => {
                        crate::ui::overlays::registry::switch_workspace(
                            self.controller.state_mut(),
                            target,
                        );
                    }
                    UiCommand::SimStepBackward(NoArgs) => {
                        if self.controller.state().simulation.has_results() {
                            let pb = &mut self.controller.state_mut().simulation.playback;
                            pb.playing = false;
                            pb.current_move = pb.current_move.saturating_sub(1);
                            self.pending_checkpoint_load = true;
                        }
                    }
                    UiCommand::SimJumpToStart(NoArgs) => {
                        if self.controller.state().simulation.has_results() {
                            let pb = &mut self.controller.state_mut().simulation.playback;
                            pb.playing = false;
                            pb.current_move = 0;
                            self.pending_checkpoint_load = true;
                        }
                    }
                    UiCommand::SimJumpToMove(SimJumpToMoveArgs {
                        move_index: move_idx,
                    }) => {
                        if self.controller.state().simulation.has_results() {
                            let total = self.controller.state().simulation.total_moves();
                            let previous = self.controller.state().simulation.playback.current_move;
                            let pb = &mut self.controller.state_mut().simulation.playback;
                            pb.playing = false;
                            pb.current_move = move_idx.min(total);
                            self.pending_checkpoint_load =
                                !pb.scrub_drag_active && pb.current_move < previous;
                        }
                    }
                    UiCommand::SimJumpToOpStart(SimJumpToOpStartArgs {
                        boundary_index: boundary_idx,
                    }) => {
                        if let Some(start) = self
                            .controller
                            .state()
                            .simulation
                            .boundaries()
                            .get(boundary_idx)
                            .map(|b| b.start_move)
                        {
                            let previous = self.controller.state().simulation.playback.current_move;
                            let pb = &mut self.controller.state_mut().simulation.playback;
                            pb.playing = false;
                            pb.current_move = start;
                            // Only force a checkpoint reload when jumping backward;
                            // forward jumps stream from current state (matches the
                            // SimJumpToMove logic). This is what makes "click TP 0
                            // (rough) from TP 6 (finish)" the slow path that spawned
                            // the loading-overlay UX, while clicks down the list
                            // stay fast. During an active drag we defer checkpoint
                            // reload until release so scrubbing doesn't block on a
                            // full checkpoint mesh upload per pointer move.
                            self.pending_checkpoint_load =
                                !pb.scrub_drag_active && pb.current_move < previous;
                        }
                    }
                    // Export events (need file dialogs)
                    UiCommand::ExportGcode(NoArgs) => {
                        let s = self.controller.state_mut();
                        s.close_modals_for_exclusivity();
                        s.show_preflight = true;
                    }
                    UiCommand::OpenExportWizard(NoArgs) => {
                        let resume = self
                            .controller
                            .state()
                            .gui
                            .wizard
                            .last_step_visited
                            .min(crate::ui::export_wizard::STEP_COUNT - 1);
                        let s = self.controller.state_mut();
                        s.close_modals_for_exclusivity();
                        s.show_export_wizard = true;
                        s.wizard_active_step = resume;
                    }
                    UiCommand::CloseExportWizard(NoArgs) => {
                        self.controller.state_mut().show_export_wizard = false;
                    }
                    UiCommand::ShowShortcuts(NoArgs) => {
                        self.controller.state_mut().show_shortcuts = true;
                    }
                    UiCommand::Quit(NoArgs) => {
                        if self.controller.state().quit_needs_confirmation() {
                            self.unsaved_guard = Some(super::UnsavedGuard::Quit);
                        } else {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    other => self.controller.handle_internal_event(AppEvent::Ui(other)),
                },

                // Everything else delegated to controller
                other => self.controller.handle_internal_event(other),
            }
        }
    }

    /// Handle keyboard shortcuts for the viewport and application.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: Selection::Toolpath, Selection::Tool)"
    )]
    pub(super) fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        self.escape_closes_a_viewport_surface(ctx);
        // Only process shortcuts when no text edit is focused
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        // Geometry selection P4.5: Escape ends the pick mode, after the
        // dock surfaces above took theirs. The key is consumed. P4.6: it
        // ends the tab editor too (a drag in progress sends nothing).
        // F4: the key goes through the one gesture translation, which
        // sends `UiCommand::EndViewportMode`; the controller ends the mode.
        // B6: a first Escape during a box cancels the box and keeps the
        // mode; the next Escape ends it.
        if self.controller.state().gui.selection_ui.mode.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            && !self.controller.state_mut().gui.selection_ui.cancel_box()
        {
            let events = {
                let state = self.controller.state();
                crate::interaction::intent::gesture_events(
                    &crate::interaction::intent::ViewportGesture::Key {
                        key: crate::interaction::intent::ViewKey::Escape,
                    },
                    &crate::interaction::intent::ViewContext {
                        workspace: state.workspace,
                        focus: state.focus(),
                        selection_ui: &state.gui.selection_ui,
                        session: state.session(),
                    },
                )
            };
            for event in events {
                self.controller.events_mut().push(event);
            }
        }
        // E-Q6 "select other": Tab in pick mode cycles the candidates under
        // the pointer. The key is consumed and goes through the one gesture
        // translation (`UiCommand::CyclePickCandidate`); the viewport frame
        // makes the list (`state::pick::step_cycle`).
        if matches!(
            self.controller.state().gui.selection_ui.mode,
            Some(crate::state::pick::ViewportMode::Pick(_))
        ) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            let events = {
                let state = self.controller.state();
                crate::interaction::intent::gesture_events(
                    &crate::interaction::intent::ViewportGesture::Key {
                        key: crate::interaction::intent::ViewKey::Tab,
                    },
                    &crate::interaction::intent::ViewContext {
                        workspace: state.workspace,
                        focus: state.focus(),
                        selection_ui: &state.gui.selection_ui,
                        session: state.session(),
                    },
                )
            };
            for event in events {
                self.controller.events_mut().push(event);
            }
        }
        // E5 (SEL-13): Ctrl+A in pick mode selects every item of the chip
        // kinds (core `kind_rule_edit`); under the default the rules
        // replace it (operator ruling 2026-10-29).
        if matches!(
            self.controller.state().gui.selection_ui.mode,
            Some(crate::state::pick::ViewportMode::Pick(_))
        ) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
        {
            match crate::ui::pick_bar::select_all_edit(self.controller.state()) {
                Ok(Some((toolpath_id, target, edit))) => {
                    self.controller
                        .events_mut()
                        .push(AppEvent::EditToolpathSelection {
                            toolpath_id,
                            target,
                            edit,
                        });
                }
                Ok(None) => {}
                Err(refusal) => self
                    .controller
                    .push_notification(refusal, crate::controller::Severity::Warning),
            }
        }

        ctx.input(|i| {
            let modifiers = i.modifiers;

            // Delete: remove the selected toolpath or tool (W1.1 — the tool
            // arm was missing, so Del never fired on a selected tool).
            if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                match *self.controller.state().focus() {
                    Selection::Toolpath(id) => {
                        self.controller
                            .events_mut()
                            .push(AppEvent::RemoveToolpath(id));
                    }
                    Selection::Tool(id) => {
                        self.controller.events_mut().push(AppEvent::RemoveTool(id));
                    }
                    _ => {}
                }
            }

            // G: generate selected toolpath, Shift+G: generate all
            if i.key_pressed(egui::Key::G) {
                if modifiers.shift {
                    self.controller.events_mut().push(AppEvent::GenerateAll);
                } else if let Selection::Toolpath(id) = *self.controller.state().focus() {
                    self.controller
                        .events_mut()
                        .push(AppEvent::GenerateToolpath(id));
                }
            }

            // Space: switch to simulation workspace if results exist
            if i.key_pressed(egui::Key::Space) && self.controller.state().simulation.has_results() {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SwitchWorkspace(
                        Workspace::Simulation,
                    )));
            }

            // H: toggle visibility of selected toolpath
            if self.controller.state().viewport.show_all_toolpaths
                && i.key_pressed(egui::Key::H)
                && let Selection::Toolpath(id) = *self.controller.state().focus()
            {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::ToggleToolpathVisibility(id)));
            }

            // 1-4: view presets
            if i.key_pressed(egui::Key::Num1) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Top,
                    )));
            }
            if i.key_pressed(egui::Key::Num2) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Front,
                    )));
            }
            if i.key_pressed(egui::Key::Num3) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Right,
                    )));
            }
            if i.key_pressed(egui::Key::Num4) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SetViewPreset(
                        crate::render::camera::ViewPreset::Isometric,
                    )));
            }
            // F: fit the selection (A C6, CAM-6).
            if i.key_pressed(egui::Key::F) && !modifiers.any() {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::FitSelection(NoArgs)));
            }
            self.handle_overlay_shortcuts(i);
        });
    }

    /// The overlay shortcuts (UX §6.8). Bound in every workspace that renders
    /// a viewport, because the overlays they reach are wanted in all of them.
    ///
    /// Before P6 no overlay had a shortcut at all. `I`, `H`, `G` and `1`-`4`
    /// keep their meanings; none of `O`, `S`, `P`, `R`, `X`, `,` or `.` was
    /// bound in either handler.
    ///
    /// Each toggle goes through the registry, so a key cannot switch on
    /// something that cannot draw, and cannot break per-surface exclusivity.
    ///
    /// Every binding refuses a command / control / alt modifier. `Ctrl+O`
    /// opens a project and `Ctrl+S` saves one (`ui/menu_bar.rs`), so a bare
    /// `key_pressed` here would fire the overlay action alongside the file
    /// action.
    fn handle_overlay_shortcuts(&mut self, i: &egui::InputState) {
        use crate::ui::overlays::registry;

        // Readiness renders no viewport, so a key there would flip a flag
        // the operator cannot see.
        if self.controller.state().workspace == Workspace::Readiness {
            return;
        }
        let modifiers = i.modifiers;
        if modifiers.command || modifiers.ctrl || modifiers.alt {
            return;
        }

        // O: open or close the All viewport options catalogue. Shift+O
        // pinned the old Overlays column. The dock has no column, so the
        // viewport redesign retired that key (MOCKUPS §11.4).
        if i.key_pressed(egui::Key::O) && !modifiers.shift {
            let overlays = &mut self.controller.state_mut().overlays;
            overlays.open = !overlays.open;
        }

        for (key, id) in [
            (egui::Key::S, "stock_box"),
            (egui::Key::P, "cutting_moves"),
            (egui::Key::R, "rapids"),
            (egui::Key::X, "collisions"),
        ] {
            if !i.key_pressed(key) || modifiers.any() {
                continue;
            }
            let Some(row) = registry::row(id) else {
                continue;
            };
            let state = self.controller.state_mut();
            let on = (row.get)(state);
            // Switching OFF needs no precondition; switching ON does.
            if on || row.precondition(state).is_ready() {
                registry::set_overlay(state, row, !on);
            }
        }

        // `,` / `.`: step the active model / stock colour source.
        if modifiers.any() {
            return;
        }
        if i.key_pressed(egui::Key::Comma) {
            registry::cycle_surface(self.controller.state_mut(), registry::COMMA_SURFACE);
        }
        if i.key_pressed(egui::Key::Period) {
            registry::cycle_surface(self.controller.state_mut(), registry::PERIOD_SURFACE);
        }
    }

    /// Escape closes the `Compute rest` confirm first, then the open dock
    /// popover, and then the All viewport options catalogue (MOCKUPS §0.4).
    /// The key is consumed, so no workspace handler sees it.
    ///
    /// The shortcut handlers run BEFORE the layout draws, so this guard must
    /// sit here. A check inside the dock's own draw would come too late: in
    /// Simulation the Escape arm would already have switched the workspace.
    ///
    /// The `Compute rest` confirm closes first, then the popover; each
    /// closes whatever has focus. With only the catalogue open, a focused
    /// widget keeps its own Escape: the search field clears its query and
    /// gives up focus, and the next Escape closes the window. With nothing
    /// open, Escape keeps the meaning the workspace gives it (in Simulation,
    /// back to Toolpaths).
    fn escape_closes_a_viewport_surface(&mut self, ctx: &egui::Context) {
        let state = self.controller.state();
        if state.workspace == Workspace::Readiness {
            return;
        }
        let takes_first = state.overlays.takes_escape_first();
        if !takes_first && !state.overlays.open {
            return;
        }
        if !takes_first && ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if pressed {
            self.controller.state_mut().overlays.close_one_for_escape();
        }
    }

    /// Handle keyboard shortcuts for the simulation workspace.
    pub(super) fn handle_simulation_shortcuts(&mut self, ctx: &egui::Context) {
        // The trace modal owns the keys while it is open. Its Escape closes
        // the modal (`egui::Modal::should_close`); here it would switch the
        // workspace, and the arrows and Space would move the playhead
        // behind the modal.
        if self.controller.state().simulation.open_trace.is_some() {
            return;
        }
        // Before the Escape arm below: with a dock popover or the catalogue
        // open, Escape closes that surface and does not leave the workspace.
        self.escape_closes_a_viewport_surface(ctx);
        // Record whether a text field (or any widget) has focus *before*
        // processing key events.  Escape causes egui to clear focus, so
        // checking inside the input closure would miss the just-cleared
        // widget and fire the workspace-switch shortcut unexpectedly.
        let has_focus = ctx.memory(|m| m.focused().is_some());

        if has_focus {
            return;
        }

        ctx.input(|i| {
            // Left/Right: step back/forward
            if i.key_pressed(egui::Key::ArrowLeft) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SimStepBackward(NoArgs)));
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SimStepForward(NoArgs)));
            }

            // Home/End: jump to start/end
            if i.key_pressed(egui::Key::Home) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SimJumpToStart(NoArgs)));
            }
            if i.key_pressed(egui::Key::End) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SimJumpToEnd(NoArgs)));
            }

            // Space: play/pause
            if i.key_pressed(egui::Key::Space) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::ToggleSimPlayback(NoArgs)));
            }

            // Escape: back to toolpaths workspace
            if i.key_pressed(egui::Key::Escape) {
                self.controller
                    .events_mut()
                    .push(AppEvent::Ui(UiCommand::SwitchWorkspace(
                        Workspace::Toolpaths,
                    )));
            }

            self.handle_overlay_shortcuts(i);

            // [ / ]: speed down/up
            if i.key_pressed(egui::Key::OpenBracket) {
                let pb = &mut self.controller.state_mut().simulation.playback;
                pb.speed = (pb.speed * 0.5).max(10.0);
            }
            if i.key_pressed(egui::Key::CloseBracket) {
                let pb = &mut self.controller.state_mut().simulation.playback;
                pb.speed = (pb.speed * 2.0).min(50000.0);
            }
        });
    }

    /// Pick a project file and open it, fitting the camera on success.
    ///
    /// G-OPENGUARD (F1.12): extracted from the `AppEvent::OpenJob` arm so
    /// the unsaved-changes dialog can run the SAME flow after Save or
    /// Discard. Nothing here checks `dirty` — the guard is the caller's
    /// job. This routine and [`Self::open_job_from_picked`] are the only
    /// place the picker, the load and the camera fit live.
    ///
    /// F218: the picker runs off the frame. The load and the fit run in
    /// [`Self::open_job_from_picked`] when the pick arrives.
    pub(super) fn open_job_interactive(&mut self) {
        let _ = self.open_file_dialog(
            FileDialogRequest::pick_file().filter("TOML project", &["toml"]),
            AfterPick::OpenJob,
        );
    }

    /// Run the first step of a File event ([`super::project_file_step`]).
    fn run_project_file_step(&mut self, ctx: &egui::Context, step: super::ProjectFileStep) {
        match step {
            super::ProjectFileStep::Ask(guard) => self.unsaved_guard = Some(guard),
            super::ProjectFileStep::Proceed(guard) => self.proceed_past_unsaved_guard(ctx, guard),
            super::ProjectFileStep::Dialog { request, then } => {
                let _ = self.open_file_dialog(request, then);
            }
        }
    }

    /// File ▸ New project, after the unsaved guard: the empty project of
    /// the app start (`AppController::new_project`), and the camera of a
    /// view with no model (the routine of the open door).
    pub(super) fn new_project(&mut self) {
        self.controller.new_project();
        crate::state::camera::fit_to_first_model(self.controller.state_mut(), CameraWrite::Instant);
    }

    /// The load and the camera fit of [`Self::open_job_interactive`], after
    /// the pick.
    pub(super) fn open_job_from_picked(&mut self, path: &std::path::Path) {
        match self.controller.open_job_from_path(path) {
            Ok(()) => {
                // G-WSMENU (2026-09-10): a load replaces every model in the
                // project, so the camera has to move with it — the import
                // dispatch has always fitted and this route never did,
                // leaving a loaded job off screen at whatever the previous
                // project's scale was. Same routine as Reset View, not a
                // second fit. It runs only on `Ok`, and only after the
                // unsaved guard has been answered.
                crate::state::camera::fit_to_first_model(
                    self.controller.state_mut(),
                    CameraWrite::Instant,
                );
                tracing::info!("Loaded job from {}", path.display());
            }
            // G-D (§4): a load refusal opens the "Project not opened"
            // modal; any other error stays a toast.
            Err(error) => self.controller.report_open_error(path, error),
        }
    }
}
