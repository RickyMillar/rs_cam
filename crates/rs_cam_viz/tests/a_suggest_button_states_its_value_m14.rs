//! M14 (`planning/ui_flow_review_2026-12-11/FIX_PLAN.md`, Stage 1 item 2):
//! every control of the Passes tab that writes a cutting value on a click
//! states the value in text.
//!
//! # The defect this exists to catch
//!
//! Before M14 the pill of a geometry row read "⚡ 2.73" and the envelope
//! header button was a bare "⚡". The glyph did not say that a click writes
//! the field, and the pill click wrote the whole proposal (feed, plunge,
//! spindle, stepover and depth), not the one field.
//!
//! # What the test holds
//!
//! The test draws the real inspector (`properties::draw`) on the Passes tab
//! of a Pocket and finds each button by its painted label.
//!
//! 1. The envelope header paints "Use suggested".
//! 2. The Depth/pass row paints "Use <value> mm", with the value of the
//!    funnel dry run (`FeedsMemo::previews`). No painted text has the old
//!    form "⚡ <number>".
//! 3. A click on that label sends one `ApplyFeedsPick { Proposal }`.
//! 4. The hover of that label lists each field and value that the click
//!    writes ("Writes: Depth/pass .. mm, ..").

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::DressupConfig;
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits, StockConfig};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::feeds::envelope::PickRequest;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::runtime::ToolpathRuntime;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::AppEvent;
use rs_cam_viz::ui::feeds::envelope::{USE_SUGGESTED, suggested_value_text};
use rs_cam_viz::ui::properties::ToolpathTab;
use rs_cam_viz::ui::{properties, tokens};

const END_MILL: ToolId = ToolId::from_raw(1);
/// The inspector width of the application (the width the w3k and p29_9
/// harnesses use).
const PANEL_WIDTH: f32 = 280.0;

/// One setup with one Pocket on a 40 x 40 mm square. The stated depth per
/// pass (30 mm) is past the depth caps of the 6 mm tool, so the funnel
/// clamps it and the row offers its action.
fn fixture() -> (AppState, rs_cam_core::ToolpathId) {
    let model = LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("m14_fixture.svg"),
        name: "M14 fixture".to_owned(),
        kind: Some(ModelKind::Svg),
        mesh: None,
        items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
            Polygon2::rectangle(0.0, 0.0, 40.0, 40.0),
        ])),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    };
    let stock = StockConfig {
        material: Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        },
        ..Default::default()
    };
    let mut tool = ToolConfig::test_default(END_MILL, ToolType::EndMill);
    tool.diameter = 6.0;
    tool.set_flute_count(ToolFact::Stated(2));
    let mut operation = rs_cam_core::compute::fixture_values::fixture_op(OperationType::Pocket);
    if let OperationConfig::Pocket(cfg) = &mut operation {
        cfg.depth_per_pass = Some(30.0);
    }
    let config = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::placeholder(),
        name: "Pocket".to_owned(),
        enabled: true,
        dressups: DressupConfig::for_op(operation.op_type()),
        operation,
        heights: Default::default(),
        tool_id: Some(END_MILL),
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
    let mut builder = ProjectSessionBuilder::new()
        .stock(stock)
        .tool(tool)
        .model(model);
    builder.add_toolpath(0, config).expect("add the Pocket");
    let mut state = AppState::new();
    state.replace_session(builder.build());
    let id = state
        .session()
        .toolpath_configs()
        .first()
        .expect("the fixture holds one toolpath")
        .id;
    state.gui.toolpath_rt.insert(id, ToolpathRuntime::new(true));
    let _ = state.set_focus(Selection::Toolpath(id));
    state.gui.pending_toolpath_tab = Some((id, ToolpathTab::Passes));
    (state, id)
}

/// A headless egui context with the application's tokens and fonts. A
/// tooltip shows at once. Trap: do not set `set_everything_is_visible`. It
/// paints the sizing pass too, and that second copy of a button takes the
/// click.
fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    ctx
}

/// Draw the inspector once at time `time` (s); return the shapes and every
/// event.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    time: f64,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, Vec<AppEvent>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 4000.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut sent = Vec::new();
    let mut out = ctx.run_ui(input, |ui| {
        egui::Panel::right("m14_properties")
            .default_size(PANEL_WIDTH)
            .max_size(PANEL_WIDTH)
            .resizable(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    properties::draw(ui, state, &mut sent);
                });
            });
    });
    out.textures_delta.clear();
    (out.shapes, sent)
}

/// Every painted text of a frame.
fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Pos2)> {
    shapes
        .iter()
        .filter_map(|c| {
            if let egui::epaint::Shape::Text(t) = &c.shape {
                Some((t.galley.job.text.clone(), t.visual_bounding_rect().center()))
            } else {
                None
            }
        })
        .collect()
}

/// True for the old pill form: the glyph, a space, then a digit.
fn is_glyph_number(text: &str) -> bool {
    text.strip_prefix("\u{26A1} ")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_digit())
}

#[test]
fn the_passes_buttons_state_the_value_they_write_m14() {
    let ctx = ctx();
    let (mut state, id) = fixture();
    let mut time = 0.0;
    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = frame(&ctx, &mut state, time, Vec::new()).0;
        time += 0.1;
    }
    let depth = state
        .gui
        .toolpath_rt
        .get(&id)
        .and_then(|rt| rt.feeds_memo.previews())
        .and_then(|p| p.depth_per_pass.as_ref())
        .map(|p| p.value)
        .expect("fixture: the funnel dry run writes the depth per pass");
    let painted = texts(&shapes);

    // 1. The header button states that it writes the suggested cut.
    assert!(
        painted.iter().any(|(t, _)| t == USE_SUGGESTED),
        "the envelope header paints {USE_SUGGESTED:?}"
    );

    // 2. The depth row states the value it writes.
    let value = suggested_value_text(depth);
    let label = format!("Use {value} mm");
    let pos = painted
        .iter()
        .find(|(t, _)| *t == label)
        .map(|(_, p)| *p)
        .unwrap_or_else(|| {
            panic!(
                "the Depth/pass row paints {label:?}; painted: {:?}",
                painted.iter().map(|(t, _)| t).collect::<Vec<_>>()
            )
        });
    let old: Vec<&String> = painted
        .iter()
        .map(|(t, _)| t)
        .filter(|t| is_glyph_number(t))
        .collect();
    assert!(old.is_empty(), "no glyph-only value button: {old:?}");

    // 4. The hover lists each field and value of the apply.
    let mut hover = Vec::new();
    for _ in 0..4 {
        let events = vec![egui::Event::PointerMoved(pos)];
        hover = texts(&frame(&ctx, &mut state, time, events).0);
        time += 1.0;
    }
    let writes = hover
        .iter()
        .map(|(t, _)| t)
        .find(|t| t.contains("Writes:"))
        .unwrap_or_else(|| panic!("the action hover lists the writes: {hover:?}"));
    assert!(
        writes.contains(&format!("Depth/pass {value} mm"))
            && writes.contains("Feed ")
            && writes.contains("Spindle "),
        "the hover names each field and value: {writes:?}"
    );

    // 3. A click on the label applies the proposal, once. The click runs
    //    on a fresh context and project, with no tooltip open.
    let ctx = self::ctx();
    let (mut state, id) = fixture();
    let mut time = 0.0;
    let mut settled = Vec::new();
    for _ in 0..3 {
        settled = texts(&frame(&ctx, &mut state, time, Vec::new()).0);
        time += 0.1;
    }
    let pos = settled
        .iter()
        .find(|(t, _)| *t == label)
        .map(|(_, p)| *p)
        .unwrap_or_else(|| panic!("the fresh inspector paints {label:?}"));
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut sent = Vec::new();
    for events in [
        vec![egui::Event::PointerMoved(pos)],
        vec![egui::Event::PointerMoved(pos), button(true)],
        vec![button(false)],
        Vec::new(),
    ] {
        sent.extend(frame(&ctx, &mut state, time, events).1);
        time += 0.05;
    }
    let picks: Vec<&AppEvent> = sent
        .iter()
        .filter(|e| matches!(e, AppEvent::ApplyFeedsPick { .. }))
        .collect();
    assert!(
        matches!(
            picks.as_slice(),
            [AppEvent::ApplyFeedsPick {
                toolpath_id,
                pick: PickRequest::Proposal,
            }] if *toolpath_id == id
        ),
        "one click applies the proposal once: {picks:?}"
    );
}
