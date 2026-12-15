//! GUI fix plan Stage 3, P2: the menus read one action table.
//!
//! `ui/actions.rs` holds `ACTIONS`, the one table of the commands that a
//! menu or a key reaches. This sentry checks:
//!
//! 1. each top menu of the real menu bar records exactly the items of the
//!    `ACTIONS` rows of that menu (the slug of each label), and the
//!    reverse;
//! 2. the Direct export submenu records the rows of its menu, with one
//!    setup item for each setup;
//! 3. `ui/menu_bar.rs` draws no button and reads no key by itself (a
//!    source scan with the comments stripped, and an anchor of eight
//!    `menu_button` calls);
//! 4. a global key through `menu_bar::draw` sends the event of its row,
//!    and a focused text field keeps its keys.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::job::FaceUp;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::actions::{ACTIONS, MenuId};
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot};
use rs_cam_viz::ui::{AppEvent, menu_bar, tokens};

// ── fixtures ─────────────────────────────────────────────────────────

fn model() -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("menu_table_fixture.svg"),
        name: "Menu fixture".to_owned(),
        kind: Some(ModelKind::Svg),
        mesh: None,
        items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
            Polygon2::rectangle(0.0, 0.0, 10.0, 10.0),
        ])),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    }
}

fn pocket(raw: usize, name: &str) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(raw),
        name: name.to_owned(),
        enabled: true,
        operation: OperationConfig::Pocket(Default::default()),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(ToolId::from_raw(1)),
        model_id: rs_cam_core::ids::ModelId::from_raw(1),
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        stock_source: Default::default(),
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        rest_analysis: Default::default(),
        planner_origin: None,
    }
}

/// One tool, one model, two setups with one pocket each; the first pocket
/// is the focus.
fn state() -> AppState {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    let mut builder = ProjectSessionBuilder::new().tool(tool).model(model());
    builder
        .add_toolpath(0, pocket(0, "Pocket"))
        .expect("pocket");
    let _back = builder.add_setup("Back".to_owned(), FaceUp::Bottom);
    builder
        .add_toolpath(1, pocket(1, "Back pocket"))
        .expect("back pocket");
    let mut state = AppState::new();
    state.replace_session(builder.build());
    let _ = state.set_focus(Selection::Toolpath(rs_cam_core::ToolpathId::from_raw(0)));
    state
}

// ── harness ──────────────────────────────────────────────────────────

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    ctx
}

/// A window of 1280 x 800 logical points. The frame starts with the held
/// `modifiers`.
fn input(events: Vec<Event>, modifiers: Modifiers) -> RawInput {
    let mut all = vec![Event::ModifiersChanged(modifiers)];
    all.extend(events);
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
        events: all,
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

/// Draw the real menu bar for one frame; return the record and the
/// events of the frame.
fn frame(
    ctx: &egui::Context,
    state: &AppState,
    events: Vec<Event>,
    modifiers: Modifiers,
) -> (UiAutomationSnapshot, Vec<AppEvent>) {
    let mut app_events = Vec::new();
    let mut out = ctx.run_ui(input(events, modifiers), |ui| {
        automation::begin_frame(ui.ctx());
        menu_bar::draw(ui, state, &mut app_events);
    });
    out.textures_delta.clear();
    (automation::snapshot(ctx), app_events)
}

/// The ids one level under `scope.` in the record.
fn children(snapshot: &UiAutomationSnapshot, scope: &str) -> BTreeSet<String> {
    let prefix = format!("{scope}.");
    snapshot
        .widgets
        .keys()
        .filter_map(|id| id.strip_prefix(&prefix))
        .filter(|rest| !rest.contains('.'))
        .map(str::to_owned)
        .collect()
}

/// The slugs of the `ACTIONS` rows of `menu`.
fn table_slugs(menu: MenuId) -> BTreeSet<String> {
    ACTIONS
        .iter()
        .filter(|row| row.menu == menu)
        .map(|row| automation::slug(row.label()))
        .collect()
}

const TOP_MENUS: [(&str, MenuId); 8] = [
    ("file", MenuId::File),
    ("edit", MenuId::Edit),
    ("toolpath", MenuId::Toolpath),
    ("tools", MenuId::Tools),
    ("workspace", MenuId::Workspace),
    ("simulation", MenuId::Simulation),
    ("view", MenuId::View),
    ("help", MenuId::Help),
];

// ── 1. each top menu holds the rows of its menu ──────────────────────

#[test]
fn each_top_menu_records_the_rows_of_its_menu_and_no_other_item() {
    let state = state();
    for (name, menu) in TOP_MENUS {
        let ctx = context();
        let (closed, _) = frame(&ctx, &state, Vec::new(), Modifiers::NONE);
        let id = format!("menu.{name}");
        let centre = closed
            .widgets
            .get(&id)
            .unwrap_or_else(|| panic!("{id} not recorded: {:?}", closed.widgets.keys()))
            .rect
            .center();
        let _ = frame(
            &ctx,
            &state,
            vec![Event::PointerMoved(centre)],
            Modifiers::NONE,
        );
        let _ = frame(&ctx, &state, vec![press(centre, true)], Modifiers::NONE);
        let _ = frame(&ctx, &state, vec![press(centre, false)], Modifiers::NONE);
        let (open, _) = frame(&ctx, &state, Vec::new(), Modifiers::NONE);
        assert_eq!(
            open.widgets.get(&id).and_then(|w| w.open),
            Some(true),
            "{id} opens"
        );

        let recorded = children(&open, &id);
        let expected = table_slugs(menu);
        assert!(!expected.is_empty(), "{id}: the table holds no row");
        assert_eq!(
            recorded, expected,
            "{id}: the recorded items differ from the ACTIONS rows of the menu"
        );
    }
}

// ── 2. the Direct export submenu ─────────────────────────────────────

#[test]
fn the_direct_export_submenu_records_its_rows_and_one_item_per_setup() {
    let state = state();
    let ctx = context();
    let scope = "menu.file.direct_export_skip_wizard";
    let mut events = Vec::new();
    let mut out = ctx.run_ui(input(Vec::new(), Modifiers::NONE), |ui| {
        automation::begin_frame(ui.ctx());
        let _scope = automation::Scope::enter(ui.ctx(), scope);
        rs_cam_viz::ui::actions::menu_items(ui, MenuId::DirectExport, &state, &mut events);
    });
    out.textures_delta.clear();
    let recorded = children(&automation::snapshot(&ctx), scope);

    let setups = state.session().list_setups();
    assert_eq!(setups.len(), 2, "the fixture holds two setups");
    let family = automation::slug("Setup");
    let mut expected: BTreeSet<String> = table_slugs(MenuId::DirectExport)
        .into_iter()
        .filter(|slug| *slug != family)
        .collect();
    for setup in setups {
        expected.insert(automation::slug(&format!("Setup: {}", setup.name)));
    }
    assert_eq!(recorded, expected);
}

// ── 3. the menu bar draws no item and reads no key ───────────────────

fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|line| match line.find("//") {
            Some(at) => line.get(..at).unwrap_or(line),
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_menu_bar_source_draws_no_button_and_reads_no_key() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/menu_bar.rs");
    let source = strip_comments(&std::fs::read_to_string(&path).expect("read menu_bar.rs"));
    assert_eq!(
        source.matches("automation::menu_button(").count(),
        8,
        "anchor: the menu bar draws eight menus"
    );
    for needle in [
        ".button(",
        "Button::",
        "key_pressed",
        "consume_shortcut",
        "consume_key",
    ] {
        assert!(
            !source.contains(needle),
            "menu_bar.rs holds `{needle}`: draw the item from ui/actions.rs"
        );
    }
}

// ── 4. a global key sends the event of its row ───────────────────────

fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn a_global_key_sends_the_event_of_its_row_once() {
    let state = state();
    let ctx = context();
    let command = Modifiers::COMMAND;
    let (_, events) = frame(&ctx, &state, vec![key_event(Key::S, command)], command);
    assert!(
        matches!(events.as_slice(), [AppEvent::SaveJob]),
        "Ctrl+S sends SaveJob once: {events:?}"
    );

    let redo = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    let (_, events) = frame(&ctx, &state, vec![key_event(Key::Z, redo)], redo);
    assert!(
        matches!(events.as_slice(), [AppEvent::Redo]),
        "Ctrl+Shift+Z sends Redo and not Undo: {events:?}"
    );

    let (_, events) = frame(&ctx, &state, vec![key_event(Key::Z, command)], command);
    assert!(
        matches!(events.as_slice(), [AppEvent::Undo]),
        "Ctrl+Z sends Undo: {events:?}"
    );

    // A focused widget keeps its keys: Ctrl+Z undoes the text.
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("a_text_field")));
    let (_, events) = frame(&ctx, &state, vec![key_event(Key::Z, command)], command);
    assert!(
        events.is_empty(),
        "a focused widget keeps Ctrl+Z: {events:?}"
    );
    // Save is not a text key: Ctrl+S saves while a field has focus.
    // egui drops the focus of an id that no widget draws, so ask again.
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("a_text_field")));
    assert!(
        ctx.memory(|memory| memory.focused().is_some()),
        "the field has focus"
    );
    let (_, events) = frame(&ctx, &state, vec![key_event(Key::S, command)], command);
    assert!(
        matches!(events.as_slice(), [AppEvent::SaveJob]),
        "Ctrl+S saves while a field has focus: {events:?}"
    );
}
