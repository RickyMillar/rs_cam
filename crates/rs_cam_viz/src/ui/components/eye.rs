//! THE eye: the one control that shows or hides an object in the viewport.
//!
//! GUI fix plan Stage 6 §2.2. Before this kit, three files painted their
//! own eye. The eye paints [`tokens::EYE_SHOWN`] or [`tokens::EYE_HIDDEN`]
//! and records a [`automation::WidgetKind::Button`] under the whole id
//! that the caller gives. The caller sends the command on `clicked()`;
//! the eye owns no state.
//!
//! The three faces:
//! - shown: the open eye in [`tokens::TEXT_BODY`];
//! - dim ([`eye_dim`]): the object may draw but does not draw now (a
//!   visible toolpath that is not selected while "Show all" is off). The
//!   open eye in [`tokens::TEXT_FAINT`];
//! - hidden: the crossed circle in [`tokens::TEXT_FAINT`].

use crate::ui::automation;
use crate::ui::tokens;

/// The face of an eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Shown,
    Dim,
    Hidden,
}

impl Face {
    /// The glyph, its colour and the automation label of the face.
    fn paint(self) -> (&'static str, egui::Color32, &'static str) {
        match self {
            Self::Shown => (tokens::EYE_SHOWN, tokens::TEXT_BODY, "Shown"),
            Self::Dim => (
                tokens::EYE_SHOWN,
                tokens::TEXT_FAINT,
                "Shown, not drawn now",
            ),
            Self::Hidden => (tokens::EYE_HIDDEN, tokens::TEXT_FAINT, "Hidden"),
        }
    }
}

/// Draw an eye under the whole automation id `id`. `shown` selects the
/// open eye or the crossed circle. `hover` tells what a click does.
pub fn eye(ui: &mut egui::Ui, id: &str, shown: bool, hover: &str) -> egui::Response {
    draw(
        ui,
        id,
        if shown { Face::Shown } else { Face::Hidden },
        hover,
    )
}

/// Draw the dim eye: the object may draw, but it does not draw now. A
/// click hides the object, the same as a click on a shown eye.
pub fn eye_dim(ui: &mut egui::Ui, id: &str, hover: &str) -> egui::Response {
    draw(ui, id, Face::Dim, hover)
}

fn draw(ui: &mut egui::Ui, id: &str, face: Face, hover: &str) -> egui::Response {
    let (glyph, colour, label) = face.paint();
    let size = egui::vec2(tokens::ROW_DENSE, tokens::ROW_DENSE);
    let button = egui::Button::new(egui::RichText::new(glyph).color(colour))
        .frame(false)
        .min_size(size);
    let response = ui.add(button).on_hover_text(hover);
    automation::record(ui, id, &response, label);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The painted text runs (text, colour) and the automation record of
    /// one frame that draws `add`.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn frame(
        add: impl FnMut(&mut egui::Ui),
    ) -> (
        Vec<(String, egui::Color32)>,
        automation::UiAutomationSnapshot,
    ) {
        let ctx = egui::Context::default();
        tokens::apply(&ctx);
        tokens::apply_fonts(&ctx);
        let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
        warmup.textures_delta.clear();
        automation::begin_frame(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), add);
        let texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => {
                    let colour = t
                        .galley
                        .job
                        .sections
                        .first()
                        .map_or(egui::Color32::TRANSPARENT, |s| s.format.color);
                    // A `Button` also lays out a transparent copy of its label.
                    (colour != egui::Color32::TRANSPARENT)
                        .then(|| (t.galley.job.text.clone(), colour))
                }
                _ => None,
            })
            .collect();
        out.textures_delta.clear();
        (texts, automation::snapshot(&ctx))
    }

    /// Stage 6 P1: shown and hidden paint different glyphs, the dim eye
    /// differs from the shown eye, and each eye records its id.
    #[test]
    fn the_eye_paints_three_faces_and_records_its_id_e6() {
        let (texts, snap) = frame(|ui| {
            let _ = eye(ui, "t.shown", true, "Hide it.");
            let _ = eye(ui, "t.hidden", false, "Show it.");
            let _ = eye_dim(ui, "t.dim", "Draws when selected.");
        });
        assert_eq!(texts.len(), 3, "{texts:?}");
        let [shown, hidden, dim] = texts.as_slice() else {
            return;
        };
        assert_eq!(shown.0, tokens::EYE_SHOWN, "{texts:?}");
        assert_eq!(hidden.0, tokens::EYE_HIDDEN, "{texts:?}");
        assert_ne!(shown.0, hidden.0, "shown and hidden share a glyph");
        assert_ne!(shown, dim, "the dim eye paints as the shown eye");
        for (id, label) in [
            ("t.shown", "Shown"),
            ("t.hidden", "Hidden"),
            ("t.dim", "Shown, not drawn now"),
        ] {
            let w = snap.widgets.get(id);
            assert!(w.is_some(), "{id} is not recorded");
            assert!(
                w.is_some_and(|w| w.kind == automation::WidgetKind::Button && w.label == label),
                "{id}: kind {:?}, label {:?}",
                w.map(|w| w.kind),
                w.map(|w| &w.label)
            );
        }
    }
}
