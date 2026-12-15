//! Stage 2 P4 (UI flow review 2026-12-11): every rail row has ONE row menu.
//!
//! The kit `RowMenu` draws the "…" menu and the right-click menu of a row
//! from one body. This sentry renders each rail row kind and checks:
//!
//! 1. the "…" menu and the right-click menu hold the same items, in order;
//! 2. the items are the lead rulings: Delete last, one word for one action,
//!    and no Rename, Duplicate or Delete on a Simulation row (ruling R-A);
//! 3. a Rename click sends `AppEvent::RenameRow`, and the controller selects
//!    the row and raises `PanelDrafts::focus_name`;
//! 4. no rail file draws a raw `context_menu` or a second row menu.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod limits_fixture;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::compute::{
    CollisionRequest, ComputeBackend, ComputeLane, ComputeMessage, ComputeRequest,
    GenerationControl, LaneSnapshot, SimulationRequest, ToolpathSubmitOutcome,
};
use rs_cam_viz::controller::AppController;
use rs_cam_viz::state::job::FaceUp;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::state::viewport::ToolpathMoveVisibility;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::automation::{self, WidgetKind};
use rs_cam_viz::ui::{AppEvent, setup_panel, sim_op_list, tokens, toolpath_panel};
use rs_cam_viz::ui_command::UiCommand;

/// The width of the rail panel in the harness: the default width of a
/// workspace side panel is near this, and every row fits in it.
const PANEL_WIDTH: f32 = 240.0;

/// The screen of the harness.
const SCREEN: egui::Vec2 = egui::vec2(1280.0, 800.0);

// ── fixtures ─────────────────────────────────────────────────────────

fn model() -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("rail_menus_fixture.svg"),
        name: "Rail fixture".to_owned(),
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

/// One tool, one model, and `setups` setups with one pocket each.
fn state_with(setups: usize) -> AppState {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    let mut builder = ProjectSessionBuilder::new().tool(tool).model(model());
    builder
        .add_toolpath(0, pocket(0, "Pocket"))
        .expect("pocket");
    if setups > 1 {
        let _back = builder.add_setup("Back".to_owned(), FaceUp::Bottom);
        builder
            .add_toolpath(1, pocket(1, "Back pocket"))
            .expect("back pocket");
    }
    let mut state = AppState::new();
    state.replace_session(builder.build());
    let _ = state.set_focus(Selection::None);
    state
}

/// A compute backend that accepts every submission and returns nothing.
struct SilentBackend;

impl ComputeBackend for SilentBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        Vec::new()
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> GenerationControl {
        GenerationControl::detached()
    }
}

// ── the harness ──────────────────────────────────────────────────────

/// A context with the app tokens and fonts. It does NOT set
/// `everything_is_visible` (as `limits_fixture::ctx` does): under that flag
/// egui reports every popup open, so a closed menu records its items.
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
        egui::Panel::left("rail_menus")
            .default_size(PANEL_WIDTH)
            .show(ui, |ui| draw(ui));
    });
    out.textures_delta.clear();
}

fn click(
    ctx: &egui::Context,
    pos: egui::Pos2,
    button: egui::PointerButton,
    draw: &mut impl FnMut(&mut egui::Ui),
) {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(ctx, vec![egui::Event::PointerMoved(pos), press(true)], draw);
    frame(ctx, vec![press(false)], draw);
    frame(ctx, Vec::new(), draw);
}

/// The local ids (after `<scope>.more.`) of the menu items and submenus
/// that the last frame recorded under `scope`, in record order.
fn items_of(ctx: &egui::Context, scope: &str) -> Vec<String> {
    let prefix = format!("{scope}.more.");
    automation::snapshot(ctx)
        .in_record_order()
        .into_iter()
        .filter(|(_, w)| matches!(w.kind, WidgetKind::MenuItem | WidgetKind::Menu))
        .filter_map(|(id, _)| id.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

/// The rect of the widget `id` in the last frame.
fn rect_of(ctx: &egui::Context, id: &str) -> egui::Rect {
    automation::snapshot(ctx)
        .widgets
        .get(id)
        .unwrap_or_else(|| panic!("the rail records no `{id}`"))
        .rect
}

/// A fresh context with two settled frames, so the layout is stable.
fn settled(draw: &mut impl FnMut(&mut egui::Ui), scope: &str) -> egui::Context {
    let ctx = ctx();
    frame(&ctx, Vec::new(), draw);
    frame(&ctx, Vec::new(), draw);
    assert!(
        items_of(&ctx, scope).is_empty(),
        "`{scope}` records menu items while its menu is closed: {:?}",
        items_of(&ctx, scope)
    );
    ctx
}

/// The items of the "…" menu of `scope`, after one click on the button.
fn more_menu(draw: &mut impl FnMut(&mut egui::Ui), scope: &str) -> Vec<String> {
    let ctx = settled(draw, scope);
    let button = rect_of(&ctx, &format!("{scope}.more"));
    click(&ctx, button.center(), egui::PointerButton::Primary, draw);
    items_of(&ctx, scope)
}

/// The items of the right-click menu of the row `row_id` (menu scope
/// `scope`). The right click lands on a free point of the row: the probe
/// walks across the row until the context menu opens.
fn context_menu(draw: &mut impl FnMut(&mut egui::Ui), row_id: &str, scope: &str) -> Vec<String> {
    for fraction in [0.5, 0.35, 0.65, 0.2, 0.8, 0.1] {
        let ctx = settled(draw, scope);
        let row = rect_of(&ctx, row_id);
        let pos = egui::pos2(row.left() + row.width() * fraction, row.center().y);
        click(&ctx, pos, egui::PointerButton::Secondary, draw);
        if automation::snapshot(&ctx)
            .widgets
            .contains_key(&format!("{scope}.context"))
        {
            return items_of(&ctx, scope);
        }
    }
    panic!("no right click on `{row_id}` opens a context menu");
}

/// Both menus of one row: they hold the same items, in the same order.
fn both_menus(draw: &mut impl FnMut(&mut egui::Ui), row_id: &str, scope: &str) -> Vec<String> {
    let more = more_menu(draw, scope);
    let context = context_menu(draw, row_id, scope);
    assert_eq!(
        more, context,
        "`{scope}`: the \u{2026} menu and the right-click menu differ"
    );
    more
}

/// The events of a click on item `item` of the "…" menu of `scope`.
fn click_item(
    draw: &mut impl FnMut(&mut egui::Ui),
    events: &std::cell::RefCell<Vec<AppEvent>>,
    scope: &str,
    item: &str,
) -> Vec<AppEvent> {
    let ctx = settled(draw, scope);
    let button = rect_of(&ctx, &format!("{scope}.more"));
    click(&ctx, button.center(), egui::PointerButton::Primary, draw);
    let target = rect_of(&ctx, &format!("{scope}.more.{item}"));
    events.borrow_mut().clear();
    click(&ctx, target.center(), egui::PointerButton::Primary, draw);
    std::mem::take(&mut *events.borrow_mut())
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

// ── the arms ─────────────────────────────────────────────────────────

#[test]
fn the_toolpath_card_and_the_setup_header_have_one_menu_each() {
    let mut state = state_with(2);
    let events = std::cell::RefCell::new(Vec::new());
    let mut draw = |ui: &mut egui::Ui| {
        let panel_ctx = toolpath_panel::PanelContext {
            analysis_simulating: false,
            plan: None,
            pending_confirm: None,
        };
        toolpath_panel::draw(ui, &mut state, &panel_ctx, &mut events.borrow_mut());
    };

    let card = both_menus(&mut draw, "rail.toolpaths.0", "rail.toolpaths.0");
    assert_eq!(
        card,
        ids(&[
            "generate",
            // Stage 6 P2: Hide / Show shows with Show all off too.
            "hide",
            "cutting_moves",
            "rapid_moves",
            "disable",
            "move_up",
            "move_down",
            "move_to_setup",
            "rename",
            "duplicate",
            "delete",
        ]),
        "the toolpath card menu"
    );

    let header = both_menus(
        &mut draw,
        "rail.toolpaths.setup.1",
        "rail.toolpaths.setup.1",
    );
    assert_eq!(
        header,
        ids(&["generate_setup", "rename", "delete_setup"]),
        "the Toolpaths setup header menu"
    );

    let sent = click_item(&mut draw, &events, "rail.toolpaths.1", "rename");
    let back = rs_cam_core::ToolpathId::from_raw(1);
    assert!(
        sent.iter()
            .any(|e| matches!(e, AppEvent::RenameRow(Selection::Toolpath(id)) if *id == back)),
        "Rename on the card sends RenameRow: {sent:?}"
    );
}

#[test]
fn the_setup_rail_rows_have_one_menu_each() {
    let mut state = state_with(2);
    let events = std::cell::RefCell::new(Vec::new());

    let card = {
        let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut events.borrow_mut());
        both_menus(&mut draw, "rail.setup.setup.0", "rail.setup.setup.0")
    };
    assert_eq!(
        card,
        ids(&["generate_setup", "rename", "delete_setup"]),
        "the setup card menu"
    );

    let _ = state.set_focus(Selection::Model(rs_cam_core::ids::ModelId::from_raw(1)));
    let model_row = {
        let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut events.borrow_mut());
        both_menus(&mut draw, "rail.setup.models.0", "rail.setup.models.0")
    };
    assert_eq!(
        model_row,
        ids(&["reload_from_disk", "delete"]),
        "the model row menu: no Rename and no Duplicate (no core command)"
    );

    let _ = state.set_focus(Selection::Tool(ToolId::from_raw(1)));
    let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut events.borrow_mut());
    let tool_row = both_menus(&mut draw, "rail.setup.tools.0", "rail.setup.tools.0");
    assert_eq!(
        tool_row,
        ids(&["rename", "duplicate", "delete"]),
        "the tool row menu"
    );
    let sent = click_item(&mut draw, &events, "rail.setup.tools.0", "rename");
    assert!(
        sent.iter().any(|e| matches!(
            e,
            AppEvent::RenameRow(Selection::Tool(id)) if *id == ToolId::from_raw(1)
        )),
        "Rename on the tool row sends RenameRow: {sent:?}"
    );
}

#[test]
fn the_last_setup_has_no_delete() {
    let state = state_with(1);
    let mut events = Vec::new();
    let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, &state, &mut events);
    let card = both_menus(&mut draw, "rail.setup.setup.0", "rail.setup.setup.0");
    assert_eq!(
        card,
        ids(&["generate_setup", "rename"]),
        "the menu of the last setup offers no Delete"
    );
}

#[test]
fn the_simulation_row_menu_has_no_edit_items_r_a() {
    let mut sim = limits_fixture::simulated_state(limits_fixture::Cut::InsideTheRigidityCap);
    let mut events = Vec::new();
    let mut draw = |ui: &mut egui::Ui| {
        let parts = sim.split_mut();
        sim_op_list::draw(
            ui,
            parts.simulation,
            parts.session,
            parts.gui,
            parts.viewport,
            &mut events,
        );
    };
    let row = both_menus(&mut draw, "rail.sim.0", "rail.sim.0");
    assert_eq!(
        row,
        ids(&[
            "jump_to_start",
            "show_in_toolpaths",
            "cutting_moves",
            "rapid_moves"
        ]),
        "the Simulation row menu (ruling R-A: no Rename, Duplicate or Delete)"
    );
}

#[test]
fn the_controller_answers_the_row_menu_events() {
    let mut controller = AppController::with_backend(SilentBackend);
    controller.state = state_with(2);
    let tp = rs_cam_core::ToolpathId::from_raw(1);

    controller.handle_internal_event(AppEvent::RenameRow(Selection::Toolpath(tp)));
    assert_eq!(*controller.state.focus(), Selection::Toolpath(tp));
    assert!(
        controller.state.panels.focus_name,
        "Rename raises the name focus flag"
    );

    let filters = ToolpathMoveVisibility {
        show_cutting: true,
        show_rapids: false,
    };
    controller.handle_internal_event(AppEvent::SetToolpathMoveVisibility(tp, filters));
    let stored = controller
        .state
        .viewport
        .toolpath_move_visibility
        .get(&tp)
        .copied()
        .expect("the filter entry");
    assert!(stored.show_cutting && !stored.show_rapids);

    let _ = controller.state.set_focus(Selection::None);
    controller.handle_internal_event(AppEvent::ShowInToolpaths(tp));
    assert_eq!(*controller.state.focus(), Selection::Toolpath(tp));
    let (_, queued) = controller.state_ref_and_events_mut();
    assert!(
        queued.iter().any(|e| matches!(
            e,
            AppEvent::Ui(UiCommand::SwitchWorkspace(Workspace::Toolpaths))
        )),
        "Show in Toolpaths opens the Toolpaths workspace: {queued:?}"
    );
}

// ── the source scan ──────────────────────────────────────────────────

/// The rail files. Each one draws its row menus through `RowMenu` only.
const RAIL_FILES: [&str; 3] = [
    "ui/setup_panel.rs",
    "ui/toolpath_panel.rs",
    "ui/sim_op_list.rs",
];

fn code_only(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(rel);
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    source
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first string literal after each `menu_button(` call.
fn menu_button_locals(code: &str) -> Vec<String> {
    code.match_indices("menu_button(")
        .filter_map(|(at, _)| {
            let rest = code.get(at..)?;
            let open = rest.find('"')?;
            let tail = rest.get(open + 1..)?;
            let close = tail.find('"')?;
            tail.get(..close).map(str::to_owned)
        })
        .collect()
}

#[test]
fn no_rail_file_draws_a_raw_row_menu() {
    for rel in RAIL_FILES {
        let code = code_only(rel);
        // Non-vacuity: each rail file attaches a RowMenu.
        assert!(
            code.contains("RowMenu::new(") || code.contains("row_menu("),
            "{rel} draws no RowMenu; the scan reads the wrong file"
        );
        assert!(
            !code.contains(".context_menu("),
            "{rel} draws a raw right-click menu; a row menu is `RowMenu` \
             (Stage 2 P4)"
        );
        let allowed: &[&str] = match rel {
            // The `+` add menu of a setup: not a row menu.
            "ui/toolpath_panel.rs" => &["add"],
            // The "+ Add tool" line of the Tools tree and its two library
            // submenus (Stage 4 P1): not a row menu.
            "ui/setup_panel.rs" => &["add", "", ""],
            _ => &[],
        };
        assert_eq!(
            menu_button_locals(&code),
            ids(allowed),
            "{rel}: a `menu_button` beside the row menus"
        );
    }
}

/// Every text that `shape` paints, the texts inside a `Shape::Vec` too.
fn shape_texts(shape: &egui::Shape, out: &mut Vec<String>) {
    if let egui::Shape::Text(text) = shape {
        out.push(text.galley.text().to_owned());
    }
    if let egui::Shape::Vec(shapes) = shape {
        for inner in shapes {
            shape_texts(inner, out);
        }
    }
}

/// Integration item 6: a disabled row-menu item paints its reason on
/// hover. egui shows `on_hover_text` only on an enabled widget, so the kit
/// also gives the reason through `on_disabled_hover_text`.
#[test]
fn a_disabled_row_menu_item_shows_its_reason_on_hover() {
    const REASON: &str = "The probe item is locked for this test.";
    let mut events = Vec::new();
    let mut draw = |ui: &mut egui::Ui| {
        let row = ui.add(egui::Label::new("Probe row").sense(egui::Sense::click()));
        rs_cam_viz::ui::components::RowMenu::new("probe".to_owned())
            .section(vec![
                rs_cam_viz::ui::components::RowMenuItem::new("Locked", AppEvent::ExportSetupSheet)
                    .enabled(false)
                    .hover(REASON),
            ])
            .attach(ui, &row, &mut events);
    };
    let ctx = settled(&mut draw, "probe");
    ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    let button = rect_of(&ctx, "probe.more");
    click(
        &ctx,
        button.center(),
        egui::PointerButton::Primary,
        &mut draw,
    );
    let item = rect_of(&ctx, "probe.more.locked").center();

    // The pointer moves onto the item, then stays still while the time
    // passes: a tooltip shows only after the pointer rests.
    let mut texts = Vec::new();
    for step in 0..4_u32 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            time: Some(10.0 + f64::from(step)),
            events: if step == 0 {
                vec![egui::Event::PointerMoved(item)]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            automation::begin_frame(ui.ctx());
            egui::Panel::left("rail_menus")
                .default_size(PANEL_WIDTH)
                .show(ui, |ui| draw(ui));
        });
        out.textures_delta.clear();
        for clipped in &out.shapes {
            shape_texts(&clipped.shape, &mut texts);
        }
    }
    assert!(
        texts.iter().any(|t| t == "Locked"),
        "non-vacuity: the open menu did not paint its item: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == REASON),
        "the disabled item did not paint its reason on hover: {texts:?}"
    );
}
