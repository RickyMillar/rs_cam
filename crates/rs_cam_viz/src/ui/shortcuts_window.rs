//! The keyboard shortcuts window (GUI fix plan Stage 3 P5).
//!
//! The window is built from two tables and holds no key of its own:
//!
//! 1. the action table (`ui/actions.rs` [`ACTIONS`]): one line for each
//!    row that has a key, in menu order, then the rows with no menu, then
//!    the pick mode rows;
//! 2. the mouse rows: the scheme table `interaction::input::rows` (the
//!    table `classify` reads) and [`MOUSE_ROWS`].
//!
//! So each key shows once, and only a key that a handler reads shows.
//! The body scrolls, so the window fits a 700 pt high screen. Escape
//! closes the window ([`close_on_escape`]).

use super::actions::{ACTIONS, ActionId, ActionRow, KeyScope, MenuId};
use crate::ui::components::UiExt as _;
use crate::ui::tokens;

/// The title of the window. The automation record reads it.
pub const TITLE: &str = "Keyboard Shortcuts";

/// Where a line of the window comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A row of the action table.
    Action(ActionId),
    /// A mouse row: the scheme table or [`MOUSE_ROWS`].
    Mouse,
}

/// One line of the window: the keys, the words, the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub keys: String,
    pub does: &'static str,
    pub source: Source,
}

/// One section of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub heading: &'static str,
    /// A line of text under the heading (the name of the mouse scheme).
    pub note: Option<&'static str>,
    pub lines: Vec<Line>,
}

/// The mouse rows that the scheme table does not hold: the view cube, the
/// pick mode clicks and the wheel. Each one is a pointer action; no key
/// reads them.
pub const MOUSE_ROWS: &[(&str, &str)] = &[
    ("Left drag on the view cube", "Orbit (any scheme)"),
    ("Click a cube face", "That view"),
    ("Click", "Pick mode: add or remove the item"),
    ("Shift+click", "Pick mode: add the item"),
    ("Ctrl+click", "Pick mode: remove the item"),
    ("Right-click", "Pick mode: the rule menu"),
    ("Drag", "Pick mode: box (left to right encloses)"),
    ("Wheel / pinch", "Zoom toward the pointer"),
];

/// The menu sections, in menu order. The Direct export submenu lists
/// under File.
const MENU_SECTIONS: &[(&str, &[MenuId])] = &[
    ("File", &[MenuId::File, MenuId::DirectExport]),
    ("Edit", &[MenuId::Edit]),
    ("Toolpath", &[MenuId::Toolpath]),
    ("Tools", &[MenuId::Tools]),
    ("Workspace", &[MenuId::Workspace]),
    ("Simulation", &[MenuId::Simulation]),
    ("View", &[MenuId::View]),
    ("Help", &[MenuId::Help]),
];

/// The key text of a row: each key, in the words of the platform.
fn keys_text(ctx: &egui::Context, row: &ActionRow) -> String {
    row.keys
        .iter()
        .map(|key| ctx.format_shortcut(key))
        .collect::<Vec<_>>()
        .join(" / ")
}

fn action_lines<'a>(ctx: &egui::Context, rows: impl Iterator<Item = &'a ActionRow>) -> Vec<Line> {
    rows.filter(|row| !row.keys.is_empty())
        .map(|row| Line {
            keys: keys_text(ctx, row),
            does: row.label(),
            source: Source::Action(row.id),
        })
        .collect()
}

/// The sections of the window, in draw order. A section with no line
/// does not show.
#[must_use]
pub fn sections(ctx: &egui::Context, scheme: rs_cam_core::settings::MouseScheme) -> Vec<Section> {
    let mut out: Vec<Section> = MENU_SECTIONS
        .iter()
        .map(|(heading, menus)| Section {
            heading,
            note: None,
            lines: action_lines(ctx, ACTIONS.iter().filter(|row| menus.contains(&row.menu))),
        })
        .collect();
    let no_menu = |row: &&ActionRow| row.menu == MenuId::None;
    out.push(Section {
        heading: "Other keys",
        note: None,
        lines: action_lines(
            ctx,
            ACTIONS
                .iter()
                .filter(no_menu)
                .filter(|row| row.scope != KeyScope::PickMode),
        ),
    });
    out.push(Section {
        heading: "Pick mode",
        note: None,
        lines: action_lines(
            ctx,
            ACTIONS
                .iter()
                .filter(no_menu)
                .filter(|row| row.scope == KeyScope::PickMode),
        ),
    });
    let mut mouse: Vec<Line> = crate::interaction::input::rows(scheme)
        .iter()
        .map(|row| (row.keys, row.does))
        .chain(MOUSE_ROWS.iter().copied())
        .map(|(keys, does)| Line {
            keys: keys.to_owned(),
            does,
            source: Source::Mouse,
        })
        .collect();
    mouse.dedup();
    out.push(Section {
        heading: "Viewport mouse",
        note: Some({
            use rs_cam_core::settings::SettingToken as _;
            scheme.label()
        }),
        lines: mouse,
    });
    out.retain(|section| !section.lines.is_empty());
    out
}

/// The most height that the window body takes: the screen content height
/// minus `4 * SPACE_7`. The title bar, the window frame and a gap above
/// and below the window take that part. The sentry
/// `the_shortcut_window_scrolls_and_lists_each_key_once_s3` measures the
/// window inside a 700 pt high screen.
#[must_use]
pub fn body_max_height(ctx: &egui::Context) -> f32 {
    (ctx.content_rect().height() - 4.0 * tokens::SPACE_7).max(tokens::SPACE_7)
}

/// Escape closes the window when it is open. The function consumes the
/// key, so no other Escape reader of the frame sees it. `app/input.rs`
/// calls it first in each key handler, before the dock surfaces and the
/// pick mode take an Escape: the window is the top surface.
pub fn close_on_escape(ctx: &egui::Context, show: &mut bool) -> bool {
    if !*show {
        return false;
    }
    let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if pressed {
        *show = false;
    }
    pressed
}

/// The shortcuts window. `scheme` is the mouse scheme of the settings
/// (B3): the "Viewport mouse" section prints its rows.
pub fn draw(ctx: &egui::Context, show: &mut bool, scheme: rs_cam_core::settings::MouseScheme) {
    let sections = sections(ctx, scheme);
    let max_height = body_max_height(ctx);
    let automation_window = egui::Window::new(TITLE)
        .open(show)
        .resizable(false)
        .default_width(380.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            // `min_scrolled_height`: egui gives a scroll area inside a
            // window only a small default height; the body takes the full
            // `max_height` when the content is taller.
            egui::ScrollArea::vertical()
                .id_salt("shortcuts_window_body")
                .max_height(max_height)
                .min_scrolled_height(max_height)
                .show(ui, |ui| {
                    for (at, section) in sections.iter().enumerate() {
                        if at > 0 {
                            ui.add_space(tokens::SPACE_3);
                        }
                        ui.heading(section.heading);
                        if let Some(note) = section.note {
                            ui.label(note);
                        }
                        draw_grid(ui, &section.lines);
                    }
                });
        });
    if let Some(window) = &automation_window {
        crate::ui::automation::modal(ctx, TITLE, &window.response);
    }
}

fn draw_grid(ui: &mut egui::Ui, lines: &[Line]) {
    ui.param_grid(ui.next_auto_id(), |ui| {
        for line in lines {
            ui.label(egui::RichText::new(&line.keys).strong().monospace());
            ui.label(line.does);
            ui.end_row();
        }
    });
}
