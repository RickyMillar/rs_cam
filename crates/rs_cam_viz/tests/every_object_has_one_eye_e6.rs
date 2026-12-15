//! GUI fix plan Stage 6 P2: every object row carries ONE eye, the kit eye
//! (`ui::components::eye`).
//!
//! The sentry renders the Setup rail and the Toolpaths rail and checks:
//!
//! 1. with "Draw" on "Selected", the rails record `rail.setup.models.eye`,
//!    `rail.setup.stock.eye` and `rail.toolpaths.<i>.eye`; the draw scope
//!    is the labelled choice `rail.toolpaths.draw` (Stage 6 P4, ruling L6),
//!    not an eye;
//! 2. a visible toolpath that does not draw now paints the dim eye, and the
//!    selected one paints the shown eye;
//! 3. a click on a toolpath eye flips `ToolpathRuntime::visible` through the
//!    controller, and a click on the stock eye flips the stock display;
//!    with Box and Solid both on, one click hides the stock (Stage 6 P5);
//! 4. no file under `src/ui/` other than `tokens.rs` holds an eye glyph;
//! 5. (Stage 6 P3) the inspector's Obstacles header and Alignment pins
//!    header carry an eye (`obstacles.eye`, `pins.eye`), the eye face reads
//!    the registry row, and a click sends `ViewAction::ToggleOverlay`.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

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
use rs_cam_viz::state::overlays::StockDisplay;
use rs_cam_viz::state::runtime::ToolpathRuntime;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::actions::ViewAction;
use rs_cam_viz::ui::automation::{self, WidgetKind};
use rs_cam_viz::ui::overlays::registry;
use rs_cam_viz::ui::{AppEvent, properties, setup_panel, tokens, toolpath_panel};
use rs_cam_viz::ui_command::UiCommand;

/// The width of the rail panel in the harness.
const PANEL_WIDTH: f32 = 240.0;

/// The screen of the harness.
const SCREEN: egui::Vec2 = egui::vec2(1280.0, 800.0);

/// The automation label of each eye face (`components/eye.rs`).
const SHOWN: &str = "Shown";
const DIM: &str = "Shown, not drawn now";
const HIDDEN: &str = "Hidden";

// ── fixtures ─────────────────────────────────────────────────────────

fn model() -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("eye_fixture.svg"),
        name: "Eye fixture".to_owned(),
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

/// One tool, one model, one setup with two pockets. Each pocket has a
/// visible runtime entry. "Show all" is off and nothing is selected.
fn state() -> AppState {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    let mut builder = ProjectSessionBuilder::new().tool(tool).model(model());
    builder.add_toolpath(0, pocket(0, "First")).expect("first");
    builder
        .add_toolpath(0, pocket(1, "Second"))
        .expect("second");
    let mut state = AppState::new();
    state.replace_session(builder.build());
    for raw in [0, 1] {
        state.gui.toolpath_rt.insert(
            rs_cam_core::ToolpathId::from_raw(raw),
            ToolpathRuntime::new(true),
        );
    }
    let _ = state.set_focus(Selection::None);
    state.viewport.show_all_toolpaths = false;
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
        egui::Panel::left("eye_rail")
            .default_size(PANEL_WIDTH)
            .show(ui, |ui| draw(ui));
    });
    out.textures_delta.clear();
}

/// Two frames, so the layout is stable.
fn settle(ctx: &egui::Context, draw: &mut impl FnMut(&mut egui::Ui)) {
    frame(ctx, Vec::new(), draw);
    frame(ctx, Vec::new(), draw);
}

fn click(ctx: &egui::Context, pos: egui::Pos2, draw: &mut impl FnMut(&mut egui::Ui)) {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(ctx, vec![egui::Event::PointerMoved(pos), press(true)], draw);
    frame(ctx, vec![press(false)], draw);
}

/// The label and rect of the eye `id` in the last frame. Panics when the
/// eye is not recorded or is not a button.
fn eye_of(ctx: &egui::Context, id: &str) -> (String, egui::Rect) {
    let snap = automation::snapshot(ctx);
    let widget = snap
        .widgets
        .get(id)
        .unwrap_or_else(|| panic!("the rail records no eye `{id}`"));
    assert_eq!(widget.kind, WidgetKind::Button, "`{id}` is not a button");
    (widget.label.clone(), widget.rect)
}

// ── the arms ─────────────────────────────────────────────────────────

/// The Setup rail: the Models row and the Stock row carry an eye. A click
/// on the stock eye switches the stock display through the registry.
#[test]
fn the_setup_rail_rows_carry_an_eye_e6() {
    let mut controller = AppController::with_backend(SilentBackend);
    controller.state = state();
    controller.state.workspace = Workspace::Setup;
    let before = registry::stock_display(&controller.state);

    let ctx = ctx();
    let sent = std::cell::RefCell::new(Vec::new());
    {
        let state = &controller.state;
        let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, state, &mut sent.borrow_mut());
        settle(&ctx, &mut draw);
        assert!(!state.viewport.show_all_toolpaths);
        let _ = eye_of(&ctx, "rail.setup.models.eye");
        let (label, rect) = eye_of(&ctx, "rail.setup.stock.eye");
        let expected = if before == StockDisplay::Off {
            HIDDEN
        } else {
            SHOWN
        };
        assert_eq!(label, expected, "the stock eye reads the stock display");
        sent.borrow_mut().clear();
        click(&ctx, rect.center(), &mut draw);
    }
    let sent = sent.into_inner();
    assert!(
        sent.iter().any(|e| matches!(e, AppEvent::View(_))),
        "a click on the stock eye sends a view action: {sent:?}"
    );
    for event in sent {
        controller.handle_internal_event(event);
    }
    let after = registry::stock_display(&controller.state);
    assert_eq!(
        after == StockDisplay::Off,
        before != StockDisplay::Off,
        "the stock eye flips the stock between Off and drawn ({before:?} -> {after:?})"
    );
}

/// Stage 6 P2 open point 5: with Box and Solid both on (MCP can set
/// both), ONE click on the stock eye hides the stock. The eye sends
/// `ViewAction::SetStockDisplay(Off)`, and the handler writes both rows
/// through `registry::set_stock_display`.
#[test]
fn one_click_on_the_stock_eye_hides_box_and_solid_e6() {
    let mut controller = AppController::with_backend(SilentBackend);
    controller.state = state();
    controller.state.workspace = Workspace::Setup;
    controller.state.viewport.show_stock = true;
    controller.state.viewport.show_stock_solid = true;
    assert_eq!(
        registry::stock_display(&controller.state),
        StockDisplay::Solid,
        "non-vacuity: the fixture draws the stock"
    );

    let ctx = ctx();
    let sent = std::cell::RefCell::new(Vec::new());
    {
        let state = &controller.state;
        let mut draw = |ui: &mut egui::Ui| setup_panel::draw(ui, state, &mut sent.borrow_mut());
        settle(&ctx, &mut draw);
        let (label, rect) = eye_of(&ctx, "rail.setup.stock.eye");
        assert_eq!(label, SHOWN, "the stock eye reads the stock display");
        sent.borrow_mut().clear();
        click(&ctx, rect.center(), &mut draw);
    }
    let sent = sent.into_inner();
    assert!(
        sent.iter().any(|e| matches!(
            e,
            AppEvent::View(ViewAction::SetStockDisplay(StockDisplay::Off))
        )),
        "the stock eye sends SetStockDisplay(Off): {sent:?}"
    );
    for event in sent {
        controller.handle_internal_event(event);
    }
    let viewport = &controller.state.viewport;
    assert!(
        !viewport.show_stock && !viewport.show_stock_solid,
        "one click hides the box and the solid block"
    );
    assert_eq!(
        registry::stock_display(&controller.state),
        StockDisplay::Off
    );
}

/// The Toolpaths rail with "Draw" on "Selected": each card eye draws, and
/// the draw scope is the "Draw" choice, not an eye (ruling L6). A visible card that does not draw now is dim; the
/// selected card is shown; a click hides a toolpath.
#[test]
fn every_toolpath_card_has_an_eye_with_show_all_off_e6() {
    let mut controller = AppController::with_backend(SilentBackend);
    controller.state = state();
    controller.state.workspace = Workspace::Toolpaths;
    let first = rs_cam_core::ToolpathId::from_raw(0);
    let second = rs_cam_core::ToolpathId::from_raw(1);

    let panel_ctx = toolpath_panel::PanelContext {
        analysis_simulating: false,
        plan: None,
        pending_confirm: None,
    };
    let ctx = ctx();
    let mut sent = Vec::new();

    // Nothing selected: both cards may draw but do not draw now.
    {
        let state = &mut controller.state;
        let mut draw = |ui: &mut egui::Ui| toolpath_panel::draw(ui, state, &panel_ctx, &mut sent);
        settle(&ctx, &mut draw);
    }
    assert!(!controller.state.viewport.show_all_toolpaths);
    let snap = automation::snapshot(&ctx);
    let scope = snap
        .widgets
        .get("rail.toolpaths.draw")
        .unwrap_or_else(|| panic!("the rail records no `rail.toolpaths.draw` choice"));
    assert_eq!(
        scope.kind,
        WidgetKind::Segmented,
        "the draw scope is a choice"
    );
    for option in ["selected", "all"] {
        assert!(
            snap.widgets
                .contains_key(&format!("rail.toolpaths.draw.{option}")),
            "the draw scope offers `{option}`"
        );
    }
    assert!(
        !snap.widgets.contains_key("rail.toolpaths.show_all"),
        "the Show all eye is gone (ruling L6)"
    );
    for index in [0, 1] {
        let (label, _) = eye_of(&ctx, &format!("rail.toolpaths.{index}.eye"));
        assert_eq!(label, DIM, "card {index} with no selection");
    }

    // The first card selected: its eye is shown, the second stays dim.
    let _ = controller.state.set_focus(Selection::Toolpath(first));
    {
        let state = &mut controller.state;
        let mut draw = |ui: &mut egui::Ui| toolpath_panel::draw(ui, state, &panel_ctx, &mut sent);
        settle(&ctx, &mut draw);
    }
    assert_eq!(eye_of(&ctx, "rail.toolpaths.0.eye").0, SHOWN);
    assert_eq!(eye_of(&ctx, "rail.toolpaths.1.eye").0, DIM);

    // A click on the second eye hides the second toolpath.
    let (_, rect) = eye_of(&ctx, "rail.toolpaths.1.eye");
    sent.clear();
    {
        let state = &mut controller.state;
        let mut draw = |ui: &mut egui::Ui| toolpath_panel::draw(ui, state, &panel_ctx, &mut sent);
        click(&ctx, rect.center(), &mut draw);
    }
    assert!(
        sent.iter().any(|e| matches!(
            e,
            AppEvent::Ui(UiCommand::ToggleToolpathVisibility(id)) if *id == second
        )),
        "a click on the eye sends ToggleToolpathVisibility: {sent:?}"
    );
    for event in std::mem::take(&mut sent) {
        controller.handle_internal_event(event);
    }
    assert!(
        !controller
            .state
            .gui
            .toolpath_rt
            .get(&second)
            .expect("the second runtime")
            .visible,
        "the click hides the second toolpath"
    );
    {
        let state = &mut controller.state;
        let mut draw = |ui: &mut egui::Ui| toolpath_panel::draw(ui, state, &panel_ctx, &mut sent);
        settle(&ctx, &mut draw);
    }
    assert_eq!(eye_of(&ctx, "rail.toolpaths.1.eye").0, HIDDEN);
}

// ── the inspector header eyes (Stage 6 P3) ───────────────────────────

/// The width of the inspector in the application (STAGE6_DESIGN §1).
const INSPECTOR_WIDTH: f32 = 340.0;

/// One inspector frame of `state` at the application width.
fn inspector_frame(
    ctx: &egui::Context,
    state: &mut AppState,
    events: Vec<egui::Event>,
    sent: &mut Vec<AppEvent>,
) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::right("eye_inspector")
            .default_size(INSPECTOR_WIDTH)
            .show(ui, |ui| properties::draw(ui, state, sent));
    });
    out.textures_delta.clear();
}

/// The face that the header eye of the registry row `row` must paint.
fn face_of(state: &AppState, row: &str) -> &'static str {
    let row = registry::row(row).expect("the row is registered");
    match ((row.get)(state), row.precondition(state).is_ready()) {
        (true, true) => SHOWN,
        (true, false) => DIM,
        (false, _) => HIDDEN,
    }
}

/// Render the inspector page of `focus`, check the header eye `eye` against
/// the registry row `row`, click it, and return the events of the click.
fn header_eye_click(focus: impl Fn(&AppState) -> Selection, eye: &str, row: &str) -> Vec<AppEvent> {
    let ctx = ctx();
    let mut state = AppState::new();
    let selection = focus(&state);
    let _ = state.set_focus(selection);
    let mut sent = Vec::new();
    inspector_frame(&ctx, &mut state, Vec::new(), &mut sent);
    inspector_frame(&ctx, &mut state, Vec::new(), &mut sent);
    let (label, rect) = eye_of(&ctx, eye);
    assert_eq!(label, face_of(&state, row), "`{eye}` reads the row `{row}`");
    sent.clear();
    let pos = rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    inspector_frame(
        &ctx,
        &mut state,
        vec![egui::Event::PointerMoved(pos), press(true)],
        &mut sent,
    );
    inspector_frame(&ctx, &mut state, vec![press(false)], &mut sent);
    sent
}

/// The Obstacles header of the setup page carries the eye of the
/// `obstacles` row, and a click sends its toggle.
#[test]
fn the_obstacles_header_carries_an_eye_e6() {
    let sent = header_eye_click(
        |state| {
            let setups = state.session().list_setups();
            Selection::Setup(setups.first().expect("the project has a setup").id)
        },
        "obstacles.eye",
        "obstacles",
    );
    assert!(
        sent.iter()
            .any(|e| matches!(e, AppEvent::View(ViewAction::ToggleOverlay("obstacles")))),
        "a click on the obstacles eye toggles the `obstacles` row: {sent:?}"
    );
}

/// The Alignment pins header of the stock page carries the eye of the
/// `alignment_pins` row, and a click sends its toggle.
#[test]
fn the_pins_header_carries_an_eye_e6() {
    let sent = header_eye_click(|_| Selection::Stock, "pins.eye", "alignment_pins");
    assert!(
        sent.iter().any(|e| matches!(
            e,
            AppEvent::View(ViewAction::ToggleOverlay("alignment_pins"))
        )),
        "a click on the pins eye toggles the `alignment_pins` row: {sent:?}"
    );
}

// ── the source scan ──────────────────────────────────────────────────

/// The eye glyphs, as an escape and as a literal character.
const GLYPHS: [&str; 4] = ["\\u{1F441}", "\u{1F441}", "\\u{2298}", "\u{2298}"];

/// Files that still hold an eye glyph and that Stage 6 P2 does not own.
/// Each entry must still hold a glyph, so the list cannot go stale.
const NOT_YET_ON_THE_KIT: [&str; 1] = [
    // The Simulation "Run order" row eye. The lead decides its part.
    "ui/sim_op_list.rs",
];

fn ui_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|error| panic!("read {}: {error}", dir.display()));
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            ui_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The source without `//` comments.
fn code_only(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n")
}

fn glyph_count(code: &str) -> usize {
    GLYPHS.iter().map(|g| code.matches(g).count()).sum()
}

#[test]
fn only_the_token_module_holds_an_eye_glyph_e6() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    ui_files(&src.join("ui"), &mut files);
    let mut tokens_hits = 0;
    let mut found = Vec::new();
    for path in &files {
        let rel = path
            .strip_prefix(&src)
            .expect("a file under src")
            .to_string_lossy()
            .replace('\\', "/");
        let source = std::fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let hits = glyph_count(&code_only(&source));
        if rel == "ui/tokens.rs" {
            tokens_hits = hits;
        } else if NOT_YET_ON_THE_KIT.contains(&rel.as_str()) {
            assert!(
                hits > 0,
                "{rel} holds no eye glyph now: take it off NOT_YET_ON_THE_KIT"
            );
        } else if hits > 0 {
            found.push(rel);
        }
    }
    assert_eq!(
        tokens_hits, 2,
        "non-vacuity: tokens.rs holds EYE_SHOWN and EYE_HIDDEN, one glyph each"
    );
    assert!(
        found.is_empty(),
        "these files paint their own eye; call `components::eye`: {found:?}"
    );
}
