//! PR-2A: Pocket lift-bridge B1 regression test.
//!
//! Reproduces the "rapid collisions on default-LUT skeleton pocket" pain
//! reported in `planning/UX_DIALIN_REVIEW_2026-05-20.md` Phase B (28
//! collisions on the `ux_2d_pocket` fixture exercised via MCP).
//!
//! Builds the equivalent of the ux_2d_pocket fixture programmatically:
//! - 100×100×12 mm hardwood stock (origin -10,-10,-12 → top at z=0).
//! - 70×50 mm outer rectangle with a Ø20 mm circular island (mirrors
//!   the `fixtures/demo_pocket.svg` shape with one polygon-with-hole).
//! - 6 mm flat end mill.
//! - PocketConfig with depth=12, depth_per_pass=4.2 (the LUT-suggested
//!   value the review observed on a 6 mm EM in hardwood).
//! - Pocket dressups via `DressupConfig::for_op(OperationType::Pocket)`,
//!   which is what `add_toolpath` actually wires up (Ramp entry + link
//!   moves + arc fitting + TSP rapid-order optimization).
//!
//! Pre-fix the ramp dressup descended from `safe_z` straight to
//! `cut_depth + 2 mm` via a rapid, punching through uncut stock at every
//! new contour entry (42 collisions observed in this scaled-up repro).
//!
//! The fix plumbs `stock_top` from the simulator's bbox down through
//! `apply_dressups` → `apply_entry` → `emit_ramp` / `emit_helix`; the
//! initial descent is now split into a rapid (down to `stock_top +
//! clearance`, still in air) followed by a plunge-feed to the ramp /
//! helix start.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;
use common::make_endmill_6mm;
use rs_cam_core::ids::ToolpathId;

use std::f64::consts::TAU;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig, StockSource};
use rs_cam_core::compute::operation_configs::{PocketConfig, PocketPattern};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::geo::P2;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    LoadedModel, ProjectSession, ProjectSessionBuilder, SimulationOptions, ToolpathConfig,
};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;

fn rounded_rect_with_island() -> Polygon2 {
    let exterior = vec![
        P2::new(5.0, 5.0),
        P2::new(75.0, 5.0),
        P2::new(75.0, 55.0),
        P2::new(5.0, 55.0),
    ];

    let mut hole = Vec::with_capacity(64);
    let cx = 40.0;
    let cy = 30.0;
    let r = 10.0;
    let n = 64;
    for i in 0..n {
        let t = (i as f64) * TAU / (n as f64);
        // CW for holes (negative area)
        hole.push(P2::new(cx + r * (-t).cos(), cy + r * (-t).sin()));
    }

    Polygon2::with_holes(exterior, vec![hole])
}

fn build_pocket_session() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new();

    let stock = StockConfig {
        x: 100.0,
        y: 100.0,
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

    let tool_idx = builder.add_tool(make_endmill_6mm());
    let tool_id = builder.tools()[tool_idx].id.raw();

    let polygon = rounded_rect_with_island();
    let model = LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        name: "demo_pocket".to_owned(),
        mesh: None,
        items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
            polygon,
        ])),
        path: PathBuf::from("synthetic://demo_pocket.svg"),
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

    let pocket = PocketConfig {
        ramp_feed_rate: None,
        stepover: Some(2.0),
        floor: rs_cam_core::compute::floor::Floor::top(12.0),
        depth_per_pass: Some(4.2),
        feed_rate: Some(770.0),
        plunge_rate: Some(385.0),
        climb: true,
        pattern: PocketPattern::Contour,
        angle: 0.0,
        finishing_passes: 0,
        spindle_rpm: Some(18_000),
        region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
        selection: rs_cam_core::selection::Selection::drawing(),
        open_paths: rs_cam_core::compute::operation_configs::OpenPaths::Skip,
        cut_past_open_sides: false,
    };

    let tc = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Pocket".to_owned(),
        enabled: true,
        operation: OperationConfig::Pocket(pocket),
        // Matches the MCP / GUI `add_toolpath` defaults — Roughing role
        // dressups (Ramp entry + link moves + arc fit + TSP). Without the
        // Ramp entry the ramp-descent bug doesn't fire.
        dressups: DressupConfig::for_op(OperationType::Pocket),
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
    let _ = builder.add_toolpath(0, tc).expect("add pocket toolpath");
    builder.build()
}

/// The simulation cell this test runs at: 0.5 mm, which is also what the
/// session's Auto resolution picks for this fixture (the 6 mm tool's radius
/// / 5 = 0.6 mm, clamped to the 0.5 mm tool-rule ceiling in
/// `session/rest_stock.rs`; the 100 x 100 mm stock is far under the 8M-column
/// budget).
///
/// G-ENTRYORDER (2026-09-25): 1.0 mm cannot resolve this pocket. Each
/// 4 mm level is cleared by several partial passes, and `conservative_top`
/// only drops when ONE stamp covers a whole cell, so a 1 mm cell cleared by
/// the union of several stamps keeps its pre-cut height, one full level
/// (4 mm) above the floor. That residue exceeds the live rapid check's
/// high-channel slack, tau = 2.207 cells = 2.2 mm at 1 mm, so the 0.5 mm
/// rapid floor over the cleared level is flagged. Measured: at 1.0 mm three
/// flags, moves 119 / 279 / 440, Z-only rapids to -3.5 / -7.5 / -11.5 at
/// (59.97, 18.60); at 0.5, 0.25 and 0.1 mm none. The stock under the tool
/// there reads -4 / -8 / -12 at 0.5 mm and finer (0.05 mm too), so the
/// rapids stop 0.5 mm over cleared material. The 1.0 mm limit is pinned by
/// `one_mm_cells_flag_only_the_known_coverage_union_residue` below.
const SIM_CELL_MM: f64 = 0.5;

/// Generate the pocket and simulate it at `resolution` mm; the rapid
/// collisions the live check reports.
fn rapid_collisions_at(resolution: f64) -> Vec<rs_cam_core::stock::collision::RapidCollision> {
    let mut session = build_pocket_session();
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .expect("generate pocket toolpath");

    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(resolution),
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

    session
        .simulation_result()
        .expect("simulation result")
        .rapid_collisions
        .clone()
}

#[test]
fn pocket_default_skeleton_emits_no_rapid_collisions() {
    let collisions = rapid_collisions_at(SIM_CELL_MM);
    let count = collisions.len();

    if count > 0 {
        eprintln!("B1 pocket repro: {count} rapid collisions");
        for c in collisions.iter().take(8) {
            eprintln!(
                "  collision @ move {} : start ({:.2},{:.2},{:.3}) -> end ({:.2},{:.2},{:.3})",
                c.move_index, c.start.x, c.start.y, c.start.z, c.end.x, c.end.y, c.end.z,
            );
        }
    }

    assert_eq!(
        count, 0,
        "pocket on default 12 mm hardwood stock with safe_z=10 should not generate \
         rapid-through-stock collisions; got {count}",
    );
}

/// G-ENTRYORDER: at 1.0 mm cells the live check flags exactly the three
/// known coverage-union residue rapids (see [`SIM_CELL_MM`]), and the same
/// moves are clear at 0.5 mm. When `conservative_top` learns that partial
/// stamps together cover a cell (queued, RAPIDPLUNGETOL option A), the
/// 1.0 mm set empties and this test fails on purpose: re-pin it then.
#[test]
fn one_mm_cells_flag_only_the_known_coverage_union_residue() {
    let coarse: Vec<usize> = rapid_collisions_at(1.0)
        .iter()
        .map(|c| c.move_index)
        .collect();
    assert_eq!(
        coarse,
        // P6.0b (b0a13361) caps the merge on a finished edge, so the pocket
        // has more moves; the residue is the same three rapids at one XY.
        // P29-8 8b (35f8e1a56): the ramp angle of `DressupConfig::for_op` is
        // the rule (5 degrees in hardwood, was 3), so each ramp has fewer
        // moves. Measured 2026-11-15: at a stated 3 degrees the set is
        // [119, 279, 440]; at the rule it is the same three Z-only rapids
        // at (59.97, 18.60) to -3.5, -7.5 and -11.5.
        vec![113, 267, 422],
        "the 1.0 mm residue set moved; if conservative_top now resolves \
         union-cleared cells, re-pin this test"
    );
    let fine = rapid_collisions_at(SIM_CELL_MM);
    for m in &coarse {
        assert!(
            fine.iter().all(|c| c.move_index != *m),
            "move {m} is flagged at {SIM_CELL_MM} mm too: not residue"
        );
    }
}
