//! PR-2A: V-carve lift-bridge B1 regression test (companion to
//! `pocket_lift_bridge_b1.rs`).
//!
//! V-carve shares the `apply_dressups` → `apply_entry` → `emit_ramp` /
//! `emit_helix` path with Pocket, so the pocket fix should cover it too.
//! This test asserts that empirically: a V-bit on a star-shaped polygon
//! over hardwood stock generates zero rapid-through-stock collisions.
//!
//! Repro mirrors the Phase B finding in
//! `planning/UX_DIALIN_REVIEW_2026-05-20.md`: 12.7 mm V-bit, 60° included
//! angle, hardwood, Finish-role dressups with the entry set to Ramp. R10
//! (2026-09-18) made the Finish default a plunge, so the fixture pins the
//! Ramp entry itself: the lift-bridge path is the ramp emitter's.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

use rs_cam_core::compute::tool_config::ToolFact;
use rs_cam_core::ids::ToolpathId;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{
    BoundaryConfig, DressupConfig, DressupEntryStyle, HeightsConfig, StockSource,
};
use rs_cam_core::compute::operation_configs::VCarveConfig;
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::geo::P2;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    LoadedModel, ProjectSession, ProjectSessionBuilder, SimulationOptions, ToolpathConfig,
};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;

/// 5-pointed star polygon (10 vertices, alternating outer/inner radius).
/// Matches the geometry of `fixtures/demo_star.svg` in spirit: a single
/// concave outline with no holes. Centered at (40, 40), outer radius 35.
fn five_point_star() -> Polygon2 {
    use std::f64::consts::PI;
    let cx = 40.0;
    let cy = 40.0;
    let r_outer = 35.0;
    let r_inner = 14.0;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        // start at top (angle = -PI/2) and alternate
        let theta = -PI / 2.0 + (i as f64) * PI / 5.0;
        let r = if i % 2 == 0 { r_outer } else { r_inner };
        pts.push(P2::new(cx + r * theta.cos(), cy + r * theta.sin()));
    }
    Polygon2::new(pts)
}

fn make_vbit_12_7mm_60deg() -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::VBit);
    tool.diameter = 12.7;
    tool.set_cutting_length(ToolFact::Stated(11.0));
    tool.included_angle = 60.0;
    tool.set_shank_diameter(ToolFact::Stated(6.35));
    tool.set_stickout(ToolFact::Stated(30.0));
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "V-bit 60deg".to_owned();
    tool
}

fn build_vcarve_session() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new();

    // Matches `test_data/ux_2d_star.toml` stock — 120×120×12 hardwood,
    // origin -10,-10,-12 so the stock top sits at z=0.
    let stock = StockConfig {
        x: 120.0,
        y: 120.0,
        z: Some(12.0),
        origin_x: -10.0,
        origin_y: -10.0,
        origin_z: -12.0,
        auto_from_model: false,
        material: Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        },
        ..StockConfig::default()
    };
    builder = builder.stock(stock);

    let tool_idx = builder.add_tool(make_vbit_12_7mm_60deg());
    let tool_id = builder.tools()[tool_idx].id.raw();

    let polygon = five_point_star();
    let model = LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        name: "demo_star".to_owned(),
        mesh: None,
        items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
            polygon,
        ])),
        path: PathBuf::from("synthetic://demo_star.svg"),
        kind: None,
        units: None,
        enriched_mesh: None,
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    };
    let model_id = builder.add_model(model);

    let vcarve = VCarveConfig {
        ramp_feed_rate: None,
        max_depth: Some(3.0),
        stepover: Some(0.5),
        feed_rate: Some(800.0),
        plunge_rate: Some(400.0),
        tolerance: 0.05,
        spindle_rpm: Some(18_000),
        selection: rs_cam_core::selection::Selection::drawing(),
    };

    let tc = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "VCarve".to_owned(),
        enabled: true,
        operation: OperationConfig::VCarve(vcarve),
        // Finish role → lead_in_out + arc_fitting + optimize_rapid_order.
        // The entry is set to Ramp by hand: R10 (2026-09-18) made the
        // Finish default `None`, and without the Ramp entry the lift-bridge
        // bug doesn't fire.
        dressups: DressupConfig {
            entry_style: DressupEntryStyle::Ramp,
            ..DressupConfig::for_op(OperationType::VCarve)
        },
        heights: HeightsConfig::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(tool_id)),
        model_id,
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
    let _ = builder.add_toolpath(0, tc).expect("add v_carve toolpath");
    builder.build()
}

#[test]
fn vcarve_default_skeleton_emits_no_rapid_collisions() {
    let mut session = build_vcarve_session();
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .expect("generate v_carve toolpath");

    // Sanity: the TP should have actual cut moves, otherwise "no
    // collisions" is a vacuous pass.
    let result = session.result_at(0).expect("v_carve produced a toolpath");
    assert!(
        result.toolpath().moves.len() > 50,
        "v_carve fixture should generate substantive toolpath (got {} moves)",
        result.toolpath().moves.len()
    );

    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(1.0),
        skip_ids: Vec::new(),
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("simulation completes");

    let sim = session.simulation_result().expect("simulation result");
    let count = sim.rapid_collisions.len();

    if count > 0 {
        eprintln!("B1 v_carve repro: {count} rapid collisions");
        for c in sim.rapid_collisions.iter().take(8) {
            eprintln!(
                "  collision @ move {} : start ({:.2},{:.2},{:.3}) -> end ({:.2},{:.2},{:.3})",
                c.move_index, c.start.x, c.start.y, c.start.z, c.end.x, c.end.y, c.end.z,
            );
        }
    }

    assert_eq!(
        count, 0,
        "v_carve on default 12 mm hardwood stock with a 12.7 mm V-bit should not \
         generate rapid-through-stock collisions; got {count}",
    );
}
