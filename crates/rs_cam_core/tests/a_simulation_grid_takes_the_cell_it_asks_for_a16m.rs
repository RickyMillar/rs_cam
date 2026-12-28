//! Sim perf item A (`planning/sim_perf_2026-12-09/CEILING_W3_W6_DESIGN.md`
//! 7.1): the simulation grid takes the cell it asks for.
//!
//! 1. `no_fixture_meets_the_grid_cap`: every fixture of the identity nets
//!    has a grid of at most 16 M cells at its project cell. Such a fixture
//!    never entered the clamp branch that item A deletes, so its stock bits
//!    do not move (PA1). The step 0 census measured the same list; this
//!    test keeps the check after the branch is gone.
//! 2. `a_grid_over_sixteen_million_cells_keeps_its_cell` (PA2): the estimate
//!    counts the full grid; an ignored evidence test builds a 17 M cell grid.
//! 3. `the_feed_optimisation_stock_keeps_its_legacy_cell` (PA4).
//! 4. `the_vertex_index_raises_the_stride_with_no_limit` (design 3.4).
//! 5. `policy_caps_are_pinned`.
//! 6. `an_unlimited_budget_refuses_past_the_system_memory` (decision O2).

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::path::{Path, PathBuf};

use rs_cam_core::budget::estimate::{
    Admission, PreflightJob, RefusalLimit, SimulationNeed, admit, index_stride_floor,
};
use rs_cam_core::budget::{GridCapRole, MemoryBudget, MemoryRoom, SimulationLoad, grid_cells};
use rs_cam_core::compute::catalog::OperationType;
use rs_cam_core::compute::config::StockSource;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::session::{
    Command, ProjectSession, SetSimulationResolutionArgs, SimulationOptions, SimulationResolution,
};

use rs_cam_core::stock::dexel::DexelGrid;

use common::op_fixtures::{CaseSpec, Fixture, Frame, Prior, SIM_CELL_MM, case_session};

/// The grid cap of HEAD `a70118968`: `DexelGrid::MAX_GRID_CELLS` and
/// `budget::grid::GRID_CELL_CEILING` (`stock/dexel.rs`, `budget/grid.rs`),
/// 16 M columns. A grid at or under it was never clamped.
const HEAD_GRID_CAP_CELLS: usize = 16_000_000;

/// The cell of the FM1 simulated cells (`feeds_matrix_instrument_fm1.rs`,
/// `run_sim_cell`).
const FM1_CELL_MM: f64 = 1.0;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The columns of the largest grid of the run that `opts` makes on
/// `session`: the footprint of `ProjectSession::simulation_need` at its
/// cell, counted before any cap (`grid_cells`, the rounding of
/// `DexelGrid::from_bounds`).
fn largest_grid(session: &ProjectSession, opts: &SimulationOptions) -> usize {
    let need = session.simulation_need(opts).expect("the need builds");
    grid_cells(need.footprint_w, need.footprint_d, need.cell_mm)
}

fn stored_cell_options(session: &ProjectSession) -> SimulationOptions {
    SimulationOptions {
        resolution: session.simulation_resolution(),
        ..SimulationOptions::default()
    }
}

#[test]
fn no_fixture_meets_the_grid_cap() {
    let mut checked: Vec<(String, usize)> = Vec::new();

    // The project fixtures: rivmap100 (the roughing benchmark copy) and
    // the rest cascade of G-RESTRES (the CLI sentries load it too).
    for relative in [
        "rivmap100_rough_2026-11-04_7effc804/rivmap100.toml",
        "rest_cascade_g_restres/project.toml",
    ] {
        let path = fixtures_dir().join(relative);
        common::require_fixture(&path);
        let session = ProjectSession::load(&path).expect("the fixture loads");
        let opts = stored_cell_options(&session);
        checked.push((relative.to_owned(), largest_grid(&session, &opts)));
    }

    // The G-OPGOLDEN and conformance cases: every op on its fixture, in
    // the identity frame and the flipped frame, at `SIM_CELL_MM`.
    for &op in OperationType::ALL {
        for frame in [Frame::TopUp, Frame::Flipped] {
            let (mut session, _) = case_session(CaseSpec {
                name: "case",
                op: rs_cam_core::compute::fixture_values::fixture_op(op),
                prior: Prior::None,
                stock_source: StockSource::Fresh,
                frame,
                fixture: Fixture::Standard,
                tool: None,
            });
            let _ = session
                .apply(Command::SetSimulationResolution(
                    SetSimulationResolutionArgs {
                        resolution: SimulationResolution::Fixed(SIM_CELL_MM),
                    },
                ))
                .expect("a positive cell");
            let opts = stored_cell_options(&session);
            checked.push((
                format!("{} {frame:?}", op.kind_str()),
                largest_grid(&session, &opts),
            ));
        }
    }

    // FM1: one stock under a 20 mm half width at 1 mm.
    let fm1 = common::session::stock_under(20.0, 18.0).bbox();
    checked.push((
        "fm1".to_owned(),
        grid_cells(fm1.max.x - fm1.min.x, fm1.max.y - fm1.min.y, FM1_CELL_MM),
    ));

    // Non-vacuity: the benchmark grid is counted. At its stored
    // `Auto` cell it holds 551 x 551 columns; the benchmark run at 0.1 mm
    // holds 1.21 M (`REVIEW.md` section 1), also far under the cap.
    let rivmap = checked
        .iter()
        .find(|(name, _)| name.starts_with("rivmap100"))
        .map(|(_, cells)| *cells)
        .expect("rivmap100 is checked");
    assert!(rivmap > 100_000, "rivmap100: {rivmap} cells");
    assert!(checked.len() > 2 * OperationType::ALL.len());

    let over: Vec<&(String, usize)> = checked
        .iter()
        .filter(|(_, cells)| *cells > HEAD_GRID_CAP_CELLS)
        .collect();
    assert!(
        over.is_empty(),
        "these fixtures meet the grid cap, so item A moves their bits: {over:?}"
    );
}

// ── 2. The grid keeps its cell (PA2) ───────────────────────────────────

fn bbox(w: f64, d: f64) -> BoundingBox3 {
    BoundingBox3 {
        min: P3::new(0.0, 0.0, -10.0),
        max: P3::new(w, d, 0.0),
    }
}

fn load(groups: u64) -> SimulationLoad {
    SimulationLoad {
        simulated_toolpaths: 3,
        setup_groups: groups,
        // Kept grids (stage 2): a viewer run holds E + G grids.
        held_grids: 3 + groups,
        snapshot_grids: 0,
        moves: 1_000,
        trace_samples: 0,
        prefix_snapshot: false,
        display: rs_cam_core::compute::simulate::SimReadsKind::Viewer,
        model_copy_bytes: 0,
    }
}

#[test]
fn a_grid_over_sixteen_million_cells_keeps_its_cell() {
    // 5000 x 5000 mm at 0.1 mm: 50 001 x 50 001 columns, 156 x the old cap.
    let side = 50_001_usize;
    assert_eq!(grid_cells(5_000.0, 5_000.0, 0.1), side * side);
    let need = SimulationNeed::over_largest([&bbox(5_000.0, 5_000.0)], 0.1, load(1));
    let dims = need.grid_dims();
    assert_eq!(
        dims,
        (side as u64, side as u64),
        "the estimate builds the full grid"
    );
    assert_eq!(need.cells(), dims.0 * dims.1, "the estimate counts it");
    assert!(need.cells() > HEAD_GRID_CAP_CELLS as u64);
}

/// The grid that `from_bounds` allocates over 17 M cells keeps the cell bits
/// of the request. 17 M x 12 B rays plus the tops: about 290 MB.
#[test]
#[ignore = "evidence: allocates a 17 M cell grid (about 290 MB)"]
fn a_seventeen_million_cell_grid_is_built_at_its_cell() {
    let cell = 0.1;
    // 412.2 mm square at 0.1 mm: 4 123 x 4 123 = 17.0 M columns.
    let side = 412.2;
    let grid = DexelGrid::z_grid_from_bounds(&bbox(side, side), cell);
    assert!(grid.rows * grid.cols > HEAD_GRID_CAP_CELLS);
    assert_eq!(grid.cell_size.to_bits(), cell.to_bits());
    assert_eq!(grid.rows * grid.cols, grid_cells(side, side, cell));
}

// ── 3. The transient grid keeps its legacy cell (PA4) ──────────────────

/// `DexelGrid::clamp_cell_size` of HEAD `a70118968`, with its literal 16 M:
/// the floor, then the coarser cell when the grid passes the cap.
fn legacy_clamp_cell_size(cell: f64, u: f64, v: f64) -> f64 {
    let cs = if cell < 1e-6 { 1e-6 } else { cell };
    let cols = (u / cs).ceil() as usize + 1;
    let rows = (v / cs).ceil() as usize + 1;
    // The legacy `rows * cols` overflowed on a 5 m box at the 1e-6 floor;
    // saturation only differs from it where it panicked.
    if rows.saturating_mul(cols) > HEAD_GRID_CAP_CELLS {
        (u * v / 16_000_000_f64).sqrt()
    } else {
        cs
    }
}

#[test]
fn the_feed_optimisation_stock_keeps_its_legacy_cell() {
    // The extents and cells of `old_callers_get_the_same_cells_bit_for_bit`
    // (`memory_budget_core_b1_b2_b3.rs`).
    let extents = [
        (100.0, 100.0),
        (380.0, 510.0),
        (1220.0, 2440.0),
        (5000.0, 5000.0),
    ];
    let cells = [0.0, -1.0, 1e-7, 0.02, 0.05, 0.1, 0.2, 0.5, 2.0];
    let mut capped = 0;
    for (u, v) in extents {
        for cell in cells {
            let legacy = legacy_clamp_cell_size(cell, u, v);
            let now = GridCapRole::TransientGrid.capped_cell(cell, u, v);
            assert_eq!(now.to_bits(), legacy.to_bits(), "{cell} over {u} x {v}");
            if legacy > cell.max(1e-6) {
                capped += 1;
            }
        }
    }
    // Non-vacuity: the cap acts on some of the cases.
    assert!(capped > 0, "the cap coarsens some cell");
}

// ── 4. The vertex index raises the stride (design 3.4) ─────────────────

#[test]
fn the_vertex_index_raises_the_stride_with_no_limit() {
    // 30 000 mm square at 1 mm, three groups: 30 001 x 30 001 cells, and
    // 2 x 3 x 30 002² = 5.4 G vertex ids at stride 1, past `u32::MAX`.
    let need = SimulationNeed::over_largest([&bbox(30_000.0, 30_000.0)], 1.0, load(3));
    let ids = |k: u64| {
        let (rows, cols) = need.grid_dims();
        2 * 3 * (rows.div_ceil(k) + 1) * (cols.div_ceil(k) + 1)
    };
    assert!(ids(1) > u64::from(u32::MAX));
    let admitted = admit(&MemoryRoom::UNLIMITED, &need)
        .map(Admission::display_stride)
        .expect("no limit and no system reading admit");
    assert_eq!(admitted, index_stride_floor(&need));
    assert!(
        ids(u64::from(admitted)) < u64::from(u32::MAX),
        "the floor fits"
    );
    assert!(
        ids(u64::from(admitted - 1)) >= u64::from(u32::MAX),
        "the floor is the smallest stride that fits"
    );
    assert_eq!(admitted, 2);

    // A need under the bound gets stride 1.
    let small = SimulationNeed::over_largest([&bbox(500.0, 500.0)], 0.1, load(3));
    assert_eq!(index_stride_floor(&small), 1);
    assert_eq!(
        admit(&MemoryRoom::UNLIMITED, &small).map(Admission::display_stride),
        Ok(1)
    );
}

// ── 5. The policy caps ─────────────────────────────────────────────────

#[test]
fn policy_caps_are_pinned() {
    assert_eq!(GridCapRole::AutoResolution.cell_cap(), 8_000_000);
    assert_eq!(GridCapRole::EntryReplay.cell_cap(), 4_000_000);
    assert_eq!(GridCapRole::TransientGrid.cell_cap(), 16_000_000);
}

// ── 6. Decision O2: no limit, the system memory ────────────────────────

#[test]
fn an_unlimited_budget_refuses_past_the_system_memory() {
    let need = SimulationNeed::over_largest([&bbox(400.0, 400.0)], 0.1, load(1));
    let bytes = need.bytes();
    let room = |system: u64| MemoryRoom {
        budget: MemoryBudget::UNLIMITED,
        idle_baseline_bytes: None,
        system_bytes: Some(system),
    };
    let refusal = admit(&room(bytes - 1), &need).expect_err("one byte short refuses");
    assert_eq!(refusal.limit, RefusalLimit::SystemMemory);
    assert_eq!(refusal.limit_bytes, bytes - 1);
    assert_eq!(refusal.need_bytes, bytes);
    let text = refusal.describe(PreflightJob::Simulation);
    assert!(
        text.starts_with("Simulation refused before it started: it needs about"),
        "{text}"
    );
    assert!(text.contains("The memory limit is unlimited"), "{text}");
    assert!(text.contains("The cell was not changed."), "{text}");
    assert_eq!(
        admit(&room(bytes), &need).map(Admission::display_stride),
        Ok(1),
        "the need at the system memory admits"
    );
}
