//! GUI fix plan Stage 4 P1: the rows of the Setup rail have ONE shape.
//!
//! - A click on a row selects. A row with a tree (Models, Tools) draws a
//!   turning triangle and records its open state; the selection is the only
//!   disclosure state. A row without a tree (Stock, Machine) records none.
//! - A "+" line names its action: "+ Import model" and "+ Add tool" are the
//!   last lines of an open tree (ruling L7) and the only lines of an empty
//!   list (ruling L9), "+ Add setup" ends the rail.
//! - No resource row carries a "…" menu. The kit row menu of a list row
//!   (a model, a tool, a setup card) stays.
//!
//! The sentry renders `setup_panel::draw` in an egui harness and reads the
//! `automation` records of the last frame.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder};
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot, WidgetKind};
use rs_cam_viz::ui::{AppEvent, setup_panel, tokens};

/// The width of the rail panel in the harness.
const PANEL_WIDTH: f32 = 240.0;

/// The screen of the harness.
const SCREEN: egui::Vec2 = egui::vec2(1280.0, 800.0);

/// The resource rows with a tree.
const TREE_ROWS: [&str; 2] = ["rail.setup.models", "rail.setup.tools"];

/// The resource rows without a tree.
const FLAT_ROWS: [&str; 2] = ["rail.setup.stock", "rail.setup.machine"];

// ── fixture ──────────────────────────────────────────────────────────

fn model() -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("s4_fixture.svg"),
        name: "S4 fixture".to_owned(),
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

/// One tool, one model, one setup, with `focus` selected.
fn state(focus: Selection) -> AppState {
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let builder = ProjectSessionBuilder::new().tool(tool).model(model());
    let mut state = AppState::new();
    state.replace_session(builder.build());
    state.workspace = Workspace::Setup;
    let _ = state.set_focus(focus);
    state
}

fn model_focus() -> Selection {
    Selection::Model(rs_cam_core::ids::ModelId::from_raw(1))
}

fn tool_focus() -> Selection {
    Selection::Tool(ToolId::from_raw(1))
}

// ── harness ──────────────────────────────────────────────────────────

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn frame(ctx: &egui::Context, events: Vec<egui::Event>, draw: &mut impl FnMut(&mut egui::Ui)) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::left("s4_rail")
            .default_size(PANEL_WIDTH)
            .show(ui, |ui| draw(ui));
    });
    out.textures_delta.clear();
}

/// Draw the rail for `focus` in two frames and return the records of the
/// last frame.
fn rail(focus: Selection) -> UiAutomationSnapshot {
    let state = state(focus);
    let ctx = ctx();
    let mut sent = Vec::new();
    let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut sent);
    frame(&ctx, Vec::new(), &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    automation::snapshot(&ctx)
}

/// The label, kind and open state of `id`. Panics when `id` is not
/// recorded.
fn record(snap: &UiAutomationSnapshot, id: &str) -> (String, WidgetKind, Option<bool>) {
    let widget = snap
        .widgets
        .get(id)
        .unwrap_or_else(|| panic!("the rail records no `{id}`"));
    (widget.label.clone(), widget.kind, widget.open)
}

// ── the arms ─────────────────────────────────────────────────────────

/// A row with a tree records its open state, and the selection opens the
/// tree. A row without a tree records no open state.
#[test]
fn a_row_with_a_tree_turns_its_mark() {
    let closed = rail(Selection::None);
    for id in TREE_ROWS {
        let (_, kind, open) = record(&closed, id);
        assert_eq!(kind, WidgetKind::Row, "`{id}` is not a row");
        assert_eq!(
            open,
            Some(false),
            "`{id}` has a tree: it records a closed disclosure"
        );
    }
    for id in FLAT_ROWS {
        let (_, kind, open) = record(&closed, id);
        assert_eq!(kind, WidgetKind::Row, "`{id}` is not a row");
        assert_eq!(open, None, "`{id}` has no tree: it records no disclosure");
    }

    let models = rail(model_focus());
    assert_eq!(record(&models, "rail.setup.models").2, Some(true));
    assert_eq!(record(&models, "rail.setup.tools").2, Some(false));

    let tools = rail(tool_focus());
    assert_eq!(record(&tools, "rail.setup.tools").2, Some(true));
    assert_eq!(record(&tools, "rail.setup.models").2, Some(false));
}

/// Each "+" line names its action. A closed tree shows no "+" line
/// (ruling L7). No record has the bare label "+".
#[test]
fn each_add_line_names_its_action() {
    let closed = rail(Selection::None);
    assert!(
        !closed.widgets.contains_key("rail.setup.models.import")
            && !closed.widgets.contains_key("rail.setup.tools.add"),
        "a closed tree shows no \"+\" line"
    );
    assert_eq!(
        record(&closed, "rail.setup.add_setup"),
        ("+ Add setup".to_owned(), WidgetKind::Button, None)
    );

    let models = rail(model_focus());
    assert_eq!(
        record(&models, "rail.setup.models.import"),
        ("+ Import model".to_owned(), WidgetKind::Button, None)
    );
    assert!(!models.widgets.contains_key("rail.setup.tools.add"));

    let tools = rail(tool_focus());
    let (label, kind, open) = record(&tools, "rail.setup.tools.add");
    assert_eq!(label, "+ Add tool");
    assert_eq!(kind, WidgetKind::Menu, "\"+ Add tool\" opens a menu");
    assert_eq!(open, Some(false));
    assert!(!tools.widgets.contains_key("rail.setup.models.import"));

    for snap in [&closed, &models, &tools] {
        // Non-vacuity: the frame holds records.
        assert!(snap.widgets.len() > 4, "the rail records too few widgets");
        for (id, widget) in &snap.widgets {
            assert_ne!(
                widget.label.trim(),
                "+",
                "`{id}` has the bare label \"+\"; a \"+\" line names its action"
            );
        }
    }
}

/// Ruling L9: a project with no model and no tool shows both "+" lines at
/// once. An empty list has no tree to open, and the add is its one act.
#[test]
fn an_empty_list_shows_its_add_line() {
    let mut state = AppState::new();
    state.replace_session(ProjectSessionBuilder::new().build());
    state.workspace = Workspace::Setup;
    let ctx = ctx();
    let mut sent = Vec::new();
    let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut sent);
    frame(&ctx, Vec::new(), &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    let snap = automation::snapshot(&ctx);
    assert_eq!(
        record(&snap, "rail.setup.models.import").0,
        "+ Import model"
    );
    assert_eq!(record(&snap, "rail.setup.tools.add").0, "+ Add tool");
    // An empty list has no triangle: it records no open state.
    for id in TREE_ROWS {
        assert_eq!(record(&snap, id).2, None, "`{id}` is empty");
    }
}

/// No resource row carries a "…" menu. Each row menu of the rail belongs
/// to a list row (`rail.setup.<list>.<index>.more`).
#[test]
fn no_rail_row_has_a_more_menu() {
    let mut row_menus = 0;
    for focus in [Selection::None, model_focus(), tool_focus()] {
        let snap = rail(focus);
        for row in TREE_ROWS.iter().chain(FLAT_ROWS.iter()) {
            assert!(snap.widgets.contains_key(*row), "the rail lost `{row}`");
            let more = format!("{row}.more");
            assert!(
                !snap.widgets.contains_key(&more),
                "the resource row `{row}` carries a \"…\" menu `{more}`"
            );
        }
        for (id, widget) in &snap.widgets {
            if widget.kind != WidgetKind::RowMenu || !id.starts_with("rail.setup.") {
                continue;
            }
            row_menus += 1;
            let owner = id
                .strip_suffix(".more")
                .unwrap_or_else(|| panic!("the row menu `{id}` is not a `.more` button"));
            let index = owner.rsplit('.').next().unwrap_or_default();
            assert!(
                index.parse::<usize>().is_ok(),
                "the row menu `{id}` belongs to no list row"
            );
        }
    }
    // Non-vacuity: the setup card and the open lists record row menus.
    assert!(row_menus >= 3, "the rail records {row_menus} row menus");
}

/// A click on "+ Add setup" sends `AddSetup`.
#[test]
fn the_add_setup_line_adds_a_setup() {
    let state = state(Selection::None);
    let ctx = ctx();
    let sent = std::cell::RefCell::new(Vec::new());
    let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut sent.borrow_mut());
    frame(&ctx, Vec::new(), &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    let rect = automation::snapshot(&ctx)
        .widgets
        .get("rail.setup.add_setup")
        .expect("the rail records `rail.setup.add_setup`")
        .rect;
    sent.borrow_mut().clear();
    let pos = rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        &ctx,
        vec![egui::Event::PointerMoved(pos), press(true)],
        &mut draw,
    );
    frame(&ctx, vec![press(false)], &mut draw);
    let sent = sent.into_inner();
    assert!(
        sent.iter().any(|e| matches!(e, AppEvent::AddSetup)),
        "a click on \"+ Add setup\" sends AddSetup: {sent:?}"
    );
}
