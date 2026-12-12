use super::AppEvent;
use super::sim_debug::{semantic_kind_color, semantic_kind_label};
use crate::render::toolpath_render::palette_color;
use crate::state::freshness::{SimFreshness, simulation_freshness};
use crate::state::job::SetupId;
use crate::state::runtime::GuiState;
use crate::state::selection::Selection;
use crate::state::simulation::SimulationState;
use crate::state::toolpath::ToolpathId;
use crate::state::viewport::ViewportState;
use crate::ui::components::{RowMenu, RowMenuItem};
use crate::ui::theme;
use crate::ui_command::{SimJumpToMoveArgs, SimJumpToOpStartArgs, UiCommand};
use rs_cam_core::session::{OpVerdict, ProjectSession, VerdictReport};
use rs_cam_core::tool_load::verdict::ToolpathLoadVerdict;
use rs_cam_core::trace::toolpath_spans::{Span, SpanKind};

/// Left panel in simulation workspace: slim operation list with visibility and jump controls.
pub fn draw(
    ui: &mut egui::Ui,
    sim: &mut SimulationState,
    session: &ProjectSession,
    gui: &GuiState,
    viewport: &mut ViewportState,
    events: &mut Vec<AppEvent>,
) {
    draw_run_controls(ui, sim, session, events);
    draw_toolpath_rows(ui, sim, session, gui, viewport, events);
}

/// The workspace primary, the recording settings and the notices above the
/// per-toolpath list.
///
/// UI-12: `draw` ran 864 lines. 470 of those were items DECLARED inside it;
/// they are at module scope now. The statements that remained split on the
/// two seams the body already had — the controls, and the row list.
fn draw_run_controls(
    ui: &mut egui::Ui,
    sim: &mut SimulationState,
    session: &ProjectSession,
    events: &mut Vec<AppEvent>,
) {
    ui.heading("Simulation");
    ui.separator();

    // The one predicate for "would a run actually simulate something" —
    // shared with the Readiness Run-sim affordances so no surface keeps
    // a second copy of the builder's admission rules.
    let can_run = crate::ui::readiness::simulation_request_is_buildable(session);

    // The one workspace primary comes before its recording settings, matching
    // Toolpaths' Generate All placement.
    // The label names the real cause of a stale run: a machine import
    // reads "machine settings changed", not "params changed".
    let freshness = simulation_freshness(session, sim);
    let run_label = if !sim.has_results() {
        "Run Simulation".to_owned()
    } else if let SimFreshness::EditedSince(causes) = freshness {
        format!(
            "Re-run Simulation \u{00B7} {}",
            causes
                .short_label()
                .unwrap_or_else(|| "project changed".to_owned())
        )
    } else if freshness.is_stale() {
        "Re-run Simulation \u{00B7} stale".to_owned()
    } else {
        "Re-run Simulation".to_owned()
    };
    if ui
        .add(
            crate::ui::components::Button::primary(run_label)
                .enabled(can_run)
                .min_width(ui.available_width()),
        )
        .on_disabled_hover_text("Generate at least one enabled toolpath before simulation.")
        .clicked()
    {
        events.push(AppEvent::RunSimulation);
    }
    ui.add_space(4.0);

    // --- Run order ---
    // The generator-trace toggle and the resolution live here: they set what
    // the next run records and at which cell. Display-only toggles (stock
    // coloring, generator overlay) live in the right-panel View section.
    let any_compute = session.toolpath_configs().iter().any(|tc| tc.enabled);
    if any_compute {
        let mut capture_trace_all = session
            .toolpath_configs()
            .iter()
            .any(|tc| tc.debug_options.enabled);
        // Recording settings are set-once: open until the first sim run,
        // collapsed afterwards (density pass 2026-06-11). The Run button
        // stays outside the collapse.
        let setup_run = egui::CollapsingHeader::new(
            egui::RichText::new("Run order")
                .small()
                .strong()
                .color(theme::TEXT_HEADING),
        )
        .id_salt("sim_setup_run")
        .default_open(!sim.has_results())
        .show(ui, |ui| {
            // Every run records the cutting metrics (operator ruling
            // 2026-10-02, "always capture"), so no capture control exists.
            // The memory budget governs how much the trace may hold.
            if ui
                .checkbox(&mut capture_trace_all, "Record generator trace")
                .on_hover_text(
                    "Captures the toolpath generator's step-by-step output, used to inspect how a toolpath was built. Re-generate the toolpaths to apply.",
                )
                .changed()
            {
                events.push(AppEvent::SetGeneratorTraceCaptureAll(capture_trace_all));
            }
            // Resolution: the ONE stored project value (G-RESTRES). Every
            // simulation and every rest operation reads it, and the project
            // file saves it. The slider keeps a draft in `state/` and sends
            // ONE command when the edit ends: each write drops the
            // simulation and the rest results recorded at the old cell.
            const RESOLUTION_HOVER: &str = "The project's simulation cell size. Every \
                simulation and every rest operation uses it, and the project file saves it. \
                A change makes the rest operations wait for a new simulation.";
            let stored = session.simulation_resolution();
            let effective_mm = session.simulation_resolution_mm();
            ui.horizontal(|ui| {
                ui.label("Resolution:").on_hover_text(RESOLUTION_HOVER);
                match stored {
                    rs_cam_core::session::SimulationResolution::Auto => {
                        ui.label(format!("{effective_mm:.3} mm (auto)"))
                            .on_hover_text(RESOLUTION_HOVER);
                    }
                    rs_cam_core::session::SimulationResolution::Fixed(stored_mm) => {
                        let mut value = sim.resolution_draft.unwrap_or(stored_mm);
                        let response = ui
                            .add(
                                egui::Slider::new(&mut value, 0.02..=1.0)
                                    .suffix(" mm")
                                    .logarithmic(true)
                                    .show_value(true),
                            )
                            .on_hover_text(RESOLUTION_HOVER);
                        if response.changed() {
                            sim.resolution_draft = Some(value);
                        }
                        let edit_ended = response.drag_stopped()
                            || (response.changed() && !response.dragged());
                        if edit_ended {
                            sim.resolution_draft = None;
                            if value.to_bits() != stored_mm.to_bits() {
                                events.push(AppEvent::SetSimulationResolution(
                                    rs_cam_core::session::SimulationResolution::Fixed(value),
                                ));
                            }
                        }
                    }
                }
            });
            let mut auto = matches!(stored, rs_cam_core::session::SimulationResolution::Auto);
            if ui
                .checkbox(&mut auto, "Auto from tool size")
                .on_hover_text(
                    "Auto takes the finer of the smallest tool's radius / 5 and the rest \
                     tool's tip radius / 5, over the whole project.",
                )
                .changed()
            {
                sim.resolution_draft = None;
                events.push(AppEvent::SetSimulationResolution(if auto {
                    rs_cam_core::session::SimulationResolution::Auto
                } else {
                    rs_cam_core::session::SimulationResolution::Fixed(effective_mm)
                }));
            }
            // Operator rulings 2026-11-15 (P32): feed modulation has three
            // settings, cap only by default. The ONE stored project value;
            // the project file saves it. Core writes each label and each
            // hover sentence.
            feed_modulation_control(ui, session.feed_modulation(), events);
        });
        crate::ui::automation::record_as(
            ui,
            "rail.sim.setup_run",
            crate::ui::automation::WidgetKind::Drawer,
            &setup_run.header_response,
            "Run order",
            Some(setup_run.body_returned.is_some()),
        );

        ui.add_space(4.0);
        ui.separator();
    }

    // A run in flight reads as running whatever the core holds. The view
    // holds no result while the run works (the submit released it), so the
    // empty card below would read "Ready to simulate" during every run.
    if freshness.is_in_flight() && !sim.has_results() {
        egui::Frame::default()
            .fill(theme::CARD_FILL)
            .inner_margin(12.0)
            .corner_radius(4)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(crate::state::freshness::running_label(sim))
                        .strong()
                        .color(theme::TEXT_HEADING),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("The result shows here when the run ends.")
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            });
        return;
    }

    // Empty state: no accepted result yet. An accepted empty result is still
    // a completed run, not the never-run state.
    if !sim.has_results() {
        egui::Frame::default()
            .fill(theme::CARD_FILL)
            .inner_margin(12.0)
            .corner_radius(4)
            .show(ui, |ui| {
                if can_run {
                    ui.label(
                        egui::RichText::new("Ready to simulate")
                            .strong()
                            .color(theme::TEXT_HEADING),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Use Run Simulation above to verify toolpaths, check collisions, and review stock removal.",
                        )
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                } else {
                    ui.label(
                        egui::RichText::new("No toolpaths computed")
                            .color(theme::WARNING),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Switch to Toolpaths workspace to add and generate operations first.",
                        )
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    if ui.button("Go to Toolpaths").clicked() {
                        events.push(AppEvent::Ui(UiCommand::SwitchWorkspace(
                            crate::state::Workspace::Toolpaths,
                        )));
                    }
                }
            });
        return;
    }

    // Staleness warning. It names the real cause (`SimFreshness::stale_reason`).
    if let Some(reason) = freshness.stale_reason(session) {
        egui::Frame::default()
            .fill(crate::ui::tokens::TINT_CAUTION)
            .stroke(egui::Stroke::new(1.5_f32, theme::WARNING))
            .inner_margin(8.0)
            .corner_radius(4)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("\u{26A0} Results are stale")
                        .strong()
                        .color(theme::WARNING),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(stale_detail(freshness, &reason))
                        .small()
                        .color(crate::ui::tokens::CAUTION),
                );
            });
        ui.add_space(4.0);
        ui.separator();
    }
}

/// **P32 (operator rulings 2026-11-15): the three-way feed modulation
/// control of "Run order".** One `ChoiceRow` over
/// `FeedModulationSwitch::ALL`; core writes each label
/// (`FeedModulationSwitch::label`) and the hover holds one sentence per
/// setting (`FeedModulationSwitch::explanation`). A click sends
/// `AppEvent::SetFeedModulation`.
fn feed_modulation_control(
    ui: &mut egui::Ui,
    stored: rs_cam_core::session::FeedModulationSwitch,
    events: &mut Vec<AppEvent>,
) {
    use rs_cam_core::session::FeedModulationSwitch;
    let options = FeedModulationSwitch::ALL.map(|switch| (switch, switch.label()));
    let hover = FeedModulationSwitch::ALL
        .map(|switch| format!("{}: {}", switch.label(), switch.explanation()))
        .join("\n");
    let mut value = stored;
    if ui
        .add(
            crate::ui::components::ChoiceRow::new("Feed modulation", &mut value, &options)
                .hover(&hover),
        )
        .changed()
        && value != stored
    {
        events.push(AppEvent::SetFeedModulation(value));
    }
}

/// The detail line of the stale warning: the reason as a sentence, then the
/// step. "machine settings changed after this run" becomes "Machine
/// settings changed after this run. Run the simulation again."
///
/// An `Ungenerated` arm gets a different step: a re-run cannot help until
/// the operation is generated again.
fn stale_detail(freshness: SimFreshness, reason: &str) -> String {
    let mut chars = reason.chars();
    let sentence = chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect::<String>()
    });
    if matches!(freshness, SimFreshness::Ungenerated(_)) {
        format!("{sentence}. A new run cannot carve it until then.")
    } else {
        format!("{sentence}. Run the simulation again.")
    }
}

/// One row per simulated toolpath, with its setup dividers.
fn draw_toolpath_rows(
    ui: &mut egui::Ui,
    sim: &mut SimulationState,
    session: &ProjectSession,
    gui: &GuiState,
    viewport: &ViewportState,
    events: &mut Vec<AppEvent>,
) {
    let boundaries = sim.boundaries().to_vec();
    let setup_boundaries = sim.setup_boundaries().to_vec();
    let load_report = sim.cached_load_report(session);
    // S1C: the row word is the op verdict of the one report.
    let report = crate::state::freshness::verdict_report(session, gui, sim);
    sim.sync_debug_state(gui);
    let active_item = sim.active_semantic_item(gui);
    let active_item_id = active_item
        .as_ref()
        .map(|item| (item.toolpath_id, item.item.id));

    let mut current_setup_id: Option<SetupId> = None;

    for (i, boundary) in boundaries.iter().enumerate() {
        // Insert setup transition divider when the setup changes
        let this_setup = setup_boundaries
            .iter()
            .rev()
            .find(|sb| sb.start_move <= boundary.start_move);
        if let Some(sb) = this_setup
            && current_setup_id != Some(sb.setup_id)
        {
            current_setup_id = Some(sb.setup_id);
            if i > 0 {
                ui.add_space(4.0);
                ui.separator();
            }
            // Stage 2 P4: THE setup label. A setup that left the project
            // keeps the name the run recorded, so no row prints an id.
            let setup_label = session.find_setup_by_id(sb.setup_id).map_or_else(
                || sb.setup_name.clone(),
                |_| session.setup_label(sb.setup_id),
            );
            ui.label(
                egui::RichText::new(setup_label)
                    .strong()
                    .color(theme::TEXT_HEADING),
            );
            ui.add_space(2.0);
        }
        let is_focused = sim.focused_toolpath() == Some(boundary.id);
        let pc = palette_color(i);
        let color = crate::ui::tokens::from_linear_rgb(pc);

        // Frame the focused (currently-playing) operation with an accent
        // border so the row visibly tracks playback.
        let frame = if is_focused {
            egui::Frame::default()
                .fill(theme::CARD_FILL_SELECTED)
                .stroke(egui::Stroke::new(1.0_f32, color))
                .inner_margin(4.0)
                .corner_radius(3)
        } else {
            egui::Frame::default().inner_margin(4.0)
        };

        // UI flow review Stage 0: the row records as `rail.sim.<index>` and
        // its menu as `rail.sim.<index>.more`.
        let row_id = format!("rail.sim.{i}");
        let _row_scope = crate::ui::automation::Scope::enter(ui.ctx(), &row_id);
        // Stage 2 P4: THE op label and THE tool label. A boundary whose op
        // left the project keeps the name the run recorded.
        let op = session.find_toolpath_config_by_id(boundary.id);
        let op_label = op.map_or_else(|| boundary.name.clone(), |_| session.op_label(boundary.id));
        let tool_label = op
            .and_then(|(_, tc)| tc.tool_id)
            .and_then(|tool_id| session.tool_by_id(tool_id))
            .map_or_else(|| boundary.tool_name.clone(), |tool| tool.label());
        frame.show(ui, |ui| {
            // DC1's compact card kit: swatch · state dot · name · tool ·
            // verdict. The row menu carries the per-toolpath C/R filters.
            // Stage 2 P4: the row senses the click BELOW its widgets, so the
            // eye keeps its clicks, and the row takes the right click.
            let row = ui
                .scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
                    let full = ui.available_width();
                    ui.horizontal(|ui| {
                        ui.set_min_height(crate::ui::tokens::ROW_ACTION);
                        ui.set_min_width(full);
                        // Stage 2 P4: the right end comes first, so the
                        // verdict chip and the eye keep their width and the
                        // name truncates in what is left. The square at the
                        // right end stays free for the row menu button
                        // (`RowMenu::attach`).
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(crate::ui::tokens::ROW_ACTION);
                            if viewport.show_all_toolpaths {
                                let visible = gui
                                    .toolpath_rt
                                    .get(&boundary.id)
                                    .is_none_or(|rt| rt.visible);
                                let glyph = if visible { "👁" } else { "⊘" };
                                let hover = if visible {
                                    "Hide this toolpath in the 3D viewport."
                                } else {
                                    "Show this toolpath in the 3D viewport."
                                };
                                if ui
                                    .add(egui::Button::new(glyph).frame(false))
                                    .on_hover_text(hover)
                                    .clicked()
                                {
                                    events.push(AppEvent::Ui(UiCommand::ToggleToolpathVisibility(
                                        boundary.id,
                                    )));
                                }
                            }
                            let load_verdict = load_report
                                .per_toolpath
                                .iter()
                                .find(|verdict| verdict.toolpath_id == boundary.id);
                            draw_verdict_chip(ui, &report, boundary.id, load_verdict);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    draw_row_body(
                                        ui,
                                        RowBody {
                                            color,
                                            is_focused,
                                            op_label: &op_label,
                                            tool_label: &tool_label,
                                        },
                                    );
                                },
                            );
                        });
                    });
                })
                .response;
            crate::ui::automation::record_as(
                ui,
                &row_id,
                crate::ui::automation::WidgetKind::Row,
                &row,
                &op_label,
                None,
            );
            let row = row.on_hover_text("Click to jump playback to this toolpath's start.");
            if row.clicked() {
                events.push(AppEvent::Ui(UiCommand::Select(Selection::Toolpath(
                    boundary.id,
                ))));
                events.push(AppEvent::Ui(UiCommand::SimJumpToOpStart(
                    SimJumpToOpStartArgs { boundary_index: i },
                )));
            }
            // Ruling R-A: no Rename, no Duplicate and no Delete here. The
            // Toolpaths rail edits the operation.
            RowMenu::new(row_id.clone())
                .section(vec![
                    RowMenuItem::new(
                        "Jump to start",
                        AppEvent::Ui(UiCommand::SimJumpToOpStart(SimJumpToOpStartArgs {
                            boundary_index: i,
                        })),
                    ),
                    RowMenuItem::new("Show in Toolpaths", AppEvent::ShowInToolpaths(boundary.id)),
                ])
                .section(crate::ui::toolpath_panel::move_visibility_items(
                    boundary.id,
                    viewport,
                ))
                .attach(ui, &row, events);

            if sim.debug.enabled {
                let outline_kind = outline_kind_for_toolpath(gui, boundary.id);
                if is_focused && outline_kind.is_some() {
                    sim.debug.set_toolpath_expanded(boundary.id, true);
                }

                if let Some(kind) = outline_kind {
                    ui.add_space(4.0);
                    let expanded = sim.debug.is_toolpath_expanded(boundary.id);
                    let toggle_label = if expanded {
                        kind.hide_label()
                    } else {
                        kind.show_label()
                    };
                    if ui
                        .small_button(toggle_label)
                        .on_hover_text(kind.hover_text())
                        .clicked()
                    {
                        sim.debug.toggle_toolpath_expanded(boundary.id);
                    }

                    if sim.debug.is_toolpath_expanded(boundary.id) {
                        // TIM-007 — a one-line kind banner so an expanded tree
                        // is self-identifying without re-reading the toggle.
                        let banner = match kind {
                            OutlineKind::StructuralSpans => "Structural spans",
                            OutlineKind::SemanticFallback => {
                                "Legacy semantic trace — spans invalidated"
                            }
                        };
                        ui.label(
                            egui::RichText::new(banner)
                                .small()
                                .italics()
                                .color(theme::TEXT_MUTED),
                        );
                        match kind {
                            OutlineKind::StructuralSpans => {
                                draw_structural_outline(ui, sim, gui, boundary, events);
                            }
                            OutlineKind::SemanticFallback => {
                                draw_semantic_outline(
                                    ui,
                                    sim,
                                    gui,
                                    boundary,
                                    active_item_id,
                                    events,
                                );
                            }
                        }
                    }
                }
            }
        });

        // The jump verb has one hit region: the row (Stage 2 P4). Its sense
        // lies BELOW the eye and the chip, so no control loses a click
        // (TIM-006 retired the old whole-card `interact`, which lay on top).

        if i + 1 < boundaries.len() {
            ui.add_space(2.0);
        }
    }
    draw_unsimulated_rows(ui, &report, &boundaries);
}

/// The facts of the drawn part of one Simulation row.
#[derive(Clone, Copy)]
struct RowBody<'a> {
    color: egui::Color32,
    is_focused: bool,
    op_label: &'a str,
    tool_label: &'a str,
}

/// The swatch, the state dot, the op label and the tool label of one
/// Simulation row. No widget senses a click: the row takes it.
fn draw_row_body(ui: &mut egui::Ui, body: RowBody<'_>) {
    let (swatch_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
    ui.painter().rect_filled(swatch_rect, 2.0, body.color);
    let dot = if body.is_focused {
        theme::ACCENT
    } else {
        theme::TEXT_DIM
    };
    let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
    ui.painter().circle_filled(dot_rect.center(), 3.0, dot);

    let name_text = if body.is_focused {
        egui::RichText::new(body.op_label).small().strong()
    } else {
        egui::RichText::new(body.op_label).small()
    };
    // A long name keeps at most 3/5 of the width, so the tool label stays
    // in view.
    let name_width = ui.available_width() * 0.6;
    ui.scope(|ui| {
        ui.set_max_width(name_width);
        ui.add(egui::Label::new(name_text).truncate().selectable(false));
    });
    ui.add(
        egui::Label::new(
            egui::RichText::new(body.tool_label)
                .small()
                .color(theme::TEXT_MUTED),
        )
        .truncate()
        .selectable(false),
    );
}

/// F13: the enabled ops that the run did not carve (blocked, not generated,
/// out of date with no result) get a row with their verdict word, so a
/// blocked op does not disappear from the list.
fn draw_unsimulated_rows(
    ui: &mut egui::Ui,
    report: &VerdictReport,
    boundaries: &[crate::state::simulation::ToolpathBoundary],
) {
    let missing: Vec<_> = report
        .ops
        .iter()
        .filter(|op| !boundaries.iter().any(|b| b.id == op.id))
        .collect();
    if missing.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.separator();
    for op in missing {
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(egui::RichText::new(&op.name).small()).truncate());
            ui.label(
                egui::RichText::new(op.word())
                    .small()
                    .color(crate::ui::verdict::tone_color(op.verdict.tone())),
            )
            .on_hover_text(op.line());
        });
    }
}

/// The op verdict that the Simulation row of `id` shows, from the one
/// report (`ProjectSession::verdict_report`). `None` for an op that is not
/// enabled.
#[must_use]
pub fn op_row_word(
    session: &ProjectSession,
    gui: &GuiState,
    sim: &SimulationState,
    id: ToolpathId,
) -> Option<OpVerdict> {
    crate::state::freshness::verdict_report(session, gui, sim)
        .op(id)
        .map(|op| op.verdict)
}

// UI-12: these items were declared INSIDE `draw`. Nesting them made
// the function 864 lines long while none of them read a local of it.
// Moving them to module scope is pure motion: no call, no order and no
// signature changed.

#[derive(Clone, Copy)]
enum OutlineKind {
    StructuralSpans,
    SemanticFallback,
}

impl OutlineKind {
    const fn show_label(self) -> &'static str {
        match self {
            Self::StructuralSpans => "Show spans",
            Self::SemanticFallback => "Show semantics",
        }
    }

    const fn hide_label(self) -> &'static str {
        match self {
            Self::StructuralSpans => "Hide spans",
            Self::SemanticFallback => "Hide semantics",
        }
    }

    const fn hover_text(self) -> &'static str {
        match self {
            Self::StructuralSpans => "Expand structural SpanKind outline for this toolpath",
            Self::SemanticFallback => {
                "Spans were invalidated; expand the legacy semantic trace fallback"
            }
        }
    }
}

fn outline_kind_for_toolpath(gui: &GuiState, toolpath_id: ToolpathId) -> Option<OutlineKind> {
    let rt = gui.toolpath_rt.get(&toolpath_id)?;
    let result = rt.run.result()?;
    if result.spans_valid() {
        if result
            .spans()
            .iter()
            .any(|span| !span.is_boundary() && span.kind != SpanKind::Operation)
        {
            Some(OutlineKind::StructuralSpans)
        } else if rt.semantic_trace.is_some() {
            Some(OutlineKind::SemanticFallback)
        } else {
            None
        }
    } else if rt.semantic_trace.is_some() {
        Some(OutlineKind::SemanticFallback)
    } else {
        None
    }
}

fn draw_structural_outline(
    ui: &mut egui::Ui,
    sim: &mut SimulationState,
    gui: &GuiState,
    boundary: &crate::state::simulation::ToolpathBoundary,
    events: &mut Vec<AppEvent>,
) {
    let Some(rt) = gui.toolpath_rt.get(&boundary.id) else {
        return;
    };
    let Some(result) = rt.run.result() else {
        return;
    };
    if !result.spans_valid() {
        return;
    }
    let spans = result.spans();
    let parent_of = structural_span_parents(spans);
    let mut root_indices = root_span_indices(spans, &parent_of);
    sort_span_indices(&mut root_indices, spans);
    if root_indices.is_empty() {
        ui.label(
            egui::RichText::new("No move-linked spans")
                .small()
                .italics()
                .color(theme::TEXT_DIM),
        );
        return;
    }

    let active_local_move =
        sim.current_local_toolpath_move()
            .and_then(|(_, toolpath_id, local_move)| {
                if toolpath_id == boundary.id {
                    Some(local_move)
                } else {
                    None
                }
            });

    ui.add_space(2.0);
    for span_index in root_indices {
        draw_span_item_row(
            ui,
            spans,
            &parent_of,
            sim,
            boundary,
            span_index,
            0,
            active_local_move,
            events,
        );
    }
}

fn structural_span_parents(spans: &[Span]) -> Vec<Option<usize>> {
    let mut parents = vec![None; spans.len()];
    for (child_index, child) in spans.iter().enumerate() {
        if child.is_boundary() {
            continue;
        }
        let parent = spans
            .iter()
            .enumerate()
            .filter_map(|(parent_index, parent)| {
                if parent_index != child_index && span_can_parent(parent, child) {
                    Some(parent_index)
                } else {
                    None
                }
            })
            .min_by(|a, b| compare_parent_candidates(spans, *a, *b));
        if let Some(slot) = parents.get_mut(child_index) {
            *slot = parent;
        }
    }
    parents
}

fn root_span_indices(spans: &[Span], parent_of: &[Option<usize>]) -> Vec<usize> {
    spans
        .iter()
        .enumerate()
        .filter_map(|(span_index, span)| {
            if span.is_boundary() {
                return None;
            }
            let has_parent = parent_of
                .get(span_index)
                .and_then(|parent| *parent)
                .is_some();
            (!has_parent).then_some(span_index)
        })
        .collect()
}

fn span_can_parent(parent: &Span, child: &Span) -> bool {
    if parent.is_boundary() {
        return false;
    }
    let parent_contains_child = parent.start_move <= child.start_move
        && parent.end_move >= child.end_move
        && parent.move_count() >= child.move_count();
    if !parent_contains_child {
        return false;
    }
    let same_range = parent.start_move == child.start_move && parent.end_move == child.end_move;
    !same_range || span_kind_rank(parent.kind) < span_kind_rank(child.kind)
}

fn compare_parent_candidates(spans: &[Span], a: usize, b: usize) -> std::cmp::Ordering {
    let a_span = spans.get(a);
    let b_span = spans.get(b);
    match (a_span, b_span) {
        (Some(a_span), Some(b_span)) => a_span
            .move_count()
            .cmp(&b_span.move_count())
            .then_with(|| span_kind_rank(b_span.kind).cmp(&span_kind_rank(a_span.kind)))
            .then_with(|| a.cmp(&b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.cmp(&b),
    }
}

fn sort_span_indices(indices: &mut [usize], spans: &[Span]) {
    indices.sort_by(|a, b| match (spans.get(*a), spans.get(*b)) {
        (Some(a_span), Some(b_span)) => a_span
            .start_move
            .cmp(&b_span.start_move)
            .then_with(|| a_span.end_move.cmp(&b_span.end_move))
            .then_with(|| span_kind_rank(a_span.kind).cmp(&span_kind_rank(b_span.kind)))
            .then_with(|| a.cmp(b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.cmp(b),
    });
}

#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn draw_span_item_row(
    ui: &mut egui::Ui,
    spans: &[Span],
    parent_of: &[Option<usize>],
    sim: &mut SimulationState,
    boundary: &crate::state::simulation::ToolpathBoundary,
    span_index: usize,
    depth: usize,
    active_local_move: Option<usize>,
    events: &mut Vec<AppEvent>,
) {
    let Some(span) = spans.get(span_index) else {
        return;
    };
    let color = span_kind_color(span.kind);
    let is_active = active_local_move.is_some_and(|move_index| span.contains(move_index));

    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 12.0);
        ui.label(
            egui::RichText::new(span.kind.display_label())
                .small()
                .color(color),
        );

        // F074: core's one span text, else the kind's GUI name.
        let label = span
            .display_label()
            .unwrap_or_else(|| span.kind.display_label().to_owned());
        let text = if is_active {
            egui::RichText::new(label).small().strong()
        } else {
            egui::RichText::new(label).small()
        };
        let response = ui.selectable_label(is_active, text);
        if response.clicked() {
            sim.clear_pinned_semantic_item();
            events.push(AppEvent::Ui(UiCommand::SimJumpToMove(SimJumpToMoveArgs {
                move_index: boundary.start_move + span.start_move,
            })));
        }

        if ui
            .small_button("►|")
            .on_hover_text("Jump to span end")
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::SimJumpToMove(SimJumpToMoveArgs {
                move_index: boundary.start_move + span.end_move,
            })));
        }
        ui.label(
            egui::RichText::new(format!("{}..{}", span.start_move, span.end_move))
                .small()
                .color(theme::TEXT_DIM),
        );
    });

    let mut children: Vec<usize> = parent_of
        .iter()
        .enumerate()
        .filter_map(|(child_index, parent)| (*parent == Some(span_index)).then_some(child_index))
        .collect();
    sort_span_indices(&mut children, spans);
    for child_index in children {
        draw_span_item_row(
            ui,
            spans,
            parent_of,
            sim,
            boundary,
            child_index,
            depth + 1,
            active_local_move,
            events,
        );
    }
}

const fn span_kind_rank(kind: SpanKind) -> u8 {
    match kind {
        SpanKind::Operation => 0,
        SpanKind::DepthPass => 1,
        SpanKind::Region => 2,
        SpanKind::Entry => 3,
        SpanKind::LeadOut => 3,
        SpanKind::LinkBridge => 3,
        SpanKind::DressupArtifact => 3,
        SpanKind::GeometryRefit => 2,
        SpanKind::WaterlineCleanup => 3,
        SpanKind::RapidOrderBarrier => 4,
    }
}

/// UP4: span kinds are a CATEGORY. The ten hues here included an amber
/// `Entry` and a green-ish `GeometryRefit`, so a span list read as a
/// verdict column when no span carries a verdict (`DESIGN_SPEC.md` §2.6
/// principle 1). They walk `SPAN_SCALE` in declaration order instead.
const fn span_kind_color(kind: SpanKind) -> egui::Color32 {
    use crate::ui::tokens::SPAN_SCALE;

    match kind {
        SpanKind::Operation => SPAN_SCALE[0],
        SpanKind::DepthPass => SPAN_SCALE[1],
        SpanKind::Region => SPAN_SCALE[2],
        SpanKind::Entry => SPAN_SCALE[3],
        SpanKind::LeadOut => SPAN_SCALE[4],
        SpanKind::LinkBridge => SPAN_SCALE[5],
        SpanKind::DressupArtifact => SPAN_SCALE[0],
        SpanKind::GeometryRefit => SPAN_SCALE[1],
        SpanKind::WaterlineCleanup => SPAN_SCALE[2],
        SpanKind::RapidOrderBarrier => SPAN_SCALE[3],
    }
}

fn draw_semantic_outline(
    ui: &mut egui::Ui,
    sim: &mut SimulationState,
    gui: &GuiState,
    boundary: &crate::state::simulation::ToolpathBoundary,
    active_item_id: Option<(ToolpathId, u64)>,
    events: &mut Vec<AppEvent>,
) {
    let Some(rt) = gui.toolpath_rt.get(&boundary.id) else {
        return;
    };
    let Some(trace) = rt.semantic_trace.as_ref() else {
        return;
    };
    let Some(index) = sim.debug.semantic_indexes.get(&boundary.id).cloned() else {
        return;
    };
    let root_items = index
        .child_indices_by_parent
        .get(&None)
        .cloned()
        .unwrap_or_default();
    if root_items.is_empty() {
        ui.label(
            egui::RichText::new("No move-linked semantics")
                .small()
                .italics()
                .color(theme::TEXT_DIM),
        );
        return;
    }

    ui.add_space(2.0);
    for item_index in root_items {
        draw_semantic_item_row(
            ui,
            trace,
            &index,
            sim,
            boundary,
            item_index,
            0,
            active_item_id,
            events,
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::indexing_slicing,
    reason = "item_index from recursive traversal of trace.items children"
)]
fn draw_semantic_item_row(
    ui: &mut egui::Ui,
    trace: &rs_cam_core::trace::semantic_trace::ToolpathSemanticTrace,
    index: &crate::state::simulation::SimulationSemanticIndex,
    sim: &mut SimulationState,
    boundary: &crate::state::simulation::ToolpathBoundary,
    item_index: usize,
    depth: usize,
    active_item_id: Option<(ToolpathId, u64)>,
    events: &mut Vec<AppEvent>,
) {
    let item = &trace.items[item_index];
    let color = semantic_kind_color(&item.kind);
    let is_active = active_item_id == Some((boundary.id, item.id));

    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 12.0);
        ui.label(
            egui::RichText::new(semantic_kind_label(&item.kind))
                .small()
                .color(color),
        );

        let text = if is_active {
            egui::RichText::new(&item.label).small().strong()
        } else {
            egui::RichText::new(&item.label).small()
        };
        let response = ui.selectable_label(is_active, text);
        if response.clicked() {
            sim.pin_semantic_item(boundary.id, item.id);
            if let Some(move_start) = item.move_start {
                events.push(AppEvent::Ui(UiCommand::SimJumpToMove(SimJumpToMoveArgs {
                    move_index: boundary.start_move + move_start,
                })));
            }
        }

        if let (Some(move_start), Some(move_end)) = (item.move_start, item.move_end) {
            if ui
                .small_button("►|")
                .on_hover_text("Jump to semantic item end")
                .clicked()
            {
                events.push(AppEvent::Ui(UiCommand::SimJumpToMove(SimJumpToMoveArgs {
                    move_index: boundary.start_move + move_end,
                })));
            }
            ui.label(
                egui::RichText::new(format!("{move_start}-{move_end}"))
                    .small()
                    .color(theme::TEXT_DIM),
            );
        }
    });

    if let Some(children) = index.child_indices_by_parent.get(&Some(item.id)) {
        for child_index in children {
            draw_semantic_item_row(
                ui,
                trace,
                index,
                sim,
                boundary,
                *child_index,
                depth + 1,
                active_item_id,
                events,
            );
        }
    }
}

/// The row verdict chip: the core word in the tone colour, the op line on
/// hover (S1C). The kinematic pill sits beside it.
fn draw_verdict_chip(
    ui: &mut egui::Ui,
    report: &VerdictReport,
    toolpath_id: ToolpathId,
    verdict: Option<&ToolpathLoadVerdict>,
) {
    ui.horizontal(|ui| {
        if let Some(op) = report.op(toolpath_id) {
            ui.label(
                egui::RichText::new(op.word())
                    .small()
                    .color(crate::ui::verdict::tone_color(op.verdict.tone())),
            )
            .on_hover_text(op.line());
        }
        // Phase 4 — the kinematic pill. It is INFORMATIONAL and carries no
        // threshold, so it does not take part in the verdict.
        if let Some(util) = verdict.and_then(|v| v.kinematic_utilization.as_ref())
            && let Some((label, detail)) = kinematics_pill(util)
        {
            ui.label(egui::RichText::new(label).small().color(theme::TEXT_DIM))
                .on_hover_text(detail);
        }
    });
}

/// The compact kinematic pill and its hover text, or `None` when nothing
/// was measurable.
///
/// Two-sided by construction: the pill shows how much of the commanded feed
/// the machine achieves, and the hover carries BOTH the headroom (feed-bound
/// time a feed rise would convert) and the over-command reading (machine-bound
/// time, and any plunge-class descent that outruns the op's own plunge rate).
/// Every field is guarded on its own `Option`; an unmeasured reading is
/// omitted, never rendered as a zero.
fn kinematics_pill(
    util: &rs_cam_core::machine::kinematic_utilization::ToolpathKinematicUtilization,
) -> Option<(String, String)> {
    let mut utilization: Option<f64> = None;
    if util.is_measured() {
        utilization = util.utilization;
    }
    let mut lines: Vec<String> = Vec::new();
    if let Some(u) = utilization {
        lines.push(format!("Achieves {:.0}% of the commanded feed.", u * 100.0));
    }
    if let Some(b) = util.bindings.as_ref() {
        let mut feed = format!("{:.0}% of fed time is feed-bound", b.feed_bound * 100.0);
        // The PRECOMPUTED field, never `headroom_estimate`: this runs once
        // per row per FRAME, and that method re-solves every move.
        if let Some(headroom) = util.headroom_at_1_30 {
            feed.push_str(&format!(
                " — a ×1.30 feed rise lands about +{:.0}%",
                headroom * 100.0
            ));
        }
        lines.push(format!("{feed}."));
        lines.push(format!(
            "{:.0}% is machine-bound (accel / per-axis rate / junction) and will not move.",
            b.machine_bound * 100.0
        ));
    }
    if util.plunge_is_measured()
        && let Some(ratio) = util.plunge.peak_ratio
    {
        lines.push(format!(
            "Plunge-class peak is {ratio:.1}× this op's own plunge rate \
             ({} of {} vertical-dominant moves over 1×).",
            util.plunge.over_1x, util.plunge.population
        ));
    }
    if lines.is_empty() {
        return None;
    }
    // Phase 3 — say WHICH feeds were read. The modulator runs after a
    // simulation, so before one this pill describes the plan, not the motion
    // the post-processor emits (`feedback_measure_emitted_motion`).
    use rs_cam_core::machine::kinematic_utilization::FeedsProvenance;
    lines.push(format!("({})", util.feeds_provenance.qualifier()));
    let planned = util.feeds_provenance == FeedsProvenance::Planned;
    let suffix = if planned { " planned" } else { "" };
    let label = match utilization {
        Some(u) => format!("⚙ {:.0}%{suffix}", u * 100.0),
        None => format!("⚙ —{suffix}"),
    };
    Some((label, lines.join("\n")))
}
