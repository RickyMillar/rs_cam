//! GUI fix plan Stage 6 P3: a map row sits beside the setting that makes
//! the map (`ui::properties::map_row`).
//!
//! The sentry renders the real inspector (`properties::draw`) at 340
//! points and checks, for `reach_map`, `rest_heatmap` and `area_regions`:
//!
//! 1. a qualifying op records the row on its tab (Reach on Geometry for a
//!    finishing op; Rest on Passes for every op; Regions on Passes for a
//!    3D Rough with By Area order);
//! 2. an op that cannot make the map records no row (a Pocket has no
//!    Reach row; a 3D Rough with Global order has no Regions row);
//! 3. with no rest grid the Rest action is "Compute…", and no row
//!    offers a greyed "Show on model";
//! 4. a click on an action goes through the registry: "Show on model"
//!    switches the regions map on, and "Compute…" opens the rest
//!    confirm.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::ToolpathId;
use rs_cam_core::adaptive3d::{AreaRegion, AreaRegionMap};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{Adaptive3dConfig, RegionOrdering};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::geo::P3;
use rs_cam_core::session::{
    AddToolpathArgs, Command, LoadedModel, ProjectSessionBuilder, ToolpathConfig,
};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_viz::state::runtime::{ToolpathRun, ToolpathRuntime};
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::state::toolpath::ToolpathResult;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot, WidgetKind};
use rs_cam_viz::ui::properties::{self, ToolpathTab};
use rs_cam_viz::ui::{AppEvent, tokens};

/// The inspector width (`the_inspector_bad_states_w0`, `PANEL_WIDTH`).
const PANEL_WIDTH: f32 = 340.0;

const TOOL: usize = 1;
const MODEL: usize = 4;

// ── fixtures ─────────────────────────────────────────────────────────

fn fresh_state() -> AppState {
    let mut state = AppState::new();
    let mut tool = ToolConfig::test_default(ToolId::from_raw(TOOL), ToolType::BallNose);
    tool.diameter = 6.0;
    state.replace_session(
        ProjectSessionBuilder::new()
            .tool(tool)
            .model(LoadedModel {
                id: rs_cam_core::ids::ModelId::from_raw(MODEL),
                path: PathBuf::from("model.stl"),
                name: "3D".to_owned(),
                kind: None,
                mesh: None,
                items: Default::default(),
                enriched_mesh: None,
                units: None,
                winding_report: None,
                load_error: None,
                import_options: Default::default(),
                import_report: None,
                drawing: Default::default(),
            })
            .build(),
    );
    state.workspace = Workspace::Toolpaths;
    state
}

fn config(operation: OperationConfig) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Map row".to_owned(),
        enabled: true,
        operation,
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(TOOL)),
        model_id: rs_cam_core::ids::ModelId::from_raw(MODEL),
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

fn rough(ordering: RegionOrdering) -> OperationConfig {
    OperationConfig::Adaptive3d(Adaptive3dConfig {
        region_ordering: ordering,
        ..Adaptive3dConfig::default()
    })
}

/// One region on a 2 x 2 grid of 1 mm cells.
fn one_region_map() -> AreaRegionMap {
    AreaRegionMap {
        origin_x: 0.0,
        origin_y: 0.0,
        cell_mm: 1.0,
        rows: 2,
        cols: 2,
        labels: vec![1; 4],
        top_z: 10.0,
        regions: vec![AreaRegion {
            order: 1,
            cell_count: 4,
            bbox_xy: [-0.5, -0.5, 1.5, 1.5],
            surface_z_range: [0.0, 1.0],
            level_z_range: Some([8.0, 2.0]),
            level_count: 4,
            anchor_xy: [0.5, 0.5],
        }],
    }
}

fn sample_path() -> Toolpath {
    let mut path = Toolpath::new();
    path.rapid_to(P3::new(0.0, 0.0, 12.0));
    path.feed_to(P3::new(2.0, 0.0, 8.0), 600.0);
    path.rapid_to(P3::new(2.0, 0.0, 12.0));
    path
}

/// Add a toolpath with `operation`, give it a result with `map` when
/// `generated`, select it, and return its id.
fn add(
    state: &mut AppState,
    operation: OperationConfig,
    map: Option<AreaRegionMap>,
    generated: bool,
) -> ToolpathId {
    let index = state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config(operation)),
        }))
        .unwrap()
        .created
        .expect("the AddToolpath row reports the new index");
    let id = state
        .session()
        .toolpath_configs()
        .get(index)
        .expect("the new toolpath is at the reported index")
        .id;
    let mut rt = ToolpathRuntime::new(true);
    if generated {
        let mut annotated = AnnotatedToolpath::new(sample_path());
        annotated.produced.area_regions = map.map(Arc::new);
        rt.run = ToolpathRun::Done(ToolpathResult {
            annotated: Arc::new(annotated),
            stats: Default::default(),
            debug_trace: None,
            semantic_trace: None,
            debug_trace_path: None,
            drill_op: None,
            lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
        });
    }
    state.gui.toolpath_rt.insert(id, rt);
    let _ = state.set_focus(Selection::Toolpath(id));
    id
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

/// One frame of the inspector with `events` as the input. Returns the
/// automation record and the app events of the frame.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    input: Vec<egui::Event>,
) -> (UiAutomationSnapshot, Vec<AppEvent>) {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 6000.0),
        )),
        events: input,
        ..Default::default()
    };
    let mut events = Vec::new();
    let mut out = ctx.run_ui(raw, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::right("e6_inspector")
            .default_size(PANEL_WIDTH)
            .max_size(PANEL_WIDTH)
            .resizable(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    properties::draw(ui, state, &mut events);
                });
            });
    });
    out.textures_delta.clear();
    (automation::snapshot(ctx), events)
}

/// Open `tab` of the toolpath `id` and settle the layout. Returns the
/// automation record of the last frame.
fn open(
    ctx: &egui::Context,
    state: &mut AppState,
    id: ToolpathId,
    tab: ToolpathTab,
) -> UiAutomationSnapshot {
    state.gui.pending_toolpath_tab = Some((id, tab));
    let _ = frame(ctx, state, Vec::new());
    frame(ctx, state, Vec::new()).0
}

/// Click the centre of `rect`. Returns the app events of the frames.
fn click(ctx: &egui::Context, state: &mut AppState, rect: egui::Rect) -> Vec<AppEvent> {
    let pos = rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut events = frame(
        ctx,
        state,
        vec![egui::Event::PointerMoved(pos), press(true)],
    )
    .1;
    events.extend(frame(ctx, state, vec![press(false)]).1);
    events
}

/// The ids under `prefix` of the frame, for a failure message.
fn ids_under(snap: &UiAutomationSnapshot, prefix: &str) -> Vec<String> {
    snap.widgets
        .keys()
        .filter(|id| id.starts_with(prefix))
        .cloned()
        .collect()
}

/// The action of the map row `row` on `tab`: its label and rect. Panics
/// when the row records no action or the action is not a button.
fn action_of(snap: &UiAutomationSnapshot, tab: &str, row: &str) -> (String, egui::Rect) {
    let id = format!("{tab}.{row}.show_on_model");
    let widget = snap.widgets.get(&id).unwrap_or_else(|| {
        panic!(
            "no action `{id}`; the tab records {:?}",
            ids_under(snap, &format!("{tab}."))
        )
    });
    assert_eq!(widget.kind, WidgetKind::Button, "`{id}` is not a button");
    (widget.label.clone(), widget.rect)
}

/// No widget of the frame is a "Show on model" action that cannot run.
fn no_disabled_show(snap: &UiAutomationSnapshot) {
    for (id, widget) in &snap.widgets {
        assert!(
            !(widget.label == "Show on model" && !widget.enabled),
            "`{id}` is a greyed Show on model"
        );
    }
}

// ── the arms ─────────────────────────────────────────────────────────

/// Reach: a finishing op records the Reach row on the Geometry tab; a
/// Pocket records none.
#[test]
fn the_reach_row_shows_only_for_a_finishing_op_e6() {
    let ctx = ctx();
    let mut state = fresh_state();
    let finish = add(
        &mut state,
        OperationConfig::DropCutter(Default::default()),
        None,
        false,
    );
    let snap = open(&ctx, &mut state, finish, ToolpathTab::Geometry);
    assert!(
        snap.widgets.contains_key("geometry.reach"),
        "a finishing op has no Reach row: {:?}",
        ids_under(&snap, "geometry.")
    );

    let ctx = self::ctx();
    let mut state = fresh_state();
    let pocket = add(
        &mut state,
        OperationConfig::Pocket(Default::default()),
        None,
        false,
    );
    let snap = open(&ctx, &mut state, pocket, ToolpathTab::Geometry);
    assert!(
        !snap.widgets.contains_key("geometry.reach")
            && !snap
                .widgets
                .contains_key("geometry.reach_map.show_on_model"),
        "a Pocket cannot make a reach map, but its Geometry tab draws the Reach row"
    );
}

/// Rest: every op records the Rest row on the Passes tab. With no rest
/// grid the one action is "Compute…", and a click opens the rest
/// confirm.
#[test]
fn the_rest_row_offers_its_compute_action_e6() {
    let ctx = ctx();
    let mut state = fresh_state();
    let pocket = add(
        &mut state,
        OperationConfig::Pocket(Default::default()),
        None,
        false,
    );
    let snap = open(&ctx, &mut state, pocket, ToolpathTab::Passes);
    assert!(
        snap.widgets.contains_key("passes.rest"),
        "the Passes tab has no Rest row: {:?}",
        ids_under(&snap, "passes.")
    );
    let (label, rect) = action_of(&snap, "passes", "rest_heatmap");
    assert_eq!(
        label, "Compute\u{2026}",
        "with no rest grid the action computes"
    );
    no_disabled_show(&snap);

    assert!(state.overlays.rest_confirm.is_none());
    let _ = click(&ctx, &mut state, rect);
    assert_eq!(
        state.overlays.rest_confirm,
        Some(pocket),
        "Compute… opens the rest confirm of the selected toolpath"
    );
}

/// Regions: a 3D Rough with By Area order records the Regions row on the
/// Passes tab; Global order records none. A generated map offers "Show on
/// model", and a click switches the map on through the registry.
#[test]
fn the_regions_row_shows_only_for_by_area_e6() {
    let ctx = ctx();
    let mut state = fresh_state();
    let global = add(
        &mut state,
        rough(RegionOrdering::Global),
        Some(one_region_map()),
        true,
    );
    let snap = open(&ctx, &mut state, global, ToolpathTab::Passes);
    assert!(
        snap.widgets.contains_key("passes.rest"),
        "non-vacuity: the Passes tab draws its map rows: {:?}",
        ids_under(&snap, "passes.")
    );
    assert!(
        !snap.widgets.contains_key("passes.regions")
            && !snap
                .widgets
                .contains_key("passes.area_regions.show_on_model"),
        "a Global 3D Rough cannot make the region map, but its Passes tab draws the Regions row"
    );

    let ctx = self::ctx();
    let mut state = fresh_state();
    let by_area = add(
        &mut state,
        rough(RegionOrdering::ByArea),
        Some(one_region_map()),
        true,
    );
    let snap = open(&ctx, &mut state, by_area, ToolpathTab::Passes);
    assert!(
        snap.widgets.contains_key("passes.regions"),
        "a By Area 3D Rough has no Regions row: {:?}",
        ids_under(&snap, "passes.")
    );
    let (label, rect) = action_of(&snap, "passes", "area_regions");
    assert_eq!(label, "Show on model");
    no_disabled_show(&snap);

    assert!(!state.viewport.show_area_regions);
    let _ = click(&ctx, &mut state, rect);
    assert!(
        state.viewport.show_area_regions,
        "Show on model switches the region map on"
    );
    let snap = frame(&ctx, &mut state, Vec::new()).0;
    let (label, _) = action_of(&snap, "passes", "area_regions");
    assert_eq!(label, "Hide", "a shown map offers Hide");
}

/// Regions: an ungenerated By Area 3D Rough offers its compute action, not
/// a greyed "Show on model".
#[test]
fn an_ungenerated_regions_row_offers_generate_e6() {
    let ctx = ctx();
    let mut state = fresh_state();
    let by_area = add(&mut state, rough(RegionOrdering::ByArea), None, false);
    let snap = open(&ctx, &mut state, by_area, ToolpathTab::Passes);
    let (label, _) = action_of(&snap, "passes", "area_regions");
    assert_eq!(
        label, "Generate",
        "an ungenerated map offers its compute action"
    );
    no_disabled_show(&snap);
}
