//! Readiness workspace panel (W3.8) — the single "is this safe to cut?" view.
//!
//! Folds signals that were already computed but scattered (op generation,
//! simulation freshness, rapid + holder collisions, tool-load verdicts, cycle
//! time) into one summary-first page. It adds no capability: thresholds come
//! from the shared [`crate::ui::readiness`] module (the same source the export
//! pre-flight modal uses, so the two can't disagree), and it is built entirely
//! from the component layer (`CountPill`, `FreshnessGate`). The persistent
//! dashboard twin of the pre-flight gate; "Export G-code…" opens that gate.

use egui_plot::{Line, MarkerShape, Plot, PlotPoints, Points};
use rs_cam_core::feeds::FeedsExplain;

use super::AppEvent;
use crate::state::{AppState, ProjectFeedsSort, ProjectFeedsState, Workspace};
use crate::ui::components::FreshnessGate;
use crate::ui::components::compare;
use crate::ui::feeds::compare::{compute_preview, read_current_values};
use crate::ui::feeds::shared::{CurrentValues, speedup, wash};
use crate::ui::readiness::{self, CheckStatus, CycleTimeBasisExt};
use crate::ui::sim_diagnostics::{default_view_rows, draw_limit_rows};
use crate::ui::{theme, tokens};
use crate::ui_command::{NoArgs, UiCommand};
use rs_cam_core::limits::{CheckRow, LimitId};

/// The single remedy presented below the readiness checks, in priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstUnmetAction {
    ReviewToolpaths,
    RunSimulation,
    ReviewFindings,
    ReviewFeeds,
}

impl FirstUnmetAction {
    const fn label(self) -> &'static str {
        match self {
            Self::ReviewToolpaths => "Review toolpaths",
            Self::RunSimulation => "Run simulation",
            Self::ReviewFindings => "Review findings",
            Self::ReviewFeeds => "Review feeds…",
        }
    }

    fn event(self) -> AppEvent {
        match self {
            Self::ReviewToolpaths => AppEvent::Ui(UiCommand::SwitchWorkspace(Workspace::Toolpaths)),
            Self::RunSimulation => AppEvent::RunSimulation,
            Self::ReviewFindings => AppEvent::Ui(UiCommand::SwitchWorkspace(Workspace::Simulation)),
            Self::ReviewFeeds => AppEvent::Ui(UiCommand::SetProjectFeedsOpen(true)),
        }
    }
}

/// Return the ordered, first unmet readiness remedy (S1C: from the one
/// verdict report).
///
/// A non-buildable simulation cannot be remedied from this screen. In that
/// case route to Toolpaths rather than offering a disabled simulation
/// action.
fn first_unmet_action(
    ops_ready: bool,
    simulation: CheckStatus,
    simulation_buildable: bool,
    to_act_on: usize,
    feeds: CheckStatus,
) -> Option<FirstUnmetAction> {
    if !ops_ready {
        return Some(FirstUnmetAction::ReviewToolpaths);
    }
    if simulation != CheckStatus::Pass {
        return Some(if simulation_buildable {
            FirstUnmetAction::RunSimulation
        } else {
            FirstUnmetAction::ReviewToolpaths
        });
    }
    if to_act_on > 0 {
        return Some(FirstUnmetAction::ReviewFindings);
    }
    if feeds != CheckStatus::Pass {
        return Some(FirstUnmetAction::ReviewFeeds);
    }
    None
}

pub fn draw(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    let sim = &state.simulation;

    // S1C: the headline, the Ops row and the finding rows come from the one
    // verdict report (`readiness::rows`). No surface folds its own tier.
    let page = readiness::rows(state);
    let sim_status = readiness::simulation_check(state);
    let export_warnings = crate::io::export::preflight_warnings(state.session(), &state.gui, sim);

    // DC5a. The rollup's rows feed BOTH the check row below and the detail
    // window, so the feeds maths runs once per frame, not once per surface.
    let feeds_rows = project_rows(state);
    let feeds_status = project_feeds_status(&feeds_rows);
    let simulation_buildable = readiness::simulation_request_is_buildable(state.session());
    let first_unmet = first_unmet_action(
        page.ops_ready,
        sim_status,
        simulation_buildable,
        page.to_act_on.len(),
        feeds_status,
    );

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(8.0);
        draw_verdict_banner(ui, &page);
        ui.add_space(12.0);

        // Detail rows gated by freshness: a stale sim dims + banners the whole
        // readout rather than asserting fresh verdicts on stale evidence.
        FreshnessGate::new(state.simulation_stale_reason()).show(ui, |ui| {
            // S1C: row 1 is the ops line of the report, then one row per
            // counted finding to act on, then the notes, folded.
            ops_row(ui, &page);
            for row in &page.to_act_on {
                finding_row(ui, row, theme::ERROR);
            }
            // A check that has not run on the current job: one line each.
            for line in &page.not_checked {
                ui.label(egui::RichText::new(*line).color(theme::WARNING));
                ui.add_space(4.0);
            }
            if !page.notes.is_empty() {
                let label = format!("Notes ({})", page.notes.len());
                let section = egui::CollapsingHeader::new(&label)
                    .id_salt("readiness_notes")
                    .default_open(false)
                    .show(ui, |ui| {
                        for row in &page.notes {
                            finding_row(ui, row, theme::TEXT_MUTED);
                        }
                    });
                crate::ui::automation::drawer(ui, &label, &section);
            }

            // The pre-flight card's text, one per `SimFreshness` arm. The
            // run freshness is not a finding, so this row stays.
            let sim_detail = crate::ui::preflight::simulation_detail(state);
            check_row(ui, sim_status, "Simulation", &sim_detail);

            // Tool load — V3 (2026-09-18). This row used to be a `check_row`
            // plus three `CountPill::verdict` counters: `within 1/1`,
            // `exceeds 0/1`, `unmodeled 0/1`. Those count TOOLPATHS. They
            // answer "how many operations are in trouble" and never "how
            // close is this cut to each limit", which is the question this
            // workspace carries by name (`SURVEY_UI.md` §4). The per-limit
            // rows replace them, drawn by the Simulation Inspector's own
            // renderer in the 560-point column this page gets.
            //
            // A limit row over its bound is a finding to act on, so the
            // headline and the finding rows above carry it (S1C).
            let row_set = state.simulation.cached_limit_rows(state.session());
            let worst = worst_limit_rows(&row_set);
            draw_limit_rows(ui, &worst);

            // Operator ruling 2026-11-15: a feed above the stated feed is a
            // warning. A report line: it does not enter the headline
            // verdict or the first unmet action, and it never refuses.
            let above = readiness::feeds_above_stated_rows(&export_warnings);
            if !above.is_empty() {
                check_row(
                    ui,
                    CheckStatus::Warning,
                    "Feeds above the stated feed",
                    &readiness::feeds_above_stated_detail(above.len()),
                );
                for warning in above {
                    caveat_line(ui, &warning.detail, theme::TEXT_MUTED);
                }
            }

            // Cycle time — information only, never gates the verdict. The row
            // now names its own basis (G-TIMEEST): the same word used to cover
            // a machine-model wall clock and a cutting-only figure ~7× smaller,
            // and this panel is read immediately before starting a cut.
            let cycle = readiness::estimate_total_time(state);
            let changes = readiness::count_tool_changes(state);
            let (title, detail, status) = match cycle.basis {
                // U3: the label names each missing input, not only the
                // weakest basis.
                Some(basis) => (
                    format!("Est. cycle time ({})", cycle.label()),
                    format!(
                        "{}  ({changes} tool changes)",
                        readiness::format_cycle_time(cycle.seconds)
                    ),
                    basis.status(),
                ),
                // No estimate at all — a dash, never 0:00.
                None => (
                    "Est. cycle time".to_owned(),
                    format!("\u{2014}  ({changes} tool changes)"),
                    CheckStatus::Warning,
                ),
            };
            check_row(ui, status, &title, &detail);
            if let Some(basis) = cycle.basis
                && basis != readiness::CycleTimeBasis::MachineModel
            {
                // Inline, not a hover: an operator planning a shift around
                // this number must not have to discover the caveat.
                caveat_line(ui, basis.caveat(), theme::WARNING);
                for remedy in readiness::cycle_time_remedies(&cycle) {
                    caveat_line(ui, remedy, theme::TEXT_MUTED);
                }
            }
        });

        // H2: the run sheet. It reads no simulation, so it stands outside
        // the freshness gate. It replaces the shoe prompts the G-code does
        // not carry (operator ruling 2026-10-16).
        ui.add_space(12.0);
        crate::ui::shoe_list::draw_run_sheet(ui, state);

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(crate::ui::tokens::SPACE_3);

        // One action row: resolve the first unmet gate, then export. Once
        // every gate passes, Export is the screen's sole Primary.
        ui.horizontal(|ui| {
            if let Some(action) = first_unmet
                && ui
                    .add(crate::ui::components::Button::primary(action.label()))
                    .on_hover_text("Resolve the first unmet readiness check")
                    .clicked()
            {
                events.push(action.event());
            }

            let export = if first_unmet.is_some() {
                crate::ui::components::Button::quiet("Export G-code\u{2026}")
            } else {
                crate::ui::components::Button::primary("Export G-code\u{2026}")
            };
            if ui
                .add(export)
                .on_hover_text("Open the export readiness gate")
                .clicked()
            {
                events.push(AppEvent::Ui(UiCommand::ExportGcode(NoArgs)));
            }
        });

        // It is ONE row, in the shape of its neighbours. The table, the
        // scatter and the machine envelope open FROM it: a 960-point chart
        // grid does not belong in a 280-point rail.
        draw_project_feeds_row(ui, feeds_status, &feeds_rows);
    });

    // DC5a. The project feeds rollup asks a PROJECT-wide question, so it
    // answers on the project-wide workspace. It used to sit behind a mode
    // flip inside the per-operation feeds modal, reachable only by selecting
    // one toolpath and opening its window.
    //
    // The window is context level, so it draws outside the scroll area.
    draw_project_feeds_window(ui.ctx(), state, feeds_rows, events);
}

/// The rollup's verdict.
///
/// `Warning` only when the project is leaving speed on the table. 1.05x is
/// the band the bottleneck callout already treats as worth acting on; below
/// it the rollup has nothing to offer and the check passes. An empty project
/// passes too — there is nothing to roll up.
/// **The worst row per limit across the setup.**
///
/// V3 (2026-09-18). The Readiness workspace draws ONE centred column with no
/// rail and no viewport (`draw_readiness_layout`), so the page has no visible
/// toolpath selection to scope a reading to, and the question it asks — "is
/// this safe to cut?" — is about the job. The fold is therefore per LIMIT,
/// across every toolpath of the load report, and each row names the
/// toolpath its reading came from whenever the project holds more than one.
///
/// P29-10 10e: the rows are the core rows of the inspector's default view
/// (`default_view_rows`), and worst is the ONE core rank
/// (`CheckRow::worse_than`: a row that exceeds, then an advisory one, then
/// the lower margin). So the Readiness rows are the rows of the inspector.
/// The order is the order in which the rows first offer each limit.
fn worst_limit_rows(set: &crate::state::simulation::LimitRowSet) -> Vec<(&CheckRow, Option<&str>)> {
    let many = set.len() > 1;
    let mut best: Vec<(LimitId, &CheckRow, Option<&str>)> = Vec::new();
    for toolpath in set {
        let source = many.then_some(toolpath.name.as_str());
        for row in default_view_rows(&toolpath.rows) {
            let limit = row.check().limit;
            match best.iter_mut().find(|(l, _, _)| *l == limit) {
                Some(slot) if row.worse_than(slot.1) => {
                    slot.1 = row;
                    slot.2 = source;
                }
                Some(_) => {}
                None => best.push((limit, row, source)),
            }
        }
    }
    best.into_iter()
        .map(|(_, row, source)| (row, source))
        .collect()
}

fn project_feeds_status(rows: &[ProjectFeedsRow]) -> CheckStatus {
    if rows.is_empty() || aggregate_speedup(rows) <= 1.05 {
        CheckStatus::Pass
    } else {
        CheckStatus::Warning
    }
}

/// The rollup, as one readiness check row.
///
/// The row states the aggregate speedup and opens the detail. It is a
/// `Warning` only when the project is leaving speed on the table; a project
/// already at or above its recommendation passes.
fn draw_project_feeds_row(ui: &mut egui::Ui, status: CheckStatus, rows: &[ProjectFeedsRow]) {
    if rows.is_empty() {
        return;
    }
    let agg = aggregate_speedup(rows);
    let detail = if agg > 1.0 {
        format!("{agg:.2}\u{00D7} available across {} toolpaths", rows.len())
    } else {
        format!("{} toolpaths at or above recommendation", rows.len())
    };
    check_row(ui, status, "Feeds", &detail);
}

/// The rollup detail, as a window the operator opens, reads and closes.
///
/// Ruling R31's shape: a thing you open and close, not a floating panel that
/// can be left over the workspace tabs.
fn draw_project_feeds_window(
    ctx: &egui::Context,
    state: &AppState,
    rows: Vec<ProjectFeedsRow>,
    events: &mut Vec<AppEvent>,
) {
    if !state.project_feeds.open {
        return;
    }
    let mut still_open = true;
    let automation_window = egui::Window::new("Feeds & Speeds \u{2014} all toolpaths")
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(960.0)
        .default_height(620.0)
        .open(&mut still_open)
        .show(ctx, |ui| {
            draw_project_rollup(ui, &state.project_feeds, rows, events);
        });
    if let Some(window) = &automation_window {
        crate::ui::automation::modal(ctx, "Feeds & Speeds all toolpaths", &window.response);
    }
    if !still_open {
        events.push(AppEvent::Ui(UiCommand::SetProjectFeedsOpen(false)));
    }
}

/// The headline "is this safe to cut?" banner: the project headline of the
/// one verdict report, in its tone (S1C).
fn draw_verdict_banner(ui: &mut egui::Ui, page: &readiness::ReadinessPage) {
    use rs_cam_core::session::VerdictTone;
    let fill = match page.tone {
        VerdictTone::Danger => tokens::TINT_DANGER,
        VerdictTone::Caution => tokens::TINT_CAUTION,
        VerdictTone::Neutral => tokens::TINT_INFO,
        VerdictTone::Good => tokens::TINT_OK,
    };
    let stroke = crate::ui::verdict::tone_color(page.tone);
    let response = egui::Frame::default()
        .fill(fill)
        .stroke(egui::Stroke::new(1.5_f32, stroke))
        .inner_margin(10.0)
        .corner_radius(6)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&page.headline)
                        .heading()
                        .strong()
                        .color(stroke),
                )
                .wrap(),
            );
        })
        .response;
    crate::ui::automation::record(ui, "readiness.headline", &response, &page.headline);
}

/// Row 1 of the Readiness checks: the ops line of the report.
fn ops_row(ui: &mut egui::Ui, page: &readiness::ReadinessPage) {
    let color = if page.ops_ready {
        theme::SUCCESS
    } else {
        theme::WARNING
    };
    // The core line counts the current ops; an op edited since its run
    // is not current, and the row names how many are out of date.
    let line = if page.ops_stale > 0 {
        format!("{} \u{00B7} {} out of date", page.ops_line, page.ops_stale)
    } else {
        page.ops_line.clone()
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(line).color(color));
    });
    ui.add_space(4.0);
}

/// One finding row: the op name and the face, the detail on hover.
fn finding_row(ui: &mut egui::Ui, row: &readiness::ReadinessRow, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(egui::RichText::new(row.text()).color(color)).wrap())
            .on_hover_text(&row.finding.detail);
    });
    ui.add_space(4.0);
}

/// A wrapped, indented qualifier under a check row — for the case where the
/// row's number is real but does not mean what its name suggests. Colour
/// separates the caveat (what is wrong) from the remedy (what to do).
fn caveat_line(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.add_space(28.0);
        ui.add(egui::Label::new(egui::RichText::new(text).small().color(color)).wrap());
    });
    ui.add_space(4.0);
}

/// One readiness check row: status glyph, label and detail.
fn check_row(ui: &mut egui::Ui, status: CheckStatus, label: &str, detail: &str) {
    let (icon, color) = match status {
        CheckStatus::Pass => ("\u{2713}", theme::SUCCESS),
        CheckStatus::Warning => ("\u{26A0}", theme::WARNING),
        CheckStatus::Fail => ("\u{2717}", theme::ERROR),
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(icon).color(color));
        ui.label(
            egui::RichText::new(format!("{label}:"))
                .strong()
                .color(theme::TEXT_HEADING),
        );
        if !detail.is_empty() {
            ui.label(egui::RichText::new(detail).color(color));
        }
    });
    ui.add_space(4.0);
}

// ────────────────────────────────────────────────────────────────────
// Project rollup (Phase 4)
// ────────────────────────────────────────────────────────────────────

/// The rollup's rows, one per ENABLED toolpath, in project order.
///
/// The Readiness check row and the rollup window both read this, so the
/// feeds maths runs ONCE per frame rather than once per surface.
fn project_rows(state: &AppState) -> Vec<ProjectFeedsRow> {
    state
        .session()
        .toolpath_configs()
        .iter()
        .filter(|tc| tc.enabled)
        .filter_map(|tc| {
            let current = read_current_values(state, tc.id)?;
            let preview = compute_preview(state, tc.id)?;
            let refusal = preview.refusal().map(ToString::to_string);
            Some(ProjectFeedsRow {
                id: tc.id,
                name: tc.name.clone(),
                current,
                explain: preview.explain().clone(),
                refusal,
            })
        })
        .collect()
}

fn draw_project_rollup(
    ui: &mut egui::Ui,
    rollup: &ProjectFeedsState,
    rows: Vec<ProjectFeedsRow>,
    events: &mut Vec<AppEvent>,
) {
    let mut rows = rows;
    let sort = rollup.sort;
    match sort {
        ProjectFeedsSort::Index => {}
        ProjectFeedsSort::Speedup => {
            rows.sort_by(|a, b| {
                speedup(&b.current, &b.explain).total_cmp(&speedup(&a.current, &a.explain))
            });
        }
        ProjectFeedsSort::Name => {
            rows.sort_by(|a, b| a.name.cmp(&b.name));
        }
    }

    if rows.is_empty() {
        ui.label(
            egui::RichText::new("No enabled toolpaths.")
                .small()
                .color(theme::TEXT_DIM),
        );
        return;
    }

    // ── Bottleneck callout ──────────────────────────────────────────
    draw_bottleneck_callout(ui, &rows);
    ui.add_space(6.0);

    // ── Project scatter overlay ────────────────────────────────────
    ui.horizontal(|ui| {
        let mut show_scatter = rollup.show_scatter;
        if ui
            .checkbox(&mut show_scatter, "Show feed-RPM scatter")
            .on_hover_text(
                "Overlay every toolpath's current→recommended move on a single feed-RPM chart.",
            )
            .changed()
        {
            events.push(AppEvent::Ui(UiCommand::SetFeedsProjectScatter(
                show_scatter,
            )));
        }
    });
    if rollup.show_scatter {
        draw_project_scatter(ui, &rows);
        ui.add_space(6.0);
    }

    // ── Toolbar: sort + select-all + apply ─────────────────────────
    let selected_count = rollup.selected.len();
    let total = rows.len();
    ui.horizontal(|ui| {
        let all_selected = selected_count == total && total > 0;
        let any_selected = selected_count > 0;
        if ui
            .checkbox(
                &mut { all_selected },
                format!("Select all ({selected_count}/{total})"),
            )
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::SetFeedsProjectSelectAll(
                !all_selected,
            )));
        }
        ui.separator();
        let mut apply_btn = ui.add_enabled(
            any_selected,
            egui::Button::new("⚡ Apply selected — changes the cut"),
        );
        apply_btn = apply_btn.on_hover_text(
            "Apply Feeds recommendations to every checked toolpath. \
             CHANGES THE CUT: DOC and WOC move as well as the speeds. \
             Rows that Suggest refuses are skipped and reported.",
        );
        if apply_btn.clicked() {
            events.push(AppEvent::ApplyFeedsProjectSelected);
        }
        if ui
            .button("⚡⚡ Apply all toolpaths — changes the cut")
            .on_hover_text(
                "Apply to every enabled toolpath regardless of selection. \
                 CHANGES THE CUT: DOC and WOC move as well as the speeds. \
                 Rows that Suggest refuses are skipped and reported.",
            )
            .clicked()
        {
            events.push(AppEvent::ApplyFeedsProject);
        }
        ui.separator();
        ui.label(egui::RichText::new("Sort:").small().color(theme::TEXT_DIM));
        if ui
            .selectable_label(sort == ProjectFeedsSort::Index, "Order")
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::SetFeedsProjectSort(
                ProjectFeedsSort::Index,
            )));
        }
        if ui
            .selectable_label(sort == ProjectFeedsSort::Speedup, "Speedup")
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::SetFeedsProjectSort(
                ProjectFeedsSort::Speedup,
            )));
        }
        if ui
            .selectable_label(sort == ProjectFeedsSort::Name, "Name")
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::SetFeedsProjectSort(
                ProjectFeedsSort::Name,
            )));
        }
    });

    ui.add_space(4.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        // UI-02: 9 columns and striped, so `param_grid` does not fit.
        egui::Grid::new("feeds_modal_project_table")
            .num_columns(9)
            .spacing([crate::ui::tokens::SPACE_3, crate::ui::tokens::SPACE_2])
            .min_row_height(crate::ui::tokens::ROW_DENSE)
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "", "Toolpath", "Feed", "Rec feed", "Δ", "DOC", "Rec DOC", "WOC", "Apply",
                ] {
                    ui.label(
                        egui::RichText::new(h)
                            .small()
                            .strong()
                            .color(theme::TEXT_DIM),
                    );
                }
                ui.end_row();

                for r in &rows {
                    let mut checked = rollup.selected.contains(&r.id);
                    if ui.checkbox(&mut checked, "").changed() {
                        events.push(AppEvent::Ui(UiCommand::ToggleFeedsProjectRow(r.id)));
                    }
                    match &r.refusal {
                        Some(why) => {
                            ui.label(
                                egui::RichText::new(format!("{} ⚠", r.name))
                                    .small()
                                    .color(theme::WARNING),
                            )
                            .on_hover_text(format!(
                                "Suggest refuses this toolpath, so no apply — batch or \
                                 single — will write to it.\n{why}"
                            ));
                        }
                        None => {
                            ui.label(egui::RichText::new(&r.name).small());
                        }
                    }
                    ui.label(compare::format_optional(
                        r.current.feed_rate_mm_min,
                        "",
                        1.0,
                    ));
                    ui.label(format!("{:.0}", r.explain.recommended.feed_rate_mm_min));
                    ui.label(compare::delta_tag(
                        r.current.feed_rate_mm_min,
                        Some(r.explain.recommended.feed_rate_mm_min),
                    ));
                    ui.label(compare::format_optional(r.current.depth_per_pass, "", 0.01));
                    ui.label(format!("{:.2}", r.explain.recommended.axial_depth_mm));
                    ui.label(compare::format_optional(r.current.stepover, "", 0.01));
                    match &r.refusal {
                        Some(why) => {
                            ui.label(egui::RichText::new("refused").small().color(theme::ERROR))
                                .on_hover_text(why);
                        }
                        None => {
                            if ui
                                .small_button("Apply")
                                .on_hover_text(
                                    "Apply the recommendation to this toolpath. \
                                     CHANGES THE CUT (DOC/WOC) as well as the speeds.",
                                )
                                .clicked()
                            {
                                events.push(AppEvent::ApplyFeedsAll(r.id));
                            }
                        }
                    }
                    ui.end_row();
                }
            });
    });
}

/// Find the toolpath with the largest feed-speedup potential and
/// surface it as a one-line callout. Skips toolpaths whose current
/// feed is already at or above the recommendation.
fn draw_bottleneck_callout(ui: &mut egui::Ui, rows: &[ProjectFeedsRow]) {
    let bottleneck = rows
        .iter()
        .filter_map(|r| {
            let s = speedup(&r.current, &r.explain);
            if s > 1.05 { Some((r, s)) } else { None }
        })
        .max_by(|a, b| a.1.total_cmp(&b.1));

    egui::Frame::group(ui.style()).show(ui, |ui| match bottleneck {
        Some((row, s)) => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Biggest opportunity:")
                        .small()
                        .strong()
                        .color(theme::TEXT_STRONG),
                );
                ui.label(
                    egui::RichText::new(&row.name)
                        .small()
                        .color(theme::TEXT_STRONG),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "feed {} → {:.0} mm/min ({:.2}× speedup)",
                        compare::format_optional(row.current.feed_rate_mm_min, "", 1.0),
                        row.explain.recommended.feed_rate_mm_min,
                        s
                    ))
                    .small()
                    .color(theme::SUCCESS),
                );
            });
            // Aggregate cycle-time gain estimate — sum of inverse speedups.
            let agg = aggregate_speedup(rows);
            if agg > 1.05 {
                ui.label(
                    egui::RichText::new(format!(
                        "Estimated project speedup if all applied: {agg:.2}×"
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
            }
        }
        None => {
            ui.label(
                egui::RichText::new(
                    "Every toolpath is already at or above its recommendation — no project-wide gain available.",
                )
                .small()
                .color(theme::TEXT_DIM),
            );
        }
    });
}

/// Crude project speedup estimate: weighted by feed-rate inverse
/// (treats faster feeds as proxy for cycle-time saved). Just for
/// the callout — the real number requires a sim.
fn aggregate_speedup(rows: &[ProjectFeedsRow]) -> f64 {
    if rows.is_empty() {
        return 1.0;
    }
    let mut t_current = 0.0;
    let mut t_recommended = 0.0;
    for r in rows {
        if let Some(feed) = r.current.feed_rate_mm_min.filter(|feed| *feed > 0.0) {
            t_current += 1.0 / feed;
        }
        if r.explain.recommended.feed_rate_mm_min > 0.0 {
            t_recommended += 1.0 / r.explain.recommended.feed_rate_mm_min;
        }
    }
    if t_recommended > 0.0 {
        t_current / t_recommended
    } else {
        1.0
    }
}

/// Scatter chart showing every toolpath on the feed-RPM plane.
/// Current = a neutral ●, Recommended = blue ◆, line connecting the two.
fn draw_project_scatter(ui: &mut egui::Ui, rows: &[ProjectFeedsRow]) {
    if rows.is_empty() {
        return;
    }
    let max_rpm = rows
        .iter()
        .filter_map(|r| r.current.spindle_rpm.map(f64::from))
        .chain(rows.iter().map(|r| r.explain.recommended.rpm))
        .chain(rows.iter().map(|r| r.explain.machine.spindle_max_rpm))
        .fold(0.0_f64, f64::max)
        * 1.1;
    let max_feed = rows
        .iter()
        .filter_map(|r| r.current.feed_rate_mm_min)
        .chain(rows.iter().map(|r| r.explain.recommended.feed_rate_mm_min))
        .chain(rows.iter().map(|r| r.explain.machine.max_feed_mm_min))
        .fold(0.0_f64, f64::max)
        * 1.05;

    // The machine envelope is the same for every toolpath (project-wide
    // machine profile), so we take it from the first row.
    let env_opt = rows.first().map(|r| r.explain.machine.clone());

    Plot::new("feeds_modal_project_scatter")
        .height(220.0)
        .include_x(0.0)
        .include_y(0.0)
        .include_x(max_rpm)
        .include_y(max_feed)
        .x_axis_label("RPM")
        .y_axis_label("feed (mm/min)")
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .show(ui, |plot_ui| {
            // Machine envelope — forbidden zones + walls, same grammar as Chart C.
            if let Some(env) = env_opt.as_ref() {
                draw_machine_envelope(plot_ui, env, max_rpm, max_feed);
            }
            for r in rows {
                let cur = match (r.current.spindle_rpm, r.current.feed_rate_mm_min) {
                    (Some(rpm), Some(feed)) if rpm > 0 => Some([f64::from(rpm), feed]),
                    _ => None,
                };
                let rec = [
                    r.explain.recommended.rpm,
                    r.explain.recommended.feed_rate_mm_min,
                ];
                if let Some(c) = cur {
                    // Connecting arrow line. Construction geometry, so it
                    // takes the diagram's dim rung; it is darker than the
                    // grey it replaces.
                    plot_ui.line(
                        Line::new("", PlotPoints::from(vec![c, rec]))
                            .color(wash(tokens::DIAGRAM_DIM, 140))
                            .width(1.0_f32),
                    );
                    plot_ui.points(
                        Points::new("", vec![c])
                            .shape(MarkerShape::Circle)
                            .filled(true)
                            .radius(4.0_f32)
                            // Ruling R23: "current" is the operator's OWN value, a
                            // "you are here" marker, not a verdict. It wore
                            // DANGER red on what is a CATEGORY — current versus
                            // recommended. TEXT_STRONG is the highest-contrast
                            // neutral and reads as a position in a chart that is
                            // otherwise all blue.
                            .color(crate::ui::tokens::TEXT_STRONG),
                    );
                }
                plot_ui.points(
                    Points::new("", vec![rec])
                        .shape(MarkerShape::Diamond)
                        .filled(true)
                        .radius(4.5_f32)
                        .color(tokens::DIAGRAM_INK),
                );
            }
        });
}

struct ProjectFeedsRow {
    id: rs_cam_core::ToolpathId,
    name: String,
    current: CurrentValues,
    explain: FeedsExplain,
    /// `Some` when `validate_tool_for_operation` refuses this row's tool ×
    /// operation pairing. Pre-fix (A-3 §3.5) the rollup had no idea: the row
    /// rendered a recommendation and an Apply button like any other, and
    /// `⚡⚡ Apply all toolpaths` swept the refused row up **silently**. The
    /// batch handler now skips it and says so; the table marks it.
    refusal: Option<String>,
}

/// Ranges that belong to an axis are drawn ON that axis, at this weight.
///
/// The machine's limits and the vendor's RPM window are facts about one
/// axis. Drawn into the plot body they were a labelled hexagon and a
/// full-height wash, both competing with the vendor band for the same
/// pixels.
const AXIS_MARK_WIDTH: f32 = 4.0;

/// Render the machine-envelope overlay of the project scatter (P17b: the
/// nomogram moved onto the chart kit and draws its own walls, so this
/// egui_plot layer has one caller and lives here): solid red walls at max RPM and max feed, and axis marks
/// for the parts of each axis past the caps and below the spindle minimum.
///
/// The envelope draws lines only. It drew three shaded regions until
/// 2026-09-23; the operator ruled "no shading" for these charts
/// (G-CHARTLINES). The wall and the axis mark already say where each limit
/// is.
fn draw_machine_envelope(
    plot_ui: &mut egui_plot::PlotUi,
    env: &rs_cam_core::feeds::MachineEnvelope,
    axis_rpm_max: f64,
    axis_feed_max: f64,
) {
    // These two ARE verdicts — beyond them the machine cannot go — so the
    // envelope keeps the danger hue that every category in these charts just
    // gave up. It used to be a hand-mixed red one step off `DANGER`.
    let forbidden_edge = wash(tokens::DANGER, 200);

    plot_ui.line(
        Line::new(
            "",
            PlotPoints::from(vec![
                [env.spindle_max_rpm, 0.0],
                [env.spindle_max_rpm, axis_feed_max],
            ]),
        )
        .color(forbidden_edge)
        .width(2.0_f32)
        .name(format!("machine max {} RPM", env.spindle_max_rpm as i64)),
    );
    plot_ui.line(
        Line::new(
            "",
            PlotPoints::from(vec![
                [0.0, env.max_feed_mm_min],
                [axis_rpm_max, env.max_feed_mm_min],
            ]),
        )
        .color(forbidden_edge)
        .width(2.0_f32)
        .name(format!(
            "machine max feed {} mm/min",
            env.max_feed_mm_min as i64
        )),
    );
    // W6: the RPM wall is labelled at the FOOT of the wall, not the head.
    //
    // Both wall labels used to sit near the top-right: this one at
    // `axis_feed_max * 0.97` and the feed label at the feed wall, which is
    // `axis_feed_max / 1.05`. Those two heights are about 5 % of the axis
    // apart, and both labels are right-anchored, so on any machine whose
    // caps are both in frame they overlapped — `max 24000 RPM` printed
    // through `max 4000 mm/min`. The walls cross at the top-right corner;
    // only one label can live there.
    // The limits are marked ON the axes they belong to, not lettered into
    // the plot body.
    //
    // They used to be two labelled hexagons floating inside the drawing.
    // They collided with each other and with the band, one of them clipped
    // at the plot edge, and a label inside a chart competes with the data
    // for attention it does not deserve — the wall already says where the
    // limit is; only the NUMBER was ever in the label, and the legend row
    // carries that. Operator, 2026-09-16: "the max and min lines should be
    // on the axis, not marked on the chart as points".
    //
    // A segment along y = 0 from the cap to the axis end says "this part of
    // the RPM axis is out of bounds" with no words at all.
    plot_ui.line(
        Line::new(
            "",
            PlotPoints::from(vec![[env.spindle_max_rpm, 0.0], [axis_rpm_max, 0.0]]),
        )
        .color(forbidden_edge)
        .width(AXIS_MARK_WIDTH)
        .name(format!(
            "Past machine cap ({} RPM)",
            env.spindle_max_rpm as i64
        )),
    );
    plot_ui.line(
        Line::new(
            "",
            PlotPoints::from(vec![[0.0, env.max_feed_mm_min], [0.0, axis_feed_max]]),
        )
        .color(forbidden_edge)
        .width(AXIS_MARK_WIDTH)
        .name(format!(
            "Past machine feed ({} mm/min)",
            env.max_feed_mm_min as i64
        )),
    );
    if env.spindle_min_rpm > 0.0 {
        plot_ui.line(
            Line::new(
                "",
                PlotPoints::from(vec![[0.0, 0.0], [env.spindle_min_rpm, 0.0]]),
            )
            .color(tokens::CAUTION)
            .width(AXIS_MARK_WIDTH)
            .name(format!(
                "Below spindle min ({} RPM)",
                env.spindle_min_rpm as i64
            )),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{FirstUnmetAction, first_unmet_action};
    use crate::ui::readiness::CheckStatus::{Pass, Warning};

    #[test]
    fn first_unmet_action_uses_readiness_order() {
        assert_eq!(
            first_unmet_action(false, Warning, true, 2, Warning),
            Some(FirstUnmetAction::ReviewToolpaths)
        );
        assert_eq!(
            first_unmet_action(true, Warning, true, 2, Warning),
            Some(FirstUnmetAction::RunSimulation)
        );
        assert_eq!(
            first_unmet_action(true, Pass, true, 2, Warning),
            Some(FirstUnmetAction::ReviewFindings)
        );
        assert_eq!(
            first_unmet_action(true, Pass, true, 0, Warning),
            Some(FirstUnmetAction::ReviewFeeds)
        );
    }

    #[test]
    fn non_buildable_simulation_routes_to_toolpaths() {
        assert_eq!(
            first_unmet_action(true, Warning, false, 1, Warning),
            Some(FirstUnmetAction::ReviewToolpaths)
        );
        assert_eq!(first_unmet_action(true, Pass, true, 0, Pass), None);
    }
}
