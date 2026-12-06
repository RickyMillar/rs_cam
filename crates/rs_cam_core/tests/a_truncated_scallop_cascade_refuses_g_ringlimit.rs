//! G-RINGLIMIT (operator ruling 2026-12-07): "max rings.. that seems
//! conservative and also should fail hard. we shouldnt just leave uncut like
//! that."
//!
//! The scallop ring cascade (`iso_field = false`) budgets its ring limit from
//! the flat-ground stepover. On steep ground the per-ring stepover shrinks,
//! so the cascade can reach the limit with region interior left. Before this
//! ruling the op reported Done with a partial path, and on wanaka the next op
//! slotted through about 4 900 mm² of uncut stock.
//!
//! The claims, pinned through the session door that the GUI, MCP and CLI
//! use (`ProjectSession::generate_toolpath`):
//!
//! 1. A truncated cascade refuses with the typed
//!    `OperationError::RingLimit`. The test matches the variant, not the text.
//! 2. The message says what happened and what to do (`iso_field`).
//! 3. The way out works: the same op with `iso_field = true` generates.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::op_fixtures::tool_for;
use common::session::{mesh_model, pinned_heights, toolpath_config};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::operation_configs::ScallopConfig;
use rs_cam_core::compute::{OperationError, StockConfig};
use rs_cam_core::session::{ProjectSession, ProjectSessionBuilder, SessionError};

/// Half side (mm) of the ridged board.
const HALF: f64 = 100.0;
/// Stock top (mm): 1 mm over the crests.
const STOCK_Z: f64 = 8.0;

/// Sharp crests over a 200 mm board, 3 mm apart and 3 mm high.
///
/// The ring limit is `ceil(extent / (2 · flat stepover)) + 10`: a flat board
/// collapses ten rings inside it. The shipped stepover law narrows the
/// stepover on convex ground; over a crest the ball-centre surface is an arc
/// of the ball radius, so the effective radius halves and the stepover falls
/// to about 0.8 of the flat value (measured on this fixture, 2026-12-07:
/// 1.28 mm against 1.58 mm at cusp 0.1 mm). The per-ring stepover is the
/// minimum over the ring, and every ring crosses a crest. A flat board of
/// `N` rings needs about `N / 0.8` here, so the cascade truncates once
/// `N / 4 > 10`. At cusp 0.05 mm on this board `N` is about 90.
fn ridged_board(iso_field: bool) -> ProjectSession {
    let mesh = height_field(HALF, 0.5, |x, _y| {
        STOCK_Z - 1.0 - 3.0 * (std::f64::consts::PI * x / 3.0).sin().abs()
    });
    let stock = StockConfig {
        x: 2.0 * HALF,
        y: 2.0 * HALF,
        z: Some(STOCK_Z),
        origin_x: -HALF,
        origin_y: -HALF,
        origin_z: 0.0,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool_idx = builder.add_tool(tool_for(OperationType::Scallop));
    let tool_id = rs_cam_core::ids::ToolId::from_raw(builder.tools()[tool_idx].id.raw());
    let model_id = builder.add_model(mesh_model(mesh, "g_ringlimit_ridges"));
    let base = toolpath_config(
        "scallop",
        OperationConfig::new_default(OperationType::Scallop),
        tool_id,
        model_id,
    );
    let OperationConfig::Scallop(fixture) = base.operation else {
        panic!("a scallop default is a scallop config");
    };
    let mut config = toolpath_config(
        "scallop",
        OperationConfig::Scallop(ScallopConfig {
            scallop_height: 0.05,
            iso_field,
            ..fixture
        }),
        tool_id,
        model_id,
    );
    config.heights = pinned_heights(STOCK_Z, 0.0);
    let _ = builder.add_toolpath(0, config).expect("add the scallop op");
    builder.build()
}

#[test]
fn a_truncated_cascade_refuses_and_the_iso_field_generates() {
    let cancel = AtomicBool::new(false);

    let mut cascade = ridged_board(false);
    match cascade.generate_toolpath(0, &cancel).map(|_| ()) {
        Err(SessionError::Operation(OperationError::RingLimit(refusal))) => {
            assert!(
                refusal.untouched_mm2 > 0.0,
                "the refusal names the interior it would leave: {refusal:?}"
            );
            let text = refusal.to_string();
            assert!(
                text.contains("ring limit") && text.contains("iso_field"),
                "the message says what happened and what to do: {text}"
            );
        }
        Ok(()) => panic!(
            "the cascade on the ridged board must reach its ring limit and refuse; \
             it generated (the fixture no longer truncates)"
        ),
        Err(other) => panic!("expected OperationError::RingLimit, got: {other}"),
    }

    let mut iso = ridged_board(true);
    let _ = iso
        .generate_toolpath(0, &cancel)
        .expect("the iso-field rings cover the region by construction");
}
