//! GUI fix plan Stage 5 P6a (`planning/ui_flow_review_2026-12-11/
//! STAGE5_P6_DESIGN.md` §2.1): the three lists of the setup page are kit
//! rows (`ItemRow`), keyed by the ENTITY id (lead ruling L17).
//!
//! # The defect this exists to catch
//!
//! Before P6a the model list was a raw checkbox keyed by its label, and the
//! obstacle and stock change rows were raw rows. A row keyed by a list
//! index or a name moves its id when the list changes, so an MCP click can
//! hit the wrong model.
//!
//! # What the test holds
//!
//! The fixture adds three models and removes the first, so the model ids
//! (1, 2) are not the list indices (0, 1). It adds one obstacle (id 4) and
//! one stock change (id 5). The real inspector draws the setup page at 240
//! and at 340 points.
//!
//! - The model rows record `setup.models.<id>` and `setup.models.<id>.enabled`
//!   in the list order, and no id of a list index.
//! - The obstacle row records `setup.obstacles.4`, `.enabled` and `.more`.
//! - The stock change row records `setup.stock_changes.5`, `.enabled` and
//!   `.more`.
//! - The page content is not wider than the panel, and every recorded row
//!   ends inside the panel.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use rs_cam_core::compute::obstacle::Obstacle;
use rs_cam_core::compute::stock_change::{StockChange, StockChangeOp, StockGeometry};
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::ids::{ObstacleId, StockChangeId};
use rs_cam_core::mesh::make_test_flat;
use rs_cam_core::session::{
    AddObstacleArgs, AddStockChangeArgs, Command, LoadedModel, ProjectSessionBuilder,
    RemoveModelArgs,
};
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::{automation, properties, tokens};

/// A headless egui context with the application's tokens and fonts.
fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

/// A flat mesh model with the name `name`.
fn flat(name: &str) -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        path: PathBuf::from(format!("{name}.stl")),
        name: name.to_owned(),
        kind: Some(ModelKind::Stl),
        mesh: Some(Arc::new(make_test_flat(40.0))),
        items: Default::default(),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    }
}

/// The setup page of a project with two models (ids 1 and 2 at the list
/// indices 0 and 1), one obstacle (id 4) and one stock change (id 5).
fn fixture() -> AppState {
    let mut builder = ProjectSessionBuilder::new();
    for name in ["Gone", "Base", "Lid"] {
        let _ = builder.add_model(flat(name));
    }
    let mut state = AppState::new();
    state.replace_session(builder.build());
    let _ = state
        .apply(Command::RemoveModel(RemoveModelArgs { index: 0 }))
        .expect("the first model goes");
    let base = state.session().models()[0].id;
    assert_eq!(base.raw(), 1, "fixture: the model ids are not the indices");
    let _ = state
        .apply(Command::AddObstacle(AddObstacleArgs {
            setup_index: 0,
            obstacle: Box::new(Obstacle::new_default_box(ObstacleId::from_raw(4))),
        }))
        .expect("the setup takes the obstacle");
    let _ = state
        .apply(Command::AddStockChange(AddStockChangeArgs {
            setup_index: 0,
            change: Box::new(StockChange {
                id: StockChangeId::from_raw(5),
                name: "Pour".to_owned(),
                enabled: true,
                op: StockChangeOp::Remove,
                geometry: StockGeometry::Model { model_id: base },
                material: Default::default(),
                display_colour: None,
                cut_as: Default::default(),
            }),
        }))
        .expect("a mesh model is a valid Model geometry");
    let setup = state.session().list_setups()[0].id;
    let _ = state.set_focus(Selection::Setup(setup));
    state
}

/// One recorded frame of the inspector at `width`. The return is the
/// content width minus the width the panel gives, and the inner right edge.
fn frame(ctx: &egui::Context, state: &mut AppState, width: f32) -> (f32, f32) {
    let mut excess = 0.0_f32;
    let mut right = 0.0_f32;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 6000.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        automation::begin_frame(ui.ctx());
        egui::Panel::right("p6_inspector")
            .default_size(width)
            .max_size(width)
            .resizable(false)
            .show(ui, |ui| {
                let given = ui.available_width();
                right = ui.max_rect().right();
                let used = ui
                    .scope(|ui| {
                        let mut events = Vec::new();
                        properties::draw(ui, state, &mut events);
                    })
                    .response
                    .rect
                    .width();
                excess = used - given;
            });
    });
    out.textures_delta.clear();
    (excess, right)
}

#[test]
fn the_setup_lists_are_kit_rows_p6() {
    let ctx = ctx();
    let mut state = fixture();
    for width in [240.0_f32, 340.0] {
        let mut excess = 0.0;
        let mut right = 0.0;
        for _ in 0..3 {
            (excess, right) = frame(&ctx, &mut state, width);
        }
        let snapshot = automation::snapshot(&ctx);
        let rows = snapshot.in_record_order();
        let at = |id: &str| {
            rows.iter()
                .position(|(key, _)| key.as_str() == id)
                .unwrap_or_else(|| panic!("at {width}: no record {id}"))
        };

        // The model rows: keyed by the model id, in the list order.
        for id in [
            "setup.models.1",
            "setup.models.1.enabled",
            "setup.models.2",
            "setup.models.2.enabled",
            "setup.obstacles.4",
            "setup.obstacles.4.enabled",
            "setup.obstacles.4.more",
            "setup.stock_changes.5",
            "setup.stock_changes.5.enabled",
            "setup.stock_changes.5.more",
        ] {
            let _ = at(id);
        }
        assert!(
            at("setup.models.1") < at("setup.models.2"),
            "at {width}: the model rows keep the list order"
        );
        assert!(
            !snapshot.widgets.contains_key("setup.models.0"),
            "at {width}: a model row is keyed by its list index"
        );
        assert_eq!(
            snapshot.widgets["setup.models.1"].label, "Base",
            "at {width}: the row label is the model name"
        );

        // The content fits the panel.
        assert!(
            excess <= 0.5,
            "at {width}: the setup page is {excess} wider than the panel"
        );
        for (id, widget) in &rows {
            if id.starts_with("setup.") {
                assert!(
                    widget.rect.right() <= right + 0.5,
                    "at {width}: {id} ends at {} past the panel edge {right}",
                    widget.rect.right()
                );
            }
        }
    }
}
