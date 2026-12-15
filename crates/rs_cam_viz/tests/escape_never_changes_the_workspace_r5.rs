//! Stage 3 P5 (GUI fix plan R5, `STAGE3_DESIGN.md` §2.6): Escape closes
//! or cancels one surface and never changes the workspace.
//!
//! # The claims
//!
//! 1. The source: `app/input.rs` sends `SwitchWorkspace` from one arm
//!    only, the dispatch of the UI command. Each Escape that it reads is a
//!    `consume_key(egui::Modifiers::NONE, egui::Key::Escape)` of a
//!    surface. Both key handlers first give Escape to the shortcuts window
//!    and then dispatch the table.
//! 2. The behaviour: in each workspace, a frame with Escape sends no
//!    `SwitchWorkspace` and keeps `state.workspace`.
//! 3. With Preferences open in Simulation, one Escape closes Preferences
//!    and keeps Simulation.
//! 4. With the shortcuts window open, one Escape clears `show_shortcuts`
//!    and closes nothing else.
//!
//! `RsCamApp` needs an `eframe::CreationContext`, so the frame of claims
//! 2-4 calls the public functions that the app frame calls, in the app
//! order (`app.rs`: the key handler, `menu_bar::draw`, then the windows).
//! Claim 1 pins that the key handlers call those functions.
//!
//! Red proof (injection 2 of §4): put an Escape arm that pushes
//! `SwitchWorkspace(Toolpaths)` back into `handle_simulation_shortcuts`.
//! Claim 1 fails.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test escape_never_changes_the_workspace_r5
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::actions::{self, KeyScope};
use rs_cam_viz::ui::{AppEvent, preferences, shortcuts_window, tokens};
use rs_cam_viz::ui_command::UiCommand;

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

/// The body of the function that starts at `signature`: up to the next
/// line that opens a function at the same indent.
fn function<'a>(code: &'a str, signature: &str) -> &'a str {
    let at = code
        .find(signature)
        .unwrap_or_else(|| panic!("app/input.rs has no `{signature}`"));
    let rest = &code[at + signature.len()..];
    let end = rest
        .find("\n    pub")
        .into_iter()
        .chain(rest.find("\n    fn "))
        .min();
    &rest[..end.unwrap_or(rest.len())]
}

const ESCAPE_CONSUME: &str = "consume_key(egui::Modifiers::NONE, egui::Key::Escape)";

#[test]
fn the_key_handlers_send_no_workspace_switch_r5() {
    let input = code_only(&source("src/app/input.rs"));
    // One SwitchWorkspace: the arm that applies the UI command.
    let switches: Vec<usize> = input
        .match_indices("SwitchWorkspace")
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        switches.len(),
        1,
        "app/input.rs sends SwitchWorkspace from {} places; only the UI command arm may",
        switches.len()
    );
    assert!(
        input.contains("UiCommand::SwitchWorkspace(target) =>"),
        "the UI command arm is gone; the sentry reads the wrong file"
    );
    // Each Escape is a consume of a surface.
    let escapes = input.matches("egui::Key::Escape").count();
    let consumes = input.matches(ESCAPE_CONSUME).count();
    assert!(consumes >= 2, "the surface and pick mode Escapes are gone");
    assert_eq!(
        escapes, consumes,
        "app/input.rs reads Escape outside a surface consume"
    );
    for handler in [
        "pub(super) fn handle_keyboard_shortcuts(",
        "pub(super) fn handle_simulation_shortcuts(",
    ] {
        let body = function(&input, handler);
        for call in [
            "crate::ui::shortcuts_window::close_on_escape(",
            "self.escape_closes_a_viewport_surface(ctx);",
            "self.dispatch_workspace_keys(ctx);",
        ] {
            assert!(body.contains(call), "`{handler}` lost `{call}`");
        }
        let window = body
            .find("close_on_escape(")
            .expect("the window close is in the handler");
        let dock = body
            .find("escape_closes_a_viewport_surface")
            .expect("the dock close is in the handler");
        assert!(
            window < dock,
            "`{handler}`: the shortcuts window is the top surface"
        );
    }
}

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn escape() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// One frame with `keys`, in the order of the app frame: the shortcuts
/// window takes Escape first, then the keys of the workspace, then the
/// global keys (`menu_bar::draw`), then Preferences and the shortcuts
/// window draw.
fn frame(ctx: &egui::Context, state: &mut AppState, keys: Vec<egui::Event>) -> Vec<AppEvent> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 700.0),
        )),
        events: keys,
        ..Default::default()
    };
    let mut events = Vec::new();
    let mut out = ctx.run_ui(input, |ui| {
        let ctx = ui.ctx().clone();
        shortcuts_window::close_on_escape(&ctx, &mut state.show_shortcuts);
        actions::dispatch_workspace_keys(&ctx, state, &mut events);
        actions::dispatch_keys(&ctx, state, KeyScope::Global, &mut events);
        preferences::draw(&ctx, state, &mut events);
        if state.show_shortcuts {
            let mut show = true;
            shortcuts_window::draw(&ctx, &mut show, state.app_settings.display.mouse_scheme);
            if !show {
                state.show_shortcuts = false;
            }
        }
    });
    out.textures_delta.clear();
    events
}

fn switches(events: &[AppEvent]) -> Vec<&AppEvent> {
    events
        .iter()
        .filter(|event| matches!(event, AppEvent::Ui(UiCommand::SwitchWorkspace(_))))
        .collect()
}

fn open_preferences(state: &mut AppState) {
    state.preferences = Some(preferences::PreferencesState::new(
        &rs_cam_core::settings::LoadedSettings::default(),
        rs_cam_core::budget::MemoryBudget::UNLIMITED,
        None,
    ));
}

#[test]
fn escape_keeps_each_workspace_r5() {
    for workspace in Workspace::ALL {
        let ctx = ctx();
        let mut state = AppState::new();
        state.workspace = workspace;
        let _ = frame(&ctx, &mut state, Vec::new());
        let events = frame(&ctx, &mut state, vec![escape()]);
        assert!(
            switches(&events).is_empty(),
            "{workspace:?}: Escape sends {:?}",
            switches(&events)
        );
        assert_eq!(state.workspace, workspace);
    }
}

#[test]
fn escape_closes_preferences_and_keeps_simulation_r5() {
    let ctx = ctx();
    let mut state = AppState::new();
    state.workspace = Workspace::Simulation;
    open_preferences(&mut state);
    let _ = frame(&ctx, &mut state, Vec::new());
    assert!(state.preferences.is_some(), "Preferences opens");
    let events = frame(&ctx, &mut state, vec![escape()]);
    assert!(state.preferences.is_none(), "one Escape closes Preferences");
    assert!(switches(&events).is_empty(), "Escape sends {events:?}");
    assert_eq!(state.workspace, Workspace::Simulation);
}

#[test]
fn escape_closes_the_shortcuts_window_r5() {
    for workspace in Workspace::ALL {
        let ctx = ctx();
        let mut state = AppState::new();
        state.workspace = workspace;
        state.show_shortcuts = true;
        open_preferences(&mut state);
        let _ = frame(&ctx, &mut state, Vec::new());
        assert!(state.show_shortcuts, "the window opens");
        let events = frame(&ctx, &mut state, vec![escape()]);
        assert!(
            !state.show_shortcuts,
            "{workspace:?}: Escape closes the window"
        );
        assert!(
            state.preferences.is_some(),
            "{workspace:?}: one Escape closes one surface only"
        );
        assert!(switches(&events).is_empty(), "Escape sends {events:?}");
        assert_eq!(state.workspace, workspace);
    }
}
