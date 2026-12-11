//! Multi-step Export Wizard — Phase 5 of `GCODE_EXPORT_OVERHAUL.md`.
//!
//! Resumable settings live on `state.gui.wizard`; the active step and
//! visibility flag live on `AppState`. Each step is a small `step_*`
//! draw fn; `draw()` dispatches based on `state.wizard_active_step`.
//!
//! Step inventory (filled in incrementally — only Step 1 is wired so
//! far):
//!
//! 1. **Post.** Dropdown of `PostFormat::ALL`, post metadata, PostLimits warnings.
//! 2. Output layout (radio + filename template).
//! 3. Coordinate & units (WCS picker + units override + safe-Z).
//! 4. Tool change & spindle summary.
//! 5. Preview + validator findings inline.
//! 6. Save with summary.

use crate::ui::automation::Recorded as _;
use rs_cam_core::export::gcode_validator::{Finding, Severity};
use rs_cam_core::gcode::{CoolantMode, PostDefinition, PostFormat, Units, WcsCode};

use super::AppEvent;
use super::readiness;
use crate::state::AppState;
use crate::state::wizard::OutputLayout;
use crate::ui::components::UiExt as _;
use crate::ui::components::format::slugify;
use crate::ui::theme;
use crate::ui_command::{NoArgs, UiCommand};

/// Total number of steps in the wizard.
pub const STEP_COUNT: u8 = 7;

const STEP_TITLES: [&str; STEP_COUNT as usize] = [
    "Post",
    "Output layout",
    "Coordinate & units",
    "Tool change & spindle",
    "Setup pauses",
    "Preview & validate",
    "Save",
];

/// Render the wizard if `state.show_export_wizard` is set.
pub fn draw(ctx: &egui::Context, state: &AppState, events: &mut Vec<AppEvent>) {
    if !state.show_export_wizard {
        return;
    }
    let mut still_open = true;
    let _scope = crate::ui::automation::Scope::enter(ctx, "wizard.export");
    let automation_window = egui::Window::new("Export Wizard")
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(640.0)
        .open(&mut still_open)
        .show(ctx, |ui| {
            draw_stepper(ui, state.wizard_active_step, events);
            ui.separator();
            ui.add_space(6.0);
            match state.wizard_active_step {
                0 => step_post(ui, state, events),
                1 => step_output_layout(ui, state, events),
                2 => step_coord_units(ui, state, events),
                3 => step_tool_change(ui, state, events),
                4 => step_setup_pauses(ui, state, events),
                5 => step_preview(ui, state, events),
                6 => step_save(ui, state, events),
                _ => placeholder(ui, state.wizard_active_step),
            }
            ui.add_space(8.0);
            ui.separator();
            draw_nav(ui, state.wizard_active_step, events);
        });
    if let Some(window) = &automation_window {
        crate::ui::automation::modal(ctx, "Export Wizard", &window.response);
    }
    if !still_open {
        events.push(AppEvent::Ui(UiCommand::CloseExportWizard(NoArgs)));
    }
}

fn draw_stepper(ui: &mut egui::Ui, active: u8, events: &mut Vec<AppEvent>) {
    let _scope = crate::ui::automation::Scope::enter(ui.ctx(), "wizard.export.step");
    ui.horizontal(|ui| {
        for (idx, title) in STEP_TITLES.iter().enumerate() {
            let n = idx as u8;
            let label = format!("{}. {}", idx + 1, title);
            let mut text = egui::RichText::new(label);
            if n == active {
                text = text.strong();
            }
            if crate::ui::automation::Recorded::recorded(
                ui.add(egui::Button::selectable(n == active, text)),
                crate::ui::automation::WidgetKind::Tab,
                title,
            )
            .clicked()
            {
                events.push(AppEvent::WizardSetStep(n));
            }
            if idx + 1 < STEP_TITLES.len() {
                ui.label("›");
            }
        }
    });
}

fn draw_nav(ui: &mut egui::Ui, active: u8, events: &mut Vec<AppEvent>) {
    let _scope = crate::ui::automation::Scope::enter(ui.ctx(), "wizard.export");
    ui.horizontal(|ui| {
        if ui
            .add_enabled(active > 0, egui::Button::new("◀ Back"))
            .recorded_id("back", crate::ui::automation::WidgetKind::Button, "Back")
            .clicked()
        {
            events.push(AppEvent::WizardSetStep(active.saturating_sub(1)));
        }
        if active + 1 == STEP_COUNT {
            // Save lives in step_save's body so it can disable based on
            // the validator gate.
        } else if ui
            .button("Next ▶")
            .recorded_id("next", crate::ui::automation::WidgetKind::Button, "Next")
            .clicked()
        {
            events.push(AppEvent::WizardSetStep(active + 1));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Cancel")
                .recorded(crate::ui::automation::WidgetKind::Button, "Cancel")
                .clicked()
            {
                events.push(AppEvent::Ui(UiCommand::CloseExportWizard(NoArgs)));
            }
        });
    });
}

fn placeholder(ui: &mut egui::Ui, step: u8) {
    ui.label(
        egui::RichText::new(format!(
            "Step {} — coming soon. Use Back to return to wired steps.",
            step + 1
        ))
        .italics(),
    );
}

// ── Step 1 — Post ────────────────────────────────────────────────────

fn step_post(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Post-processor");
    ui.add_space(4.0);

    let current = state.session().post_config().format;
    let mut selected = current;

    crate::ui::automation::combo(
        ui,
        "",
        "Controller",
        egui::ComboBox::from_label("Controller").selected_text(current.label()),
        |ui| {
            for pf in PostFormat::ALL {
                crate::ui::automation::selectable_value(ui, &mut selected, *pf, pf.label());
            }
        },
    );

    if selected != current {
        events.push(AppEvent::WizardSetPost(selected));
    }

    ui.add_space(10.0);
    let post_def = selected.definition();

    ui.param_grid("wizard_step_post_meta", |ui| {
        ui.label("Name:");
        ui.label(&post_def.name);
        ui.end_row();

        ui.label("Units:");
        ui.label(post_def.units.as_word());
        ui.end_row();

        ui.label("Default WCS:");
        let wcs_label = post_def
            .wcs
            .map(|w| w.as_word().to_owned())
            .unwrap_or_else(|| "(none in preamble)".to_owned());
        ui.label(wcs_label);
        ui.end_row();

        ui.label("XYZ decimals:");
        ui.label(post_def.decimals.xyz.to_string());
        ui.end_row();

        ui.label("Feed decimals:");
        ui.label(post_def.decimals.feed.to_string());
        ui.end_row();

        ui.label("Cutter comp:");
        if post_def.supports_cutter_comp {
            ui.label("supported");
        } else {
            // G1: the export refuses an "In Control" profile on this post.
            ui.label("not supported").on_hover_text(
                "This controller has no G41/G42. The export refuses a profile \
                 with compensation \"In Control\". Use \"In Computer\".",
            );
        }
        ui.end_row();

        ui.label("Arc linearise:");
        let arc_lbl = if post_def.arc_linearize.enabled {
            format!(
                "on (≤ {:.3} mm radius → G1 chord)",
                post_def.arc_linearize.threshold_mm
            )
        } else {
            "off".to_owned()
        };
        ui.label(arc_lbl);
        ui.end_row();
    });

    ui.add_space(10.0);
    draw_limit_warnings(ui, post_def, state.session().post_config().spindle_speed);
}

// ── Step 2 — Output layout ───────────────────────────────────────────

fn step_output_layout(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Output layout");
    ui.add_space(4.0);

    let wiz = &state.gui.wizard;
    let setups_with_ops = crate::io::export::setups_with_enabled_ops(state.session());
    let current = wiz.effective_layout(
        state.session().post_config().format.definition(),
        setups_with_ops,
    );
    let mut selected = current;

    ui.label("How should the emitted g-code be split across files?");
    ui.add_space(4.0);
    for &layout in &[
        OutputLayout::SingleFile,
        OutputLayout::PerSetup,
        OutputLayout::PerToolpath,
    ] {
        ui.radio_value(&mut selected, layout, layout.label());
    }
    if selected != current {
        events.push(AppEvent::WizardSetOutputLayout(selected));
    }

    ui.add_space(4.0);
    let setup_count = state.session().list_setups().len();
    if matches!(selected, OutputLayout::PerSetup) && setup_count <= 1 {
        ui.colored_label(
            crate::ui::tokens::CAUTION,
            "⚠ Project has only one setup — \"per setup\" will produce a single file.",
        );
    }

    ui.add_space(12.0);
    ui.heading("Filename template");
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Substitutions: {job}, {setup}, {toolpath}, {ext}")
            .small()
            .italics(),
    );
    let mut template = wiz.filename_template.clone();
    let resp = ui.add(
        egui::TextEdit::singleline(&mut template)
            .desired_width(360.0)
            .hint_text("{job}.nc"),
    );
    if resp.changed() {
        events.push(AppEvent::WizardSetFilenameTemplate(template));
    }

    ui.add_space(8.0);
    let preview = render_filename_preview(&wiz.filename_template, state, selected);
    ui.param_grid("wizard_filename_preview", |ui| {
        ui.label("Preview:");
        ui.label(egui::RichText::new(preview).monospace());
        ui.end_row();
    });
}

/// The wizard's preview of the filename the save path will write.
/// `pub(crate)` so `app::export` can assert the preview and the
/// saved name agree.
pub(crate) fn render_filename_preview(
    template: &str,
    state: &AppState,
    layout: OutputLayout,
) -> String {
    let job = if state.session().name().is_empty() {
        "untitled"
    } else {
        state.session().name()
    };
    let setup = state
        .session()
        .list_setups()
        .first()
        .map(|s| s.name.as_str())
        .unwrap_or("setup1");
    let toolpath = state
        .session()
        .toolpath_configs()
        .iter()
        .find(|tc| tc.enabled)
        .map(|tc| tc.name.as_str())
        .unwrap_or("toolpath1");
    let mut out = template
        .replace("{job}", &slugify(job))
        .replace("{setup}", &slugify(setup))
        .replace("{toolpath}", &slugify(toolpath))
        .replace("{ext}", "nc");
    if !out.contains('.') {
        out.push_str(".nc");
    }
    match layout {
        OutputLayout::SingleFile => out,
        OutputLayout::PerSetup => format!("{out}  (one per setup)"),
        OutputLayout::PerToolpath => format!("{out}  (one per toolpath)"),
    }
}

// ── Step 3 — Coordinate & units ──────────────────────────────────────

fn step_coord_units(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Coordinate system & units");
    ui.add_space(4.0);

    let post = state.session().post_config().format.definition();
    let wiz = &state.gui.wizard;

    // ── WCS picker ──
    ui.label(
        egui::RichText::new(format!(
            "Post default: {}",
            post.wcs.map_or("(none in preamble)", |w| w.as_word())
        ))
        .small()
        .italics(),
    );
    let mut wcs_selected = wiz.wcs_override;
    let wcs_label =
        wcs_selected.map_or_else(|| "Use post default".to_owned(), |w| w.as_word().to_owned());
    crate::ui::automation::combo(
        ui,
        "",
        "Work coordinate system (WCS)",
        egui::ComboBox::from_label("Work coordinate system (WCS)").selected_text(wcs_label),
        |ui| {
            crate::ui::automation::selectable_value(
                ui,
                &mut wcs_selected,
                None,
                "Use post default",
            );
            for w in [
                WcsCode::G54,
                WcsCode::G55,
                WcsCode::G56,
                WcsCode::G57,
                WcsCode::G58,
                WcsCode::G59,
            ] {
                crate::ui::automation::selectable_value(
                    ui,
                    &mut wcs_selected,
                    Some(w),
                    w.as_word(),
                );
            }
        },
    );
    if wcs_selected != wiz.wcs_override {
        events.push(AppEvent::WizardSetWcsOverride(wcs_selected));
    }

    ui.add_space(12.0);

    // ── Units picker ──
    ui.label(
        egui::RichText::new(format!(
            "Post emits: {} ({})",
            post.units.as_word(),
            units_label(post.units)
        ))
        .small()
        .italics(),
    );
    let mut units_selected = wiz.units_override;
    let units_label_text = units_selected.map_or_else(
        || "Use post default".to_owned(),
        |u| format!("{} ({})", u.as_word(), units_label(u)),
    );
    crate::ui::automation::combo(
        ui,
        "",
        "Units",
        egui::ComboBox::from_label("Units").selected_text(units_label_text),
        |ui| {
            crate::ui::automation::selectable_value(
                ui,
                &mut units_selected,
                None,
                "Use post default",
            );
            crate::ui::automation::selectable_value(
                ui,
                &mut units_selected,
                Some(Units::Mm),
                "G21 (mm)",
            );
            crate::ui::automation::selectable_value(
                ui,
                &mut units_selected,
                Some(Units::Inch),
                "G20 (inch)",
            );
        },
    );
    if units_selected != wiz.units_override {
        events.push(AppEvent::WizardSetUnitsOverride(units_selected));
    }

    if units_selected == Some(Units::Inch) {
        // A1 (2026-06-11): inch output is blocked at export — the
        // emitter would only swap the modal word while coordinates stay
        // in millimeters (a silent 25.4× scale error). Proper
        // conversion is backlogged.
        ui.colored_label(
            crate::ui::tokens::DANGER,
            "⚠ Inch output (G20) is not supported yet — coordinates are \
             millimeters and are not converted. Export is blocked until \
             units are set back to mm.",
        );
    } else if let Some(u) = units_selected
        && u != post.units
    {
        ui.colored_label(
            crate::ui::tokens::CAUTION,
            format!(
                "⚠ Units override ({}) differs from post default ({}). \
                 Coordinate values are not auto-converted — verify your \
                 toolpath is in the right unit system.",
                u.as_word(),
                post.units.as_word(),
            ),
        );
    }

    ui.add_space(12.0);

    // ── Safe-Z override ──
    let project_safe_z = state.session().post_config().safe_z;
    ui.label(
        egui::RichText::new(format!("Project default: {project_safe_z:.3} mm"))
            .small()
            .italics(),
    );
    let mut use_override = wiz.safe_z_override.is_some();
    let mut safe_z_value = wiz.safe_z_override.unwrap_or(project_safe_z);
    let toggle = ui.checkbox(&mut use_override, "Override safe-Z for this export");
    let prev_override = wiz.safe_z_override;

    if use_override {
        let resp = ui.add(
            egui::DragValue::new(&mut safe_z_value)
                .speed(0.5)
                .suffix(" mm")
                .range(-1000.0..=1000.0),
        );
        let new_override = Some(safe_z_value);
        if (toggle.changed() || resp.changed()) && new_override != prev_override {
            events.push(AppEvent::WizardSetSafeZOverride(new_override));
        }
    } else if toggle.changed() && prev_override.is_some() {
        events.push(AppEvent::WizardSetSafeZOverride(None));
    }

    ui.add_space(12.0);

    // ── Dry-run toggle ──
    let mut dry_run = wiz.dry_run;
    let dry_resp = ui.checkbox(&mut dry_run, "Dry-run (clamp every cutting move to safe-Z)");
    if dry_resp.changed() {
        events.push(AppEvent::WizardSetDryRun(dry_run));
    }
    if dry_run {
        let effective_safe_z = wiz.safe_z_override.unwrap_or(project_safe_z);
        ui.label(
            egui::RichText::new(format!(
                "Spindle stays in air at Z={effective_safe_z:.3} mm — verify XY paths and \
                 feed rates without touching material."
            ))
            .small()
            .italics(),
        );
    }
}

// ── Step 4 — Tool change & spindle ───────────────────────────────────

fn step_tool_change(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Tool change & spindle");
    ui.add_space(4.0);

    let session = state.session();
    let enabled_tcs: Vec<&rs_cam_core::session::ToolpathConfig> = session
        .toolpath_configs()
        .iter()
        .filter(|tc| tc.enabled)
        .collect();

    if enabled_tcs.is_empty() {
        ui.colored_label(
            crate::ui::tokens::CAUTION,
            "⚠ No enabled toolpaths — export will fail at the next step.",
        );
        return;
    }

    // ── Tool summary (read-only) ──
    ui.label(
        egui::RichText::new("Tools used (edit pre/post snippets in the toolpath inspector):")
            .small(),
    );
    ui.add_space(4.0);
    let mut by_tool: std::collections::BTreeMap<
        Option<rs_cam_core::ids::ToolId>,
        Vec<&rs_cam_core::session::ToolpathConfig>,
    > = std::collections::BTreeMap::new();
    for tc in &enabled_tcs {
        by_tool.entry(tc.tool_id).or_default().push(*tc);
    }
    // UI-02: 4 columns and striped, so `param_grid` does not fit.
    egui::Grid::new("wizard_step_tool_summary")
        .num_columns(4)
        .spacing([crate::ui::tokens::SPACE_3, crate::ui::tokens::SPACE_2])
        .min_row_height(crate::ui::tokens::ROW_DENSE)
        .striped(true)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Tool").strong());
            ui.label(egui::RichText::new("Toolpaths").strong());
            ui.label(egui::RichText::new("Pre").strong());
            ui.label(egui::RichText::new("Post").strong());
            ui.end_row();
            for (tool_id, tcs) in &by_tool {
                let tool_name = session
                    .tools()
                    .iter()
                    .find(|t| Some(t.id) == *tool_id)
                    .map_or_else(
                        || match tool_id {
                            Some(id) => format!("tool {id}"),
                            None => rs_cam_core::session::NO_TOOL_NAME.to_owned(),
                        },
                        |t| t.name.clone(),
                    );
                ui.label(tool_name);
                ui.label(format!("{}", tcs.len()));
                let any_pre = tcs.iter().any(|tc| tc.pre_gcode.is_some());
                let any_post = tcs.iter().any(|tc| tc.post_gcode.is_some());
                ui.label(if any_pre { "✓" } else { "—" });
                ui.label(if any_post { "✓" } else { "—" });
                ui.end_row();
            }
        });
    if by_tool.len() > 1 {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!(
                "{} tool change{} required during export.",
                by_tool.len() - 1,
                if by_tool.len() == 2 { "" } else { "s" },
            ))
            .small()
            .italics(),
        );
    }

    // H2: the run sheet, the same list the Readiness page draws. The
    // G-code carries no shoe prompt (operator ruling 2026-10-16).
    ui.add_space(12.0);
    crate::ui::shoe_list::draw_run_sheet(ui, state);

    ui.add_space(12.0);

    // ── Tool-change handling ──
    ui.heading("Tool change handling");
    ui.add_space(4.0);
    {
        use rs_cam_core::gcode::ToolChangeMode;
        let post = state.session().post_config().format.definition();
        let post_uses_m6 = post.tool_change_commands_m6();
        ui.label(
            egui::RichText::new(format!(
                "Post default: {}",
                if post_uses_m6 {
                    "M6 tool change"
                } else {
                    "pause for manual change (M0)"
                }
            ))
            .small()
            .italics(),
        );
        let wiz = &state.gui.wizard;
        let mut selected = wiz.tool_change_override;
        let selected_label =
            selected.map_or_else(|| "Use post default".to_owned(), |m| m.label().to_owned());
        crate::ui::automation::combo(
            ui,
            "",
            "Tool change",
            egui::ComboBox::from_label("Tool change").selected_text(selected_label),
            |ui| {
                crate::ui::automation::selectable_value(
                    ui,
                    &mut selected,
                    None,
                    "Use post default",
                );
                for mode in [
                    ToolChangeMode::Pause,
                    ToolChangeMode::M6,
                    ToolChangeMode::Suppress,
                ] {
                    crate::ui::automation::selectable_value(
                        ui,
                        &mut selected,
                        Some(mode),
                        mode.label(),
                    );
                }
            },
        );
        if selected != wiz.tool_change_override {
            events.push(AppEvent::WizardSetToolChangeMode(selected));
        }
        if selected == Some(ToolChangeMode::M6) && !post_uses_m6 {
            ui.colored_label(
                crate::ui::tokens::CAUTION,
                "⚠ Vanilla GRBL rejects M6 (error:20). Only use this on a \
                 controller with a configured tool changer (e.g. grblHAL ATC).",
            );
        }
        if selected == Some(ToolChangeMode::Suppress) {
            ui.label(
                egui::RichText::new(
                    "Tool-change blocks are stripped; per-tool spindle RPM is kept. \
                     You are responsible for swapping tools outside the program.",
                )
                .small()
                .italics(),
            );
        }
    }

    if state.session().post_config().format == rs_cam_core::gcode::PostFormat::GrblHal {
        ui.add_space(12.0);
        draw_grblhal_options(ui, state, events);
    }

    ui.add_space(12.0);

    // ── Spindle warmup ──
    ui.heading("Spindle warmup");
    ui.add_space(4.0);
    let wiz = &state.gui.wizard;
    let mut warmup = wiz.spindle_warmup_secs;
    let resp = ui.add(
        egui::DragValue::new(&mut warmup)
            .speed(1.0)
            .suffix(" s")
            .range(0..=120),
    );
    ui.label(
        egui::RichText::new(
            "Dwell after spindle-on before the first cutting move. Zero = no extra dwell \
             beyond the post's preamble.",
        )
        .small()
        .italics(),
    );
    if resp.changed() && warmup != wiz.spindle_warmup_secs {
        events.push(AppEvent::WizardSetSpindleWarmup(warmup));
    }

    ui.add_space(12.0);

    // ── Coolant summary ──
    ui.heading("Coolant");
    ui.add_space(4.0);
    let mut counts = [0usize; 4];
    for tc in &enabled_tcs {
        let idx = coolant_idx(tc.coolant);
        #[expect(
            clippy::indexing_slicing,
            reason = "coolant_idx returns 0..=3, counts is len 4."
        )]
        {
            counts[idx] += 1;
        }
    }
    ui.param_grid("wizard_step_coolant_summary", |ui| {
        for (idx, &count) in counts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            ui.label(coolant_label(coolant_from_idx(idx)));
            ui.label(format!("{count} toolpath(s)"));
            ui.end_row();
        }
    });
    ui.label(
        egui::RichText::new("Coolant is per-toolpath; edit in the toolpath inspector.")
            .small()
            .italics(),
    );
}

/// G11: the grblHAL options. Each checkbox shows the value the export
/// uses: the project's own choice, else the machine profile's fact. A
/// click writes the project's post block. Labels stay short; the hover
/// text says what each option does and where the default comes from.
fn draw_grblhal_options(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    use crate::state::wizard::{ControllerOption, OutputLayout};
    ui.heading("grblHAL");
    ui.add_space(4.0);
    let session = state.session();
    let post = session.post_config();
    let mut resolved = rs_cam_core::gcode::WizardOverlay::default();
    post.apply_controller_options(session.machine(), &mut resolved);
    let profile = session.machine().controller.as_ref();
    let source = |own: Option<bool>| {
        if own.is_some() {
            "Set for this project."
        } else if profile.is_some() {
            "From the machine profile ($$ import)."
        } else {
            "No machine profile facts. Import $$ and $I on the Machine panel."
        }
    };

    let mut row = |ui: &mut egui::Ui,
                   option: ControllerOption,
                   label: &str,
                   value: bool,
                   own: Option<bool>,
                   hover: &str| {
        let mut checked = value;
        let resp = ui
            .checkbox(&mut checked, label)
            .on_hover_text(format!("{hover}\n\n{}", source(own)));
        if resp.changed() {
            events.push(AppEvent::WizardSetControllerOption(option, Some(checked)));
        }
    };
    row(
        ui,
        ControllerOption::WaitsForSpindle,
        "Controller waits for spindle",
        resolved.controller_waits_for_spindle,
        post.controller_waits_for_spindle,
        "On: the export writes no warm-up dwell (G4). Use it when $394 (spindle \
         delay) or $340 (at-speed, with an encoder) is above 0.",
    );
    row(
        ui,
        ControllerOption::MistOutput,
        "Mist output present",
        resolved.mist_output == Some(true),
        post.mist_output,
        "On: the export writes M7. Off: grblHAL refuses M7 on a board with no \
         mist output, so the export drops it with a warning.",
    );
    row(
        ui,
        ControllerOption::NativeDrillCycles,
        "Native drill cycles",
        resolved.native_drill_cycles,
        post.native_drill_cycles,
        "On: drill operations export as G81/G82/G83. The simulation shows the \
         expanded moves. grblHAL's G83 retracts fully and dwells 0.25 s at each \
         peck, so its time differs.",
    );

    // One file per setup: the layout of step 2, here too.
    let setups = crate::io::export::setups_with_enabled_ops(session);
    let layout = state
        .gui
        .wizard
        .effective_layout(state.session().post_config().format.definition(), setups);
    let mut per_setup = layout == OutputLayout::PerSetup;
    if ui
        .checkbox(&mut per_setup, "One file per setup")
        .on_hover_text(
            "An M0 setup pause is a feed hold on grblHAL: you cannot jog to \
             re-zero. One file per setup lets you zero each side (BitZero) \
             before you start it.",
        )
        .changed()
    {
        events.push(AppEvent::WizardSetOutputLayout(if per_setup {
            OutputLayout::PerSetup
        } else {
            OutputLayout::SingleFile
        }));
    }

    if profile.is_some_and(rs_cam_core::machine::ControllerSettings::ignores_m6) {
        ui.colored_label(crate::ui::tokens::CAUTION, "$341=4: M6 is ignored")
            .on_hover_text(
                "The machine profile says $341=4. The board ignores M6, so a \
                 multi-tool file runs on with the old tool. Set $341=3, or use \
                 tool change = pause.",
            );
    }
}

// ── Step 5 — Setup pauses ────────────────────────────────────────────

/// Preset pause messages for between-setup `M0` prompts. The actual
/// re-zero / probe / home logic runs in the operator's sender macros
/// (g-Sender / UGS / CNCjs) — this just instructs them what to do
/// before pressing Resume.
const PAUSE_PRESETS: &[(&str, &str)] = &[
    ("Default", ""),
    ("Re-zero (manual)", "Flip stock and re-zero, then Resume"),
    ("Run Z Probe macro", "Run Z Probe macro, then Resume"),
    (
        "Run XYZ Corner Probe macro",
        "Run XYZ Corner Probe macro, then Resume",
    ),
    ("Home then re-zero", "Home all axes, re-zero, then Resume"),
];

fn step_setup_pauses(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Setup pauses");
    ui.add_space(4.0);

    let setups = state.session().list_setups();
    if setups.len() <= 1 {
        ui.label(
            egui::RichText::new("Project has one setup — no inter-setup pauses to configure.")
                .italics(),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(
                "Add a second setup (e.g. for a flip operation) to expose this step.",
            )
            .small()
            .weak(),
        );
        return;
    }

    ui.label(
        egui::RichText::new(
            "Each transition emits an `M0` pause. The message below appears as the \
             prompt in your sender (g-Sender / UGS / CNCjs). Probe / home gcode is \
             expected to live in the sender's macros — this just tells the operator \
             what to run before pressing Resume.",
        )
        .small()
        .italics(),
    );
    ui.add_space(8.0);

    // The first setup has no preceding pause, so skip it.
    for setup in setups.iter().skip(1) {
        let setup_id = setup.id;
        let header = format!("Before setup “{}”", setup.name);
        ui.label(egui::RichText::new(header).strong());

        // Preset picker — current preset is whichever PAUSE_PRESETS row
        // matches the message text exactly. Custom messages select "Custom".
        let current = setup.pause_message.as_deref().unwrap_or("");
        let matched_preset = PAUSE_PRESETS.iter().position(|(_, msg)| *msg == current);

        ui.horizontal(|ui| {
            ui.label("Preset:");
            let label = matched_preset.map_or("Custom", |idx| {
                PAUSE_PRESETS.get(idx).map_or("Custom", |(name, _)| *name)
            });
            crate::ui::automation::combo(
                ui,
                "",
                "Preset",
                egui::ComboBox::from_id_salt(("pause_preset", setup_id)).selected_text(label),
                |ui| {
                    for (idx, (name, msg)) in PAUSE_PRESETS.iter().enumerate() {
                        let selected = matched_preset == Some(idx);
                        if crate::ui::automation::selectable_label(ui, selected, *name).clicked() {
                            let new_msg = if msg.is_empty() {
                                None
                            } else {
                                Some((*msg).to_owned())
                            };
                            if new_msg.as_deref().unwrap_or("") != current {
                                events.push(AppEvent::WizardSetSetupPauseMessage {
                                    setup_id,
                                    message: new_msg,
                                });
                            }
                        }
                    }
                },
            );
        });

        // Free-form override — typing here switches to "Custom" implicitly.
        let mut text = current.to_owned();
        let resp = ui.add(
            egui::TextEdit::singleline(&mut text)
                .desired_width(f32::INFINITY)
                .hint_text("Custom message (or pick a preset above)"),
        );
        if resp.changed() && text != current {
            let new_msg = if text.is_empty() { None } else { Some(text) };
            events.push(AppEvent::WizardSetSetupPauseMessage {
                setup_id,
                message: new_msg,
            });
        }

        ui.add_space(10.0);
    }
}

// ── Step 6 — Preview & validate ──────────────────────────────────────

const PREVIEW_LINE_LIMIT: usize = 200;

fn step_preview(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Preview & validate");
    ui.add_space(4.0);

    // Re-emit on every frame. The emitter is fast (sub-ms for typical
    // projects); cache only matters if profiling shows a hotspot.
    let gcode_result = crate::io::export::export_gcode_from_session(
        state.session(),
        &state.gui,
        &state.simulation,
    );

    let gcode = match gcode_result {
        Ok(s) => s,
        Err(err) => {
            ui.colored_label(
                crate::ui::tokens::DANGER,
                format!("Cannot generate preview: {err}"),
            );
            return;
        }
    };

    let findings = crate::io::export::validate_export(state.session(), &state.gui, &gcode);

    let line_count = gcode.lines().count();
    let preview: String = gcode
        .lines()
        .take(PREVIEW_LINE_LIMIT)
        .collect::<Vec<_>>()
        .join("\n");

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!(
                "{} lines emitted; preview shows first {} line(s).",
                line_count,
                line_count.min(PREVIEW_LINE_LIMIT),
            ))
            .small(),
        );
        if line_count > PREVIEW_LINE_LIMIT {
            ui.label(
                egui::RichText::new(format!("(+{} hidden)", line_count - PREVIEW_LINE_LIMIT))
                    .small()
                    .italics(),
            );
        }
    });
    ui.add_space(4.0);
    egui::ScrollArea::vertical()
        .id_salt("wizard_preview_scroll")
        .max_height(220.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut preview.as_str())
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .desired_rows(12),
            );
        });

    ui.add_space(10.0);
    ui.heading("Validator findings");
    ui.add_space(4.0);

    if findings.is_empty() {
        ui.colored_label(crate::ui::tokens::OK, "✓ No findings. Safe to save.");
    } else {
        let (errors, warnings, infos) = count_by_severity(&findings);
        ui.label(
            egui::RichText::new(format!(
                "{} error(s), {} warning(s), {} info note(s).",
                errors, warnings, infos,
            ))
            .small(),
        );
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("wizard_findings_scroll")
            .max_height(160.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for f in &findings {
                    draw_finding(ui, f);
                }
            });

        if errors > 0 {
            ui.add_space(8.0);
            let wiz = &state.gui.wizard;
            let mut allow = wiz.allow_validator_errors;
            let resp = ui.checkbox(
                &mut allow,
                "I understand the risks — allow save with validator errors present",
            );
            if resp.changed() && allow != wiz.allow_validator_errors {
                events.push(AppEvent::WizardSetAllowValidatorErrors(allow));
            }
            if !allow {
                ui.colored_label(
                    crate::ui::tokens::DANGER,
                    "Save is blocked: errors must be resolved or the override above must be checked.",
                );
            }
        }
    }
}

fn draw_finding(ui: &mut egui::Ui, f: &Finding) {
    let (icon, color) = match f.severity {
        Severity::Error => ("✕", crate::ui::tokens::DANGER),
        Severity::Warning => ("⚠", crate::ui::tokens::CAUTION),
        Severity::Info => ("ℹ", crate::ui::tokens::INFO),
    };
    ui.horizontal(|ui| {
        ui.colored_label(color, icon);
        ui.label(egui::RichText::new(format!("L{}: {:?} — {}", f.line, f.kind, f.message)).small());
    });
}

fn count_by_severity(findings: &[Finding]) -> (usize, usize, usize) {
    let mut e = 0;
    let mut w = 0;
    let mut i = 0;
    for f in findings {
        match f.severity {
            Severity::Error => e += 1,
            Severity::Warning => w += 1,
            Severity::Info => i += 1,
        }
    }
    (e, w, i)
}

// ── Step 6 — Save with summary ───────────────────────────────────────

fn step_save(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.heading("Save");
    ui.add_space(4.0);

    let session = state.session();
    let wiz = &state.gui.wizard;
    let post = state.session().post_config().format;
    let post_def = post.definition();

    let gcode_result =
        crate::io::export::export_gcode_from_session(session, &state.gui, &state.simulation);
    let gcode = match gcode_result {
        Ok(s) => s,
        Err(err) => {
            ui.colored_label(
                crate::ui::tokens::DANGER,
                format!("Cannot prepare export: {err}"),
            );
            return;
        }
    };

    let line_count = gcode.lines().count();
    let findings = crate::io::export::validate_export(session, &state.gui, &gcode);
    let (errors, warnings, infos) = count_by_severity(&findings);

    let mut total_moves = 0usize;
    let mut cutting_dist = 0.0f64;
    let mut tool_set: Vec<Option<rs_cam_core::ids::ToolId>> = Vec::new();
    let mut longest_cut = 0.0f64;
    for tc in session.toolpath_configs() {
        if !tc.enabled {
            continue;
        }
        if !tool_set.contains(&tc.tool_id) {
            tool_set.push(tc.tool_id);
        }
        if let Some(rt) = state.gui.toolpath_rt.get(&tc.id)
            && let Some(result) = rt.run.result()
        {
            total_moves += result.stats.move_count;
            cutting_dist += result.stats.cutting_distance;
            longest_cut = longest_cut.max(result.stats.cutting_distance);
        }
    }
    let tool_changes = tool_set.len().saturating_sub(1);
    // G-TIMEEST: this step used to accumulate its own
    // `cutting_distance / feed_rate()` alongside the loop above — one of seven
    // copies, and the one an operator reads at the moment of export. It now
    // shares the single `readiness` decision, which also tells us which model
    // produced the number so the row can say so.
    let cycle = readiness::estimate_total_time(state);

    ui.param_grid("wizard_step_save_summary", |ui| {
        ui.label("Post:");
        ui.label(&post_def.name);
        ui.end_row();

        ui.label("Layout:");
        ui.label(
            wiz.effective_layout(
                post_def,
                crate::io::export::setups_with_enabled_ops(state.session()),
            )
            .label(),
        );
        ui.end_row();

        ui.label("Filename template:");
        ui.label(egui::RichText::new(&wiz.filename_template).monospace());
        ui.end_row();

        ui.label("G-code lines (preview build):");
        ui.label(format!("{line_count}"));
        ui.end_row();

        ui.label("Total moves:");
        ui.label(format!("{total_moves}"));
        ui.end_row();

        ui.label("Cutting distance:");
        ui.label(format!("{cutting_dist:.0} mm"));
        ui.end_row();

        ui.label("Longest single-toolpath cut:");
        ui.label(format!("{longest_cut:.0} mm"));
        ui.end_row();

        match cycle.basis {
            // U3: the label names each missing input; the hover carries the
            // caveat and each remedy.
            Some(_) => {
                ui.label(format!("Estimated cycle time ({}):", cycle.label()));
                ui.label(readiness::format_cycle_time(cycle.seconds))
                    .on_hover_text(readiness::cycle_time_hover(&cycle));
            }
            // No estimate is a dash, never a plausible-looking 0.0 min.
            None => {
                ui.label("Estimated cycle time:");
                ui.label("\u{2014}");
            }
        }
        ui.end_row();

        ui.label("Tool changes:");
        ui.label(format!("{tool_changes}"));
        ui.end_row();

        if wiz.dry_run {
            ui.label("Dry-run:");
            ui.colored_label(
                crate::ui::tokens::CAUTION,
                "ON — cutting Z clamped to safe-Z",
            );
            ui.end_row();
        }

        ui.label("Validator findings:");
        ui.label(format!("{errors} error / {warnings} warn / {infos} info"));
        ui.end_row();
    });

    // Below the grid, not inside it — the caveat is a paragraph and a grid
    // cell will not wrap one. This is the last screen before Save, so the
    // qualification has to be visible rather than hover-only.
    if let Some(basis) = cycle.basis
        && basis != readiness::CycleTimeBasis::MachineModel
    {
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(basis.caveat())
                    .small()
                    .color(theme::WARNING),
            )
            .wrap(),
        );
        for remedy in readiness::cycle_time_remedies(&cycle) {
            ui.add(
                egui::Label::new(egui::RichText::new(remedy).small().color(theme::TEXT_MUTED))
                    .wrap(),
            );
        }
    }

    ui.add_space(12.0);

    let save_blocked = errors > 0 && !wiz.allow_validator_errors;
    if save_blocked {
        ui.colored_label(
            crate::ui::tokens::DANGER,
            format!(
                "Save is blocked: {errors} validator error(s). Go back to Preview & validate \
                 to review and tick the override checkbox if you want to proceed anyway."
            ),
        );
    }

    ui.horizontal(|ui| {
        let save = ui.add_enabled(!save_blocked, egui::Button::new("Save…"));
        if save.clicked() {
            events.push(AppEvent::WizardSave);
        }
    });
}

fn coolant_idx(c: CoolantMode) -> usize {
    match c {
        CoolantMode::Off => 0,
        CoolantMode::Mist => 1,
        CoolantMode::Flood => 2,
        CoolantMode::Both => 3,
    }
}
fn coolant_from_idx(i: usize) -> CoolantMode {
    match i {
        1 => CoolantMode::Mist,
        2 => CoolantMode::Flood,
        3 => CoolantMode::Both,
        _ => CoolantMode::Off,
    }
}
fn coolant_label(c: CoolantMode) -> &'static str {
    match c {
        CoolantMode::Off => "Off",
        CoolantMode::Mist => "Mist (M7)",
        CoolantMode::Flood => "Flood (M8)",
        CoolantMode::Both => "Mist + Flood (M7+M8)",
    }
}

fn units_label(u: Units) -> &'static str {
    match u {
        Units::Mm => "mm",
        Units::Inch => "inch",
    }
}

fn draw_limit_warnings(ui: &mut egui::Ui, post: &PostDefinition, project_rpm: u32) {
    let mut any = false;
    if let Some(max_rpm) = post.limits.max_rpm
        && project_rpm > max_rpm.get()
    {
        ui.colored_label(
            crate::ui::tokens::CAUTION,
            format!(
                "⚠ Project spindle {} rpm exceeds post limit {} rpm — \
                 emitter will clamp at the move site.",
                project_rpm,
                max_rpm.get(),
            ),
        );
        any = true;
    }
    if let Some(max_feed) = post.limits.max_feed {
        ui.label(
            egui::RichText::new(format!(
                "Post limit: max feed {:.0} mm/min (per-move clamping)",
                max_feed.get()
            ))
            .small(),
        );
        any = true;
    }
    if !any {
        ui.label(
            egui::RichText::new("No PostLimits set — values pass through unclamped.")
                .small()
                .italics(),
        );
    }
}
