//! `SuggestButton` — the apply action, three roles, one type.
//!
//! Component layer (IA cleanup, Wave 1). The audit found the suggest action
//! hand-rolled in several places (`suggest_pill` + bulk "Suggest all" buttons)
//! and, worse, visually confusable with the provenance *badge* — a coloured ⚡
//! could read as "where from" rather than "apply" (finding P4-003 / P7-003).
//!
//! `SuggestButton` is the single apply affordance. The provenance signal is a
//! separate type ([`super::provenance::ProvenanceBadge`]), so "where from" can
//! never be mistaken for "apply" again. A [`SuggestScope::Field`] renders a
//! small button whose text states the value it writes ("Use 2.73 mm"), in
//! the source colour (M14: no glyph-only button writes a value); a
//! [`SuggestScope::Recipe`] renders a doubled-glyph labelled button (apply a
//! whole recipe).

use super::provenance::ProvKind;

/// What a suggest action applies.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SuggestScope {
    /// A single field — rendered as a small button that states the value.
    Field,
    /// A whole recipe — rendered as `⚡⚡ <label>`.
    Recipe,
}

/// A single-field recommendation: the value to write and where it came from.
///
/// G-PILLCLAMP (2026-09-10): `recommended` is the value the pill WRITES, and
/// it must be the apply funnel's as-applied value for that field
/// (`rs_cam_core::feeds::suggest::preview_field_applies`), never the raw
/// calculator output — on the demo pocket those were 1.2 mm and 4.2 mm.
/// `clamped` says which one this is: `true` for a funnel value, `false` when
/// the funnel does not write the field and the pill can only offer the raw
/// calculator number. `calculator` carries the raw number for the hover so
/// the operator can see a clamp happened.
#[derive(Clone)]
pub struct Suggestion<'a> {
    pub recommended: f64,
    pub source: ProvKind,
    pub reference: Option<&'a str>,
    /// `recommended` came out of the apply funnel (clamped, rounded).
    pub clamped: bool,
    /// The raw calculator value behind `recommended`, when known.
    pub calculator: Option<f64>,
    /// M14: a click writes more than this field (a geometry pill applies
    /// the whole proposal). The text lists each field and value it writes
    /// (`feeds::envelope::proposal_writes`); `None` when the click writes
    /// this field only.
    pub writes: Option<String>,
}

/// The suggest action widget. `enabled = false` greys it (e.g. the current
/// value already matches the recommendation).
pub struct SuggestButton<'a> {
    scope: SuggestScope,
    source: ProvKind,
    label: std::borrow::Cow<'a, str>,
    hover: Option<String>,
    enabled: bool,
}

impl<'a> SuggestButton<'a> {
    /// One field. `label` states the value the click writes ("Use 2.73
    /// mm", "Use Contour Parallel").
    pub fn field(source: ProvKind, label: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        Self {
            scope: SuggestScope::Field,
            source,
            label: label.into(),
            hover: None,
            enabled: true,
        }
    }

    pub fn recipe(source: ProvKind, label: &'a str) -> Self {
        Self {
            scope: SuggestScope::Recipe,
            source,
            label: std::borrow::Cow::Borrowed(label),
            hover: None,
            enabled: true,
        }
    }

    pub fn hover(mut self, text: impl Into<String>) -> Self {
        self.hover = Some(text.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl egui::Widget for SuggestButton<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let color = self.source.color();
        let btn = match self.scope {
            SuggestScope::Field => {
                egui::Button::new(egui::RichText::new(self.label.as_ref()).color(color)).small()
            }
            SuggestScope::Recipe => egui::Button::new(
                egui::RichText::new(format!("\u{26A1}\u{26A1} {}", self.label)).color(color),
            )
            .small(),
        };
        let resp = ui.add_enabled(self.enabled, btn);
        match self.hover {
            Some(h) => resp.on_hover_text(h),
            None => resp,
        }
    }
}
