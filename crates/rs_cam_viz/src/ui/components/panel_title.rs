//! `PanelTitle` — the title of a Setup-side inspector panel (GUI fix plan
//! Stage 5 P5).
//!
//! Each panel drew its title with a raw `ui.heading(..)` and a separator.
//! This kit part is the one door: one call paints the title in the
//! `TextStyle::Heading` rung in `TEXT_STRONG`, then the separator.
//!
//! - The title takes ONE line. A long title (a model or a tool name)
//!   truncates with an ellipsis, so it does not widen the panel. The hover
//!   gives the whole text.
//! - The title records no automation widget (lead ruling L16): a title is
//!   no control, the wire has no label kind, and a record of another kind
//!   would mislead a `get_ui_widgets` filter.

use crate::ui::tokens;

/// The title of an inspector panel. See the module doc.
#[must_use]
pub struct PanelTitle {
    text: String,
}

impl PanelTitle {
    /// A title that reads `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    /// Paint the title and the separator under it. Returns the response of
    /// the title text.
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui.add(
            egui::Label::new(
                egui::RichText::new(&self.text)
                    .heading()
                    .color(tokens::TEXT_STRONG),
            )
            .truncate(),
        );
        ui.separator();
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The painted text galleys of one frame.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn galleys(out: &egui::FullOutput) -> Vec<(egui::Pos2, std::sync::Arc<egui::Galley>)> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some((t.pos, std::sync::Arc::clone(&t.galley))),
                _ => None,
            })
            .collect()
    }

    /// Draw `title` in a column `width` points wide. Returns the frame and
    /// the rect of the title response.
    fn draw(title: &str, width: f32) -> (egui::FullOutput, egui::Rect) {
        let ctx = egui::Context::default();
        tokens::apply(&ctx);
        tokens::apply_fonts(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let mut out = ctx.run_ui(input, |ui| {
            let _ = ui.allocate_ui(egui::vec2(width, 200.0), |ui| {
                ui.set_max_width(width);
                rect.set(PanelTitle::new(title).show(ui).rect);
            });
        });
        out.textures_delta.clear();
        (out, rect.get())
    }

    /// The title text paints whole on one line.
    #[test]
    fn a_panel_title_paints_its_text_p5() {
        let (out, _) = draw("Stock", 240.0);
        let painted = galleys(&out);
        assert!(
            painted
                .iter()
                .any(|(_, g)| g.job.text == "Stock" && !g.elided && g.rows.len() == 1),
            "the title \"Stock\" paints on one line"
        );
    }

    /// A long title (a model name) stays inside the given width: one line,
    /// truncated with an ellipsis.
    #[test]
    fn a_long_panel_title_stays_inside_the_width_p5() {
        const WIDTH: f32 = 240.0;
        let long = "A very long model name from a CAD export with a revision tag rev 12 final";
        let (out, rect) = draw(long, WIDTH);
        let painted = galleys(&out);
        let found = painted.iter().find(|(_, g)| g.job.text == long);
        assert!(found.is_some(), "the long title paints");
        let Some((pos, galley)) = found else {
            return;
        };
        assert_eq!(galley.rows.len(), 1, "the long title takes one line");
        assert!(galley.elided, "the long title truncates");
        assert!(
            pos.x + galley.rect.width() <= WIDTH + 0.5,
            "the painted title ends inside {WIDTH} points: {}",
            pos.x + galley.rect.width()
        );
        assert!(
            rect.right() <= WIDTH + 0.5,
            "the title response ends inside {WIDTH} points: {}",
            rect.right()
        );
    }
}
