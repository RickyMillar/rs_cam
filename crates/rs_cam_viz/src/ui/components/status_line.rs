//! `StatusLine` — the status line of an inspector header (W2b, W6).
//!
//! One line, from the right edge: the one button, the notes counter
//! ([`NotesCounter`]), then a faint meta text (the move count), then the
//! status line. One rule (Stage 5 P1, F07):
//!
//! - The status line has priority over the meta text.
//! - The meta text draws only when the whole status line and the meta text
//!   both fit.
//! - The status line truncates at the end. Its hover holds the full line,
//!   then the details.
//!
//! The line never grows the panel (FR-2 F22).

use crate::ui::components::{Button, NotesCounter, Notice};
use crate::ui::tokens;

/// The status line. See the module doc.
#[must_use]
pub struct StatusLine<'a> {
    line: &'a str,
    color: egui::Color32,
    hover: String,
    meta: Option<(String, String)>,
    button: Option<Button>,
    notes: &'a [Notice],
}

impl<'a> StatusLine<'a> {
    /// A status `line` in `color`. `hover` starts with the full line, then
    /// the details.
    pub fn new(line: &'a str, color: egui::Color32, hover: impl Into<String>) -> Self {
        Self {
            line,
            color,
            hover: hover.into(),
            meta: None,
            button: None,
            notes: &[],
        }
    }

    /// The faint meta text and its hover. The meta text can drop out of
    /// the line, so the caller puts what it says in the line hover too.
    pub fn meta(mut self, meta: Option<(String, String)>) -> Self {
        self.meta = meta;
        self
    }

    /// The one button at the right edge.
    pub fn button(mut self, button: Option<Button>) -> Self {
        self.button = button;
        self
    }

    /// The notes of the counter (none draws no counter).
    pub fn notes(mut self, notes: &'a [Notice]) -> Self {
        self.notes = notes;
        self
    }

    /// Draw the line. True when the button was clicked.
    pub fn show(self, ui: &mut egui::Ui) -> bool {
        let Self {
            line,
            color,
            hover,
            meta,
            button,
            notes,
        } = self;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clicked = button.is_some_and(|button| ui.add(button).clicked());
                let _ = NotesCounter::new(notes).show(ui);
                if let Some((text, text_hover)) = meta {
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let line_width = ui
                        .painter()
                        .layout_no_wrap(line.to_owned(), font, color)
                        .size()
                        .x;
                    if small_width(ui, &text) + line_width <= ui.available_width() {
                        let _ = ui
                            .label(egui::RichText::new(text).small().color(tokens::TEXT_FAINT))
                            .on_hover_text(text_hover);
                    }
                }
                let rest = ui.available_width().max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(rest, tokens::ROW_DENSE),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_max_width(rest);
                        let label = egui::Label::new(egui::RichText::new(line).color(color))
                            .truncate()
                            .show_tooltip_when_elided(false);
                        let _ = ui.add(label).on_hover_text(hover);
                    },
                );
                clicked
            })
            .inner
        })
        .inner
    }
}

/// The width of one small label of `text`.
fn small_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Small.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, tokens::TEXT_FAINT)
        .size()
        .x
        + ui.spacing().item_spacing.x
}
