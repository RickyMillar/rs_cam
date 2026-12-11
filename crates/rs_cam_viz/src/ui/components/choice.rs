//! The choice rule (UI flow review Stage 2): ONE function decides how a
//! closed set of values draws.
//!
//! - 2 or 3 values: a segmented [`ChoiceRow`]; each value is one button.
//! - 4 or more values: a [`DropDown`] in the control column of the row.
//!
//! A panel never selects the kind; it calls [`pick`]. A dynamic list
//! (tools, setups, models) changes its length, so it always uses
//! [`DropDown::show_ui`] and not [`pick`].

use super::{ChoiceRow, DropDown, PropRow};

/// The largest set that draws as a segmented row.
pub const SEGMENTED_MAX: usize = 3;

/// Draw `options` as one row labelled by `row`; a click writes the value into
/// `value`. True when the value changed this frame. The kind follows the
/// choice rule of the module doc.
///
/// The segmented row takes the label and the hover of `row`; it draws no
/// field state outline.
pub fn pick<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    row: PropRow<'_>,
    id_salt: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    if options.len() <= SEGMENTED_MAX {
        let hover = row.hover_string();
        ui.add(ChoiceRow::new(row.label_text(), value, options).hover(&hover))
            .changed()
    } else {
        let selected = options
            .iter()
            .find(|(option, _)| option == value)
            .map_or("", |(_, text)| *text);
        DropDown::new(id_salt, selected)
            .in_row(row)
            .items(ui, value, options)
            .changed
    }
}
