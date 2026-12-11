//! The automation snapshot: the menu bar records its menus at the shared
//! door, an open menu adds its items, and the last whole frame is the one
//! that `get_ui_widgets` reads.

use super::*;
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};

/// A window of 1280 x 800 logical points.
fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
        events,
        ..RawInput::default()
    }
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Draw the real menu bar for one frame with `events`, then return the
/// snapshot of that frame.
fn frame(
    ctx: &egui::Context,
    state: &crate::state::AppState,
    events: Vec<Event>,
) -> UiAutomationSnapshot {
    let mut app_events = Vec::new();
    let mut out = ctx.run_ui(input(events), |ui| {
        begin_frame(ui.ctx());
        crate::ui::menu_bar::draw(ui, state, &mut app_events);
    });
    out.textures_delta.clear();
    snapshot(ctx)
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    crate::ui::tokens::apply(&ctx);
    crate::ui::tokens::apply_fonts(&ctx);
    ctx
}

const TOP_MENUS: [&str; 8] = [
    "menu.file",
    "menu.edit",
    "menu.toolpath",
    "menu.tools",
    "menu.workspace",
    "menu.simulation",
    "menu.view",
    "menu.help",
];

/// Each top menu records at the shared door with a real rect and a closed
/// state. A click at the centre of `menu.file` opens it, and the next frame
/// holds its items under `menu.file.`. No id takes a `#n` suffix.
#[test]
fn the_menu_bar_records_its_menus_and_an_open_menu_its_items() {
    let ctx = context();
    let state = crate::state::AppState::new();

    let closed = frame(&ctx, &state, Vec::new());
    for id in TOP_MENUS {
        let w = closed
            .widgets
            .get(id)
            .unwrap_or_else(|| panic!("{id} not recorded: {:?}", closed.widgets.keys()));
        assert_eq!(w.kind, WidgetKind::Menu, "{id}");
        assert_eq!(w.open, Some(false), "{id}");
        assert!(w.rect.is_positive(), "{id}: empty rect {:?}", w.rect);
        assert!(
            w.rect.max.x <= 1280.0 && w.rect.min.y >= 0.0,
            "{id}: {:?}",
            w.rect
        );
    }
    assert!(
        !closed.widgets.keys().any(|k| k.starts_with("menu.file.")),
        "a closed menu records no item: {:?}",
        closed.widgets.keys()
    );

    let centre = closed.widgets["menu.file"].rect.center();
    let _ = frame(&ctx, &state, vec![Event::PointerMoved(centre)]);
    let _ = frame(&ctx, &state, vec![press(centre, true)]);
    let _ = frame(&ctx, &state, vec![press(centre, false)]);
    let open = frame(&ctx, &state, Vec::new());

    assert_eq!(
        open.widgets["menu.file"].open,
        Some(true),
        "menu.file opens"
    );
    for id in [
        "menu.file.import_stl",
        "menu.file.open_job_ctrl_o",
        "menu.file.save_job",
        "menu.file.export_g_code",
        "menu.file.direct_export_skip_wizard",
        "menu.file.preferences",
        "menu.file.quit",
    ] {
        let w = open
            .widgets
            .get(id)
            .unwrap_or_else(|| panic!("{id} not recorded: {:?}", open.widgets.keys()));
        assert!(w.rect.is_positive(), "{id}: empty rect");
        assert!(
            w.rect.min.y >= open.widgets["menu.file"].rect.max.y - 1.0,
            "{id} is under the menu button: {:?}",
            w.rect
        );
    }
    assert_eq!(
        open.widgets["menu.file.save_job"].kind,
        WidgetKind::MenuItem
    );
    assert_eq!(
        open.widgets["menu.file.direct_export_skip_wizard"].kind,
        WidgetKind::Menu
    );
    assert!(
        !open.widgets.keys().any(|k| k.contains('#')),
        "an id repeats: {:?}",
        open.widgets.keys()
    );
}

/// `begin_frame` keeps the whole frame before it as the last frame, so a
/// read before the UI pass sees every widget of the frame before.
#[test]
fn begin_frame_keeps_the_last_whole_frame() {
    let ctx = context();
    let state = crate::state::AppState::new();
    let drawn = frame(&ctx, &state, Vec::new());
    assert!(drawn.widgets.contains_key("menu.file"));

    let mut out = ctx.run_ui(input(Vec::new()), |ui| {
        begin_frame(ui.ctx());
        let last = last_frame(ui.ctx());
        assert_eq!(
            last.widgets.keys().collect::<Vec<_>>(),
            drawn.widgets.keys().collect::<Vec<_>>(),
            "the last frame is the frame before"
        );
        assert!(
            snapshot(ui.ctx()).widgets.is_empty(),
            "a new frame starts empty"
        );
    });
    out.textures_delta.clear();
}

/// A second widget with an id that the frame holds gets `#2`; a scope
/// guard puts its scope back on drop; a slug keeps letters and digits.
#[test]
fn a_repeated_id_takes_a_suffix_and_a_scope_ends_on_drop() {
    let ctx = context();
    let mut out = ctx.run_ui(input(Vec::new()), |ui| {
        begin_frame(ui.ctx());
        {
            let _scope = Scope::enter(ui.ctx(), "passes");
            let _ = ui.button("Depth").recorded(WidgetKind::Button, "Depth");
            let _ = ui.button("Depth").recorded(WidgetKind::Button, "Depth");
        }
        let _ = ui.button("Depth").recorded(WidgetKind::Button, "Depth");
    });
    out.textures_delta.clear();
    let snap = snapshot(&ctx);
    let ids: Vec<&str> = snap.widgets.keys().map(String::as_str).collect();
    assert_eq!(ids, ["depth", "passes.depth", "passes.depth#2"]);
    assert_eq!(slug("Open Job...  Ctrl+O"), "open_job_ctrl_o");
    assert_eq!(slug("\u{2026}"), "");
    assert_eq!(slug("Feeds & Speeds"), "feeds_speeds");
    let order: Vec<u32> = snap
        .in_record_order()
        .iter()
        .map(|(_, w)| w.order)
        .collect();
    assert_eq!(order, [0, 1, 2]);
}
