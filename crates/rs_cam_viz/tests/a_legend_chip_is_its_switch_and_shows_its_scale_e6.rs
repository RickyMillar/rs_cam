//! GUI fix plan Stage 6 P4: a legend chip is its switch and shows its
//! scale (`STAGE6_DESIGN.md` §2.4, §4).
//!
//! The sentry renders the dock and the legend and checks:
//!
//! 1. with moves drawn, a click on `legend.chip.moves` opens its popover
//!    (`OverlayPanelState::legend_open`), and a click on
//!    `legend.moves.rapids` in the popover flips the Rapids row through the
//!    registry;
//! 2. with the Deviation stock colour drawn in Simulation, the chip paints
//!    the two end labels of its scale, and `chip_ends` gives the same text
//!    as the gradient labels of the full key (`legend_rail.rs`,
//!    `scale_key`, `Legend::Deviation`: "Over-cut −1 mm", "+1 mm remaining");
//! 3. the open legend is ONE line at each viewport width; a chip that does
//!    not fit goes to the "+n" chip;
//! 4. ruling L5: the "Moves" chip shows with Cutting moves and Rapids both
//!    off, as a dim chip;
//! 5. Stage 6 P6 (lead item 1): in Palette colour the Moves popover shows
//!    the four span rows as ONE line of switch chips
//!    (`legend.moves.span_*`), the key does not repeat a span word, and a
//!    click on a chip flips its row;
//! 6. Stage 6 P6 (lead item 2): every text of an open chip popover lies
//!    inside the popover rect.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddToolpathArgs, AdoptResultArgs, Command, LoadedModel, ProjectSessionBuilder, ToolpathConfig,
};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_viz::state::job::{ModelKind, ModelUnits};
use rs_cam_viz::state::runtime::{ToolpathRun, ToolpathRuntime};
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::state::simulation::{SimulationResults, StockVizMode};
use rs_cam_viz::state::toolpath::ToolpathResult;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::overlays::legend_rail;
use rs_cam_viz::ui::overlays::registry::{self, Legend};
use rs_cam_viz::ui::{AppEvent, automation, tokens, viewport_overlay};

// ── fixtures ─────────────────────────────────────────────────────────

fn row(id: &str) -> &'static registry::OverlayRow {
    registry::row(id).unwrap_or_else(|| panic!("registry row `{id}` is gone"))
}

fn config() -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: rs_cam_core::ToolpathId::from_raw(0),
        name: "Finish".to_owned(),
        enabled: true,
        operation: OperationConfig::Pocket(Default::default()),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(ToolId::from_raw(1)),
        model_id: rs_cam_core::ids::ModelId::from_raw(4),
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

fn annotated() -> AnnotatedToolpath {
    let mut path = Toolpath::new();
    path.rapid_to(P3::new(0.0, 0.0, 5.0));
    path.feed_to(P3::new(10.0, 0.0, -1.0), 600.0);
    path.feed_to(P3::new(10.0, 10.0, -1.0), 600.0);
    path.rapid_to(P3::new(10.0, 10.0, 5.0));
    AnnotatedToolpath::new(path)
}

/// One tool, one 2D model and one selected toolpath. `generated` gives it a
/// result (the viz run and the core cache); without it no move can draw, so
/// the legend has no "Moves" chip.
fn state(workspace: Workspace, generated: bool) -> AppState {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    let mut state = AppState::new();
    state.replace_session(
        ProjectSessionBuilder::new()
            .tool(tool)
            .model(LoadedModel {
                id: rs_cam_core::ids::ModelId::from_raw(4),
                path: PathBuf::from("model.svg"),
                name: "2D".to_owned(),
                kind: Some(ModelKind::Svg),
                mesh: None,
                items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
                    Polygon2::rectangle(-10.0, -10.0, 10.0, 10.0),
                ])),
                enriched_mesh: None,
                units: Some(ModelUnits::Millimeters),
                winding_report: None,
                load_error: None,
                import_options: Default::default(),
                import_report: None,
                drawing: Default::default(),
            })
            .build(),
    );
    let index = state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config()),
        }))
        .expect("the toolpath adds")
        .created
        .expect("the AddToolpath row reports the new index");
    let id = state
        .session()
        .toolpath_configs()
        .get(index)
        .expect("the new toolpath")
        .id;
    let mut rt = ToolpathRuntime::new(true);
    if !generated {
        state.gui.toolpath_rt.insert(id, rt);
        let _ = state.set_focus(Selection::Toolpath(id));
        state.workspace = workspace;
        return state;
    }
    rt.run = ToolpathRun::Done(ToolpathResult {
        annotated: Arc::new(annotated()),
        stats: Default::default(),
        debug_trace: None,
        semantic_trace: None,
        debug_trace_path: None,
        drill_op: None,
        lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
    });
    state.gui.toolpath_rt.insert(id, rt);
    let revision = state.session().toolpath_revision_at(index);
    let _effects = state
        .apply(Command::AdoptResult(AdoptResultArgs {
            index,
            revision,
            result: Box::new(rs_cam_core::session::ToolpathComputeResult {
                op_data: rs_cam_core::ops::drill_op::OpData::Toolpath(Arc::new(annotated())),
                stats: Default::default(),
                debug_trace: None,
                semantic_trace: None,
                provenance: rs_cam_core::session::ResultProvenance::Dressed,
                lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
            }),
        }))
        .expect("the index is in range");
    let _ = state.set_focus(Selection::Toolpath(id));
    state.workspace = workspace;
    state
}

/// A Simulation state with a final display mesh of three vertices and one
/// deviation per vertex, the stock drawn, and the Deviation colour on.
/// `generated` adds the "Moves" chip in front of the other chips.
fn deviation_state(generated: bool) -> AppState {
    let mut state = state(Workspace::Simulation, generated);
    state.simulation.results = Some(SimulationResults {
        mesh: Arc::new(StockMesh::empty()),
        total_moves: 0,
        boundaries: Vec::new(),
        setup_boundaries: Vec::new(),
        checkpoints: Vec::new(),
        selected_toolpaths: None,
        playback_data: Vec::new(),
        stock_bbox: BoundingBox3::empty(),
        cut_trace: None,
        cut_trace_path: None,
        column_grid_cell_mm: 1.0,
        prior_stocks: HashMap::new(),
    });
    let mut mesh = StockMesh::empty();
    mesh.vertices = vec![0.0; 9];
    state.simulation.playback.display_mesh = Some(mesh);
    state.simulation.playback.display_deviations = Some(vec![-0.5, 0.0, 0.5]);
    state.simulation.playback.display_mesh_is_final = true;
    state.viewport.show_sim_stock = true;
    registry::set_overlay(&mut state, row("stock_colour_deviation"), true);
    assert_eq!(state.simulation.stock_viz_mode, StockVizMode::Deviation);
    state
}

// ── harness ──────────────────────────────────────────────────────────

fn ctx(viewport: egui::Rect) -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(raw_input(viewport, Vec::new()), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn raw_input(viewport: egui::Rect, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(viewport),
        events,
        ..Default::default()
    }
}

/// One frame of the dock and the legend. Returns every painted text.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
) -> Vec<String> {
    let mut app_events: Vec<AppEvent> = Vec::new();
    let mut output = ctx.run_ui(raw_input(viewport, events), |ui| {
        automation::begin_frame(ui.ctx());
        viewport_overlay::draw(ui, state, &mut app_events, viewport);
    });
    output.textures_delta.clear();
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn settle(ctx: &egui::Context, state: &mut AppState, viewport: egui::Rect) -> Vec<String> {
    let mut texts = Vec::new();
    for _ in 0..4 {
        texts = frame(ctx, state, viewport, Vec::new());
    }
    texts
}

fn click(ctx: &egui::Context, state: &mut AppState, viewport: egui::Rect, pos: egui::Pos2) {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        ctx,
        state,
        viewport,
        vec![egui::Event::PointerMoved(pos), press(true)],
    );
    frame(ctx, state, viewport, vec![press(false)]);
}

/// The rect of the recorded widget `id` in the last frame.
fn widget(ctx: &egui::Context, id: &str) -> egui::Rect {
    automation::snapshot(ctx)
        .widgets
        .get(id)
        .unwrap_or_else(|| panic!("the frame records no `{id}`"))
        .rect
}

fn viewport(width: f32, height: f32) -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))
}

// ── the arms ─────────────────────────────────────────────────────────

/// A click on the Moves chip opens its popover; a click on Rapids in the
/// popover flips the Rapids row.
#[test]
fn the_moves_chip_opens_its_switches_e6() {
    let viewport = viewport(1400.0, 900.0);
    let mut state = state(Workspace::Toolpaths, true);
    let ctx = ctx(viewport);
    settle(&ctx, &mut state, viewport);
    assert_eq!(state.overlays.legend_open, None);

    let chip = widget(&ctx, "legend.chip.moves");
    click(&ctx, &mut state, viewport, chip.center());
    assert_eq!(
        state.overlays.legend_open,
        Some(legend_rail::MOVES_CHIP),
        "a click on the Moves chip opened no popover"
    );
    settle(&ctx, &mut state, viewport);

    let rapids = row("rapids");
    let before = (rapids.get)(&state);
    let switch = widget(&ctx, "legend.moves.rapids");
    click(&ctx, &mut state, viewport, switch.center());
    assert_eq!(
        (rapids.get)(&state),
        !before,
        "a click on the Rapids switch in the popover did not flip the row"
    );
    assert_eq!(
        state.overlays.legend_open,
        Some(legend_rail::MOVES_CHIP),
        "a click inside the popover closed it"
    );
}

/// The Deviation chip paints the two ends of its scale, and the ends come
/// from the gradient labels of the full key.
#[test]
fn the_deviation_chip_shows_its_scale_ends_e6() {
    let viewport = viewport(1400.0, 900.0);
    // The first chip always draws (the fold rule). Lead ruling L8: a chip
    // with a scale comes before the "Moves" chip, so the fixture HAS a
    // "Moves" chip and the deviation chip is still first.
    let mut state = deviation_state(true);
    let keys: Vec<&str> = legend_rail::active_chips(&state)
        .iter()
        .map(|chip| chip.key)
        .collect();
    assert!(
        keys.contains(&legend_rail::MOVES_CHIP),
        "non-vacuity: the fixture has no Moves chip: {keys:?}"
    );
    assert_eq!(
        keys.first().copied(),
        Some("deviation"),
        "the deviation chip is not the first chip: {keys:?}"
    );
    // The gradient labels of `scale_key` for `Legend::Deviation` are
    // "Over-cut \u{2212}1 mm" and "+1 mm remaining" (legend_rail.rs); the
    // shortening keeps the number and its unit.
    let ends = legend_rail::chip_ends(&state, &Legend::Deviation);
    assert_eq!(
        ends,
        Some(("\u{2212}1 mm".to_owned(), "+1 mm".to_owned())),
        "the deviation chip ends differ from the full key"
    );
    let ctx = ctx(viewport);
    let texts = settle(&ctx, &mut state, viewport);
    for end in ["\u{2212}1 mm", "+1 mm"] {
        assert!(
            texts.iter().any(|text| text == end),
            "the deviation chip does not paint its end `{end}`: {texts:?}"
        );
    }
}

/// The open legend is one line of chips at each width; at a narrow width
/// the chips that do not fit go to one "+n" chip.
#[test]
fn the_legend_is_one_line_e6() {
    let mut folded_somewhere = false;
    for (width, height) in [(1400.0, 700.0), (860.0, 700.0), (480.0, 600.0)] {
        let viewport = viewport(width, height);
        let mut state = deviation_state(true);
        registry::set_overlay(&mut state, row("height_planes"), true);
        let chips = legend_rail::active_chips(&state);
        assert!(
            chips.len() >= 3,
            "non-vacuity: only {} chips at {width} × {height}",
            chips.len()
        );
        let ctx = ctx(viewport);
        settle(&ctx, &mut state, viewport);
        let legend = ctx
            .memory(|m| m.area_rect(egui::Id::new(legend_rail::LEGEND_AREA_ID)))
            .expect("the legend never drew");
        assert!(
            legend.height() <= tokens::ROW_ACTION + 2.0 * tokens::SPACE_2 + 2.0,
            "at {width} × {height} the legend is {:.1} pt high: more than one line",
            legend.height()
        );
        let drawn = chips
            .iter()
            .filter(|chip| ctx.read_response(legend_rail::chip_id(chip.key)).is_some())
            .count();
        assert!(drawn >= 1, "at {width} × {height} no chip drew");
        if drawn < chips.len() {
            folded_somewhere = true;
            let _ = widget(&ctx, "legend.chip.folded");
        }
    }
    assert!(
        folded_somewhere,
        "non-vacuity: no width folded a chip into the \"+n\" chip"
    );
}

/// Ruling L5: the Moves chip shows, dim, with Cutting moves and Rapids
/// both off.
#[test]
fn the_moves_chip_stays_with_both_move_rows_off_e6() {
    let viewport = viewport(1400.0, 900.0);
    let mut state = state(Workspace::Toolpaths, true);
    registry::set_overlay(&mut state, row("cutting_moves"), false);
    registry::set_overlay(&mut state, row("rapids"), false);
    assert!(!(row("cutting_moves").get)(&state));
    assert!(!(row("rapids").get)(&state));
    let moves = legend_rail::active_chips(&state)
        .into_iter()
        .find(|chip| chip.key == legend_rail::MOVES_CHIP)
        .expect("the Moves chip is gone with both move rows off");
    assert!(moves.is_dim(), "with both rows off the Moves chip is dim");
    let ctx = ctx(viewport);
    settle(&ctx, &mut state, viewport);
    let chip = widget(&ctx, "legend.chip.moves");
    click(&ctx, &mut state, viewport, chip.center());
    assert_eq!(state.overlays.legend_open, Some(legend_rail::MOVES_CHIP));
    settle(&ctx, &mut state, viewport);
    let _ = widget(&ctx, "legend.moves.cutting_moves");
}

/// One frame of the dock and the legend. Returns each painted text with
/// its visual rect and its clip rect.
fn frame_texts(
    ctx: &egui::Context,
    state: &mut AppState,
    viewport: egui::Rect,
) -> Vec<(String, egui::Rect, egui::Rect)> {
    let mut app_events: Vec<AppEvent> = Vec::new();
    let mut output = ctx.run_ui(raw_input(viewport, Vec::new()), |ui| {
        automation::begin_frame(ui.ctx());
        viewport_overlay::draw(ui, state, &mut app_events, viewport);
    });
    output.textures_delta.clear();
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn walk(
        shape: &egui::Shape,
        clip: egui::Rect,
        out: &mut Vec<(String, egui::Rect, egui::Rect)>,
    ) {
        match shape {
            egui::Shape::Text(text) => {
                out.push((
                    text.galley.text().to_owned(),
                    text.visual_bounding_rect(),
                    clip,
                ));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, clipped.clip_rect, &mut out);
    }
    out
}

/// Lead item 2 of P6: every text of an open chip popover lies inside the
/// popover rect. A key row that the popover frame cuts at its bottom edge
/// fails. The viewports are high enough that no popover scrolls. The cause
/// was the popover area: its scroll area took at most the height of the
/// last frame (400 pt in the first frame).
#[test]
fn every_popover_text_lies_inside_the_popover_e6() {
    let mut checked = 0;
    for (width, height) in [(1400.0, 900.0), (900.0, 800.0)] {
        let viewport = viewport(width, height);
        let mut state = deviation_state(true);
        registry::set_overlay(&mut state, row("height_planes"), true);
        let keys: Vec<&'static str> = legend_rail::active_chips(&state)
            .iter()
            .map(|chip| chip.key)
            .collect();
        assert!(keys.len() >= 3, "non-vacuity: only the chips {keys:?}");
        // One context for every popover: the popover area keeps its size
        // from the last frame, so a switch from a short popover to a tall
        // one must not cut the tall one. The walk goes both ways.
        let ctx = ctx(viewport);
        let walk: Vec<&'static str> = keys.iter().chain(keys.iter().rev()).copied().collect();
        for key in walk {
            state.overlays.legend_open = Some(key);
            settle(&ctx, &mut state, viewport);
            let texts = frame_texts(&ctx, &mut state, viewport);
            let popover = ctx
                .memory(|m| m.area_rect(egui::Id::new(legend_rail::POPOVER_AREA_ID)))
                .unwrap_or_else(|| panic!("the `{key}` popover never drew"));
            let inside: Vec<&(String, egui::Rect, egui::Rect)> = texts
                .iter()
                .filter(|(_, rect, clip)| {
                    // The scroll area of the popover clips at its top in
                    // Y; a text of the legend or the dock has the
                    // viewport as its clip.
                    clip.top() >= popover.top() - 0.5 && popover.x_range().contains(rect.center().x)
                })
                .collect();
            assert!(
                !inside.is_empty(),
                "non-vacuity: the `{key}` popover paints no text: popover {popover:?} texts {texts:?}"
            );
            for (text, rect, clip) in inside {
                let shown = popover.intersect(*clip);
                assert!(
                    shown.expand(0.5).contains_rect(*rect),
                    "at {width} × {height} the `{key}` popover cuts `{text}`: \
                     the text {rect:?} is outside the shown rect {shown:?}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 10, "non-vacuity: only {checked} texts checked");
}

/// Lead item 1 (Stage 6 P6): in Palette colour the Moves popover draws
/// the four span rows as switch chips on one line, each span word paints
/// once (the key does not repeat it), and a click on a chip flips its row.
#[test]
fn the_span_rows_are_one_line_of_chips_e6() {
    const SPANS: [(&str, &str); 4] = [
        ("span_entry", "Entry"),
        ("span_lead_out", "Lead-out"),
        ("span_link_bridge", "Link bridge"),
        ("span_dressup", "Dressup"),
    ];
    let viewport = viewport(1400.0, 900.0);
    let mut state = state(Workspace::Toolpaths, true);
    for (id, _) in SPANS {
        registry::set_overlay(&mut state, row(id), true);
    }
    state.overlays.legend_open = Some(legend_rail::MOVES_CHIP);
    let ctx = ctx(viewport);
    settle(&ctx, &mut state, viewport);
    let texts = frame_texts(&ctx, &mut state, viewport);
    let popover = ctx
        .memory(|m| m.area_rect(egui::Id::new(legend_rail::POPOVER_AREA_ID)))
        .expect("the Moves popover never drew");
    let in_popover: Vec<&str> = texts
        .iter()
        .filter(|(_, rect, _)| popover.contains(rect.center()))
        .map(|(text, _, _)| text.as_str())
        .collect();
    let mut chip_rects = Vec::new();
    for (id, word) in SPANS {
        let count = in_popover
            .iter()
            .filter(|text| text.eq_ignore_ascii_case(word))
            .count();
        assert_eq!(
            count, 1,
            "the Moves popover paints `{word}` {count} times (the chip only): {in_popover:?}"
        );
        chip_rects.push(widget(&ctx, &format!("legend.moves.{id}")));
    }
    let first = *chip_rects.first().expect("four span chips");
    assert!(
        chip_rects
            .iter()
            .all(|rect| (rect.center().y - first.center().y).abs() < 1.0),
        "the four span chips sit on one line: {chip_rects:?}"
    );

    let entry = row("span_entry");
    let before = (entry.get)(&state);
    click(&ctx, &mut state, viewport, first.center());
    assert_eq!(
        (entry.get)(&state),
        !before,
        "a click on the Entry chip did not flip the row"
    );
    assert_eq!(
        state.overlays.legend_open,
        Some(legend_rail::MOVES_CHIP),
        "a click on a span chip closed the popover"
    );
}
