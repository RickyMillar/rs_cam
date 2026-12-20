//! G-RINGLIMIT (operator ruling 2026-12-07): "max rings.. that seems
//! conservative and also should fail hard. we shouldnt just leave uncut like
//! that."
//!
//! A scallop ring cascade (`iso_field = false`) that reaches its ring limit
//! with region interior left refuses. It never ships a partial path.
//!
//! Since G-RINGBUDGET (2026-12-21) the production limit is a bound
//! (`scallop_cascade_ring_bound`): a correct cascade on any relief ends
//! inside it (`a_relief_scallop_cascade_ends_inside_its_ring_bound_g_ringbudget`).
//! So no correct op reaches the refusal through the session, and this file
//! makes a cascade truncate BY CONSTRUCTION: it runs the kernel with a limit
//! below the bound, on a region wider than that limit can erode even at the
//! largest ring step.
//!
//! The claims:
//!
//! 1. The truncated cascade refuses with the typed `RingLimitReached`, and
//!    the session error is `OperationError::RingLimit` (the test matches the
//!    variant, not the text).
//! 2. The message says what happened, the area, and what to do
//!    (`iso_field`).
//! 3. The way out works through the session door: the iso-field op
//!    generates on the ridged board.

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
use rs_cam_core::finish::finish_setup::build_finish_surface_with_cell_size_and_cancel;
use rs_cam_core::finish::scallop::{
    ScallopStop, generate_scallop_rings, scallop_cascade_ring_bound,
};
use rs_cam_core::geo::P2;
use rs_cam_core::mesh::{SpatialIndex, make_test_flat};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{ProjectSession, ProjectSessionBuilder};
use rs_cam_core::tool::{BallEndmill, MillingCutter};

/// Half side (mm) of the ridged board.
const HALF: f64 = 100.0;
/// Stock top (mm): 1 mm over the crests.
const STOCK_Z: f64 = 8.0;

/// Side (mm) of the flat square of the truncation case.
const SQUARE: f64 = 50.0;
/// The ring limit (offsets) of the truncation case.
const CAP: usize = 3;
/// The cascade's largest ring step, as a fraction of the cusp radius: the
/// ceiling of the stepover clamp (`ring_generation.rs`, `cusp_r * 3.0`).
const MAX_STEP_FRACTION: f64 = 3.0;

/// Sharp crests over a 200 mm board, 3 mm apart and 3 mm high.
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
fn a_truncated_cascade_refuses_with_a_typed_error() {
    let mesh = make_test_flat(SQUARE);
    let index = SpatialIndex::build(&mesh, 10.0);
    let cutter = BallEndmill::new(3.0, 25.0);
    let cusp_r = cutter.cusp_radius_mm();
    let never_cancel = || false;
    let surface =
        build_finish_surface_with_cell_size_and_cancel(&mesh, &index, &cutter, 1.0, &never_cancel)
            .expect("no cancel");
    let b = &mesh.bbox;
    let square = Polygon2::new(vec![
        P2::new(b.min.x, b.min.y),
        P2::new(b.max.x, b.min.y),
        P2::new(b.max.x, b.max.y),
        P2::new(b.min.x, b.max.y),
    ]);

    // Vacuity guard: the construction. `CAP` offsets plus the probe offset,
    // each at the largest step, erode less than the inradius of the square,
    // so interior is left whatever step the cascade takes. And `CAP` is
    // below the production bound, so only the explicit limit truncates.
    #[expect(clippy::cast_precision_loss, reason = "a ring count of a few units")]
    let deepest = (CAP + 1) as f64 * MAX_STEP_FRACTION * cusp_r;
    assert!(
        deepest < 0.5 * SQUARE,
        "the construction must leave interior: {deepest} mm of erosion on a \
         {SQUARE} mm square"
    );
    let bound = scallop_cascade_ring_bound(&square, cusp_r);
    assert!(
        CAP < bound,
        "the explicit limit ({CAP}) must be below the production bound ({bound})"
    );

    let refusal = generate_scallop_rings(
        &square,
        &mesh,
        &index,
        &cutter,
        &surface.slope_map,
        &surface.heightmap,
        cusp_r,
        0.1,
        0.0,
        b.min.z,
        CAP,
        0.5,
    )
    .expect_err("a cascade capped below its need must refuse");
    assert_eq!(refusal.max_rings, CAP);
    assert!(
        refusal.untouched_mm2 > 0.0,
        "the refusal names the interior it would leave: {refusal:?}"
    );

    // Claim 1: the session error is the typed variant.
    let error = OperationError::from(ScallopStop::RingLimit(refusal));
    let OperationError::RingLimit(typed) = &error else {
        panic!("expected OperationError::RingLimit, got: {error}");
    };
    assert_eq!(**typed, refusal);

    // Claim 2: the text that the GUI status, MCP and the CLI print.
    let text = error.to_string();
    assert!(
        text.contains("ring limit")
            && text.contains(&format!("{:.0} mm²", refusal.untouched_mm2))
            && text.contains("iso_field"),
        "the message says what happened, the area and what to do: {text}"
    );
}

/// Claim 3: the way out works through the session door.
#[test]
fn the_iso_field_generates_on_the_ridged_board() {
    let cancel = AtomicBool::new(false);
    let mut iso = ridged_board(true);
    let _ = iso
        .generate_toolpath(0, &cancel)
        .expect("the iso-field rings cover the region by construction");
}
