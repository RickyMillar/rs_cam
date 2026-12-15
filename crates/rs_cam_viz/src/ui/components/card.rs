//! `SectionHeader` (§4.1) and `Card` (§4.2).
//!
//! # SectionHeader
//!
//! The audit found the same header — `.small().strong()` in a grey — inlined
//! many times, beside a `UiExt::named_section` helper that few call sites
//! used. `named_section` calls into [`SectionHeader`], and UI-03 converted
//! the standalone titles that were still hand-rolled. A
//! `.small().strong()` chain that survives is not a header;
//! `component_contracts_up2` holds the list and the reason for each.
//!
//! # Card
//!
//! `theme::card_frame` keeps its signature and calls into [`Card`], so its 5
//! call sites move without being edited.

use crate::ui::{
    components::{motion, text},
    tokens,
};

/// A section header: an optional chevron, the title, an optional trailing
/// slot, and a hairline beneath.
pub struct SectionHeader {
    title: String,
    trailing: Option<String>,
    rule: bool,
    hover: Option<String>,
    small_caps: bool,
}

/// The letter spacing of a small-caps section label: 0.07 em, as the
/// visual target (`.mk-sec` of the review page) sets it.
const SMALL_CAPS_TRACKING_EM: f32 = 0.07;

impl SectionHeader {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            trailing: None,
            rule: true,
            hover: None,
            small_caps: false,
        }
    }

    /// The small-caps section label of an inspector tab (design rule 7):
    /// the title in capitals at `SIZE_CAPTION`, letter-spaced, in
    /// `TEXT_FAINT`, with no rule line. Space groups the sections.
    #[must_use]
    pub fn small_caps(mut self) -> Self {
        self.small_caps = true;
        self.rule = false;
        self
    }

    /// A count or a status word at the right end of the header.
    #[must_use]
    pub fn trailing(mut self, trailing: impl Into<String>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    /// The hover of the title: what the section holds (IC1). A section
    /// explains itself here, not in a caption under the header.
    #[must_use]
    pub fn hover(mut self, hover: impl Into<String>) -> Self {
        self.hover = Some(hover.into());
        self
    }

    /// Draw the hairline beneath. On by default.
    #[must_use]
    pub fn rule(mut self, rule: bool) -> Self {
        self.rule = rule;
        self
    }

    /// Draw the header. `SPACE_4` above and `SPACE_2` below (§2.1).
    ///
    /// Deliberately NOT `SPACE_5` / `SPACE_3`: the operator ruled that an
    /// inspector at the looser rhythm "looks a bit too spaced apart" and
    /// should "retain some density".
    pub fn show(self, ui: &mut egui::Ui) {
        let _ = self.draw(ui, None::<fn(&mut egui::Ui)>);
    }

    /// Draw the header with a control in the trailing slot (GUI fix plan
    /// Stage 6: the eye of a section). `trailing` draws at the right end,
    /// right of the trailing caption. Returns what `trailing` returns.
    pub fn show_with<R: Default>(
        self,
        ui: &mut egui::Ui,
        trailing: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        self.draw(ui, Some(trailing)).unwrap_or_default()
    }

    /// The one body of [`Self::show`] and [`Self::show_with`]. The
    /// right-to-left slot opens only when a caption or a control fills it.
    fn draw<R>(
        self,
        ui: &mut egui::Ui,
        trailing: Option<impl FnOnce(&mut egui::Ui) -> R>,
    ) -> Option<R> {
        ui.add_space(tokens::SPACE_4);
        let out = ui
            .horizontal(|ui| {
                let title = if self.small_caps {
                    ui.label(small_caps_job(&self.title))
                } else {
                    ui.label(text::subhead(&self.title))
                };
                if let Some(hover) = &self.hover {
                    title.on_hover_text(hover);
                }
                if self.trailing.is_none() && trailing.is_none() {
                    return None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let out = trailing.map(|draw| draw(ui));
                    if let Some(caption) = &self.trailing {
                        ui.label(text::caption(caption));
                    }
                    out
                })
                .inner
            })
            .inner;
        if self.rule {
            // Ruling R5: the semantic token, never the ramp position.
            let y = ui.cursor().top();
            let x = ui.max_rect().x_range();
            ui.painter()
                .hline(x, y, egui::Stroke::new(1.0, tokens::HAIRLINE));
        }
        ui.add_space(tokens::SPACE_2);
        out
    }
}

/// The text of a small-caps label ([`SectionHeader::small_caps`]).
fn small_caps_job(title: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &title.to_uppercase(),
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(tokens::SIZE_CAPTION),
            color: tokens::TEXT_FAINT,
            extra_letter_spacing: tokens::SIZE_CAPTION * SMALL_CAPS_TRACKING_EM,
            ..Default::default()
        },
    );
    job
}

/// A raised, rounded surface holding a group of related things.
pub struct Card {
    selected: bool,
    hovered: bool,
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl Card {
    #[must_use]
    pub fn new() -> Self {
        Self {
            selected: false,
            hovered: false,
        }
    }

    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Tell the card it is hovered. The caller owns the hit test, because a
    /// card's hover region is usually its whole row, not the frame.
    #[must_use]
    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    /// The frame this card paints.
    ///
    /// Ruling R14: when a card is both selected and hovered, SELECTION owns
    /// the fill — selection is state and hover is transient — and hover adds
    /// the accent stroke. That introduces no fourth carrier of the accent,
    /// because the card is already selected.
    pub fn frame(&self) -> egui::Frame {
        let fill = if self.selected {
            tokens::ACCENT_QUIET
        } else if self.hovered {
            tokens::hover_lift(tokens::SURFACE_RAISED)
        } else {
            tokens::SURFACE_RAISED
        };

        let stroke = if self.selected && self.hovered {
            egui::Stroke::new(1.0, tokens::ACCENT)
        } else if self.selected {
            egui::Stroke::new(1.0, tokens::ACCENT_QUIET)
        } else {
            egui::Stroke::new(1.0, tokens::HAIRLINE)
        };

        egui::Frame::default()
            .fill(fill)
            .stroke(stroke)
            .inner_margin(tokens::SPACE_3)
            .corner_radius(tokens::RADIUS_MD)
    }

    /// Draw the card and its body.
    pub fn show<R>(
        self,
        ui: &mut egui::Ui,
        body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        self.frame().show(ui, body)
    }
}

/// A full-viewport scrim, painted behind a modal window (§2.3).
///
/// The pattern existed once, in a rollup window that is now deleted.
/// It is the rule now: a modal that does not dim what it covers reads as a panel that
/// happens to float.
pub fn scrim(ctx: &egui::Context, id: egui::Id, visible: bool) {
    let t = motion::slow(ctx, id, visible);
    if t <= 0.0 {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        id.with("scrim"),
    ));
    let mut colour = tokens::SCRIM;
    colour = egui::Color32::from_rgba_premultiplied(
        colour.r(),
        colour.g(),
        colour.b(),
        (f32::from(colour.a()) * t).round().clamp(0.0, 255.0) as u8,
    );
    painter.rect_filled(ctx.viewport_rect(), egui::CornerRadius::ZERO, colour);
}
