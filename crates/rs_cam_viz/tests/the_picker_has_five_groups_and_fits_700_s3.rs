//! Stage 3 P4 (GUI fix plan, `STAGE3_DESIGN.md` §2.4): the add-operation
//! picker.
//!
//! # The claims
//!
//! At a 1400 x 700 window, a click on "+ Add toolpath" opens the picker.
//!
//! 1. The popup stays inside the screen: its area bottom is at or above
//!    700. The list scrolls (`ScrollArea`), because 25 rows do not fit.
//! 2. The five group headers draw in the order of `OpGroup::ALL`. The
//!    test scrolls the list to the end and records the order in which
//!    each header first shows.
//! 3. With one STL model and no drawing, each `Cuts2d` item that the
//!    model cannot serve is off. Its hover is the reason only, in plain
//!    words, with no description.
//! 4. The hover of an active item is its description. It shows in the
//!    frame after the pointer stops, so the picker has no tooltip delay.
//!
//! Red proof (injection 3 of §4): remove the `ScrollArea` in
//! `add_menu_items`. Claim 1 fails.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_picker_has_five_groups_and_fits_700_s3
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::compute::catalog::{OpGroup, OperationConfig, OperationType};
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder, ToolpathConfig};
use rs_cam_viz::state::AppState;
use rs_cam_viz::ui::automation::{self, WidgetKind};
use rs_cam_viz::ui::{tokens, toolpath_panel};

const SCREEN: egui::Vec2 = egui::vec2(1400.0, 700.0);
const PANEL_WIDTH: f32 = 240.0;

/// One STL model: a mesh, no drawing item.
fn stl_model() -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("picker_fixture.stl"),
        name: "Picker fixture".to_owned(),
        kind: Some(ModelKind::Stl),
        mesh: Some(Arc::new(rs_cam_core::mesh::make_test_flat(40.0))),
        items: Arc::default(),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    }
}

fn tool() -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    tool
}

/// One setup, one tool, the STL model and one Face, so the rail draws
/// "+ Add toolpath" below the row.
fn state() -> AppState {
    let config = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(0),
        name: "Face".to_owned(),
        enabled: true,
        operation: OperationConfig::Face(Default::default()),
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
    let mut builder = ProjectSessionBuilder::new().tool(tool()).model(stl_model());
    builder
        .add_toolpath(0, config)
        .expect("add the fixture face");
    let mut state = AppState::new();
    state.replace_session(builder.build());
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

/// Run one frame of the toolpath panel at 1400 x 700 and return every
/// text that the frame painted, with its galley rect.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
)]
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::left("picker_toolpath_tree")
            .default_size(PANEL_WIDTH)
            .show(ui, |ui| {
                let mut events = Vec::new();
                let panel_ctx = toolpath_panel::PanelContext {
                    analysis_simulating: false,
                    plan: None,
                    pending_confirm: None,
                };
                toolpath_panel::draw(ui, state, &panel_ctx, &mut events);
            });
    });
    let painted = out
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text) => Some((
                text.galley.job.text.clone(),
                egui::Rect::from_min_size(text.pos, text.galley.size()),
            )),
            _ => None,
        })
        .collect();
    out.textures_delta.clear();
    painted
}

/// The recorded widget with `label` and `kind` in the last frame.
fn widget(ctx: &egui::Context, label: &str, kind: WidgetKind) -> automation::UiWidgetState {
    automation::snapshot(ctx)
        .widgets
        .into_values()
        .find(|w| w.label == label && w.kind == kind)
        .unwrap_or_else(|| panic!("the frame records no {kind:?} `{label}`"))
}

/// A settled panel with the picker open.
fn open_picker() -> (egui::Context, AppState) {
    let ctx = ctx();
    let mut state = state();
    let _ = frame(&ctx, &mut state, Vec::new());
    let _ = frame(&ctx, &mut state, Vec::new());
    let button = widget(&ctx, toolpath_panel::ADD_TOOLPATH_MENU, WidgetKind::Menu).rect;
    let pos = button.center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = frame(
        &ctx,
        &mut state,
        vec![egui::Event::PointerMoved(pos), press(true)],
    );
    let _ = frame(&ctx, &mut state, vec![press(false)]);
    let _ = frame(&ctx, &mut state, Vec::new());
    let _ = frame(&ctx, &mut state, Vec::new());
    assert_eq!(
        widget(&ctx, toolpath_panel::ADD_TOOLPATH_MENU, WidgetKind::Menu).open,
        Some(true),
        "a click on `{}` opens the picker",
        toolpath_panel::ADD_TOOLPATH_MENU
    );
    (ctx, state)
}

/// The rects of the foreground areas (the popups) of the last frame.
fn popup_rects(ctx: &egui::Context) -> Vec<egui::Rect> {
    ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| layer.order == egui::Order::Foreground)
            .filter_map(|layer| memory.area_rect(layer.id))
            .collect()
    })
}

/// The still frames after a pointer move; the test reads the last one.
const STILL_FRAMES: usize = 10;

/// Hover `pos` from rest and return the texts of the last still frame.
///
/// The pointer first rests away from the list for [`SETTLE_FRAMES`]
/// frames (0.5 s, more than the egui grace time `tooltip_grace_time: 0.2`
/// in `egui-0.36.2/src/style.rs`), so no earlier tooltip lets the next one
/// skip the delay. Then the pointer moves onto `pos` and stays still for
/// [`STILL_FRAMES`] frames.
///
/// egui shows a tooltip only when the pointer is still. The pointer speed
/// comes from a position history of 0.1 s (`History::new(2..1000, 0.1)` in
/// `egui-0.36.2/src/input_state/mod.rs`), so the speed is zero again only
/// after 0.1 s. A new tooltip area also draws invisible in its first frame.
/// Each frame advances `predicted_dt` (1/60 s), so 10 frames are 0.17 s.
/// That is below the egui default delay (`tooltip_delay: 0.5`): a tooltip
/// here proves that the picker has no delay.
fn hover(ctx: &egui::Context, state: &mut AppState, pos: egui::Pos2) -> Vec<(String, egui::Rect)> {
    let away = egui::pos2(SCREEN.x - 10.0, SCREEN.y - 10.0);
    let _ = frame(ctx, state, vec![egui::Event::PointerMoved(away)]);
    for _ in 0..SETTLE_FRAMES {
        let _ = frame(ctx, state, Vec::new());
    }
    let _ = frame(ctx, state, vec![egui::Event::PointerMoved(pos)]);
    let mut painted = Vec::new();
    for _ in 0..STILL_FRAMES {
        painted = frame(ctx, state, Vec::new());
    }
    painted
}

/// One frame that turns the mouse wheel by `delta_y` points at `pos`.
fn wheel(ctx: &egui::Context, state: &mut AppState, pos: egui::Pos2, delta_y: f32) {
    let _ = frame(
        ctx,
        state,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta_y),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            },
        ],
    );
    // egui spreads a wheel step over later frames (smooth scroll). Let the
    // list come to rest before the caller reads a rect.
    for _ in 0..SETTLE_FRAMES {
        let _ = frame(ctx, state, Vec::new());
    }
}

/// The frames after a wheel step until the list is at rest.
const SETTLE_FRAMES: usize = 30;

/// Scroll the picker until the item `label` is whole in view, and return
/// its rect. The recorded rect is the `interact_rect`, which egui clips to
/// the visible part of the list.
fn scroll_to(ctx: &egui::Context, state: &mut AppState, label: &str) -> egui::Rect {
    let popup = *popup_rects(ctx)
        .first()
        .unwrap_or_else(|| panic!("the open picker has no popup area"));
    // To the top first, then down in small steps.
    wheel(ctx, state, popup.center(), 5000.0);
    for _ in 0..80 {
        let rect = widget(ctx, label, WidgetKind::MenuItem).rect;
        if rect.height() >= tokens::ROW_ACTION - 1.0 && popup.contains_rect(rect) {
            return rect;
        }
        wheel(ctx, state, popup.center(), -20.0);
    }
    panic!("the picker does not scroll `{label}` into view");
}

#[test]
fn the_picker_stays_on_a_700_screen_and_scrolls_s3() {
    let (ctx, _state) = open_picker();
    let popups = popup_rects(&ctx);
    assert!(!popups.is_empty(), "the open picker has no popup area");
    for rect in &popups {
        assert!(
            rect.bottom() <= SCREEN.y && rect.top() >= 0.0,
            "the picker popup {rect:?} leaves the {}-high screen; the list must scroll",
            SCREEN.y
        );
    }
}

#[test]
fn the_picker_draws_the_five_groups_in_order_s3() {
    let (ctx, mut state) = open_picker();
    let headers: Vec<&str> = OpGroup::ALL.iter().map(|g| g.label()).collect();
    let pointer = widget(&ctx, "Adaptive 3D", WidgetKind::MenuItem)
        .rect
        .center();
    let mut seen: Vec<String> = Vec::new();
    let mut events = vec![egui::Event::PointerMoved(pointer)];
    for _ in 0..40 {
        let mut painted = frame(&ctx, &mut state, events);
        painted.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        for (text, _) in painted {
            if headers.contains(&text.as_str()) && !seen.contains(&text) {
                seen.push(text);
            }
        }
        events = vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -60.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        }];
    }
    assert_eq!(
        seen, headers,
        "the picker draws one header per OpGroup, in OpGroup::ALL order"
    );
}

#[test]
fn a_greyed_item_names_its_reason_and_an_active_item_its_description_s3() {
    let (ctx, mut state) = open_picker();
    let snapshot = automation::snapshot(&ctx);
    let session = state.session();
    let mut hovered = 0;
    let mut probes = Vec::new();
    for &op in OperationType::ALL
        .iter()
        .filter(|op| op.group() == OpGroup::Cuts2d)
    {
        let spec = op.spec();
        let item = snapshot
            .widgets
            .values()
            .find(|w| w.label == spec.label && w.kind == WidgetKind::MenuItem)
            .unwrap_or_else(|| panic!("the picker records no item `{}`", spec.label));
        let offered = toolpath_panel::add_menu_offers(session, op);
        assert_eq!(
            item.enabled, offered,
            "`{}` is on exactly when one model serves it",
            spec.label
        );
        if !offered {
            probes.push(op);
        }
    }
    assert!(
        probes.len() >= 4,
        "the STL-only project greys the drawing ops of 2D cuts: {probes:?}"
    );
    for op in probes {
        let spec = op.spec();
        let rect = scroll_to(&ctx, &mut state, spec.label);
        let painted = hover(&ctx, &mut state, rect.center());
        let texts: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
        let reason = toolpath_panel::menu_requires(spec.geometry);
        assert!(
            texts.contains(&reason),
            "the hover of greyed `{}` names the reason `{reason}`: {texts:?}",
            spec.label
        );
        assert!(
            !texts.iter().any(|t| t.contains(spec.description)),
            "the hover of greyed `{}` is the reason only, not the description",
            spec.label
        );
        hovered += 1;
    }
    assert!(hovered >= 4, "the test hovers each greyed 2D item");

    let active = OperationType::Adaptive3d.spec();
    let rect = scroll_to(&ctx, &mut state, active.label);
    let painted = hover(&ctx, &mut state, rect.center());
    assert!(
        painted.iter().any(|(t, _)| t == active.description),
        "the hover of active `{}` shows its description one frame after the \
         pointer stops (no tooltip delay)",
        active.label
    );
}
