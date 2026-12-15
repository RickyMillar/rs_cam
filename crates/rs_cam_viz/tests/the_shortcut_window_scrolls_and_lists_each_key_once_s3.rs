//! Stage 3 P5 (GUI fix plan, `STAGE3_DESIGN.md` §2.1, §2.5): the keys
//! and the shortcuts window read the one action table.
//!
//! # The claims
//!
//! 1. A key is unique inside the scopes of each workspace
//!    (`actions::workspace_scopes`). Space is legal twice: "Go to
//!    Simulation" and "Play or pause" are in scopes that no workspace runs
//!    together.
//! 2. Each line of the window maps to an `ACTIONS` row or a mouse row.
//!    Each row that has a key shows once. Each row that has a key has a
//!    handler: an event, or a named reader (the pick mode keys in
//!    `app/input.rs`, F12 in `app.rs`).
//! 3. `app/input.rs` reads no plain key with `key_pressed` (no second
//!    path). The pick mode keys that it consumes are the keys of the
//!    `KeyScope::PickMode` rows, and the F12 key of `app.rs` is the key
//!    of the Screenshot row.
//! 4. The window fits a 1400 x 700 screen. On a 2000 pt high screen the
//!    same window is taller than 700 pt, so at 700 pt the body scrolls.
//!
//! Red proof (injection 6 of §4): give "Step forward" the key `F` in
//! `ACTIONS`. Claim 1 fails: `F` is also "Fit selection" in the
//! Viewport scope, and Simulation runs both scopes.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_shortcut_window_scrolls_and_lists_each_key_once_s3
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::settings::MouseScheme;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::actions::{self, ACTIONS, ActionId, KeyScope, Target};
use rs_cam_viz::ui::shortcuts_window::{self, MOUSE_ROWS, Source};
use rs_cam_viz::ui::tokens;

const SCHEMES: [MouseScheme; 2] = [MouseScheme::DesktopCad, MouseScheme::WebCad];

/// The rows whose key no `actions::event` sends: a named reader holds it.
const NAMED_READERS: [ActionId; 4] = [
    ActionId::Screenshot,
    ActionId::PickEnd,
    ActionId::PickCycle,
    ActionId::PickSelectAll,
];

fn source(path: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap_or_else(|e| panic!("read {path}: {e}"))
}

/// The text with each `//` comment removed.
fn code_only(text: &str) -> String {
    text.lines()
        .map(|line| line.find("//").map_or(line, |at| &line[..at]))
        .collect::<Vec<_>>()
        .join("\n")
}

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

#[test]
fn each_key_is_unique_in_the_scopes_of_a_workspace_s3() {
    let mut keyed = 0;
    for workspace in Workspace::ALL {
        let scopes = actions::workspace_scopes(workspace);
        assert!(
            scopes.contains(&KeyScope::Global),
            "{workspace:?} runs no global key"
        );
        let mut seen: Vec<(egui::KeyboardShortcut, ActionId)> = Vec::new();
        for row in ACTIONS.iter().filter(|row| scopes.contains(&row.scope)) {
            for shortcut in row.keys {
                keyed += 1;
                if let Some((_, other)) = seen.iter().find(|(key, _)| key == shortcut) {
                    panic!(
                        "{workspace:?}: {shortcut:?} is the key of {other:?} and of {:?}",
                        row.id
                    );
                }
                seen.push((*shortcut, row.id));
            }
        }
    }
    // Non-vacuity: the four workspaces read more than 40 keys.
    assert!(keyed > 40, "the scopes read only {keyed} keys");
}

#[test]
fn each_line_of_the_window_maps_to_one_row_s3() {
    let ctx = ctx();
    let state = AppState::new();
    let toolpath = Target::Toolpath(rs_cam_core::ToolpathId::from_raw(0));
    for scheme in SCHEMES {
        let sections = shortcuts_window::sections(&ctx, scheme);
        let lines: Vec<_> = sections.iter().flat_map(|s| s.lines.iter()).collect();
        for line in &lines {
            match line.source {
                Source::Action(id) => {
                    let row = actions::row(id).expect("each action line names a row");
                    assert!(!row.keys.is_empty(), "{id:?} shows with no key");
                    assert_eq!(line.does, row.label(), "{id:?} shows other words");
                    let read = NAMED_READERS.contains(&id)
                        || actions::event(id, &state, Target::Selection).is_some()
                        || actions::event(id, &state, toolpath).is_some();
                    assert!(read, "{id:?} shows a key that no handler reads");
                }
                Source::Mouse => {
                    let in_scheme = rs_cam_viz::interaction::input::rows(scheme)
                        .iter()
                        .any(|row| row.keys == line.keys && row.does == line.does);
                    let in_extra = MOUSE_ROWS
                        .iter()
                        .any(|(keys, does)| *keys == line.keys && *does == line.does);
                    assert!(
                        in_scheme || in_extra,
                        "`{}` is not a mouse row: a hand-typed line",
                        line.keys
                    );
                }
            }
        }
        for row in ACTIONS.iter().filter(|row| !row.keys.is_empty()) {
            let count = lines
                .iter()
                .filter(|line| line.source == Source::Action(row.id))
                .count();
            assert_eq!(count, 1, "{:?} shows {count} times", row.id);
        }
        // The lines that M05 saw twice, and the isolation line with no
        // handler, are gone.
        assert!(
            !lines.iter().any(|line| line.does.contains("isolation")),
            "the isolation line has no handler"
        );
        let mouse = lines
            .iter()
            .filter(|line| line.source == Source::Mouse)
            .count();
        assert!(
            mouse > MOUSE_ROWS.len(),
            "the window lost the scheme rows: {mouse}"
        );
    }
}

/// `consume_key(egui::Modifiers::<m>, egui::Key::<k>)` of a shortcut.
fn consume_text(shortcut: &egui::KeyboardShortcut) -> String {
    let modifiers = if shortcut.modifiers == egui::Modifiers::NONE {
        "NONE"
    } else if shortcut.modifiers == egui::Modifiers::COMMAND {
        "COMMAND"
    } else {
        panic!("a pick mode key with {:?}", shortcut.modifiers)
    };
    format!(
        "consume_key(egui::Modifiers::{modifiers}, egui::Key::{:?})",
        shortcut.logical_key
    )
}

#[test]
fn the_app_reads_its_keys_from_the_table_s3() {
    let input = code_only(&source("src/app/input.rs"));
    assert!(
        input.contains("crate::ui::actions::dispatch_workspace_keys(ctx, state, events)"),
        "app/input.rs no longer dispatches the table"
    );
    assert!(
        !input.contains("key_pressed("),
        "app/input.rs reads a key outside the table (a second path)"
    );
    let pick: Vec<_> = ACTIONS
        .iter()
        .filter(|row| row.scope == KeyScope::PickMode)
        .collect();
    assert_eq!(pick.len(), 3, "the pick mode has three keys");
    for row in pick {
        for shortcut in row.keys {
            let text = consume_text(shortcut);
            assert!(
                input.contains(&text),
                "{:?}: app/input.rs does not read `{text}`",
                row.id
            );
        }
    }
    let app = code_only(&source("src/app.rs"));
    let screenshot = actions::row(ActionId::Screenshot).expect("the Screenshot row");
    let [key] = screenshot.keys else {
        panic!("the Screenshot row has one key");
    };
    assert_eq!(key.modifiers, egui::Modifiers::NONE);
    assert!(
        app.contains(&format!("key_pressed(egui::Key::{:?})", key.logical_key)),
        "app.rs reads a screenshot key that is not the key of the row"
    );
}

/// The rect of the window after a few frames at `height`.
fn window_rect(height: f32) -> egui::Rect {
    let ctx = ctx();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, height));
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let mut show = true;
            shortcuts_window::draw(ui.ctx(), &mut show, MouseScheme::DesktopCad);
        });
        out.textures_delta.clear();
    }
    // The frame draws one window and no other area of the middle order.
    let rects: Vec<egui::Rect> = ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| layer.order == egui::Order::Middle)
            .filter_map(|layer| memory.area_rect(layer.id))
            .collect()
    });
    let [rect] = rects.as_slice() else {
        panic!("the frame draws {} windows, not one", rects.len());
    };
    *rect
}

#[test]
fn the_window_fits_700_and_scrolls_s3() {
    let tall = window_rect(2000.0);
    assert!(
        tall.height() > 700.0,
        "the window holds {} pt; the 700 pt case proves no scroll",
        tall.height()
    );
    let short = window_rect(700.0);
    assert!(
        short.top() >= 0.0 && short.bottom() <= 700.0,
        "the window leaves a 700 pt screen: {short:?}"
    );
    let body = code_only(&source("src/ui/shortcuts_window.rs"));
    assert!(
        body.contains("egui::ScrollArea::vertical()"),
        "the window body holds no ScrollArea"
    );
}
