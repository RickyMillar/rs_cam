//! `NotesCounter` — the quiet count of the notes of a panel (W1, P2).
//!
//! A note is not a problem, so it takes no row on the panel. The counter is
//! a small quiet button: the detail glyph (`GLYPH_DETAIL`) and the count. A
//! click opens a popover with one entry per note face. Each face wraps at
//! the popover width and never truncates (M16); the hover of an entry gives
//! its detail. With no notes the counter draws nothing and takes no
//! space.

use crate::ui::{
    components::{Button, Notice},
    tokens,
};

/// The quiet count of a list of notes.
#[must_use]
pub struct NotesCounter<'a> {
    notes: &'a [Notice],
}

impl<'a> NotesCounter<'a> {
    pub fn new(notes: &'a [Notice]) -> Self {
        Self { notes }
    }

    /// The text of the button: the detail glyph and the count.
    #[must_use]
    pub fn text(count: usize) -> String {
        format!("{} {count}", tokens::GLYPH_DETAIL)
    }

    /// Draw the counter. `None` when there are no notes: nothing is drawn
    /// and no space is taken.
    pub fn show(self, ui: &mut egui::Ui) -> Option<egui::Response> {
        if self.notes.is_empty() {
            return None;
        }
        // The popover is no wider than the panel it opens from.
        let width = ui.available_width().max(tokens::LABEL_COL_WIDTH);
        let response = ui.add(Button::quiet(Self::text(self.notes.len())));
        let _ = egui::Popup::menu(&response).width(width).show(|ui| {
            ui.set_max_width(width);
            for note in self.notes {
                let line = ui.add(
                    egui::Label::new(
                        egui::RichText::new(&note.text)
                            .size(tokens::SIZE_BODY)
                            .color(tokens::TEXT_BODY),
                    )
                    .wrap_mode(egui::TextWrapMode::Wrap),
                );
                let hover = match note.detail.as_deref() {
                    Some(detail) if !detail.is_empty() => format!("{}\n\n{detail}", note.text),
                    _ => note.text.clone(),
                };
                let _ = line.on_hover_text(hover);
            }
        });
        Some(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::Role;

    /// The painted text runs of one frame, without the transparent copy of
    /// a `Button` label.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn texts_of(out: &egui::FullOutput) -> Vec<std::sync::Arc<egui::Galley>> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t)
                    if t.galley
                        .job
                        .sections
                        .iter()
                        .any(|s| s.format.color != egui::Color32::TRANSPARENT) =>
                {
                    Some(std::sync::Arc::clone(&t.galley))
                }
                _ => None,
            })
            .collect()
    }

    /// M16: a long note wraps in the popover; it does not truncate. The
    /// test opens the popover of a 340-point panel with a click, then reads
    /// the galley of the note: every word of the face paints, on more than
    /// one row, and no row is elided.
    #[test]
    fn a_note_wraps_not_truncates_m16() {
        const PANEL: f32 = 340.0;
        let words: Vec<String> = (0..40).map(|i| format!("w{i:02}")).collect();
        let text = words.join(" ");
        assert!(text.chars().count() >= 150, "non-vacuity: a long note");
        let notes = vec![Notice::new(Role::Info, text.clone())];
        let ctx = egui::Context::default();
        tokens::apply(&ctx);
        tokens::apply_fonts(&ctx);
        let input = |events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(PANEL, 600.0),
            )),
            events,
            ..egui::RawInput::default()
        };
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let run = |events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(input(events), |ui| {
                if let Some(r) = NotesCounter::new(&notes).show(ui) {
                    rect.set(r.rect);
                }
            });
            out.textures_delta.clear();
            out
        };
        let _ = run(Vec::new());
        let pos = rect.get().center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = run(vec![egui::Event::PointerMoved(pos), press(true)]);
        let _ = run(vec![press(false)]);
        let open = run(Vec::new());
        let galleys = texts_of(&open);
        let note = galleys.iter().find(|g| g.job.text == text);
        assert!(
            note.is_some(),
            "the click did not open the popover: {:?}",
            galleys.iter().map(|g| &g.job.text).collect::<Vec<_>>()
        );
        let Some(note) = note else { return };
        assert!(!note.elided, "the note truncates");
        assert!(note.rows.len() > 1, "the note paints on one row only");
        let painted: String = note
            .rows
            .iter()
            .flat_map(|r| r.glyphs.iter().map(|g| g.chr))
            .collect();
        let last = words.last().map_or("", String::as_str);
        assert!(
            painted.contains(last),
            "the last word {last:?} does not paint: {painted:?}"
        );
    }

    /// Draw a counter of `notes`; returns whether it drew, the painted
    /// text runs and the cursor movement.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn draw(notes: &[Notice]) -> (bool, Vec<String>, f32) {
        let ctx = egui::Context::default();
        tokens::apply(&ctx);
        tokens::apply_fonts(&ctx);
        let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
        warmup.textures_delta.clear();
        let mut drew = false;
        let mut moved = 0.0;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let before = ui.cursor().top();
            drew = NotesCounter::new(notes).show(ui).is_some();
            moved = ui.cursor().top() - before;
        });
        let texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                // A `Button` also lays out a transparent copy of its label.
                egui::epaint::Shape::Text(t)
                    if t.galley
                        .job
                        .sections
                        .iter()
                        .any(|s| s.format.color != egui::Color32::TRANSPARENT) =>
                {
                    Some(t.galley.job.text.clone())
                }
                _ => None,
            })
            .collect();
        out.textures_delta.clear();
        (drew, texts, moved)
    }

    /// W1: no notes, no counter: nothing painted and no space taken.
    #[test]
    fn no_notes_draw_nothing_w1() {
        let (drew, texts, moved) = draw(&[]);
        assert!(!drew);
        assert!(texts.is_empty(), "{texts:?}");
        assert!(moved.abs() < 0.01, "the counter took {moved} points");
    }

    /// W1: with notes, the counter paints the glyph and the count once,
    /// and the faces stay in the closed popover.
    #[test]
    fn notes_draw_the_glyph_and_the_count_w1() {
        let notes = vec![
            Notice::new(Role::Info, "Two faces are below the floor").detail("Why."),
            Notice::new(Role::Info, "The boundary is the model outline"),
        ];
        let (drew, texts, moved) = draw(&notes);
        assert!(drew);
        assert!(moved > 0.0, "non-vacuity: the counter takes a row");
        let want = NotesCounter::text(2);
        assert_eq!(texts.iter().filter(|t| **t == want).count(), 1, "{texts:?}");
        assert!(
            !texts.iter().any(|t| t.starts_with("Two faces")),
            "a face painted on the panel: {texts:?}"
        );
    }
}
