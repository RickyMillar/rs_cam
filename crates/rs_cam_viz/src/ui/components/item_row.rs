//! `ItemRow` — THE list row of one object: a rail row, a setup list row, a
//! checklist row (GUI fix plan Stage 5 P6, `STAGE5_P6_DESIGN.md` §2.1).
//!
//! The row is `lead · name · trailing`, at [`tokens::ROW_DENSE`], with an
//! optional muted summary line under the name. The square at the right end
//! stays free for the "…" button of the caller's [`RowMenu`], unless the
//! caller turns it off with [`ItemRow::menu_room`].
//!
//! The row's click sense is registered through `UiBuilder::sense`, so a
//! widget of the lead (a toggle, the model eye) keeps its own clicks.
//!
//! Automation: the row records `WidgetKind::Row` at its id. A toggle lead
//! records `WidgetKind::Field` at `<id>.enabled`. The caller builds the id
//! from the ENTITY id, never from a list index (lead ruling L17).
//!
//! [`RowMenu`]: crate::ui::components::RowMenu

use crate::ui::automation::{self, WidgetKind};
use crate::ui::tokens;

/// The control at the start of a row.
pub enum Lead<'a> {
    /// No lead.
    None,
    /// A checkbox with no text. It records `WidgetKind::Field` at
    /// `<id>.enabled` and shows `hover`.
    Toggle { on: bool, hover: &'a str },
    /// A filled dot in `color` (a palette mark). It records nothing.
    Dot(egui::Color32),
    /// A caller widget (the rail model eye). It keeps its own clicks.
    Custom(Box<dyn FnOnce(&mut egui::Ui) + 'a>),
}

/// The part of a row between the name and the menu square.
enum Trailing<'a> {
    None,
    /// A muted text and its hover. The text keeps its galley width.
    Text(&'a str, &'a str),
    /// A caller area of the given width.
    Ui(f32, Box<dyn FnOnce(&mut egui::Ui) + 'a>),
}

/// One list row. See the module doc.
#[must_use]
pub struct ItemRow<'a> {
    id: &'a str,
    name: &'a str,
    lead: Lead<'a>,
    selected: bool,
    name_hover: Option<&'a str>,
    trailing: Trailing<'a>,
    summary: Option<&'a str>,
    menu_room: bool,
    click_toggles: bool,
}

/// What a click on the row did this frame.
pub struct ItemRowResponse {
    /// The whole row. Attach `RowMenu::new(id)` to it.
    pub row: egui::Response,
    /// The new toggle state, when it changed this frame.
    pub toggled: Option<bool>,
    /// A click on the row, not on the lead. Always false for a
    /// [`ItemRow::click_toggles`] row.
    pub clicked: bool,
}

impl<'a> ItemRow<'a> {
    /// A row with no lead, not selected, with the menu square.
    pub fn new(id: &'a str, name: &'a str) -> Self {
        Self {
            id,
            name,
            lead: Lead::None,
            selected: false,
            name_hover: None,
            trailing: Trailing::None,
            summary: None,
            menu_room: true,
            click_toggles: false,
        }
    }

    pub fn lead(mut self, lead: Lead<'a>) -> Self {
        self.lead = lead;
        self
    }

    /// The selected row takes the `ACCENT_QUIET` fill.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The hover of the row.
    pub fn name_hover(mut self, hover: &'a str) -> Self {
        self.name_hover = Some(hover);
        self
    }

    /// A muted text after the name, with its own hover.
    pub fn trailing_text(mut self, text: &'a str, hover: &'a str) -> Self {
        self.trailing = Trailing::Text(text, hover);
        self
    }

    /// A caller area after the name, `width` wide.
    pub fn trailing_ui(mut self, width: f32, f: impl FnOnce(&mut egui::Ui) + 'a) -> Self {
        self.trailing = Trailing::Ui(width, Box::new(f));
        self
    }

    /// A second line under the name: one muted caption that truncates.
    pub fn summary(mut self, text: &'a str) -> Self {
        self.summary = Some(text);
        self
    }

    /// `false`: the row keeps no square for a row menu.
    pub fn menu_room(mut self, keep: bool) -> Self {
        self.menu_room = keep;
        self
    }

    /// A click on the row flips the toggle (a checklist row).
    pub fn click_toggles(mut self) -> Self {
        self.click_toggles = true;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> ItemRowResponse {
        let Self {
            id,
            name,
            lead,
            selected,
            name_hover,
            trailing,
            summary,
            menu_room,
            click_toggles,
        } = self;
        let menu = if menu_room { tokens::ROW_DENSE } else { 0.0 };
        let mut toggle_on = None;
        let mut toggled = None;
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
                        let mut name_left = ui.cursor().left();
                        ui.horizontal(|ui| {
                            ui.set_min_height(tokens::ROW_DENSE);
                            match lead {
                                Lead::None => {}
                                Lead::Toggle { on, hover } => {
                                    toggle_on = Some(on);
                                    let mut value = on;
                                    let check = ui
                                        .add(egui::Checkbox::without_text(&mut value))
                                        .on_hover_text(hover);
                                    automation::record_as(
                                        ui,
                                        &format!("{id}.enabled"),
                                        WidgetKind::Field,
                                        &check,
                                        name,
                                        None,
                                    );
                                    if check.changed() {
                                        toggled = Some(value);
                                    }
                                }
                                Lead::Dot(color) => {
                                    let _ = ui.add(
                                        egui::Label::new(
                                            egui::RichText::new("\u{25CF}").color(color),
                                        )
                                        .selectable(false),
                                    );
                                }
                                Lead::Custom(f) => f(ui),
                            }
                            name_left = ui.cursor().left();
                            let spacing = ui.spacing().item_spacing.x;
                            let trailing_width = match &trailing {
                                Trailing::None => 0.0,
                                Trailing::Text(text, _) => {
                                    trailing_galley(ui, text).size().x + spacing
                                }
                                Trailing::Ui(w, _) => *w + spacing,
                            };
                            // The name truncates first: the trailing part and
                            // the menu square keep their width.
                            let text_width =
                                (ui.available_width() - trailing_width - menu).max(0.0);
                            ui.allocate_ui(egui::vec2(text_width, tokens::ROW_DENSE), |ui| {
                                if !matches!(trailing, Trailing::None) {
                                    // The trailing part sits at the right end.
                                    ui.set_min_width(text_width);
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(name).color(tokens::TEXT_STRONG),
                                    )
                                    .truncate()
                                    .selectable(false),
                                );
                            });
                            match trailing {
                                Trailing::None => {}
                                Trailing::Text(text, hover) => {
                                    let galley = trailing_galley(ui, text);
                                    let _ = ui
                                        .add(egui::Label::new(galley).selectable(false))
                                        .on_hover_text(hover);
                                }
                                Trailing::Ui(w, f) => {
                                    let _ = ui.allocate_ui(egui::vec2(w, tokens::ROW_DENSE), f);
                                }
                            }
                        });
                        if let Some(summary) = summary {
                            ui.horizontal(|ui| {
                                let indent = (name_left - ui.cursor().left()).max(0.0);
                                ui.add_space(indent);
                                let summary_width = (ui.available_width() - menu).max(0.0);
                                ui.allocate_ui(
                                    egui::vec2(summary_width, tokens::ROW_DENSE),
                                    |ui| {
                                        // The elided label shows the full
                                        // text on hover.
                                        ui.add(
                                            egui::Label::new(super::text::caption(summary))
                                                .truncate()
                                                .selectable(false),
                                        );
                                    },
                                );
                            });
                        }
                    });
            })
            .response;
        let row = match name_hover {
            Some(hover) => response.on_hover_text(hover),
            None => response,
        };
        automation::record_as(ui, id, WidgetKind::Row, &row, name, None);
        let mut clicked = row.clicked();
        if click_toggles {
            if clicked && toggled.is_none() {
                toggled = toggle_on.map(|on| !on);
            }
            clicked = false;
        }
        ItemRowResponse {
            row,
            toggled,
            clicked,
        }
    }
}

/// The galley of a trailing text: muted, one line.
fn trailing_galley(ui: &egui::Ui, text: &str) -> std::sync::Arc<egui::Galley> {
    egui::WidgetText::from(egui::RichText::new(text).color(tokens::TEXT_MUTED)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    )
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        tokens::apply(&ctx);
        tokens::apply_fonts(&ctx);
        let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
        warmup.textures_delta.clear();
        ctx
    }

    /// The row records its id as a Row and its toggle at `<id>.enabled` as
    /// a Field, both with the name as the label.
    #[test]
    fn an_item_row_records_its_row_and_its_toggle_p6() {
        let ctx = ctx();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_max_width(300.0);
            let _ = ItemRow::new("t.9", "Clamp")
                .lead(Lead::Toggle {
                    on: true,
                    hover: "On: the row is on.",
                })
                .show(ui);
        });
        out.textures_delta.clear();
        let snap = automation::snapshot(&ctx);
        let row = snap.widgets.get("t.9").unwrap();
        assert_eq!(row.kind, WidgetKind::Row);
        assert_eq!(row.label, "Clamp");
        let toggle = snap.widgets.get("t.9.enabled").unwrap();
        assert_eq!(toggle.kind, WidgetKind::Field);
        assert_eq!(toggle.label, "Clamp");
    }

    /// A long name truncates before the menu square, and the row does not
    /// grow past the available width, at the rail width and at the
    /// inspector width.
    #[test]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn an_item_row_keeps_the_menu_square_free_p6() {
        let name = "n".repeat(200);
        for width in [240.0_f32, 340.0] {
            let ctx = ctx();
            let mut row_rect = egui::Rect::NOTHING;
            let mut available = 0.0_f32;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(width);
                available = ui.available_width();
                let resp = ItemRow::new("t.long", &name)
                    .lead(Lead::Toggle {
                        on: false,
                        hover: "On.",
                    })
                    .summary(&name)
                    .show(ui);
                row_rect = resp.row.rect;
            });
            let texts: Vec<egui::Rect> = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text.starts_with("nnn") => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .collect();
            out.textures_delta.clear();
            assert_eq!(texts.len(), 2, "the name and the summary paint at {width}");
            assert!(
                row_rect.width() <= available + 0.5,
                "the row is {} wide of {available} at {width}",
                row_rect.width()
            );
            for text in texts {
                assert!(
                    text.right() <= row_rect.right() - tokens::ROW_DENSE + 0.5,
                    "a text ends at {} and the menu square starts at {} at {width}",
                    text.right(),
                    row_rect.right() - tokens::ROW_DENSE
                );
            }
        }
    }
}
