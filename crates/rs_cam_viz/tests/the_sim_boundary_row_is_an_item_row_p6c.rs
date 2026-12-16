//! GUI fix plan Stage 5 P6c (`planning/ui_flow_review_2026-12-11/
//! STAGE5_P6_DESIGN.md` §2.4, ruling L22): each toolpath row of the
//! Simulation inspector is one `ItemRow`. The palette dot leads, the name
//! follows, the tool name is the summary line, and the eye, C and R sit at
//! the row end (`toolpath_row_controls::WIDTH`).
//!
//! # What the test holds
//!
//! The fixture holds simulation results with two toolpath boundaries, ids
//! 7 and 3 in that order. The real inspector draws the Simulation panel at
//! 240 and at 340 points.
//!
//! - Each row records `inspector.simulation.toolpaths.<raw>` (a Row, the
//!   toolpath name as its label) and the eye `….<raw>.eye`, in the list
//!   order. The eye is inside its row.
//! - The tool name and "Jump to start" paint.
//! - The content is not wider than the panel, and each row ends inside it.
//! - A click on the eye of toolpath 3 sends `ToggleToolpathVisibility(3)`.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_sim_boundary_row_is_an_item_row_p6c
//! ```

#![expect(
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure; an index found by `position` is in bounds"
)]

use std::collections::HashMap;
use std::sync::Arc;

use rs_cam_core::dexel_stock::StockCutDirection;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_viz::state::simulation::{SimulationResults, ToolpathBoundary};
use rs_cam_viz::state::toolpath::ToolpathId;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::{AppEvent, automation, properties, tokens};
use rs_cam_viz::ui_command::UiCommand;

/// The tool name of every boundary: the summary line of each row.
const TOOL_NAME: &str = "p6c 6mm End Mill";

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn boundary(raw: usize, name: &str, start_move: usize, end_move: usize) -> ToolpathBoundary {
    ToolpathBoundary {
        id: ToolpathId::from_raw(raw),
        name: name.to_owned(),
        tool_name: TOOL_NAME.to_owned(),
        start_move,
        end_move,
        direction: StockCutDirection::FromTop,
    }
}

/// The Simulation workspace with results of two toolpaths, ids 7 and 3.
fn fixture() -> AppState {
    let mut state = AppState::new();
    rs_cam_viz::ui::overlays::registry::switch_workspace(&mut state, Workspace::Simulation);
    state.simulation.results = Some(SimulationResults {
        mesh: Arc::new(StockMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            colors: Vec::new(),
            material_slots: Vec::new(),
        }),
        total_moves: 20,
        boundaries: vec![
            boundary(7, "Rough pocket", 0, 10),
            boundary(3, "Finish contour", 10, 20),
        ],
        setup_boundaries: Vec::new(),
        checkpoints: Vec::new(),
        selected_toolpaths: None,
        playback_data: Vec::new(),
        stock_bbox: BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        },
        cut_trace: None,
        cut_trace_path: None,
        column_grid_cell_mm: 0.5,
        prior_stocks: HashMap::new(),
    });
    state
}

/// One frame of the inspector at `width` with `input`. The return is the
/// events, the painted texts, the content width minus the width the
/// panel gives, and the inner right edge.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    width: f32,
    input: Vec<egui::Event>,
) -> (Vec<AppEvent>, Vec<String>, f32, f32) {
    let mut excess = 0.0_f32;
    let mut right = 0.0_f32;
    let mut events = Vec::new();
    let raw = egui::RawInput {
        events: input,
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 2000.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::right("p6c_inspector")
            .default_size(width)
            .max_size(width)
            .resizable(false)
            .show(ui, |ui| {
                let given = ui.available_width();
                right = ui.max_rect().right();
                let used = ui
                    .scope(|ui| properties::draw(ui, state, &mut events))
                    .response
                    .rect
                    .width();
                excess = used - given;
            });
    });
    out.textures_delta.clear();
    let texts = out
        .shapes
        .iter()
        .filter_map(|c| {
            if let egui::Shape::Text(t) = &c.shape {
                Some(t.galley.text().to_owned())
            } else {
                None
            }
        })
        .collect();
    (events, texts, excess, right)
}

fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn the_sim_boundary_row_is_an_item_row_p6c() {
    for width in [240.0_f32, 340.0] {
        let ctx = ctx();
        let mut state = fixture();
        let mut texts = Vec::new();
        let mut excess = 0.0;
        let mut right = 0.0;
        for _ in 0..3 {
            (_, texts, excess, right) = frame(&ctx, &mut state, width, Vec::new());
        }
        let snapshot = automation::snapshot(&ctx);
        let rows = snapshot.in_record_order();
        let at = |id: &str| {
            rows.iter()
                .position(|(key, _)| key.as_str() == id)
                .unwrap_or_else(|| panic!("at {width}: no record {id}"))
        };
        for (raw, name) in [(7, "Rough pocket"), (3, "Finish contour")] {
            let row_id = format!("inspector.simulation.toolpaths.{raw}");
            let eye_id = format!("{row_id}.eye");
            let (_, row) = &rows[at(&row_id)];
            let (_, eye) = &rows[at(&eye_id)];
            assert_eq!(
                row.kind,
                automation::WidgetKind::Row,
                "at {width}: {row_id}"
            );
            assert_eq!(row.label, name, "at {width}: the row label is the name");
            assert!(
                row.rect.expand(0.5).contains_rect(eye.rect),
                "at {width}: the eye {:?} is outside its row {:?}",
                eye.rect,
                row.rect
            );
            assert!(
                row.rect.right() <= right + 0.5,
                "at {width}: {row_id} ends at {} past the panel edge {right}",
                row.rect.right()
            );
        }
        assert!(
            at("inspector.simulation.toolpaths.7") < at("inspector.simulation.toolpaths.3"),
            "at {width}: the rows keep the boundary order"
        );
        for needle in [TOOL_NAME, "Jump to start"] {
            assert!(
                texts.iter().any(|t| t == needle),
                "at {width}: {needle:?} does not paint: {texts:?}"
            );
        }
        assert!(
            excess <= 0.5,
            "at {width}: the Simulation panel is {excess} wider than the panel"
        );

        // A click on the eye of toolpath 3 toggles toolpath 3.
        let eye = snapshot.widgets["inspector.simulation.toolpaths.3.eye"]
            .rect
            .center();
        let (mut sent, ..) = frame(
            &ctx,
            &mut state,
            width,
            vec![egui::Event::PointerMoved(eye), press(eye, true)],
        );
        sent.extend(frame(&ctx, &mut state, width, vec![press(eye, false)]).0);
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "test: the filter reads one variant of AppEvent and skips every other"
        )]
        let toggled: Vec<_> = sent
            .iter()
            .filter_map(|e| match e {
                AppEvent::Ui(UiCommand::ToggleToolpathVisibility(id)) => Some(id.raw()),
                _ => None,
            })
            .collect();
        assert_eq!(toggled, [3], "at {width}: the eye click sent {sent:?}");
    }
}
