//! `DropDown` — the one drop-down list of the app (UI flow review Stage 2,
//! M04, M12).
//!
//! The builder owns each rule of the element, and no caller sets them:
//!
//! - the closed box takes the full width of its column (in a row: the
//!   control column of the [`PropRow`]);
//! - the arrow is the one egui `ComboBox` arrow. No item text and no
//!   selected text holds a drawn arrow glyph;
//! - the closed text truncates, and the hover gives the full selected text;
//! - the popup is at most the window height minus a `tokens` margin, and
//!   egui scrolls a longer list.
//!
//! The content is one of three kinds, each a terminal call:
//!
//! - [`DropDown::items`]: a fixed list of values;
//! - [`DropDown::groups`]: a fixed list in named groups. Each group name is a
//!   header that the operator cannot select, in ONE flat list (no submenu);
//! - [`DropDown::show_ui`]: a dynamic list (tools, setups, models) that the
//!   caller draws.
//!
//! [`DropDown::filter`] adds a filter field at the top of the popup.
//!
//! The record goes through the Stage 0 door [`automation::combo`]: in a row
//! the local id is the slug of the row label, else the slug of
//! [`DropDown::label`]; [`DropDown::automation`] sets the local id. Each item
//! of an open list records as a `dropdown_item` under `<scope>.<local>`; an
//! item of [`DropDown::groups`] records under `<scope>.<local>.<group>`.

use crate::ui::{automation, components::PropRow, tokens};

/// The arrow glyphs that no drop-down text may hold: egui draws the one
/// arrow of the box. Char literals, so the glyph scan of the kit does not
/// ask the fonts for them.
const ARROW_GLYPHS: [char; 4] = ['\u{25BC}', '\u{25BE}', '\u{25B6}', '\u{25B8}'];

/// True when `text` holds a drawn arrow glyph.
#[must_use]
pub fn has_arrow_glyph(text: &str) -> bool {
    text.chars().any(|c| ARROW_GLYPHS.contains(&c))
}

/// What a drop-down returns.
pub struct DropDownResponse<R> {
    /// What the content closure returned; `None` while the list is closed.
    pub inner: Option<R>,
    /// A fixed list ([`DropDown::items`], [`DropDown::groups`]) wrote a new
    /// value this frame. [`DropDown::show_ui`] leaves it `false`.
    pub changed: bool,
    /// The response of the closed box, with the hover on it.
    pub response: egui::Response,
    /// The rectangles of the row, when the drop-down draws in a row.
    pub rects: Option<super::RowRects>,
}

/// The drop-down builder. See the module doc.
#[must_use]
pub struct DropDown<'a> {
    id_salt: &'a str,
    selected: &'a str,
    label: &'a str,
    local: &'a str,
    filter: Option<egui::Id>,
    row: Option<PropRow<'a>>,
}

impl<'a> DropDown<'a> {
    /// A drop-down with the egui id salt `id_salt` and the closed text
    /// `selected`.
    pub fn new(id_salt: &'a str, selected: &'a str) -> Self {
        debug_assert!(
            !has_arrow_glyph(selected),
            "a drop-down text holds an arrow glyph: {selected:?}"
        );
        Self {
            id_salt,
            selected,
            label: "",
            local: "",
            filter: None,
            row: None,
        }
    }

    /// The record label of a drop-down outside a row. Its slug is the local
    /// id when [`Self::automation`] gives none. A drop-down in a row takes
    /// the row label.
    pub fn label(mut self, label: &'a str) -> Self {
        self.label = label;
        self
    }

    /// The local automation id. Use it to keep an id that a site records
    /// today.
    pub fn automation(mut self, local: &'a str) -> Self {
        self.local = local;
        self
    }

    /// A filter field at the top of the popup. The filter text lives in egui
    /// memory under `id`. An item shows when its text holds the filter text
    /// (case-insensitive); a group shows when one of its items shows.
    pub fn filter(mut self, id: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.filter = Some(egui::Id::new(id));
        self
    }

    /// Draw the drop-down in the control column of `row`. The row label is
    /// the record label, and the row hover goes on the closed box.
    pub fn in_row(mut self, row: PropRow<'a>) -> Self {
        self.row = Some(row);
        self
    }

    /// A fixed list: one item per option. A click writes the option into
    /// `value`.
    pub fn items<T: PartialEq + Copy>(
        self,
        ui: &mut egui::Ui,
        value: &mut T,
        options: &[(T, &str)],
    ) -> DropDownResponse<()> {
        let filter = self.filter;
        let mut changed = false;
        let mut out = self.draw(ui, |ui| {
            let needle = filter_field(ui, filter);
            for (option, text) in options {
                if matches_filter(text, &needle) {
                    changed |= item(ui, value, *option, text);
                }
            }
        });
        out.changed = changed;
        out
    }

    /// A fixed list in named groups. Each group name is a header that the
    /// operator cannot select; the items of all groups form ONE flat list.
    pub fn groups<T: PartialEq + Copy>(
        self,
        ui: &mut egui::Ui,
        value: &mut T,
        groups: &[(&str, &[(T, &str)])],
    ) -> DropDownResponse<()> {
        let filter = self.filter;
        let mut changed = false;
        let mut out = self.draw(ui, |ui| {
            let needle = filter_field(ui, filter);
            for (name, options) in groups {
                if !options
                    .iter()
                    .any(|(_, text)| matches_filter(text, &needle))
                {
                    continue;
                }
                group_header(ui, name);
                // Stage 0: each item of a group records as
                // `<local>.<group>.<item>`.
                let _group = automation::Scope::child(ui.ctx(), &automation::slug(name));
                for (option, text) in *options {
                    if matches_filter(text, &needle) {
                        changed |= item(ui, value, *option, text);
                    }
                }
            }
        });
        out.changed = changed;
        out
    }

    /// A dynamic list that `add_contents` draws. Draw each item with
    /// [`automation::selectable_value`] or [`automation::selectable_label`],
    /// so it records.
    pub fn show_ui<R>(
        self,
        ui: &mut egui::Ui,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> DropDownResponse<R> {
        self.draw(ui, add_contents)
    }

    fn draw<R>(
        self,
        ui: &mut egui::Ui,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> DropDownResponse<R> {
        let Self {
            id_salt,
            selected,
            label,
            local,
            filter: _,
            row,
        } = self;
        match row {
            Some(row) => {
                let out = row.show(ui, |ui| {
                    // The row label names the record: `combo` reads it from
                    // the field guard of the row.
                    combo(ui, id_salt, selected, local, "", add_contents)
                });
                let (inner, response) = out.inner;
                let hover = format!("{selected}\n\n{}", out.hover);
                DropDownResponse {
                    inner,
                    changed: false,
                    response: response.on_hover_text(hover),
                    rects: Some(out.rects),
                }
            }
            None => {
                let (inner, response) = combo(ui, id_salt, selected, local, label, add_contents);
                DropDownResponse {
                    inner,
                    changed: false,
                    response: response.on_hover_text(selected),
                    rects: None,
                }
            }
        }
    }
}

/// The one egui box with the rules of the module doc, through the record
/// door.
fn combo<R>(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &str,
    local: &str,
    label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> (Option<R>, egui::Response) {
    let max_height =
        (ui.ctx().content_rect().height() - 2.0 * tokens::SPACE_7).max(tokens::ROW_ACTION);
    let inner = automation::combo(
        ui,
        local,
        label,
        egui::ComboBox::from_id_salt(id_salt)
            .width(ui.available_width())
            .height(max_height)
            .truncate()
            .selected_text(selected),
        add_contents,
    );
    (inner.inner, inner.response)
}

/// One item of a fixed list. True when the click wrote a new value.
fn item<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, option: T, text: &str) -> bool {
    debug_assert!(
        !has_arrow_glyph(text),
        "a drop-down item holds an arrow glyph: {text:?}"
    );
    let before = *value;
    let _ = automation::selectable_value(ui, value, option, text);
    *value != before
}

/// A group header: a caption that the operator cannot select. A panel that
/// draws its own list in [`DropDown::show_ui`] calls it too (the Machine
/// list reads the library only while the list is open, so it cannot give
/// [`DropDown::groups`] its slices).
pub(crate) fn group_header(ui: &mut egui::Ui, name: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(name)
                .size(tokens::SIZE_CAPTION)
                .color(tokens::TEXT_FAINT),
        )
        .selectable(false)
        .sense(egui::Sense::hover()),
    );
}

/// Draw the filter field when the drop-down has one; return the filter text
/// in lower case (empty: no filter).
fn filter_field(ui: &mut egui::Ui, filter: Option<egui::Id>) -> String {
    let Some(id) = filter else {
        return String::new();
    };
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id).unwrap_or_default());
    let response = ui.add(
        egui::TextEdit::singleline(&mut text)
            .hint_text("Filter")
            .desired_width(f32::INFINITY),
    );
    automation::record_in(
        ui.ctx(),
        "filter",
        automation::WidgetKind::Field,
        &response,
        "Filter",
        None,
    );
    let needle = text.to_lowercase();
    ui.data_mut(|d| d.insert_temp(id, text));
    ui.separator();
    needle
}

/// True when `text` holds `needle` (lower case), or `needle` is empty.
fn matches_filter(text: &str, needle: &str) -> bool {
    needle.is_empty() || text.to_lowercase().contains(needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_scan_finds_each_glyph_s2() {
        for c in ARROW_GLYPHS {
            assert!(has_arrow_glyph(&format!("Wood {c}")));
        }
        assert!(!has_arrow_glyph("Wood"));
    }

    #[test]
    fn the_filter_is_case_blind_s2() {
        assert!(matches_filter("White Oak", "oak"));
        assert!(matches_filter("White Oak", ""));
        assert!(!matches_filter("Maple", "oak"));
    }
}
