//! The Setup workspace's left rail: the project's resources, then its setups.
//!
//! # What DC4 changed and why
//!
//! `planning/ui_declutter_2026-09-14/PLAN.md` Pattern D: the same kind of
//! object was drawn at three weights. Stock was a full card. Machine was a
//! full card. Models was a `▸` disclosure. Tools was a `▸` disclosure in a
//! different workspace. The two setup cards were different HEIGHTS from each
//! other, because one carried an extra line.
//!
//! Stock, Machine, Models and Tools are the project's RESOURCES. You click
//! one to open its editor in the right sidebar, so they are NAVIGATION, not
//! content, and a navigation item is one line. Each is now one
//! [`tokens::ROW_DENSE`] row: a label and its current value. Stage 4 P1: a
//! row with a tree (Models, Tools) adds a turning triangle, and the last
//! line of an open tree is a "+" line that names its action.
//!
//! Ruling R29 brought the Tool Library here from the Toolpaths workspace. A
//! tool is a resource, so it joins the resource list rather than taking a
//! fifth workspace tab.
//!
//! # Rule D: one object kind, one weight, one height
//!
//! A setup card is ONE row at a fixed height. The name truncates and the
//! orientation is one short word off a fixed list, so no card can grow a
//! second line. The lines that used to vary between cards — the datum, the
//! workholding counts, the flip instruction and the fresh-stock note — are
//! on the card's hover text, and the setup's own properties panel edits
//! them.

use super::{AppEvent, MODEL_FILE_EXTENSIONS};
use crate::state::AppState;
use crate::state::job::FaceUp;
use crate::state::overlays::StockDisplay;
use crate::state::selection::Selection;
use crate::ui::actions::ViewAction;
use crate::ui::automation::{self, Recorded, WidgetKind};
use crate::ui::components::{Card, Role, RowMenu, RowMenuItem, eye};
use crate::ui::overlays::registry;
use crate::ui::tokens;
use crate::ui_command::{NoArgs, UiCommand};
use rs_cam_core::session::SetupData;
use rs_cam_core::session::XYDatum;

/// The label column of a resource row.
///
/// Every resource row shares one left edge for its value, which is what
/// makes the four rows read as one list. 64 points holds the longest label,
/// `Machine`, at the body rung with room to spare, and stays on the grid.
/// A column narrower than the longest label lets that one row push its
/// value right and the shared edge is then gone.
const LABEL_COLUMN: f32 = tokens::SPACE_7 + tokens::SPACE_7;

/// The state dot. Ruling R30 sets a 6-point indicator, so the diameter
/// comes off the grid rather than from a literal.
const DOT_DIAMETER: f32 = tokens::SPACE_3 - tokens::SPACE_1;

/// Half the diameter, which is what the painter asks for.
const DOT_RADIUS: f32 = DOT_DIAMETER / 2.0;

/// The width the state dot reserves in a row.
const DOT_SLOT: f32 = tokens::SPACE_3;

/// Left panel for the Setup workspace: the resource rows, then the setups.
pub fn draw(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    ui.add_space(tokens::SPACE_2);

    draw_stock_row(ui, state, events);
    draw_machine_row(ui, state, events);
    draw_models_row(ui, state, events);
    draw_tools_row(ui, state, events);

    // The rows above and the cards below are different KINDS of object, so a
    // hairline separates them. Every row above is navigation. Every card
    // below is a setup you work in.
    ui.add_space(tokens::SPACE_3);
    let y = ui.cursor().top();
    let x = ui.max_rect().x_range();
    ui.painter()
        .hline(x, y, egui::Stroke::new(1.0, tokens::HAIRLINE));
    ui.add_space(tokens::SPACE_3);

    for (index, setup) in state.session().list_setups().iter().enumerate() {
        draw_setup_card(ui, index, setup, state, events);
        ui.add_space(tokens::SPACE_2);
    }

    ui.add_space(tokens::SPACE_2);
    if add_line(ui, "rail.setup.add_setup", "+ Add setup").clicked() {
        events.push(AppEvent::AddSetup);
    }
}

/// One "+" line: a button whose label names its action, for example
/// "+ Add setup". It has the look of the "+ Add toolpath" button of the
/// Toolpaths rail: egui draws a menu button with the same `Button`. The
/// line records as `id`.
fn add_line(ui: &mut egui::Ui, id: &str, label: &str) -> egui::Response {
    let response = ui.button(label);
    automation::record_as(ui, id, WidgetKind::Button, &response, label, None);
    response
}

// ── the resource rows ────────────────────────────────────────────────

/// The Stock row. The value is the EFFECTIVE size for the active setup's
/// orientation, so it accounts for `face_up` and `z_rotation`.
/// The size text of the Stock row: `W × D × H mm`, each in whole mm. A
/// dimension that is not set (NaN) prints as "—": the row must not show an
/// unset thickness as "0 mm".
fn stock_size_text((w, d, h): (f64, f64, f64)) -> String {
    let dim = |v: f64| {
        if v.is_nan() {
            "\u{2014}".to_owned()
        } else {
            format!("{v:.0}")
        }
    };
    format!("{} × {} × {} mm", dim(w), dim(d), dim(h))
}

fn draw_stock_row(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    let stock = state.session().stock_config();
    // A thickness that is not set (S11: a new project, a drawing stock) is
    // not 0 mm. It goes through the frame permutation as NaN, and
    // `stock_size_text` prints it as a dash.
    let height = stock.z.map_or(f64::NAN, |_| stock.box_height());
    let dims = if let Some(setup) = active_setup(state) {
        let (w, d, h) = setup.face_up.effective_stock(stock.x, stock.y, height);
        setup.z_rotation.effective_stock(w, d, h)
    } else {
        (stock.x, stock.y, height)
    };
    let value = stock_size_text(dims);

    let selected = *state.focus() == Selection::Stock;
    // Stage 6 P2: the eye shows or hides the stock (Off or Box). The
    // write is `registry::set_stock_display`, the one write of the dock's
    // Stock control, so one click hides the stock also when Box and Solid
    // are both on.
    let shown = registry::stock_display(state) != StockDisplay::Off;
    let door = if shown {
        StockDisplay::Off
    } else {
        StockDisplay::Box
    };
    let row_eye = RowEye {
        shown,
        refusal: None,
        hover: if shown {
            "Hide the stock in the viewport."
        } else {
            "Show the stock box in the viewport."
        },
    };
    let out = resource_row(ui, "Stock", &value, selected, None, Some(&row_eye));
    if out.eye_clicked {
        events.push(AppEvent::View(ViewAction::SetStockDisplay(door)));
    }
    if out
        .row
        .on_hover_text("Stock dimensions and material")
        .clicked()
    {
        events.push(AppEvent::Ui(UiCommand::Select(Selection::Stock)));
    }
}

/// The Machine row. It is the only entry point to the Machine Setup panel —
/// preset, feeds, kinematics and the GRBL `$$` import.
fn draw_machine_row(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    let name = state.session().machine().name.as_str();
    let selected = *state.focus() == Selection::Machine;
    let row = resource_row(ui, "Machine", name, selected, None, None).row;
    if row.on_hover_text("Machine, feeds and kinematics").clicked() {
        events.push(AppEvent::Ui(UiCommand::Select(Selection::Machine)));
    }
}

/// The Models row, with its list nested under it while a model is selected.
///
/// Selection IS the disclosure state. The row therefore needs no stored
/// open flag, and opening the list and opening the editor are one click.
fn draw_models_row(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    let models = state.session().models();
    let open = matches!(*state.focus(), Selection::Model(_));

    let value = if models.is_empty() {
        "none".to_owned()
    } else {
        models.len().to_string()
    };
    // Stage 6 P2: the eye of the row is the `model` overlay row. It shows
    // or hides every model at once; the eye of each model stays below.
    let model_row = registry::row(MODEL_ROW);
    let shown = model_row.is_some_and(|r| (r.get)(state));
    let refusal = if shown {
        None
    } else {
        model_row.and_then(|r| r.precondition(state).reason().map(str::to_owned))
    };
    let row_eye = RowEye {
        shown,
        refusal,
        hover: if shown {
            "Hide the models in the viewport."
        } else {
            "Show the models in the viewport."
        },
    };
    // An empty list has no tree: a click on the row opens the file dialog.
    let tree = (!models.is_empty()).then_some(open);
    let out = resource_row(ui, "Models", &value, open, tree, Some(&row_eye));
    if out.eye_clicked {
        events.push(AppEvent::View(ViewAction::ToggleOverlay(MODEL_ROW)));
    }
    let row = out.row;
    if row.on_hover_text("The project's models").clicked() {
        // A second click on an open row closes it, which is what a
        // disclosure does.
        if open {
            events.push(AppEvent::Ui(UiCommand::Select(Selection::None)));
        } else if let Some(first) = models.first() {
            events.push(AppEvent::Ui(UiCommand::Select(Selection::Model(first.id))));
        } else {
            import_model_from_disk(events);
        }
    }

    // Ruling L9: an empty list has no tree to open, so its "+" line shows
    // at once. It is the first act of a new project.
    if !open && !models.is_empty() {
        return;
    }
    ui.indent("setup_rail_models", |ui| {
        for (index, model) in models.iter().enumerate() {
            let mid = model.id;
            let selected = *state.focus() == Selection::Model(mid);
            let row_id = format!("rail.setup.models.{index}");
            let response = list_row(ui, &row_id, selected, &model.name, |ui| {
                // P4.D: the eye shows or hides the model in the viewport
                // (its mesh and its drawing). A view choice only.
                model_eye(ui, &row_id, state, model.id, events);
            });
            if response.clicked() {
                events.push(AppEvent::Ui(UiCommand::Select(Selection::Model(mid))));
            }
            // Stage 2 P4: no Rename and no Duplicate. The core has no
            // command for them (ruling R-B).
            RowMenu::new(row_id)
                .section(vec![RowMenuItem::new(
                    "Reload from disk",
                    AppEvent::ReloadModel(mid),
                )])
                .delete("Delete", AppEvent::RemoveModel(mid))
                .attach(ui, &response, events);
        }
        // Stage 4 P1: the last line of the open tree (and the only line
        // of an empty list) imports a model.
        if add_line(ui, "rail.setup.models.import", "+ Import model").clicked() {
            import_model_from_disk(events);
        }
    });
}

/// The registry row of the eye of the Models row.
const MODEL_ROW: &str = "model";

/// The eye of one model row (geometry selection P4.D): a click shows or
/// hides the model in the viewport, through `UiCommand::SetModelVisibility`.
/// It records as `<row_id>.eye`.
fn model_eye(
    ui: &mut egui::Ui,
    row_id: &str,
    state: &AppState,
    model_id: rs_cam_core::ids::ModelId,
    events: &mut Vec<AppEvent>,
) {
    let visible = state.overlays.model_visibility.is_visible(model_id);
    let hover = if visible {
        "Hide this model in the viewport: its mesh and its drawing. \
         Generation and the simulation do not change."
    } else {
        "Show this model in the viewport again."
    };
    if eye(ui, &format!("{row_id}.eye"), visible, hover).clicked() {
        events.push(AppEvent::Ui(UiCommand::SetModelVisibility(
            crate::ui_command::SetModelVisibilityArgs {
                model_id,
                visible: !visible,
            },
        )));
    }
}

/// Prompt for a model file using the File menu's accepted extensions and
/// classification.
///
/// F218: the dialog runs off the frame. The pick goes through
/// `AfterPick::ImportModel`, which classifies the path with
/// `model_import_event`, the File menu import route.
pub(in crate::ui) fn import_model_from_disk(events: &mut Vec<AppEvent>) {
    events.push(
        crate::app::file_dialog::FileDialogRequest::pick_file()
            .filter("Model Files", MODEL_FILE_EXTENSIONS)
            .event(crate::app::file_dialog::AfterPick::ImportModel),
    );
}

/// The Tools row — the Tool Library's new home (ruling R29).
///
/// The nested list holds the tools and appears while a tool is selected.
/// Each tool row carries Rename, Duplicate and Delete in its row menu. The
/// last line of the open tree, "+ Add tool", holds the add routes and the
/// library manager (Stage 4 P1).
fn draw_tools_row(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    let open = matches!(*state.focus(), Selection::Tool(_));
    let count = state.session().tools().len();

    let value = if count == 0 {
        "none".to_owned()
    } else {
        count.to_string()
    };
    // An empty list has no tree: a click on the row opens the library.
    let tree = (count > 0).then_some(open);
    let row = resource_row(ui, "Tools", &value, open, tree, None).row;
    if row.on_hover_text("The tool library").clicked() {
        if open {
            events.push(AppEvent::Ui(UiCommand::Select(Selection::None)));
        } else if let Some(first) = state.session().tools().first() {
            events.push(AppEvent::Ui(UiCommand::Select(Selection::Tool(first.id))));
        } else {
            events.push(empty_tools_row_event());
        }
    }

    // Ruling L9: an empty list shows its "+" line at once.
    if !open && count > 0 {
        return;
    }
    ui.indent("setup_rail_tools", |ui| {
        for (index, tool) in state.session().tools().iter().enumerate() {
            let selected = *state.focus() == Selection::Tool(tool.id);
            let row_id = format!("rail.setup.tools.{index}");
            let response = list_row(ui, &row_id, selected, &tool.label(), |_| {});
            if response.clicked() {
                events.push(AppEvent::Ui(UiCommand::Select(Selection::Tool(tool.id))));
            }
            RowMenu::new(row_id)
                .rename(Some(AppEvent::RenameRow(Selection::Tool(tool.id))))
                .duplicate(Some(AppEvent::DuplicateTool(tool.id)))
                .delete("Delete", AppEvent::RemoveTool(tool.id))
                .attach(ui, &response, events);
        }
        add_tool_line(ui, events);
    });
}

/// The "+ Add tool" line, the last line of the open Tools tree. It records
/// as `rail.setup.tools.add`, through the same `automation::menu_button`
/// door as the "+ Add toolpath" button of the Toolpaths rail. The menu
/// holds each tool type, the "From library" submenu and "Manage library…".
fn add_tool_line(ui: &mut egui::Ui, events: &mut Vec<AppEvent>) {
    let _scope = automation::Scope::enter(ui.ctx(), "rail.setup.tools");
    automation::menu_button(ui, "add", WidgetKind::Menu, "+ Add tool", |ui| {
        for &tt in crate::state::job::ToolType::ALL {
            if ui
                .button(tt.label())
                .recorded(WidgetKind::MenuItem, tt.label())
                .clicked()
            {
                events.push(AppEvent::AddTool(tt));
                ui.close();
            }
        }
        let libraries = rs_cam_core::io::tool_library::list_libraries();
        if !libraries.is_empty() {
            ui.separator();
            automation::menu_button(ui, "", WidgetKind::Menu, "From library", |ui| {
                for lib in &libraries {
                    automation::menu_button(ui, "", WidgetKind::Menu, lib, |ui| {
                        match rs_cam_core::io::tool_library::load_library(lib) {
                            Ok(catalog) if catalog.tools.is_empty() => {
                                ui.label("(empty)");
                            }
                            Ok(catalog) => {
                                for tool in &catalog.tools {
                                    let label = tool.label();
                                    if ui
                                        .button(&label)
                                        .recorded(WidgetKind::MenuItem, &label)
                                        .clicked()
                                    {
                                        events.push(AppEvent::AddToolFromLibrary(Box::new(
                                            tool.clone(),
                                        )));
                                        ui.close();
                                    }
                                }
                            }
                            Err(e) => {
                                ui.label(format!("load error: {e}"));
                            }
                        }
                    });
                }
            });
        }
        ui.separator();
        if ui
            .button("Manage library…")
            .recorded(WidgetKind::MenuItem, "Manage library…")
            .on_hover_text("Browse, edit, and organise the reusable tool catalogs.")
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::OpenToolLibrary(NoArgs)));
            ui.close();
        }
    });
}

/// One row of a nested resource list (a model or a tool), at
/// [`tokens::ROW_DENSE`]: `leading · label`, then a free square at the right
/// end for the "…" button of its [`RowMenu`].
///
/// The row's click sense is registered through `UiBuilder::sense`, so a
/// widget of `leading` (the model eye) keeps its own clicks. The row records
/// as `row_id`.
fn list_row(
    ui: &mut egui::Ui,
    row_id: &str,
    selected: bool,
    label: &str,
    leading: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let response = ui
        .scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
            let fill = if selected {
                tokens::ACCENT_QUIET
            } else if ui.response().hovered() {
                tokens::hover_lift(tokens::SURFACE_BASE)
            } else {
                tokens::SURFACE_BASE
            };
            egui::Frame::default()
                .fill(fill)
                .corner_radius(tokens::RADIUS_SM)
                .inner_margin(egui::Margin::symmetric(tokens::SPACE_2 as i8, 0))
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.set_min_width(width);
                    ui.horizontal(|ui| {
                        ui.set_min_height(tokens::ROW_DENSE);
                        leading(ui);
                        // The square at the right end stays free for the
                        // row menu button.
                        let text_width = (ui.available_width() - tokens::ROW_DENSE).max(0.0);
                        ui.allocate_ui(egui::vec2(text_width, tokens::ROW_DENSE), |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(label).color(tokens::TEXT_STRONG),
                                )
                                .truncate()
                                .selectable(false),
                            );
                        });
                    });
                });
        })
        .response;
    automation::record_as(ui, row_id, WidgetKind::Row, &response, label, None);
    response
}

/// The row menu of one setup, on the Setup rail card and on the Toolpaths
/// rail header (Stage 2 P4). The two rows offer the same items:
///
/// 1. "Generate setup": generate every enabled operation in this setup.
///    `busy` is the reason the item is disabled (a plan runs), or `None`.
/// 2. Rename.
/// 3. "Delete setup…" (it asks first), when `can_delete`: the last setup
///    has no Delete. The core has no setup duplicate (ruling R-B).
pub(crate) fn setup_row_menu<'a>(
    scope: String,
    setup_id: rs_cam_core::ids::SetupId,
    can_delete: bool,
    busy: Option<&'a str>,
) -> RowMenu<'a> {
    let generate = RowMenuItem::new("Generate setup", AppEvent::GenerateSetupOnly(setup_id))
        .enabled(busy.is_none())
        .hover(busy.unwrap_or(
            "Generate every enabled operation in THIS setup. The setups \
             above it are simulated as they stand, not regenerated.",
        ));
    let menu = RowMenu::new(scope)
        .section(vec![generate])
        .rename(Some(AppEvent::RenameRow(Selection::Setup(setup_id))));
    if can_delete {
        menu.delete(
            "Delete setup\u{2026}",
            AppEvent::RequestRemoveSetup(setup_id),
        )
    } else {
        menu
    }
}

/// The empty Tools row opens the same library surface as the
/// "Manage library…" item of "+ Add tool".
fn empty_tools_row_event() -> AppEvent {
    AppEvent::Ui(UiCommand::OpenToolLibrary(NoArgs))
}

/// The eye at the right end of a resource row (Stage 6 P2).
struct RowEye {
    /// The object draws.
    shown: bool,
    /// Why the object cannot show now (the registry row's own reason).
    /// The eye is disabled while it stands; a shown eye has none.
    refusal: Option<String>,
    /// What a click does.
    hover: &'static str,
}

/// What one resource row gives back: the row and a click on its eye.
struct ResourceRowOut {
    row: egui::Response,
    eye_clicked: bool,
}

/// One resource row: `label · value · eye · mark`, at [`tokens::ROW_DENSE`].
/// A row with a [`RowEye`] draws it left of the mark square and records it
/// as `rail.setup.<label slug>.eye`.
///
/// `tree` is `Some(open)` for a row with a tree (Models, Tools): the row
/// draws a turning triangle in the mark square and records its open state.
/// The selection is the only disclosure state, so `open` comes from the
/// focus. A row without a tree (Stock, Machine) leaves the square empty,
/// so the eyes of the rows stay in one column.
///
/// The row carries NO card frame. A card says "this is an object you read";
/// a resource row says "this opens somewhere else".
///
/// The row's own click sense is registered through `UiBuilder::sense`, which
/// egui places BELOW the senses of the widgets inside it. The eye therefore
/// receives its own clicks and the row receives the rest.
fn resource_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    selected: bool,
    tree: Option<bool>,
    row_eye: Option<&RowEye>,
) -> ResourceRowOut {
    // UI flow review Stage 0: the row records as `rail.setup.<label slug>`.
    let row_id = format!("rail.setup.{}", automation::slug(label));
    let mut eye_clicked = false;
    let response = ui
        .scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
            let fill = if selected {
                tokens::ACCENT_QUIET
            } else if ui.response().hovered() {
                tokens::hover_lift(tokens::SURFACE_BASE)
            } else {
                tokens::SURFACE_BASE
            };
            egui::Frame::default()
                .fill(fill)
                .corner_radius(tokens::RADIUS_SM)
                .inner_margin(egui::Margin::symmetric(tokens::SPACE_2 as i8, 0))
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.set_min_width(width);
                    ui.spacing_mut().interact_size.y = tokens::ROW_DENSE;
                    ui.horizontal(|ui| {
                        ui.set_min_height(tokens::ROW_DENSE);
                        ui.allocate_ui(egui::vec2(LABEL_COLUMN, tokens::ROW_DENSE), |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(label).color(tokens::TEXT_MUTED),
                                )
                                .selectable(false),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            tree_mark(ui, tree);
                            if let Some(row_eye) = row_eye {
                                let eye_id = format!("{row_id}.eye");
                                let enabled = row_eye.refusal.is_none();
                                let response = ui
                                    .add_enabled_ui(enabled, |ui| {
                                        eye(ui, &eye_id, row_eye.shown, row_eye.hover)
                                    })
                                    .inner;
                                let response = match &row_eye.refusal {
                                    Some(reason) => response.on_disabled_hover_text(reason),
                                    None => response,
                                };
                                eye_clicked = response.clicked();
                            }
                            // The value reads from the label column
                            // rightwards and truncates, so a long
                            // machine name cannot grow the row.
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(value).color(tokens::TEXT_STRONG),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                },
                            );
                        });
                    });
                });
        })
        .response;
    automation::record_as(ui, &row_id, WidgetKind::Row, &response, label, tree);
    ResourceRowOut {
        row: response,
        eye_clicked,
    }
}

/// The mark square at the right end of a resource row. A row with a tree
/// paints the egui disclosure triangle: it points right while the tree is
/// closed and down while it is open. A row without a tree paints nothing.
/// The square is the egui icon width, so no size is typed here.
fn tree_mark(ui: &mut egui::Ui, tree: Option<bool>) {
    let side = ui.spacing().icon_width;
    let (_, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    if let Some(open) = tree {
        let openness = if open { 1.0 } else { 0.0 };
        egui::collapsing_header::paint_default_icon(ui, openness, &response);
    }
}

// ── the setup cards ──────────────────────────────────────────────────

/// One setup card: `dot · name · orientation`, at ONE fixed height.
///
/// The dot is the setup's generation state, the figure DC2 removed from the
/// Toolpaths panel's per-setup header. The operator ruled that the `2/3`
/// fraction "means nothing obvious" and asked for indicators on cards, so
/// the count is on hover and the card carries the Role.
fn draw_setup_card(
    ui: &mut egui::Ui,
    index: usize,
    setup: &SetupData,
    state: &AppState,
    events: &mut Vec<AppEvent>,
) {
    let setup_id = setup.id;
    let is_selected = *state.focus() == Selection::Setup(setup_id);

    // F2.2 — `is_current()`, not `ComputeStatus::Done`. An edited operation
    // keeps `Done`, so a header that read `n/n` disagreed with a card that
    // said STALE about the same operation.
    let total = setup.toolpath_indices().len();
    let ready = setup
        .toolpath_indices()
        .iter()
        .filter(|&&idx| {
            crate::state::freshness::freshness_at(state.session(), &state.gui, idx)
                .is_some_and(|f| f.is_current())
        })
        .count();
    let (role, state_line) = match (total, ready) {
        (0, _) => (Role::Unknown, "No operations".to_owned()),
        (t, 0) => (Role::Unknown, format!("0 of {t} operations current")),
        (t, r) if r == t => (Role::Ok, format!("All {t} operations current")),
        (t, r) => (Role::Caution, format!("{r} of {t} operations current")),
    };

    let orient = if setup.z_rotation == rs_cam_core::compute::transform::ZRotation::Deg0 {
        setup.face_up.label().to_owned()
    } else {
        format!("{} +{}", setup.face_up.label(), setup.z_rotation.label())
    };

    let detail = setup_detail(setup, state, &state_line, &orient);
    let name = state.session().setup_label(setup_id);

    let response = ui
        .scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
            let hovered = ui.response().hovered();
            Card::new()
                .selected(is_selected)
                .hovered(hovered)
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.set_min_width(width);
                    ui.horizontal(|ui| {
                        ui.set_min_height(tokens::ROW_DENSE);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // The free width for the row menu button. The
                            // button square is the card height: `ROW_DENSE +
                            // 2 × SPACE_3` (the `Card` inner margin) plus two
                            // 1-point strokes. The content ends one margin and
                            // one stroke inside that edge, so the slot is
                            // `ROW_DENSE + SPACE_3`; `SPACE_1` covers the stroke.
                            ui.add_space(tokens::ROW_DENSE + tokens::SPACE_3 + tokens::SPACE_1);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&orient)
                                        .small()
                                        .color(tokens::TEXT_MUTED),
                                )
                                .selectable(false),
                            );
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    state_dot(ui, role);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&name).color(tokens::TEXT_STRONG),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                },
                            );
                        });
                    });
                });
        })
        .response;

    automation::record_as(
        ui,
        &format!("rail.setup.setup.{index}"),
        WidgetKind::Row,
        &response,
        &name,
        None,
    );
    let response = response.on_hover_text(detail);
    if response.clicked() {
        events.push(AppEvent::Ui(UiCommand::Select(Selection::Setup(setup_id))));
    }
    // The controller refuses "Generate setup" while a plan runs; this rail
    // has no plan state, so the item stays enabled here.
    let can_delete = state.session().list_setups().len() > 1;
    setup_row_menu(
        format!("rail.setup.setup.{index}"),
        setup_id,
        can_delete,
        None,
    )
    .attach(ui, &response, events);
}

/// The lines that used to sit on the card and made one card taller than
/// another. They are hover text now (Rule D).
fn setup_detail(setup: &SetupData, state: &AppState, state_line: &str, orient: &str) -> String {
    let datum = match &setup.datum.xy_method {
        XYDatum::CornerProbe(c) => format!("Corner ({})", c.label()),
        XYDatum::CenterOfStock => "Center".to_owned(),
        XYDatum::AlignmentPins => "Pins".to_owned(),
        XYDatum::Manual => "Manual".to_owned(),
    };
    let obstacles = setup.obstacles.len();
    let pins = state.session().stock_config().alignment_pins.len();

    let mut detail = format!("{state_line}\nOrientation: {orient}\nXY datum: {datum}");
    if obstacles == 0 && pins == 0 {
        detail.push_str("\nNo workholding");
    } else {
        detail.push_str(&format!("\nObstacles {obstacles} · Pins {pins}"));
    }
    if setup.face_up != FaceUp::Top {
        detail.push('\n');
        detail.push_str(setup.face_up.flip_instruction());
    }
    // The fresh-stock note for every setup after the first. A full italic
    // line on every Setup-2+ card forever was warning-as-wallpaper.
    if state.session().list_setups().first().map(|s| s.id) != Some(setup.id) {
        detail.push_str(
            "\nThis setup's simulation starts from uncut stock — material removed \
             by prior setups is not reflected.",
        );
    }
    detail
}

/// Paint the state dot.
///
/// §2.6 rule 3 says colour is never the only channel, so every caller also
/// writes the same state as words into the row's hover text.
fn state_dot(ui: &mut egui::Ui, role: Role) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(DOT_SLOT, tokens::ROW_DENSE),
        egui::Sense::hover(),
    );
    ui.painter()
        .circle_filled(rect.center(), DOT_RADIUS, role.text());
}

/// Determine the active setup from the current selection.
fn active_setup(state: &AppState) -> Option<&SetupData> {
    let setups = state.session().list_setups();
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: Selection::Setup, Selection::Obstacle, Selection::Toolpath)"
    )]
    let setup_id = match state.focus() {
        Selection::Setup(id) => Some(*id),
        Selection::Obstacle(id, _) => Some(*id),
        Selection::Toolpath(tp_id) => state
            .session()
            .setup_of_toolpath_id(*tp_id)
            .and_then(|idx| setups.get(idx))
            .map(|s| s.id),
        _ => None,
    };
    if let Some(sid) = setup_id {
        setups.iter().find(|s| s.id == sid)
    } else {
        setups.first()
    }
}

#[cfg(test)]
mod tests {
    use super::{AppEvent, empty_tools_row_event};
    use crate::ui_command::UiCommand;
    use std::path::{Path, PathBuf};

    #[test]
    fn empty_models_route_accepts_uppercase_extensions() {
        assert!(matches!(
            // F218: the pick of the empty Models row runs this classifier
            // (`AfterPick::ImportModel`).
            crate::ui::model_import_event(PathBuf::from("relief.STP")),
            Some(AppEvent::ImportStep(path)) if path.as_path() == Path::new("relief.STP")
        ));
    }

    /// A thickness that is not set prints as a dash, in the place where
    /// the frame permutation puts it. It never prints as "0".
    #[test]
    fn an_unset_stock_thickness_is_a_dash_not_zero() {
        use rs_cam_core::compute::transform::FaceUp;
        assert_eq!(
            super::stock_size_text((100.0, 100.0, f64::NAN)),
            "100 × 100 × \u{2014} mm"
        );
        // A setup with the front face up puts the thickness on the depth.
        let (w, d, h) = FaceUp::Front.effective_stock(100.0, 50.0, f64::NAN);
        assert_eq!(super::stock_size_text((w, d, h)), "100 × \u{2014} × 50 mm");
        // A set thickness prints as a number.
        assert_eq!(
            super::stock_size_text((50.0, 50.0, 20.0)),
            "50 × 50 × 20 mm"
        );
    }

    #[test]
    fn empty_tools_route_opens_the_tool_library() {
        assert!(matches!(
            empty_tools_row_event(),
            AppEvent::Ui(UiCommand::OpenToolLibrary(_))
        ));
    }
}
