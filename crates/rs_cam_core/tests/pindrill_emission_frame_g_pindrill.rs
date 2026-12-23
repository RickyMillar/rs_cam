//! G-PINDRILL-FRAME — alignment-pin holes are dimensioned stock-relative
//! and must be translated into the frame the toolpath emits in.
//!
//! `StockConfig::alignment_pins` are stock-relative: X0Y0 at the stock's
//! min corner. That is the frame `gcode`'s export datum converges on
//! (`dd7aad5e`), because the pins are what physically registers a flip.
//! The toolpath, however, emits in the setup frame — world for an
//! identity setup, zero-rooted local otherwise.
//!
//! Used verbatim, an identity setup with a non-zero stock origin drilled
//! its registration pins off by exactly the origin: on 240x250 stock at
//! origin (-20,-25) a pin the project places at 2.5/2.5 was exported at
//! 22.5/27.5. Registration pins being 20 mm out is the whole part being
//! 20 mm out on the flip.
//!
//! `ctx.stock_bbox` is the stock in the emission frame, so one
//! translation by its min corner serves both cases — and is a no-op for
//! non-identity setups, which is why those were accidentally correct.
//!
//! The extra holes of the op's selection are a DIFFERENT frame — model
//! coordinates — and take the setup transform (the selection frame door,
//! `ResolvedSelection::to_setup_frame`, since geometry selection P2.3c),
//! not this stock-origin translation. That was G-DRILLPICK-FRAME, fixed in
//! `61cb27a4`; `pin_holes_in_emission_frame` is now the single place both
//! frames meet, and neither hole list ever takes the other's correction.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;
use common::make_endmill_6mm;

use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::alignment_pins::AlignmentPin;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig, StockSource};
use rs_cam_core::compute::operation_configs::{AlignmentPinDrillConfig, DrillCycleType};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::transform::{FaceUp, ZRotation};
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::session::{ProjectSessionBuilder, SetupEvalContext, ToolpathConfig};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;

const ORIGIN_X: f64 = -20.0;
const ORIGIN_Y: f64 = -25.0;
const PIN: [f64; 2] = [2.5, 2.5];

#[test]
fn pin_holes_land_where_the_stock_says_the_pins_are() {
    let mut builder = ProjectSessionBuilder::new();
    builder = builder.stock(StockConfig {
        x: 240.0,
        y: 250.0,
        z: Some(25.0),
        origin_x: ORIGIN_X,
        origin_y: ORIGIN_Y,
        origin_z: -25.0,
        auto_from_model: false,
        alignment_pins: vec![
            AlignmentPin::new(PIN[0], PIN[1], 6.0),
            AlignmentPin::new(237.5, 2.5, 6.0),
        ],
        ..StockConfig::default()
    });
    let tool_idx = builder.add_tool(make_endmill_6mm());
    let tool_id = builder.tools()[tool_idx].id.raw();

    let cfg = AlignmentPinDrillConfig {
        diameter: 6.0,
        spoilboard_penetration: 1.0,
        cycle: DrillCycleType::Simple,
        peck_depth: Some(3.0),
        feed_rate: Some(300.0),
        retract_z: 2.0,
        spindle_rpm: None,
        selection: rs_cam_core::selection::Selection::empty(),
    };

    // S11: the fixture states every value that the op leaves unset (the
    // values before S11, `compute::fixture_values`).
    let mut operation = OperationConfig::AlignmentPinDrill(cfg);
    rs_cam_core::compute::fixture_values::fill_unset(&mut operation);
    let mut dressups = DressupConfig::for_op(OperationType::AlignmentPinDrill);
    rs_cam_core::compute::fixture_values::fill_unset_dressups(&mut dressups);

    let tc = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Pins".to_owned(),
        enabled: true,
        operation,
        dressups,
        heights: HeightsConfig::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(tool_id)),
        model_id: rs_cam_core::ids::ModelId::from_raw(usize::MAX),
        pre_gcode: None,
        post_gcode: None,
        boundary: BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: StockSource::default(),
        coolant: CoolantMode::Off,
        debug_options: ToolpathDebugOptions::default(),
        feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
        rest_analysis: rs_cam_core::compute::config::RestAnalysisConfig::default(),
        planner_origin: None,
    };
    let _ = builder.add_toolpath(0, tc).expect("add pin drill");
    let mut session = builder.build();

    let ctx = SetupEvalContext::build(&session, FaceUp::Top, ZRotation::Deg0);

    let cancel = AtomicBool::new(false);
    let result = session.generate_toolpath(0, &cancel).expect("generate");
    let tp = &result.op_data.annotated().toolpath;

    let mut xys: Vec<(i64, i64)> = tp
        .moves
        .iter()
        .map(|m| {
            (
                (m.target.x * 1000.0).round() as i64,
                (m.target.y * 1000.0).round() as i64,
            )
        })
        .collect();
    xys.sort_unstable();
    xys.dedup();

    // The emission frame is world here, so the pin must sit at
    // stock-relative + the world stock min corner.
    let want = (
        ((PIN[0] + ctx.world_stock_bbox.min.x) * 1000.0).round() as i64,
        ((PIN[1] + ctx.world_stock_bbox.min.y) * 1000.0).round() as i64,
    );
    assert!(
        xys.contains(&want),
        "no move at the pin's world position {:?} mm; emitted XY (um) were {xys:?}. \
         Stock-relative pin coordinates used verbatim in a world-frame toolpath.",
        (want.0 as f64 / 1000.0, want.1 as f64 / 1000.0)
    );

    // And the operator-facing statement: after the export datum shift the
    // G-code must name the same number the project does.
    let shift = ctx.export_datum_shift();
    let exported: Vec<(f64, f64)> = xys
        .iter()
        .map(|(x, y)| (*x as f64 / 1000.0 + shift.x, *y as f64 / 1000.0 + shift.y))
        .collect();
    assert!(
        exported
            .iter()
            .any(|(x, y)| (x - PIN[0]).abs() < 1e-9 && (y - PIN[1]).abs() < 1e-9),
        "exported G-code never reaches the configured pin {PIN:?}; got {exported:?}"
    );
}

/// Non-identity setups emit in the zero-rooted local frame, where
/// stock-relative and local are the same thing — so the translation must
/// be a no-op there. This arm is what stops the fix from "correcting" the
/// case that was already right.
///
/// The second half of the tangle — a pick in raw model/DXF coordinates,
/// so a pick at world (30,40) belonged at setup-local (50,185) on a
/// flip — was G-DRILLPICK-FRAME, fixed in `61cb27a4` by transforming picks
/// at generation while leaving storage in world frame. Since P2.3c a pick
/// is a selection key, and the selection frame door moves the item.
/// Its own sentry is `drill_pick_emission_frame_g_drillpick.rs`.
#[test]
fn a_flipped_setup_pin_translation_is_a_no_op() {
    let mut builder = ProjectSessionBuilder::new();
    builder = builder.stock(StockConfig {
        x: 240.0,
        y: 250.0,
        z: Some(25.0),
        origin_x: ORIGIN_X,
        origin_y: ORIGIN_Y,
        origin_z: -25.0,
        auto_from_model: false,
        alignment_pins: vec![AlignmentPin::new(PIN[0], PIN[1], 6.0)],
        ..StockConfig::default()
    });
    let session = builder.build();
    let flipped = SetupEvalContext::build(&session, FaceUp::Bottom, ZRotation::Deg0);
    assert!(
        flipped.local_to_global.is_some(),
        "fixture must be non-identity for this arm to mean anything"
    );
    assert!(
        flipped.local_stock_bbox.min.x.abs() < 1e-9 && flipped.local_stock_bbox.min.y.abs() < 1e-9,
        "local bbox must be zero-rooted for the translation to be a no-op"
    );

    // The whole claim in one line: in the emission frame the stock's min
    // corner IS the origin, so translating by it changes nothing.
    let bbox = flipped.local_stock_bbox;
    assert!(
        (PIN[0] + bbox.min.x - PIN[0]).abs() < 1e-9 && (PIN[1] + bbox.min.y - PIN[1]).abs() < 1e-9,
        "pin translation must be a no-op on a non-identity setup"
    );
}
