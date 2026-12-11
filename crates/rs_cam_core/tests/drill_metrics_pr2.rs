//! Step 3 PR2 end-to-end test: drill ops produce `DrillToolpathSummary` +
//! drill gates + drill cylinders in the composite mesh, end-to-end through
//! a `ProjectSession`.
//!
//! Substitutes for the WANAKA TP0/TP2 revalidation step (the §9 plan gate);
//! the real WANAKA TOML referenced in `wanaka_e2e_chipload_gate.rs` lives
//! outside the repo and varies by machine. This synthetic test constructs
//! the same end-to-end shape — load via session API, generate, simulate,
//! inspect the trace — so the regression bar lives in-repo.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::tool_config::ToolFact;
use rs_cam_core::ids::ToolpathId;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::alignment_pins::AlignmentPin;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig, StockSource};
use rs_cam_core::compute::operation_configs::{AlignmentPinDrillConfig, DrillCycleType};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{
    ProjectSession, ProjectSessionBuilder, SimulationOptions, ToolpathConfig,
};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;

fn make_drill_tool(diameter: f64) -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = diameter;
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "Test Drill".to_owned();
    tool
}

fn make_drill_toolpath(tool_id: usize, peck_depth: f64) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Pin Drill".to_owned(),
        enabled: true,
        operation: OperationConfig::AlignmentPinDrill(AlignmentPinDrillConfig {
            diameter: 4.0,
            spoilboard_penetration: 1.0,
            cycle: DrillCycleType::Peck,
            peck_depth: Some(peck_depth),
            feed_rate: Some(300.0),
            retract_z: 2.0,
            spindle_rpm: Some(18_000),
            selection: rs_cam_core::selection::Selection::empty(),
        }),
        dressups: DressupConfig::default(),
        heights: HeightsConfig::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(tool_id)),
        model_id: rs_cam_core::ids::ModelId::from_raw(0),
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
    }
}

fn build_drill_session(peck_depth: f64, tool_diameter: f64) -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new();
    let stock = StockConfig {
        x: 100.0,
        y: 100.0,
        // Keep total hole depth (stock z + spoilboard penetration) under
        // 0.75 × chip-welding threshold for softwood (8 × 4mm tool / 4 =
        // 8 mm safe per unit D, so 0.75 × 8 = 6 → 24mm safe at D=4mm).
        z: Some(14.0),
        auto_from_model: false,
        alignment_pins: vec![
            AlignmentPin::new(20.0, 20.0, 4.0),
            AlignmentPin::new(80.0, 80.0, 4.0),
        ],
        material: Material::SolidWood {
            species: WoodSpecies::GenericSoftwood,
        },
        ..StockConfig::default()
    };
    builder = builder.stock(stock);

    let tool_idx = builder.add_tool(make_drill_tool(tool_diameter));
    let tool_id = builder.tools()[tool_idx].id.raw();
    let tc = make_drill_toolpath(tool_id, peck_depth);
    let _ = builder.add_toolpath(0, tc).expect("add drill toolpath");
    builder.build()
}

/// End-to-end: a session with one AlignmentPinDrill toolpath produces a
/// populated `DrillToolpathSummary` in the simulation trace, with peck
/// count matching the cycle's nominal pecks.
#[test]
fn drill_session_produces_drill_summary_with_pecks() {
    let mut session = build_drill_session(3.0, 4.0); // 15mm depth / 3mm peck → 5 pecks
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .expect("generate drill toolpath");

    // Pre-sim assertion: the compute result carries the DrillOp variant
    // (PR1 invariant).
    let result = session.result_at(0).expect("result exists");
    assert!(
        result.is_drill_op(),
        "AlignmentPinDrill toolpath should carry OpData::DrillOp"
    );
    let drill_op = result.drill_op().expect("drill_op present");
    assert_eq!(drill_op.holes.len(), 2, "two holes from config");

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
    let trace = sim.cut_trace.as_ref().expect("cut trace present");

    // PR2 assertion 1: drill_summaries is populated for the drill toolpath.
    let summary = trace
        .drill_summary_for(ToolpathId::from_raw(0))
        .expect("drill summary for TP0 must be present");
    assert_eq!(summary.toolpath_id, ToolpathId::from_raw(0));
    assert_eq!(summary.hole_count, 2);
    assert!(
        summary.peck_count >= 2,
        "expected at least one peck per hole; got peck_count={}",
        summary.peck_count
    );
    assert!(
        summary.deepest_hole_mm > 0.0,
        "deepest_hole_mm must be positive; got {}",
        summary.deepest_hole_mm
    );
    assert!(
        summary.peck_pattern_adequate,
        "Ø4 peck depth 3mm in softwood should be adequate (3/4 = 0.75 < 2.0 threshold)"
    );

    // PR2 assertion 2: drill_samples carries one entry per peck per hole.
    let drill_samples_for_tp: Vec<_> = trace
        .drill_samples
        .iter()
        .filter(|s| s.toolpath_id == ToolpathId::from_raw(0))
        .collect();
    assert_eq!(
        drill_samples_for_tp.len(),
        summary.peck_count,
        "drill_samples count should match summary.peck_count"
    );
    // R-5 re-pin (2026-08-04): the `Peck` arm used to return a flat 1.0
    // regardless of peck depth, so this asserted `> 0.99` on every
    // sample. That flatness is exactly what let narrate print
    // "score 1.00 (1=cleared)" beside "peck pattern INADEQUATE". The
    // score now falls off with the per-peck D/d, so a healthy pecking
    // op reads high but not free. The bar is what "well evacuated"
    // means for this fixture (Ø4, 3 mm peck = 0.75 D/d in softwood),
    // not a restatement of the constant.
    assert!(
        drill_samples_for_tp
            .iter()
            .all(|s| s.chip_evacuation_score > 0.85),
        "Peck cycle at 0.75 D/d should evacuate well across pecks; got values: {:?}",
        drill_samples_for_tp
            .iter()
            .map(|s| s.chip_evacuation_score)
            .collect::<Vec<_>>()
    );

    // PR2 assertion 3: tool-load report carries drill_gates for the drill op.
    let report = session.tool_load_report();
    let verdict = report
        .per_toolpath
        .iter()
        .find(|v| v.toolpath_id == ToolpathId::from_raw(0))
        .expect("tool-load verdict for drill TP");
    let drill_gates = verdict
        .drill_gates
        .as_ref()
        .expect("drill_gates verdict populated for drill op");
    assert!(
        !drill_gates.chip_welding.is_exceeded(),
        "Ø4 / 15mm softwood drill (D/d=3.75 vs softwood threshold 8) should NOT trigger chip welding: {:?}",
        drill_gates.chip_welding
    );
    assert!(
        !drill_gates.peck_adequacy.is_exceeded(),
        "Ø4 / 3mm peck softwood (D/d=0.75) should NOT trigger peck adequacy: {:?}",
        drill_gates.peck_adequacy
    );

    // PR2 assertion 4: the composite simulation mesh is not empty. Since
    // 2026-10-09 `append_drill_cylinders` adds a wall only for a hole the
    // display grid cannot resolve; a resolved hole is in the dexel mesh.
    // The session door is `SimReads::Batch` (mesh on request), so the mesh
    // is the on-demand mesh of the last checkpoint: the door of the scrub.
    let mesh = sim
        .checkpoints
        .last()
        .expect("the run has a checkpoint")
        .build_mesh()
        .expect("a batch run keeps the group tail");
    assert!(
        mesh.vertices.len() > 198,
        "composite mesh should carry the drilled stock; got {} verts",
        mesh.vertices.len() / 3
    );
}

/// Drill with an oversized peck depth in softwood should trip the
/// peck-adequacy gate.
#[test]
fn drill_session_oversize_peck_trips_peck_adequacy_gate() {
    // peck=13mm on Ø2 → peck/D = 6.5 vs the Janka-banded softwood
    // per-peck threshold 6.0 (`Material::drill_per_peck_max_dtd`,
    // raised from the flat 2.0 in the 2026-06-03 banding fix) →
    // inadequate. A Ø4 tool can't trip this any more — the 15mm hole
    // caps per-peck D/d at 3.75.
    let mut session = build_drill_session(13.0, 2.0);
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .expect("generate drill toolpath");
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

    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.as_ref())
        .expect("cut trace");
    let summary = trace
        .drill_summary_for(ToolpathId::from_raw(0))
        .expect("drill summary");
    assert!(
        !summary.peck_pattern_adequate,
        "13mm peck on Ø2 softwood (peck/D=6.5 vs threshold 6.0) should flag inadequate"
    );

    let report = session.tool_load_report();
    let verdict = report
        .per_toolpath
        .iter()
        .find(|v| v.toolpath_id == ToolpathId::from_raw(0))
        .expect("verdict for TP0");
    let drill_gates = verdict.drill_gates.as_ref().expect("drill_gates populated");
    assert!(
        drill_gates.peck_adequacy.is_exceeded(),
        "oversize peck must trip peck-adequacy gate: {:?}",
        drill_gates.peck_adequacy
    );
}
