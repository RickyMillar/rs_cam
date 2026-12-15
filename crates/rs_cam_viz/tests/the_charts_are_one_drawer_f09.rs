//! GUI fix plan Stage 5 P3 (finding F09): on the Passes tab the daily
//! fields come first. The two charts (the SAFE CUT envelope plot and the
//! feed x rpm nomogram) are in ONE drawer "Charts" after the feeds card.
//!
//! 1. Open (the default, lead ruling L2): the Stepover row and the Speed
//!    rows paint above the drawer header; both charts paint below the
//!    feeds card; the envelope caution paints once.
//! 2. Closed: no envelope plot and no nomogram paint; the envelope caution
//!    paints once, under the drawer header; the daily rows still paint.
//! 3. The drawer records as `passes.charts` (`WidgetKind::Drawer`) with
//!    its open state, and a click on its header writes
//!    `PanelDrafts::passes_charts_open`.
//!
//! The fixture is the roughing Pocket of
//! `the_card_states_the_width_assumptions_p13c`: its envelope has a note,
//! so the caution exists (non-vacuity).
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_charts_are_one_drawer_f09
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits, StockConfig};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::feeds::force_budget::COMPUTED_WIDTH_ASSUMPTIONS_FACE;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::app::INSPECTOR_DEFAULT_WIDTH;
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::runtime::ToolpathRuntime;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::automation::{self, WidgetKind};
use rs_cam_viz::ui::{properties, tokens};

/// The label of the drawer (`tabs/passes.rs`).
const CHARTS: &str = "Charts";
/// The automation id of the drawer: the tab key and the label slug.
const CHARTS_ID: &str = "passes.charts";
/// The small-caps title of the envelope header (`envelope::TITLE_PLANE`).
const SAFE_CUT: &str = "SAFE CUT";
/// The y axis title of the nomogram (`explore.rs` `FEED_AXIS_TITLE`). The
/// x axis title "RPM" is also the unit of the Spindle row.
const NOMOGRAM_AXIS: &str = "FEED (mm/min)";
/// The row label of the depth parameter rows and the feed row.
const STEPOVER: &str = "Stepover";
const FEED: &str = "Feed";
/// The button at the end of the feeds card (the "Limits" drawer row).
const VENDOR_DATA: &str = "Vendor data\u{2026}";

fn tool() -> ToolConfig {
    let diameter = 6.0;
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.name = "F09 fixture".to_owned();
    tool.diameter = diameter;
    tool.set_flute_count(ToolFact::Stated(2));
    tool.set_cutting_length(ToolFact::Stated((diameter * 3.0_f64).max(12.0)));
    tool.set_shank_diameter(ToolFact::Stated(diameter.max(3.175)));
    tool.shaft_diameter = diameter.max(3.175);
    tool.set_stickout(ToolFact::Stated(tool.cutting_length_planning_mm() + 8.0));
    tool
}

/// The roughing Pocket of the P13c card fixture, on the Passes tab.
fn state() -> AppState {
    let stock = StockConfig {
        material: Material::SolidWood {
            species: WoodSpecies::GenericSoftwood,
        },
        ..Default::default()
    };
    let config = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(0),
        name: "F09 fixture".to_owned(),
        enabled: true,
        operation: OperationConfig::new_default(OperationType::Pocket),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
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
    };
    let model = LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("f09_fixture.svg"),
        name: "F09 fixture".to_owned(),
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
    };
    let mut builder = ProjectSessionBuilder::new()
        .stock(stock)
        .tool(tool())
        .model(model);
    builder
        .add_toolpath(0, config)
        .expect("add the F09 fixture");
    let mut state = AppState::new();
    state.replace_session(builder.build());
    let id = state.session().toolpath_configs()[0].id;
    state.gui.toolpath_rt.insert(id, ToolpathRuntime::new(true));
    let _ = state.set_focus(Selection::Toolpath(id));
    state.gui.pending_toolpath_tab = Some((id, properties::ToolpathTab::Passes));
    state
}

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

/// One frame of the inspector at `INSPECTOR_DEFAULT_WIDTH` in a tall
/// window (nothing clips): each painted text run and its top y.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
)]
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    events: Vec<egui::Event>,
) -> Vec<(String, f32)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 6000.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::right("f09_inspector")
            .default_size(INSPECTOR_DEFAULT_WIDTH)
            .max_size(INSPECTOR_DEFAULT_WIDTH)
            .resizable(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut events = Vec::new();
                    properties::draw(ui, state, &mut events);
                });
            });
    });
    let mut texts: Vec<(String, f32)> = Vec::new();
    for clipped in &out.shapes {
        let run = match &clipped.shape {
            egui::epaint::Shape::Text(text) => (text.galley.job.text.clone(), text.pos.y),
            _ => continue,
        };
        // A button paints its text twice at one place (`Vendor data…`,
        // `Generate`); a run counts once per place.
        if !texts.contains(&run) {
            texts.push(run);
        }
    }
    out.textures_delta.clear();
    texts
}

/// The settled Passes tab (the first frames settle one-shot state).
fn painted(ctx: &egui::Context, state: &mut AppState) -> Vec<(String, f32)> {
    let _ = frame(ctx, state, Vec::new());
    let _ = frame(ctx, state, Vec::new());
    frame(ctx, state, Vec::new())
}

/// The top y of each run whose text is `text`.
fn ys(texts: &[(String, f32)], text: &str) -> Vec<f32> {
    texts
        .iter()
        .filter(|(t, _)| t == text)
        .map(|(_, y)| *y)
        .collect()
}

/// The top y of the one run whose text is `text`.
fn y_of(texts: &[(String, f32)], text: &str) -> f32 {
    let found = ys(texts, text);
    assert!(
        found.len() == 1,
        "`{text}` paints {} times, not once; runs were {texts:#?}",
        found.len()
    );
    found[0]
}

/// The caution of the envelope notes (`envelope::draw_notes`).
fn caution() -> String {
    format!("\u{26A0} {COMPUTED_WIDTH_ASSUMPTIONS_FACE}")
}

/// The recorded `passes.charts` drawer of the last frame.
fn drawer(ctx: &egui::Context) -> automation::UiWidgetState {
    let widget = automation::snapshot(ctx)
        .widgets
        .remove(CHARTS_ID)
        .unwrap_or_else(|| panic!("the frame records no `{CHARTS_ID}`"));
    assert_eq!(widget.kind, WidgetKind::Drawer, "`{CHARTS_ID}` is a drawer");
    widget
}

#[test]
fn the_open_drawer_holds_both_charts_below_the_card_f09() {
    let mut state = state();
    assert!(
        state.panels.passes_charts_open,
        "lead ruling L2: the Charts drawer is open by default"
    );
    let ctx = ctx();
    let texts = painted(&ctx, &mut state);
    let stepover = y_of(&texts, STEPOVER);
    let feed = y_of(&texts, FEED);
    let charts = y_of(&texts, CHARTS);
    let vendor = y_of(&texts, VENDOR_DATA);
    let safe_cut = y_of(&texts, SAFE_CUT);
    let nomogram = ys(&texts, NOMOGRAM_AXIS);
    eprintln!(
        "open @{INSPECTOR_DEFAULT_WIDTH}: Stepover y {stepover:.1}, Feed y {feed:.1}, \
         Vendor data y {vendor:.1}, Charts y {charts:.1}, SAFE CUT y {safe_cut:.1}, \
         nomogram y {nomogram:?}"
    );
    assert!(
        stepover < charts,
        "the Stepover row paints above the drawer"
    );
    assert!(feed < charts, "the Speed rows paint above the drawer");
    assert!(stepover < feed, "the op rows paint above the Speed rows");
    assert!(vendor < charts, "the feeds card paints above the drawer");
    assert!(charts < safe_cut, "the envelope plot paints in the drawer");
    assert!(
        !nomogram.is_empty() && nomogram.iter().all(|y| *y > safe_cut),
        "the nomogram paints in the drawer, under the envelope plot"
    );
    // Non-vacuity and one place: the open drawer paints the caution once,
    // on or under the envelope header.
    let cautions = ys(&texts, &caution());
    assert_eq!(
        cautions.len(),
        1,
        "the open drawer paints the caution once; runs were {texts:#?}"
    );
    assert!(
        cautions.iter().all(|y| *y >= safe_cut - 1.0),
        "the caution paints with the envelope header"
    );
    let widget = drawer(&ctx);
    assert_eq!(widget.open, Some(true), "the drawer records its open state");
}

#[test]
fn the_closed_drawer_paints_the_caution_and_no_chart_f09() {
    let mut state = state();
    state.panels.passes_charts_open = false;
    let ctx = ctx();
    let texts = painted(&ctx, &mut state);
    for chart in [
        SAFE_CUT,
        NOMOGRAM_AXIS,
        rs_cam_viz::ui::feeds::envelope::DEPTH_AXIS_TITLE,
    ] {
        assert!(
            ys(&texts, chart).is_empty(),
            "the closed drawer paints no chart, but `{chart}` paints"
        );
    }
    let stepover = y_of(&texts, STEPOVER);
    let feed = y_of(&texts, FEED);
    let charts = y_of(&texts, CHARTS);
    eprintln!(
        "closed @{INSPECTOR_DEFAULT_WIDTH}: Stepover y {stepover:.1}, Feed y {feed:.1}, \
         Charts y {charts:.1}"
    );
    assert!(stepover < charts && feed < charts, "the daily rows paint");
    // The caution never hides: once, and the first run under the header.
    let caution = caution();
    let cautions = ys(&texts, &caution);
    assert_eq!(
        cautions.len(),
        1,
        "the closed drawer paints the caution once; runs were {texts:#?}"
    );
    let next = texts
        .iter()
        .filter(|(_, y)| *y > charts + 1.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t.clone());
    assert_eq!(
        next.as_deref(),
        Some(caution.as_str()),
        "the caution is the first line under the drawer header"
    );
    let widget = drawer(&ctx);
    assert_eq!(widget.open, Some(false), "the drawer records its state");
}

#[test]
fn a_click_on_the_header_closes_the_drawer_f09() {
    let mut state = state();
    let ctx = ctx();
    let _ = painted(&ctx, &mut state);
    let at = drawer(&ctx).rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = frame(
        &ctx,
        &mut state,
        vec![egui::Event::PointerMoved(at), press(true)],
    );
    let _ = frame(&ctx, &mut state, vec![press(false)]);
    assert!(
        !state.panels.passes_charts_open,
        "a click on the header writes the closed state"
    );
}
