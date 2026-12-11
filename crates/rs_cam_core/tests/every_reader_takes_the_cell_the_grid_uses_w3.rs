//! Sim perf W3 (`planning/sim_perf_2026-12-09/CEILING_W3_W6_DESIGN.md`
//! 4.2, 4.3 and 7.2): one cell for every reader.
//!
//! After item A no simulation grid is coarsened. So the project cell, the
//! cell of each grid of a run, `SimulationResult::column_grid_cell_mm` and
//! the cell in the trace provenance are the same bits. The tests:
//!
//! 1. `every_grid_and_every_report_hold_one_cell` (PW1): a Top setup and a
//!    Front (lateral) setup simulate; every checkpoint grid, the project
//!    cell, the result cell and the trace cell have equal bits.
//! 2. `the_diagnostics_cell_is_the_same_before_and_after_a_run` (PW2): the
//!    cell finding of the diagnostics states one cell before the run and
//!    after it.
//! 3. `a_stock_edit_drops_the_rest_record`: the identity key of a rest
//!    snapshot holds the cell, not the stock size. So a stock size edit
//!    must drop the simulation (and with it the prior stocks) and the
//!    toolpath results.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::budget::MemoryRoom;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::fixture_values::{FIXTURE_STOCK_Z_MM, fixture_op};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::compute::transform::FaceUp;
use rs_cam_core::dexel_stock::TriDexelStock;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::session::{
    Command, LoadedModel, ProjectSession, ProjectSessionBuilder, SetSimulationResolutionArgs,
    SetStockConfigArgs, SimulationOptions, SimulationResolution, ToolpathConfig, VerdictKind,
};

/// The project cell (mm). It is not 0.5 mm, the ceiling of the tool rule
/// of the rest cell, so a reader that falls back to that value shows.
const CELL_MM: f64 = 0.75;
/// The stepover of each Face (mm). `CELL_MM` > `STEPOVER_MM / 2`, so the
/// diagnostics state the cell in a finding.
const STEPOVER_MM: f64 = 1.0;

/// A Face op in a Top setup and in a Front setup, both generated, with the
/// project cell set to [`CELL_MM`].
fn session() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new()
        .stock(StockConfig {
            z: Some(FIXTURE_STOCK_Z_MM),
            ..StockConfig::default()
        })
        .tool(ToolConfig::test_default(
            ToolId::from_raw(1),
            ToolType::EndMill,
        ));
    let model_id = builder.add_model(LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        path: std::path::PathBuf::from("flat.stl"),
        name: "Flat".to_owned(),
        kind: Some(rs_cam_core::compute::stock_config::ModelKind::Stl),
        mesh: Some(Arc::new(rs_cam_core::mesh::make_test_flat(40.0))),
        items: Default::default(),
        enriched_mesh: None,
        units: Some(rs_cam_core::compute::stock_config::ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });
    let config = |id: usize, name: &str| {
        let mut operation = fixture_op(OperationType::Face);
        assert!(operation.set_stepover(STEPOVER_MM), "a Face has a stepover");
        ToolpathConfig {
            shoe: Default::default(),
            feeds_lock: Default::default(),
            id: ToolpathId::from_raw(id),
            name: name.to_owned(),
            enabled: true,
            operation,
            dressups: Default::default(),
            heights: Default::default(),
            tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
            model_id,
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
    };
    let _ = builder.add_toolpath(0, config(0, "Top")).expect("setup 0");
    let front = builder.add_setup("Front".to_owned(), FaceUp::Front);
    let _ = builder
        .add_toolpath(front, config(1, "Front"))
        .expect("the Front setup");
    let mut session = builder.build();
    let _ = session
        .apply(Command::SetSimulationResolution(
            SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(CELL_MM),
            },
        ))
        .expect("a positive cell");
    let cancel = AtomicBool::new(false);
    for index in 0..2 {
        let _ = session
            .generate_toolpath(index, &cancel)
            .expect("the Face generates");
    }
    session
}

/// Simulate every toolpath at the project cell.
fn simulate(session: &mut ProjectSession) {
    let cancel = AtomicBool::new(false);
    let _ = session
        .run_simulation(
            &SimulationOptions {
                resolution: session.simulation_resolution(),
                ..SimulationOptions::default()
            },
            &cancel,
            &MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
}

/// The cell bits of every grid that a stock holds.
fn grid_cells(stock: &TriDexelStock) -> Vec<u64> {
    let mut cells = vec![stock.z_grid.cell_size.to_bits()];
    cells.extend(stock.x_grid.iter().map(|g| g.cell_size.to_bits()));
    cells.extend(stock.y_grid.iter().map(|g| g.cell_size.to_bits()));
    cells
}

/// PW1.
#[test]
fn every_grid_and_every_report_hold_one_cell() {
    let mut s = session();
    simulate(&mut s);
    let want = CELL_MM.to_bits();
    assert_eq!(s.simulation_resolution_mm().to_bits(), want, "the project");
    let sim = s.simulation_result().expect("a result");
    assert_eq!(sim.column_grid_cell_mm.to_bits(), want, "the result");
    let trace = sim.cut_trace.as_ref().expect("a cut trace");
    let traced = trace
        .provenance
        .as_ref()
        .and_then(|p| p.column_grid_cell_mm)
        .expect("the trace states its cell");
    assert_eq!(traced.to_bits(), want, "the trace provenance");

    // Non-vacuity: a checkpoint of each group, and the Front one is lateral.
    let groups: std::collections::BTreeSet<usize> =
        sim.checkpoints.iter().map(|c| c.group_ordinal).collect();
    assert_eq!(groups.len(), 2, "a Top and a Front group: {groups:?}");
    assert!(
        sim.checkpoints
            .iter()
            .any(|c| c.stock_local_to_global.is_some()),
        "the Front group keeps a lateral (setup-local) stock"
    );
    // Kept grids (stage 2): the session door is a batch run, so it keeps
    // the stock of each group tail and of each reader only. Each group
    // still holds one stock: its tail.
    let held_groups: std::collections::BTreeSet<usize> = sim
        .checkpoints
        .iter()
        .filter(|c| c.stock.held().is_some())
        .map(|c| c.group_ordinal)
        .collect();
    assert_eq!(held_groups, groups, "each group holds its tail stock");
    for c in &sim.checkpoints {
        let Some(stock) = c.stock.held() else {
            continue;
        };
        for bits in grid_cells(stock) {
            assert_eq!(
                bits,
                want,
                "group {} grid cell {} mm",
                c.group_ordinal,
                f64::from_bits(bits)
            );
        }
    }
}

/// The cell findings of the diagnostics.
fn cell_findings(s: &ProjectSession) -> Vec<String> {
    s.diagnostics()
        .verdicts
        .iter()
        .filter(|v| v.kind == VerdictKind::SimCellAboveHalfStepover)
        .map(|v| v.headline.clone())
        .collect()
}

/// PW2.
#[test]
fn the_diagnostics_cell_is_the_same_before_and_after_a_run() {
    let mut s = session();
    let before = cell_findings(&s);
    assert_eq!(before.len(), 2, "one finding per Face: {before:?}");
    let needle = format!("cell {CELL_MM} mm");
    assert!(
        before.iter().all(|h| h.contains(&needle)),
        "{needle:?} in {before:?}"
    );
    simulate(&mut s);
    assert!(s.simulation_result().is_some(), "the run is stored");
    assert_eq!(cell_findings(&s), before);
}

/// The rest record follows the stock: a stock size edit drops it.
#[test]
fn a_stock_edit_drops_the_rest_record() {
    let mut s = session();
    simulate(&mut s);
    assert!(s.simulation_result().is_some(), "non-vacuity: a run");
    assert!(s.result_at(0).is_some(), "non-vacuity: a toolpath result");
    let mut stock = s.stock_config().clone();
    stock.x += 10.0;
    let _ = s
        .apply(Command::SetStockConfig(SetStockConfigArgs {
            stock: Box::new(stock),
        }))
        .expect("a valid stock");
    assert!(
        s.simulation_result().is_none(),
        "the run and its prior stocks"
    );
    assert!(s.result_at(0).is_none(), "the toolpath result");
}
