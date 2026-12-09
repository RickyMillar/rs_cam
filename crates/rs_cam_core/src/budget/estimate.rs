//! Memory estimators: what a job will hold, before it runs (B1).
//!
//! The formula is the model R of `planning/memory_budget_2026-10-01/PLAN.md`
//! ("Model"), updated to what the code holds after waves 1 and 2 (M1-M5,
//! M8, W2-E). Every per-element size is `size_of` of the real type, never a
//! typed number, so a change to a type moves the estimate with it. Each term
//! of [`SimulationEstimate`] names the code that holds it. A term that a
//! measurement finds wrong changes here and nowhere else.
//!
//! The model per grid column, for E toolpaths in G setup groups:
//!
//! `R = C x [E x dexel (prior stock) + G x dexel (group tail stock)
//!      + G x mesh (composite) + (2 x mesh + 2 x dexel + top) (scrub)]
//!      + moves x Move + samples x sample`
//!
//! Item A (`planning/sim_perf_2026-12-09/HANDOVER.md` 7.4) removed the
//! term `E x dexel (checkpoint stock)`: a checkpoint holds no playback twin,
//! only the `Arc` of its local stock, which a prior stock or a group tail
//! stock already counts. The viewer builds the scrub stock on demand
//! (`SimCheckpointMesh::scrub_stock`), so the scrub term counts it.
//!
//! The estimate counts the inline size of each element. It does not count
//! heap memory that an element owns: a dexel ray with more than one segment
//! (`SmallVec` spill), and the `span_path` vector of a cut sample. So it is a
//! lower bound on a part with many multi-segment rays.
//!
//! The estimate does not count, and says so here:
//!
//! - the per-vertex `deviations` (one `f32` per composite vertex, about
//!   2 x G x 4 B per column) and the `column_deviations` (at most one
//!   `ColumnDeviation` per column per group). They exist only when the
//!   request carries a model mesh (`compute/simulate.rs`,
//!   `compute_deviations` and `collect_column_deviations`). The GUI drops
//!   the column deviations when it adopts the run
//!   (`rs_cam_viz/src/controller/events/compute.rs`,
//!   `core_simulation_from_lane`); the session and the CLI keep them.
//! - the prefix memo snapshot (`compute/sim_prefix.rs`, at most
//!   `SimPrefixCache::max_bytes`), which a Generate All ladder can hold.
//! - the live grid of a run in progress (the group stock), and the
//!   per-group mesh build before it is composited.

use std::mem::size_of;

use super::MemoryBudget;
use super::grid::{effective_cell, effective_grid_cells, floor_cell, grid_cells};
use crate::compute::simulate::SimulationRequest;
use crate::geo::BoundingBox3;
use crate::stock::dexel::DexelGrid;
use crate::stock::simulation_cut::SimulationCutSample;
use crate::toolpath::{Move, Toolpath};

/// Bytes as `u64`. `usize` is never wider than 64 bits on a supported
/// target; a wider value saturates.
fn bytes(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// Bytes of one dexel column: the ray cell, one `f32` in
/// `DexelGrid::conservative_top` and one `bool` in `DexelGrid::machined`
/// ([`DexelGrid::column_bytes`]). W2.2: the ray cell is one segment. The
/// overflow pools (the rays of two or more segments) are not in it: a plan
/// does not know them before the simulation runs.
#[must_use]
pub fn dexel_cell_bytes() -> u64 {
    bytes(DexelGrid::column_bytes())
}

/// Bytes of the display mesh per grid column.
///
/// `stock/dexel_mesh_mc.rs` (`z_grid_marching_cubes`, the capacity block
/// after step 3) reserves, per grid corner, a top and a bottom vertex of
/// three `f32` in `vertices` and the same again in `colors`, and per cell
/// twelve `u32` in `indices`. A grid has `(rows + 1) x (cols + 1)` corners;
/// the estimate counts one corner per cell, which is exact in the limit of a
/// large grid.
///
/// S5: a mesh of a stock with an added material also holds one
/// [`crate::stock::material_slot::MaterialSlot`] per vertex
/// (`StockMesh::material_slots`). The estimate counts it for every stock,
/// so it stays an upper bound; a one-material stock holds none.
///
/// A held mesh is a copy through `StockMesh::append_transformed`
/// (`stock/stock_mesh.rs`), which reserves the exact length, not the
/// capacity of the build. A closed Z-grid solid fills about this
/// reservation, so the term is an upper bound on a held mesh.
#[must_use]
pub fn mesh_cell_bytes() -> u64 {
    /// Vertices per corner: the top and the bottom surface.
    const VERTICES_PER_CORNER: usize = 2;
    /// Components per vertex position and per vertex colour.
    const COMPONENTS: usize = 3;
    /// Indices per cell, from `Vec::with_capacity(cells * 12)`.
    const INDICES_PER_CELL: usize = 12;
    let positions = VERTICES_PER_CORNER * COMPONENTS * size_of::<f32>();
    let colours = VERTICES_PER_CORNER * COMPONENTS * size_of::<f32>();
    let slots = VERTICES_PER_CORNER * size_of::<crate::stock::material_slot::MaterialSlot>();
    let indices = INDICES_PER_CELL * size_of::<u32>();
    bytes(positions + colours + slots + indices)
}

/// Bytes per grid cell of the list of ray tops that a flipped map builds:
/// one `f32` per cell (`compute/stock_carry.rs`,
/// `recompute_conservative_top`). It lives while
/// `SimCheckpointMesh::scrub_stock` maps a Bottom checkpoint.
#[must_use]
pub fn scrub_top_list_bytes() -> u64 {
    bytes(size_of::<f32>())
}

/// Bytes of one toolpath move ([`Move`], `toolpath.rs`).
#[must_use]
pub fn move_bytes() -> u64 {
    bytes(size_of::<Move>())
}

/// Bytes of one cut-trace sample ([`SimulationCutSample`],
/// `stock/simulation_cut.rs`), without its `span_path` heap.
#[must_use]
pub fn trace_sample_bytes() -> u64 {
    bytes(size_of::<SimulationCutSample>())
}

/// Everything in a simulation that does not depend on the cell size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimulationLoad {
    /// E: toolpaths that the simulation carves.
    pub simulated_toolpaths: u64,
    /// G: setup groups.
    pub setup_groups: u64,
    /// Toolpath moves that the result keeps.
    pub moves: u64,
    /// Cut-trace samples. Every simulation keeps its trace
    /// (`compute/simulate.rs`, the `append_samples` call), so the estimate
    /// always counts them.
    pub trace_samples: u64,
}

/// The estimate of one kept simulation result, term by term, in bytes.
///
/// The lines cited are the state of the code on 2026-10-01 (wave 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimulationEstimate {
    /// E prior stocks: `record_pre_carve` inserts one `Arc` per toolpath
    /// into `prior_stocks` (`compute/simulate.rs:1515-1522`). The first
    /// toolpath of a group takes a fresh clone; every later one takes the
    /// previous checkpoint's `mesh_stock` `Arc` (M3,
    /// `compute/simulate.rs:1311`), so E prior stocks are E grids.
    pub prior_stock: u64,
    /// G group tail stocks: the `mesh_stock` of the LAST toolpath of each
    /// group (`compute/simulate.rs:1311`). No prior stock shares it; a tail
    /// phantom shares it when there is one (`compute/simulate.rs:1835`).
    /// A group of n toolpaths holds n + 1 local grids.
    pub group_tail_stock: u64,
    /// One composite mesh of G group meshes (`compute/simulate.rs:1218-1232`,
    /// `finish_group`), behind ONE `Arc` (`compute/simulate.rs:1900`). The
    /// view shares the `Arc` (M4); the session copy holds an empty mesh
    /// (W2-E, `rs_cam_viz/src/controller/events/compute.rs`,
    /// `core_simulation_from_lane`).
    pub composite_mesh: u64,
    /// The scrub working set, at most two meshes, two grids and one list of
    /// ray tops. A checkpoint builds its mesh on demand into a one-slot
    /// cache (`rs_cam_viz/src/state/simulation.rs`, `SimCheckpoint::mesh`,
    /// M2), and the scrub path releases every other cache. The scrub path
    /// then clones that mesh into `playback.display_mesh`
    /// (`rs_cam_viz/src/app/simulation.rs`). A forward scrub keeps a
    /// `live_stock` grid and replaces the display mesh with one built from
    /// it. Zero before the first scrub.
    ///
    /// Item A: the viewer builds a scrub stock (one grid) on demand by
    /// `SimCheckpointMesh::scrub_stock` and keeps no cache of it. A scrub
    /// reset builds it while `playback.live_stock` still holds the old grid
    /// (`app/simulation.rs`, the reset), and the MCP composite export
    /// builds one beside the live stock (`app/mcp/simulation.rs`). So two
    /// grids live at once, plus the list of ray tops of a flipped map
    /// ([`scrub_top_list_bytes`]).
    pub scrub: u64,
    /// The playback copy of every toolpath, `build_playback_data` in
    /// `rs_cam_viz/src/compute/worker/execute/mod.rs:40` (the copies at
    /// `:81` and `:100`).
    pub moves: u64,
    /// The cut trace.
    pub trace: u64,
}

impl SimulationEstimate {
    /// The sum of every term, saturating.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.at_rest().saturating_add(self.scrub)
    }

    /// The sum of every term but [`Self::scrub`]: what the result holds
    /// after the run and before the first scrub, saturating.
    #[must_use]
    pub fn at_rest(&self) -> u64 {
        [
            self.prior_stock,
            self.group_tail_stock,
            self.composite_mesh,
            self.moves,
            self.trace,
        ]
        .iter()
        .fold(0u64, |sum, term| sum.saturating_add(*term))
    }
}

impl SimulationLoad {
    /// The cost of one grid column over the whole result:
    /// `E x dexel + G x (dexel + mesh) + 2 x mesh + 2 x dexel + top`.
    #[must_use]
    pub fn bytes_per_cell(&self) -> u64 {
        self.estimate(1).total().saturating_sub(self.fixed_bytes())
    }

    /// The part of the estimate that the cell size does not change: the
    /// moves and the trace.
    #[must_use]
    pub fn fixed_bytes(&self) -> u64 {
        self.moves
            .saturating_mul(move_bytes())
            .saturating_add(self.trace_samples.saturating_mul(trace_sample_bytes()))
    }

    /// The estimate at `cells` grid columns, term by term. The display
    /// meshes have the full resolution (display stride 1).
    #[must_use]
    pub fn estimate(&self, cells: u64) -> SimulationEstimate {
        self.estimate_cells(cells, cells)
    }

    /// The estimate of a `rows` x `cols` grid whose display meshes sample
    /// every `stride`-th row and column, term by term.
    ///
    /// Only [`SimulationEstimate::composite_mesh`] and ONE of the two
    /// meshes of [`SimulationEstimate::scrub`] read the stride. They count
    /// [`display_mesh_blocks`], not `rows x cols`. The second scrub mesh
    /// stays at `rows x cols`: while the playback runs, the viewer shows the
    /// preview mesh (`stock/dexel_mesh.rs`,
    /// `dexel_stock_to_entry_surface_mesh`), which has one vertex for each
    /// grid cell at every stride. A full mesh term is an upper bound of it.
    /// At stride 1 the block count is `rows x cols`, so the estimate is
    /// [`Self::estimate`]`(rows x cols)` exactly.
    #[must_use]
    pub fn estimate_at_stride(&self, rows: u64, cols: u64, stride: u32) -> SimulationEstimate {
        self.estimate_cells(
            rows.saturating_mul(cols),
            display_mesh_blocks(rows, cols, stride),
        )
    }

    /// The estimate with `dexel_cells` grid columns in each grid term and
    /// `mesh_cells` cells in each display mesh term that reads the stride.
    fn estimate_cells(&self, dexel_cells: u64, mesh_cells: u64) -> SimulationEstimate {
        let dexel = dexel_cells.saturating_mul(dexel_cell_bytes());
        let mesh = mesh_cells.saturating_mul(mesh_cell_bytes());
        // The playback preview mesh does not read the stride.
        let full_mesh = dexel_cells.saturating_mul(mesh_cell_bytes());
        let e = self.simulated_toolpaths;
        let g = self.setup_groups;
        // The two scrub grids and the top list of a flipped map.
        let scrub_stocks = dexel
            .saturating_mul(2)
            .saturating_add(dexel_cells.saturating_mul(scrub_top_list_bytes()));
        SimulationEstimate {
            prior_stock: e.saturating_mul(dexel),
            group_tail_stock: g.saturating_mul(dexel),
            composite_mesh: g.saturating_mul(mesh),
            scrub: mesh.saturating_add(full_mesh).saturating_add(scrub_stocks),
            moves: self.moves.saturating_mul(move_bytes()),
            trace: self.trace_samples.saturating_mul(trace_sample_bytes()),
        }
    }
}

/// The cells of one display mesh of a `rows` x `cols` grid at `stride`.
///
/// `stock/dexel_mesh_mc.rs` (`marching_cubes_on_blocks`, step 1) builds
/// `rows.div_ceil(k) x cols.div_ceil(k)` blocks for a stride `k`, and the
/// emit step (`emit_envelope`) reserves per block what
/// [`mesh_cell_bytes`] counts per cell. A stride of 0 is 1. At stride 1
/// the count is `rows x cols`.
#[must_use]
pub fn display_mesh_blocks(rows: u64, cols: u64, stride: u32) -> u64 {
    let k = u64::from(stride.max(1));
    rows.div_ceil(k).saturating_mul(cols.div_ceil(k))
}

/// The bytes one kept simulation result holds (the plan's R), total.
///
/// `cells` is the columns of ONE grid; use
/// [`super::grid::effective_grid_cells`] for the cell the grid really uses.
#[must_use]
pub fn estimate_simulation_bytes(
    cells: u64,
    simulated_toolpaths: u64,
    setup_groups: u64,
    moves: u64,
    trace_samples: u64,
) -> u64 {
    SimulationLoad {
        simulated_toolpaths,
        setup_groups,
        moves,
        trace_samples,
    }
    .estimate(cells)
    .total()
}

/// The answer of [`largest_cell_that_fits`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CellFit {
    /// The budget has no limit, so every cell fits.
    Unlimited,
    /// The finest cell, in mm, whose simulation fits the budget.
    Fits(f64),
    /// No cell fits: the moves and the trace alone, or the smallest
    /// possible grid, already need more than the limit.
    Nothing {
        /// The estimate at the coarsest possible grid, in bytes.
        need_bytes: u64,
        /// The limit, in bytes.
        limit_bytes: u64,
    },
}

/// The finest cell size (so the LARGEST grid) whose simulation estimate fits
/// the budget, for a refusal message ("the cell that fits is X mm").
///
/// The grid column count falls as the cell grows, so a bisection between a
/// cell that does not fit and one that does finds the boundary. The loop
/// stops when the midpoint is no longer strictly between the two ends, that
/// is at `f64` precision. The answer ignores the dexel ceiling clamp; the
/// caller compares it with [`super::grid::effective_cell`].
#[must_use]
pub fn largest_cell_that_fits(
    budget: &MemoryBudget,
    footprint_w: f64,
    footprint_d: f64,
    load: &SimulationLoad,
) -> CellFit {
    let Some(limit) = budget.limit_bytes else {
        return CellFit::Unlimited;
    };
    let w = footprint_w.max(0.0);
    let d = footprint_d.max(0.0);
    let fits = |cell: f64| -> bool {
        let cells = bytes(grid_cells(w, d, cell));
        load.estimate(cells).total() <= limit
    };
    // The coarsest grid: one cell spans the whole footprint.
    let coarsest = floor_cell(w.max(d));
    if !fits(coarsest) {
        let cells = bytes(grid_cells(w, d, coarsest));
        return CellFit::Nothing {
            need_bytes: load.estimate(cells).total(),
            limit_bytes: limit,
        };
    }
    let per_cell = load.bytes_per_cell().max(1);
    let max_cells = limit.saturating_sub(load.fixed_bytes()) / per_cell;
    // At `sqrt(w d / N)` the grid holds more than `(w / c)(d / c) = N`
    // columns, so this start does not fit, unless the floor already fits.
    let start = floor_cell(((w * d) / max_cells.max(1) as f64).sqrt());
    if fits(start) {
        return CellFit::Fits(start);
    }
    let (mut lo, mut hi) = (start, coarsest);
    loop {
        let mid = lo + (hi - lo) / 2.0;
        if mid <= lo || mid >= hi {
            break;
        }
        if fits(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    CellFit::Fits(hi)
}

// ── Wave 3: the request load, the trace count and the preflight ─────────

/// The smallest trace sample step, in mm.
///
/// The ONE value: `compute/simulate.rs` (`run_simulation_memoized`) calls
/// [`trace_sample_step_mm`] for its sample step, and the estimator calls the
/// same function.
pub const TRACE_SAMPLE_STEP_FLOOR_MM: f64 = 0.25;

/// The trace sample step the simulator uses at `resolution_mm`. The
/// simulator and the estimator both call this function.
#[must_use]
pub fn trace_sample_step_mm(resolution_mm: f64) -> f64 {
    resolution_mm.max(TRACE_SAMPLE_STEP_FLOOR_MM)
}

/// The cut-trace samples one toolpath keeps, about one per sample step of
/// path length.
///
/// G-SIMMEM (`75aa2869`): "the cut trace keeps one sample per sample step".
/// Each move with a length counts `max(1, ceil(length / step))`; a move with
/// no length counts nothing. The walk's own reservation
/// (`dexel_stock/simulation.rs`, `estimate_sample_count`) is private and
/// coalesces Z-subdivided moves differently, so this count is an estimate
/// for the budget, not the walk's exact count.
#[must_use]
pub fn estimate_trace_samples(toolpath: &Toolpath, sample_step_mm: f64) -> u64 {
    let step = floor_cell(sample_step_mm);
    let mut total = 0u64;
    for pair in toolpath.moves.windows(2) {
        let [from, to] = pair else { continue };
        let length = (to.target - from.target).norm();
        if length.is_nan() || length <= 0.0 {
            continue;
        }
        let by_length = (length / step).ceil();
        let count = if by_length.is_finite() && by_length >= 1.0 {
            by_length as u64
        } else {
            1
        };
        total = total.saturating_add(count);
    }
    total
}

/// What one simulation request will hold: its grid footprint, its cell and
/// its load. The preflight and the worker ledger read the same value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimulationNeed {
    /// The X extent of the largest grid of the run, in mm.
    pub footprint_w: f64,
    /// The Y extent of the largest grid of the run, in mm.
    pub footprint_d: f64,
    /// The requested cell, in mm, before the ceiling clamp.
    pub cell_mm: f64,
    /// Everything that does not depend on the cell.
    pub load: SimulationLoad,
}

impl SimulationNeed {
    /// The need of `request`.
    ///
    /// - E: the toolpath entries of every group.
    /// - G: the groups (a group with no entry still builds its stock).
    /// - moves: every entry's moves.
    /// - trace: [`estimate_trace_samples`] at [`trace_sample_step_mm`].
    ///   Every simulation keeps its trace, so the trace is always counted.
    /// - footprint: the grid with the most columns among the request's
    ///   `stock_bbox` and each group's `local_stock_bbox`. The model R uses
    ///   ONE cell count for every grid; this takes the largest.
    #[must_use]
    pub fn of_request(request: &SimulationRequest) -> Self {
        let step = trace_sample_step_mm(request.resolution);
        let mut load = SimulationLoad {
            setup_groups: bytes(request.groups.len()),
            ..SimulationLoad::default()
        };
        for entry in request
            .groups
            .iter()
            .flat_map(|group| group.toolpaths.iter())
        {
            let toolpath = &entry.annotated.toolpath;
            load.simulated_toolpaths = load.simulated_toolpaths.saturating_add(1);
            load.moves = load.moves.saturating_add(bytes(toolpath.moves.len()));
            load.trace_samples = load
                .trace_samples
                .saturating_add(estimate_trace_samples(toolpath, step));
        }
        let boxes = std::iter::once(&request.stock_bbox).chain(
            request
                .groups
                .iter()
                .filter_map(|group| group.local_stock_bbox.as_ref()),
        );
        Self::over_largest(boxes, request.resolution, load)
    }

    /// The need of `load` over the largest of `boxes` at `cell_mm`.
    #[must_use]
    pub fn over_largest<'a>(
        boxes: impl IntoIterator<Item = &'a BoundingBox3>,
        cell_mm: f64,
        load: SimulationLoad,
    ) -> Self {
        let mut best = (0.0, 0.0, 0usize);
        for bbox in boxes {
            let w = (bbox.max.x - bbox.min.x).max(0.0);
            let d = (bbox.max.y - bbox.min.y).max(0.0);
            let cells = effective_grid_cells(w, d, cell_mm);
            if cells > best.2 {
                best = (w, d, cells);
            }
        }
        Self {
            footprint_w: best.0,
            footprint_d: best.1,
            cell_mm,
            load,
        }
    }

    /// The columns of the largest grid, after the floor and the ceiling
    /// clamp.
    #[must_use]
    pub fn cells(&self) -> u64 {
        bytes(effective_grid_cells(
            self.footprint_w,
            self.footprint_d,
            self.cell_mm,
        ))
    }

    /// The cell the grid really uses, in mm, after the clamp.
    #[must_use]
    pub fn effective_cell_mm(&self) -> f64 {
        effective_cell(self.cell_mm, self.footprint_w, self.footprint_d)
    }

    /// The estimate in bytes (the plan's R for this run).
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.load.estimate(self.cells()).total()
    }

    /// The rows and the columns of the largest grid, after the floor and the
    /// ceiling clamp.
    ///
    /// Each count is [`grid_cells`] of one axis at the effective cell (a
    /// zero extent on the other axis counts one column), so the dexel
    /// rounding stays in `grid.rs`. The product is [`Self::cells`].
    #[must_use]
    pub fn grid_dims(&self) -> (u64, u64) {
        let cell = self.effective_cell_mm();
        let rows = bytes(grid_cells(0.0, self.footprint_d, cell));
        let cols = bytes(grid_cells(self.footprint_w, 0.0, cell));
        (rows, cols)
    }

    /// The estimate in bytes when the display meshes sample every
    /// `stride`-th row and column ([`SimulationLoad::estimate_at_stride`]).
    /// At stride 1 it equals [`Self::bytes`].
    #[must_use]
    pub fn bytes_at_stride(&self, stride: u32) -> u64 {
        let (rows, cols) = self.grid_dims();
        self.load.estimate_at_stride(rows, cols, stride).total()
    }

    /// The largest display stride that changes the estimate: at
    /// `max(rows, cols)` each display mesh is one block, and a larger stride
    /// gives the same block count (`stock/dexel_mesh_mc.rs`,
    /// `marching_cubes_on_blocks`).
    #[must_use]
    pub fn display_stride_cap(&self) -> u32 {
        let (rows, cols) = self.grid_dims();
        u32::try_from(rows.max(cols).max(1)).unwrap_or(u32::MAX)
    }
}

/// Why the preflight refused a simulation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreflightRefusal {
    /// The estimate of the run, in bytes.
    pub need_bytes: u64,
    /// The limit, in bytes.
    pub limit_bytes: u64,
    /// The resident size of an otherwise idle process, in bytes.
    pub baseline_bytes: u64,
    /// The finest cell whose estimate fits beside the baseline.
    pub fit: CellFit,
    /// The cell the refused run asked for, after the ceiling clamp, in mm.
    pub requested_cell_mm: f64,
}

/// The preflight: `Ok` when `baseline_bytes + need` fits the budget, or
/// when the budget has no limit.
///
/// `baseline_bytes` is the resident size of an otherwise IDLE process, not
/// the live reading: a live reading also counts the result this run
/// replaces and the jobs the ledger is about to finish. So a refusal means
/// that even an idle process cannot hold the run. A run that passes can
/// still meet the guard during the run.
///
/// The refusal carries the finest cell that fits the room beside the
/// baseline ([`largest_cell_that_fits`]). The grid is never coarsened
/// here; the caller names the cell, and the operator decides.
///
/// # Errors
/// [`PreflightRefusal`] when the run does not fit.
pub fn preflight_simulation(
    budget: &MemoryBudget,
    baseline_bytes: u64,
    need: &SimulationNeed,
) -> Result<(), PreflightRefusal> {
    let Some(limit_bytes) = budget.limit_bytes else {
        return Ok(());
    };
    let need_bytes = need.bytes();
    if fits_beside(limit_bytes, baseline_bytes, need_bytes) {
        return Ok(());
    }
    let room = MemoryBudget::with_limit(limit_bytes.saturating_sub(baseline_bytes));
    let fit = largest_cell_that_fits(&room, need.footprint_w, need.footprint_d, &need.load);
    Err(PreflightRefusal {
        need_bytes,
        limit_bytes,
        baseline_bytes,
        fit,
        requested_cell_mm: need.effective_cell_mm(),
    })
}

/// The one test of the preflight: the idle baseline plus the estimate is
/// no more than the limit.
fn fits_beside(limit_bytes: u64, baseline_bytes: u64, need_bytes: u64) -> bool {
    baseline_bytes.saturating_add(need_bytes) <= limit_bytes
}

/// The preflight with the display stride as a degrade (sim perf item D,
/// operator ruling OR6).
///
/// - `Ok(1)` when [`preflight_simulation`] passes. A job that fits at
///   stride 1 does not change.
/// - `Ok(k)` with `k > 1` when the preflight refuses at stride 1, and `k` is
///   the smallest stride whose estimate
///   ([`SimulationNeed::bytes_at_stride`]) passes the same test.
/// - `Err` with the refusal of [`preflight_simulation`], unchanged, when no
///   stride up to [`SimulationNeed::display_stride_cap`] passes.
///
/// The stride changes only the display meshes. The grid, the stock, the cut
/// trace and the rest stock do not read it.
///
/// # Errors
/// [`PreflightRefusal`] when no display stride makes the run fit.
pub fn preflight_display_stride(
    budget: &MemoryBudget,
    baseline_bytes: u64,
    need: &SimulationNeed,
) -> Result<u32, PreflightRefusal> {
    let refusal = match preflight_simulation(budget, baseline_bytes, need) {
        Ok(()) => return Ok(1),
        Err(refusal) => refusal,
    };
    let limit_bytes = refusal.limit_bytes;
    let fits = |stride: u32| fits_beside(limit_bytes, baseline_bytes, need.bytes_at_stride(stride));
    // The estimate does not grow with the stride (the block count of each
    // axis does not grow), so when the cap does not fit, no stride fits.
    let cap = need.display_stride_cap();
    if cap < 2 || !fits(cap) {
        return Err(refusal);
    }
    // The first candidate: `display_stride_for` counts `ceil(cells / k²)`
    // mesh cells, which is never more than the real block count. So no
    // stride below its answer fits, and the search starts there.
    // `fixed` is every term but the display meshes; `mesh_per_block` is the
    // display mesh bytes of one block over all mesh terms.
    let (rows, cols) = need.grid_dims();
    let cells = rows.saturating_mul(cols);
    let fixed = need.load.estimate_cells(cells, 0).total();
    let per_block = need.load.estimate_cells(0, 1).total();
    let mesh_per_block = per_block.saturating_sub(need.load.estimate_cells(0, 0).total());
    let allowance = limit_bytes
        .saturating_sub(baseline_bytes)
        .saturating_sub(fixed);
    let first = crate::stock::dexel_mesh_mc::display_stride_for(allowance, cells, mesh_per_block)
        .unwrap_or(cap)
        .clamp(2, cap);
    // `low` does not fit and `high` fits. Double the candidate, then halve
    // the gap: a few steps, never one step per stride.
    let mut low = first - 1;
    let mut high = first;
    while !fits(high) {
        low = high;
        high = high.saturating_mul(2).min(cap);
    }
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if fits(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(high)
}

#[expect(
    clippy::panic,
    reason = "test module; a failed `let ... else` is a failed test."
)]
#[cfg(test)]
mod wave3_tests {
    //! The preflight arithmetic. The limits are arbitrary values on the two
    //! sides of an estimate that the real types give; none is a memory
    //! claim.

    use super::{
        CellFit, MemoryBudget, SimulationLoad, SimulationNeed, estimate_trace_samples,
        preflight_simulation,
    };
    use crate::geo::{BoundingBox3, P3};
    use crate::toolpath::Toolpath;

    fn need() -> SimulationNeed {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(100.0, 50.0, 10.0),
        };
        let load = SimulationLoad {
            simulated_toolpaths: 3,
            setup_groups: 1,
            moves: 10,
            trace_samples: 0,
        };
        SimulationNeed::over_largest([&bbox], 0.5, load)
    }

    #[test]
    fn the_trace_count_is_one_sample_per_step_of_length() {
        let mut toolpath = Toolpath::new();
        toolpath.rapid_to(P3::new(0.0, 0.0, 5.0));
        toolpath.feed_to(P3::new(0.0, 0.0, 5.0), 100.0);
        toolpath.feed_to(P3::new(10.0, 0.0, 5.0), 100.0);
        // 0 for the zero-length move, ceil(10 / 0.3) = 34 for the cut.
        assert_eq!(estimate_trace_samples(&toolpath, 0.3), 34);
    }

    #[test]
    fn the_preflight_refuses_only_past_the_room_beside_the_baseline() {
        let need = need();
        let bytes = need.bytes();
        let baseline = bytes / 4;
        let fits = MemoryBudget::with_limit(baseline + bytes);
        assert_eq!(preflight_simulation(&fits, baseline, &need), Ok(()));
        assert_eq!(
            preflight_simulation(&MemoryBudget::UNLIMITED, u64::MAX, &need),
            Ok(())
        );

        let tight = MemoryBudget::with_limit(baseline + bytes - 1);
        let Err(refusal) = preflight_simulation(&tight, baseline, &need) else {
            panic!("one byte short must refuse");
        };
        assert_eq!(refusal.need_bytes, bytes);
        assert_eq!(refusal.limit_bytes, baseline + bytes - 1);
        assert_eq!(refusal.baseline_bytes, baseline);
        let CellFit::Fits(cell) = refusal.fit else {
            panic!("a coarser cell fits: {:?}", refusal.fit);
        };
        assert!(cell > refusal.requested_cell_mm, "the fit is coarser");
    }
}
