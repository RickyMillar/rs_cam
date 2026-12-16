//! Shared per-toolpath row controls, used by the Simulation workspace op
//! list and by the Simulation section of the inspector.
//!
//! Renders compact toggle buttons — eye (overall visibility), cut and rapid.
//! All use tight symbolic glyphs so they fit on one row next to the toolpath
//! name.
//!
//! DC1 removed the third caller and the parameter that served it. The
//! operations panel no longer draws a glyph row: its card is one row with
//! one always-visible eye, and every other action sits in the card's `…`
//! menu. The `queue_state: Option<bool>` argument that added an inline
//! Enable/Disable and a Duplicate (SHE-006) went with it, because no caller
//! passed `Some` any more.
//!
//! Stage 6 P2: the eye is the kit eye (`components::eye`) and always draws.
//! It means "this toolpath may draw"; the draw rule stays
//! `state::viewport::toolpaths_to_draw`.

use crate::state::toolpath::ToolpathId;
use crate::state::viewport::ViewportState;
use crate::ui::AppEvent;
use crate::ui::components::eye;
use crate::ui::{theme, tokens};

/// The size of the cut and the rapid button.
const GLYPH_BUTTON: egui::Vec2 = egui::vec2(18.0, 16.0);

/// The width of the three controls of [`draw`]: the eye (a `ROW_DENSE`
/// square, `components::eye`), the cut and the rapid button, and the
/// `item_spacing` (`SPACE_2`) between them. A caller row keeps this width
/// for the controls (the Simulation boundary row, P6c).
pub const WIDTH: f32 = tokens::ROW_DENSE + 2.0 * GLYPH_BUTTON.x + 2.0 * tokens::SPACE_2;
use crate::ui_command::UiCommand;

/// Draw the three per-toolpath viewport toggles for one row. The eye
/// records as `inspector.simulation.toolpaths.<toolpath id>.eye`.
pub fn draw(
    ui: &mut egui::Ui,
    tp_id: ToolpathId,
    overall_visible: bool,
    viewport: &mut ViewportState,
    events: &mut Vec<AppEvent>,
) {
    let eye_id = format!("inspector.simulation.toolpaths.{}.eye", tp_id.raw());
    let hover = if overall_visible {
        "Hide this toolpath in the 3D viewport. Simulation still includes it."
    } else {
        "Show this toolpath again in the 3D viewport."
    };
    if eye(ui, &eye_id, overall_visible, hover).clicked() {
        events.push(AppEvent::Ui(UiCommand::ToggleToolpathVisibility(tp_id)));
    }

    // Per-toolpath cut / rapid visibility. The global viewport toggles gate
    // these, so a per-row C / R does nothing while its global toggle is off —
    // grey it out so the layering explains itself (P4-004). Capture the global
    // flags before the mutable entry borrow.
    let global_cutting = viewport.show_cutting;
    let global_rapids = viewport.show_rapids;
    let entry = viewport.toolpath_move_visibility.entry(tp_id).or_default();

    let cut_text = "C";
    let cut_btn = egui::Button::new(egui::RichText::new(cut_text).small().color(
        if entry.show_cutting {
            theme::TEXT_HEADING
        } else {
            theme::TEXT_DIM
        },
    ))
    .min_size(GLYPH_BUTTON);
    let cut_resp = ui.add_enabled(global_cutting, cut_btn);
    let cut_resp = if global_cutting {
        cut_resp.on_hover_text(if entry.show_cutting {
            "Hide green cutting/feed moves for this toolpath."
        } else {
            "Show green cutting/feed moves for this toolpath."
        })
    } else {
        cut_resp.on_disabled_hover_text(
            "Cutting moves is off (legend \u{25B8} Moves). Switch it on there to use this \
             per-toolpath toggle.",
        )
    };
    if cut_resp.clicked() {
        entry.show_cutting = !entry.show_cutting;
    }

    let rapid_text = "R";
    let rapid_btn = egui::Button::new(egui::RichText::new(rapid_text).small().color(
        if entry.show_rapids {
            theme::TEXT_HEADING
        } else {
            theme::TEXT_DIM
        },
    ))
    .min_size(GLYPH_BUTTON);
    let rapid_resp = ui.add_enabled(global_rapids, rapid_btn);
    let rapid_resp = if global_rapids {
        rapid_resp.on_hover_text(if entry.show_rapids {
            "Hide orange rapid-traverse moves for this toolpath."
        } else {
            "Show orange rapid-traverse moves for this toolpath."
        })
    } else {
        rapid_resp.on_disabled_hover_text(
            "Rapids is off (legend \u{25B8} Moves). Switch it on there to use this \
             per-toolpath toggle.",
        )
    };
    if rapid_resp.clicked() {
        entry.show_rapids = !entry.show_rapids;
    }
}
