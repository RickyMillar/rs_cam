//! GUI fix plan Stage 7 part P0, lead ruling S7-L10
//! (`planning/ui_flow_review_2026-12-11/STAGE7_DESIGN.md`): the "Now
//! playing" table of the Simulation inspector (Navigate tab) states the
//! move of the playhead in its operation, "<within> / <total>". The row
//! moved here from the deleted Simulation inspector panel.
//!
//! # What the test holds
//!
//! The fixture holds simulation results with two toolpath boundaries:
//! moves 0..10 and 10..20. The playhead is at move 16, inside the second
//! operation. The real `sim_diagnostics::draw` on the Navigate tab paints
//! the label "Move" and, after it, the value "6 / 10".
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test now_playing_names_the_move_s7
//! ```

#![expect(
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashMap;
use std::sync::Arc;

use rs_cam_core::dexel_stock::StockCutDirection;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_viz::state::simulation::{SimInspectorTab, SimulationResults, ToolpathBoundary};
use rs_cam_viz::state::toolpath::ToolpathId;
use rs_cam_viz::state::{AppState, StateParts, Workspace};
use rs_cam_viz::ui::tokens;

/// The move of the playhead: inside the second boundary (10..20).
const PLAYHEAD: usize = 16;

fn boundary(raw: usize, name: &str, start_move: usize, end_move: usize) -> ToolpathBoundary {
    ToolpathBoundary {
        id: ToolpathId::from_raw(raw),
        name: name.to_owned(),
        tool_name: "s7 6mm End Mill".to_owned(),
        start_move,
        end_move,
        direction: StockCutDirection::FromTop,
    }
}

/// The Simulation workspace with results of two toolpaths, the playhead in
/// the second, and the inspector on the Navigate tab.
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
    state.simulation.playback.current_move = PLAYHEAD;
    state.simulation.inspector_tab = SimInspectorTab::Navigate;
    state
}

/// The text runs that the Simulation inspector paints on the second of
/// two frames.
fn painted(state: &mut AppState) -> Vec<String> {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut texts = Vec::new();
    for pass in 0..2 {
        let StateParts {
            simulation,
            session,
            gui,
            ..
        } = state.split_mut();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 2000.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let mut events = Vec::new();
            rs_cam_viz::ui::sim_diagnostics::draw(ui, simulation, session, gui, &mut events);
        });
        if pass == 1 {
            for clipped in &out.shapes {
                if let egui::epaint::Shape::Text(text) = &clipped.shape {
                    texts.push(text.galley.job.text.clone());
                }
            }
        }
        out.textures_delta.clear();
    }
    texts
}

#[test]
fn now_playing_names_the_move_in_its_operation_s7() {
    let mut state = fixture();
    // The expected value comes from the same state the row reads.
    let (within, total) = state.simulation.current_toolpath_progress();
    assert_eq!(
        (within, total),
        (PLAYHEAD - 10, 10),
        "the fixture must put the playhead in the second operation"
    );
    let value = format!("{within} / {total}");
    let texts = painted(&mut state);
    let Some(section) = texts.iter().position(|t| t == "Now playing") else {
        panic!("the Navigate tab did not paint \"Now playing\". Runs were {texts:#?}");
    };
    let Some(label) = texts.iter().skip(section).position(|t| t == "Move") else {
        panic!("\"Now playing\" has no \"Move\" row. Runs were {texts:#?}");
    };
    assert!(
        texts.iter().skip(section + label).any(|t| *t == value),
        "the \"Move\" row must read {value:?}. Runs were {texts:#?}"
    );
}
