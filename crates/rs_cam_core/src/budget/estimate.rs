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
//! `R = C x [H x dexel (held stock) + G x mesh (composite)
//!      + (2 x mesh + 2 x dexel + top) (scrub)]
//!      + moves x Move + samples x sample`
//!
//! H is the grid slots the run keeps (kept grids, stage 2):
//! `SimReadsKind::kept_grids`, the one rule that the run reads too. A
//! `Viewer` run keeps every slot, so H = E + G (a group of n toolpaths
//! holds n + 1 grids). A `Batch` run keeps only the slots its readers read.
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
//! Mesh on request: the composite and scrub terms are costs of the GUI
//! viewer only. A load of kind `SimReadsKind::Batch` books them at zero
//! (`SimReadsKind::builds_display`, the one rule that the run reads too).
//!
//! The estimate does not count, and says so here:
//!
//! - the per-vertex `deviations` (one `f32` per composite vertex, about
//!   2 x G x 4 B per column). They exist only for a `SimReads::Viewer`
//!   request with a model (`compute/simulate.rs`, `compute_deviations`). The run
//!   stores no column deviations; a reader collects them from one
//!   checkpoint (`collect_checkpoint_column_deviations`).
//! - the spatial index of each deviation model. It lives only while
//!   `compute_deviations` runs.
//! - the live grid of a run in progress (the group stock), and the
//!   per-group mesh build before it is composited.

use std::mem::size_of;
use std::sync::Arc;

use super::MemoryBudget;
use super::grid::{floor_cell, grid_cells};
use crate::compute::simulate::{SimReadsKind, SimulationRequest, viewer_frame_moves_models};
use crate::geo::{BoundingBox3, P3, Triangle};
use crate::mesh::TriangleMesh;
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

/// Bytes that one held dexel grid holds now: the cells by
/// [`dexel_cell_bytes`] plus the overflow pools
/// ([`DexelGrid::overflow_bytes`]). A plan cannot know the pools; a grid
/// that exists can.
#[must_use]
pub fn held_grid_bytes(grid: &DexelGrid) -> u64 {
    bytes(grid.cell_count())
        .saturating_mul(dexel_cell_bytes())
        .saturating_add(bytes(grid.overflow_bytes()))
}

/// Bytes that one held stock holds now: [`held_grid_bytes`] of the Z grid
/// and of the X and Y grids when the stock has them. R1: the S5 memo counts
/// each grid it keeps alive with this function.
#[must_use]
pub fn held_stock_bytes(stock: &crate::dexel_stock::TriDexelStock) -> u64 {
    [
        Some(&stock.z_grid),
        stock.x_grid.as_ref(),
        stock.y_grid.as_ref(),
    ]
    .into_iter()
    .flatten()
    .map(held_grid_bytes)
    .fold(0, u64::saturating_add)
}

/// Vertices per grid corner of a display mesh: the top and the bottom
/// surface (`stock/dexel_mesh_mc.rs`, `emit_envelope`, `top_idx` and
/// `bot_idx`). [`mesh_cell_bytes`] and [`index_stride_floor`] read it.
pub const VERTICES_PER_CORNER: usize = 2;

/// Indices per grid cell of a display mesh, from
/// `Vec::with_capacity(cells * 12)` in `stock/dexel_mesh_mc.rs`
/// (`emit_envelope`).
pub const INDICES_PER_CELL: usize = 12;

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
    /// Components per vertex position and per vertex colour.
    const COMPONENTS: usize = 3;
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

/// The bytes of one triangle mesh: its vertices, its index triples and its
/// faces ([`TriangleMesh`]).
#[must_use]
pub fn triangle_mesh_bytes(mesh: &TriangleMesh) -> u64 {
    bytes(mesh.vertices.len())
        .saturating_mul(bytes(size_of::<P3>()))
        .saturating_add(bytes(mesh.triangles.len()).saturating_mul(bytes(size_of::<[u32; 3]>())))
        .saturating_add(bytes(mesh.faces.len()).saturating_mul(bytes(size_of::<Triangle>())))
}

/// Row 48: the bytes of the moved copies of `models` that a viewer run on
/// `stock_bbox` makes (`ProjectSession::viewer_deviation_models`). Zero when
/// the frame of the run is the world frame: the run then reads the models
/// themselves ([`viewer_frame_moves_models`]). A copy has the size of its
/// source, so `models` can be the sources or the copies.
#[must_use]
pub fn model_copy_bytes(stock_bbox: &BoundingBox3, models: &[Arc<TriangleMesh>]) -> u64 {
    if !viewer_frame_moves_models(stock_bbox) {
        return 0;
    }
    models.iter().fold(0u64, |sum, model| {
        sum.saturating_add(triangle_mesh_bytes(model))
    })
}

/// Everything in a simulation that does not depend on the cell size.
///
/// No `Default`: each literal states [`Self::display`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationLoad {
    /// E: toolpaths that the simulation carves.
    pub simulated_toolpaths: u64,
    /// G: setup groups.
    pub setup_groups: u64,
    /// H: the grid slots the run keeps
    /// ([`crate::compute::simulate::SimReadsKind::kept_grids`] with no
    /// snapshot group). `Viewer`: E + G.
    pub held_grids: u64,
    /// The further slots that the run keeps when it stores a prefix
    /// snapshot: a `Batch` run keeps every slot of the snapshot group, so a
    /// resume finds its prior stock. Booked only with
    /// [`Self::prefix_snapshot`]. `Viewer`: 0.
    pub snapshot_grids: u64,
    /// Toolpath moves that the result keeps.
    pub moves: u64,
    /// Cut-trace samples. Every simulation keeps its trace
    /// (`compute/simulate.rs`, the `append_samples` call), so the estimate
    /// always counts them.
    pub trace_samples: u64,
    /// R1: the run leaves a prefix memo snapshot behind
    /// (`compute/sim_prefix.rs`, `SimMemo::store`). The snapshot owns a
    /// copy of the trace and one grid; see
    /// [`SimulationEstimate::prefix_snapshot`].
    pub prefix_snapshot: bool,
    /// Mesh on request: what the surface reads. Only a `Viewer` load books
    /// [`SimulationEstimate::composite_mesh`] and
    /// [`SimulationEstimate::scrub`] ([`SimReadsKind::builds_display`]).
    pub display: SimReadsKind,
    /// Row 48: the moved model copies of a `Viewer` run
    /// ([`model_copy_bytes`]). `Batch`: 0, it reads no model.
    pub model_copy_bytes: u64,
}

/// The estimate of one kept simulation result, term by term, in bytes.
///
/// The lines cited are the state of the code on 2026-10-01 (wave 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimulationEstimate {
    /// H held grids ([`SimulationLoad::held_grids`], plus
    /// [`SimulationLoad::snapshot_grids`] when the run stores a snapshot).
    /// `record_pre_carve` inserts the prior stock of a kept slot into
    /// `prior_stocks`, and `push_checkpoint` keeps the stock of a kept slot
    /// (`compute/simulate.rs`). The prior stock of entry k + 1 is the `Arc`
    /// of checkpoint k (M3), so one slot is one grid. Every group tail is
    /// kept (the carry and the column deviations read it).
    pub held_stock: u64,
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
    /// R1: the prefix memo snapshot that a storing run leaves behind, zero
    /// when the run does not store. The snapshot owns a copy of the cut
    /// samples (`PrefixState::cut_samples`) and the group stock
    /// (`PrefixState::group_stock`, one grid); it shares the checkpoint and
    /// prior stock `Arc`s with the result (`compute/sim_prefix.rs`,
    /// `PrefixState::estimated_snapshot_bytes`), and the result's own terms
    /// count those grids while it lives. `SimPrefixCache::admits` caps the
    /// snapshot at `SimPrefixCache::max_bytes` and counts the shared grids
    /// at full cost ([`held_stock_bytes`]), because an edit drops the result.
    pub prefix_snapshot: u64,
    /// Row 48: the copies of the deviation models in the frame of the stock
    /// ([`SimulationLoad::model_copy_bytes`]). `maps/geom_cache.rs`
    /// (`cached_transform`) holds them after the run, so that the next run
    /// makes no copy.
    pub model_copy: u64,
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
            self.held_stock,
            self.composite_mesh,
            self.moves,
            self.trace,
            self.prefix_snapshot,
            self.model_copy,
        ]
        .iter()
        .fold(0u64, |sum, term| sum.saturating_add(*term))
    }
}

impl SimulationLoad {
    /// The cost of one grid column over the whole result:
    /// `H x dexel + G x mesh + 2 x mesh + 2 x dexel + top`, plus one
    /// `dexel` (and the snapshot slots) for a stored prefix snapshot.
    #[must_use]
    pub fn bytes_per_cell(&self) -> u64 {
        self.estimate(1).total().saturating_sub(self.fixed_bytes())
    }

    /// The part of the estimate that the cell size does not change: the
    /// moves, the trace and the model copies, and the snapshot copy of the
    /// trace when the run stores one.
    #[must_use]
    pub fn fixed_bytes(&self) -> u64 {
        let trace = self.trace_samples.saturating_mul(trace_sample_bytes());
        let copies = if self.prefix_snapshot { 2 } else { 1 };
        self.moves
            .saturating_mul(move_bytes())
            .saturating_add(trace.saturating_mul(copies))
            .saturating_add(self.model_copy_bytes)
    }

    /// The load of a run that leaves a prefix memo snapshot behind when
    /// `stored` is true (R1).
    #[must_use]
    pub fn with_prefix_snapshot(self, stored: bool) -> Self {
        Self {
            prefix_snapshot: stored,
            ..self
        }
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
        let g = self.setup_groups;
        let held = if self.prefix_snapshot {
            self.held_grids.saturating_add(self.snapshot_grids)
        } else {
            self.held_grids
        };
        // The two scrub grids and the top list of a flipped map.
        let scrub_stocks = dexel
            .saturating_mul(2)
            .saturating_add(dexel_cells.saturating_mul(scrub_top_list_bytes()));
        let trace = self.trace_samples.saturating_mul(trace_sample_bytes());
        // Mesh on request: a batch run builds no composite and has no
        // viewer to scrub.
        let (composite_mesh, scrub) = if self.display.builds_display() {
            (
                g.saturating_mul(mesh),
                mesh.saturating_add(full_mesh).saturating_add(scrub_stocks),
            )
        } else {
            (0, 0)
        };
        SimulationEstimate {
            held_stock: held.saturating_mul(dexel),
            composite_mesh,
            scrub,
            moves: self.moves.saturating_mul(move_bytes()),
            trace,
            prefix_snapshot: if self.prefix_snapshot {
                trace.saturating_add(dexel)
            } else {
                0
            },
            model_copy: self.model_copy_bytes,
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
/// `cells` is the columns of ONE grid ([`super::grid::grid_cells`]; the
/// simulation grid has no cap, sim perf item A). The run keeps every grid
/// slot (E + G), as a `Viewer` run does. It counts no model copy.
#[must_use]
pub fn estimate_simulation_bytes(
    cells: u64,
    simulated_toolpaths: u64,
    setup_groups: u64,
    moves: u64,
    trace_samples: u64,
    display: SimReadsKind,
) -> u64 {
    SimulationLoad {
        simulated_toolpaths,
        setup_groups,
        held_grids: simulated_toolpaths.saturating_add(setup_groups),
        snapshot_grids: 0,
        moves,
        trace_samples,
        prefix_snapshot: false,
        display,
        model_copy_bytes: 0,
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
/// is at `f64` precision. The simulation grid has no cap (sim perf item
/// A), so the grid at the answer is the grid the run builds.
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
    /// - display: the kind of `request.reads` (mesh on request).
    /// - model copies: [`model_copy_bytes`] of the deviation models.
    /// - H: [`SimulationRequest::kept_grids`] with no snapshot group; the
    ///   snapshot slots: the further slots of the snapshot group
    ///   ([`SimulationRequest::snapshot_group`]), booked when the caller
    ///   sets [`SimulationLoad::prefix_snapshot`].
    /// - footprint: the grid with the most columns among the request's
    ///   `stock_bbox` and each group's `local_stock_bbox`. The model R uses
    ///   ONE cell count for every grid; this takes the largest. The grid has
    ///   no cap, so the count is the count `DexelGrid::from_bounds`
    ///   allocates (sim perf item A).
    #[must_use]
    pub fn of_request(request: &SimulationRequest) -> Self {
        let step = trace_sample_step_mm(request.resolution);
        let held_grids = request.kept_grids(None).held_grids();
        let snapshot_grids = request
            .kept_grids(request.snapshot_group())
            .held_grids()
            .saturating_sub(held_grids);
        let mut load = SimulationLoad {
            simulated_toolpaths: 0,
            setup_groups: bytes(request.groups.len()),
            held_grids,
            snapshot_grids,
            moves: 0,
            trace_samples: 0,
            prefix_snapshot: false,
            display: request.reads.kind(),
            model_copy_bytes: model_copy_bytes(
                &request.stock_bbox,
                request.reads.deviation_models(),
            ),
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
            let cells = grid_cells(w, d, cell_mm);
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

    /// The need of a run that leaves a prefix memo snapshot behind when
    /// `stored` is true (R1, [`SimulationLoad::with_prefix_snapshot`]).
    #[must_use]
    pub fn with_prefix_snapshot(self, stored: bool) -> Self {
        Self {
            load: self.load.with_prefix_snapshot(stored),
            ..self
        }
    }

    /// The columns of the largest grid ([`grid_cells`]: the floor, no cap).
    #[must_use]
    pub fn cells(&self) -> u64 {
        bytes(grid_cells(self.footprint_w, self.footprint_d, self.cell_mm))
    }

    /// The estimate in bytes (the plan's R for this run).
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.load.estimate(self.cells()).total()
    }

    /// The rows and the columns of the largest grid.
    ///
    /// Each count is [`grid_cells`] of one axis at the cell (a zero extent
    /// on the other axis counts one column), so the dexel rounding stays in
    /// `grid.rs`. The product is [`Self::cells`].
    #[must_use]
    pub fn grid_dims(&self) -> (u64, u64) {
        let cell = self.cell_mm;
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
    /// `marching_cubes_on_blocks`). Mesh on request: a load that builds no
    /// display ([`SimReadsKind::builds_display`]) has cap 1, so the
    /// preflight never degrades a batch run.
    #[must_use]
    pub fn display_stride_cap(&self) -> u32 {
        if !self.load.display.builds_display() {
            return 1;
        }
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
    /// The cell the refused run asked for, in mm. The grid has no cap, so
    /// it is also the cell of the grid (sim perf item A).
    pub requested_cell_mm: f64,
    /// What `limit_bytes` is: the memory budget, or the memory of the
    /// machine when the budget has no limit (decision O2).
    pub limit: RefusalLimit,
}

/// The limit that a [`PreflightRefusal`] compares the need with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalLimit {
    /// The configured memory budget, beside the idle baseline.
    MemoryBudget,
    /// The physical memory of the machine ([`super::system_memory_bytes`]).
    /// The preflight reads it only when the budget has no limit (sim perf
    /// item A, operator ruling O2).
    SystemMemory,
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
        requested_cell_mm: need.cell_mm,
        limit: RefusalLimit::MemoryBudget,
    })
}

/// The one test of the preflight: the idle baseline plus the estimate is
/// no more than the limit.
fn fits_beside(limit_bytes: u64, baseline_bytes: u64, need_bytes: u64) -> bool {
    baseline_bytes.saturating_add(need_bytes) <= limit_bytes
}

/// The display stride as a degrade (sim perf item D, operator ruling OR6).
/// [`admit`] calls it when the room has a limit and an idle baseline.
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
fn smallest_stride_that_fits(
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

/// The proof that a simulation passed the memory preflight (sim perf item
/// C). Every run and every plan carve takes one
/// (`compute::simulate::run_simulation_memoized`,
/// `compute::plan_carve::carve_prior_stock`), so no run starts without it.
///
/// Only [`admit`] makes one for a product surface.
/// [`Admission::unbudgeted`] exists for a test, a bench or an instrument;
/// the scan sentry `one_memory_preflight_for_every_surface_c` holds that no
/// product source names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Admission {
    display_stride: u32,
}

impl Admission {
    /// The display stride of the admitted run. The stride changes only the
    /// display meshes; the grid, the stock and the cut trace do not read it.
    #[must_use]
    pub const fn display_stride(self) -> u32 {
        self.display_stride
    }

    /// Stride 1 with no check. Tests, benches and instruments only.
    #[must_use]
    pub const fn unbudgeted() -> Self {
        Self { display_stride: 1 }
    }

    /// The admission of a run whose grid a policy cap already bounds:
    /// stride 1 when [`SimulationNeed::cells`] is at most the transient
    /// grid cap ([`super::grid::GridCapRole::TransientGrid`]), else `None`.
    ///
    /// The ONE product caller is the isolated candidate run of the strategy
    /// advisor (`session/compute.rs`): its cell comes from the `Auto` rule,
    /// so its grid holds about the `AutoResolution` cap. It runs inside
    /// generation and is not a session command.
    #[must_use]
    pub fn under_policy_cap(need: &SimulationNeed) -> Option<Self> {
        let cap = bytes(super::grid::GridCapRole::TransientGrid.cell_cap());
        (need.cells() <= cap).then_some(Self { display_stride: 1 })
    }
}

/// THE memory preflight of a simulation and of a plan carve, for every
/// surface (sim perf items C and A).
///
/// Every answer is at least [`index_stride_floor`], so no display mesh
/// vertex id passes `u32::MAX`.
///
/// - No limit: `Err` when the machine memory is known and the need at the
///   floor stride passes it (operator ruling O2,
///   [`RefusalLimit::SystemMemory`]); else `Ok` at the floor.
/// - A limit and no idle baseline: `Ok` at the floor (the rule of the GUI
///   backend before item C).
/// - Else the smallest display stride from the floor whose estimate fits
///   beside the baseline ([`SimulationNeed::bytes_at_stride`]).
/// - No stride fits: `Err` with the refusal of [`preflight_simulation`].
///
/// # Errors
/// [`PreflightRefusal`] when no display stride makes the run fit.
pub fn admit(
    room: &super::MemoryRoom,
    need: &SimulationNeed,
) -> Result<Admission, PreflightRefusal> {
    let floor = index_stride_floor(need);
    if !room.budget.is_limited() {
        return match room.system_bytes {
            Some(system) if need.bytes_at_stride(floor) > system => {
                Err(system_memory_refusal(system, need))
            }
            Some(_) | None => Ok(Admission {
                display_stride: floor,
            }),
        };
    }
    let Some(baseline) = room.idle_baseline_bytes else {
        return Ok(Admission {
            display_stride: floor,
        });
    };
    // The estimate does not grow with the stride, so every stride at or
    // above the smallest one that fits also fits: the larger of the two
    // lower bounds is the answer.
    smallest_stride_that_fits(&room.budget, baseline, need).map(|memory| Admission {
        display_stride: memory.max(floor),
    })
}

/// The refusal of decision O2: the budget has no limit, and the need passes
/// the memory of the machine.
fn system_memory_refusal(system_bytes: u64, need: &SimulationNeed) -> PreflightRefusal {
    let fit = largest_cell_that_fits(
        &MemoryBudget::with_limit(system_bytes),
        need.footprint_w,
        need.footprint_d,
        &need.load,
    );
    PreflightRefusal {
        need_bytes: need.bytes(),
        limit_bytes: system_bytes,
        baseline_bytes: 0,
        fit,
        requested_cell_mm: need.cell_mm,
        limit: RefusalLimit::SystemMemory,
    }
}

/// The smallest display stride whose composite mesh reservation keeps every
/// vertex id under `u32::MAX` (sim perf item A, design 3.4).
///
/// A display mesh reserves [`VERTICES_PER_CORNER`] vertices per block
/// corner (`stock/dexel_mesh_mc.rs`, `emit_envelope`; `u32::MAX` is its
/// "no vertex" sentinel), and the composite mesh holds the meshes of every
/// setup group in one index space (`stock/stock_mesh.rs`,
/// `append_transformed`). So the bound is
/// `2 x G x (ceil(r / k) + 1) x (ceil(c / k) + 1) < u32::MAX`. The answer is
/// 1 for every grid under about 700 M cells; a larger answer needs an
/// unlimited budget, because the memory refuses first on any real limit.
/// When no stride up to [`SimulationNeed::display_stride_cap`] meets the
/// bound, the answer is the cap, and the mesh build refuses at run time.
/// Mesh on request: a load that builds no display has floor 1.
#[must_use]
pub fn index_stride_floor(need: &SimulationNeed) -> u32 {
    if !need.load.display.builds_display() {
        return 1;
    }
    let (rows, cols) = need.grid_dims();
    let groups = u128::from(need.load.setup_groups.max(1));
    let per_corner = u128::from(bytes(VERTICES_PER_CORNER)).saturating_mul(groups);
    let fits = |stride: u32| {
        let k = u64::from(stride.max(1));
        let corners = u128::from(rows.div_ceil(k).saturating_add(1))
            .saturating_mul(u128::from(cols.div_ceil(k).saturating_add(1)));
        per_corner.saturating_mul(corners) < u128::from(u32::MAX)
    };
    if fits(1) {
        return 1;
    }
    let cap = need.display_stride_cap();
    if !fits(cap) {
        return cap;
    }
    // `low` does not fit and `high` fits; the vertex count does not grow
    // with the stride.
    let (mut low, mut high) = (1_u32, cap);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if fits(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    high
}

/// The job that a preflight refusal names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreflightJob {
    /// A simulation run.
    Simulation,
    /// The start of a generation plan that simulates.
    GenerateAll,
    /// The prior-stock carve of one plan step (P2).
    PlanCarve,
}

impl PreflightJob {
    /// The name of the job at the head of the sentence.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Simulation => "Simulation",
            Self::GenerateAll => "Generate All",
            Self::PlanCarve => "Plan carve",
        }
    }
}

impl PreflightRefusal {
    /// THE sentence of a preflight refusal on every surface (moved from viz
    /// `ComputeError::preflight_refusal_message`, the same bytes).
    ///
    /// It names the need, the idle baseline, the limit and the finest
    /// simulation cell that fits. The grid is never coarsened in silence:
    /// the sentence names the cell, and the operator chooses.
    #[must_use]
    pub fn describe(&self, job: PreflightJob) -> String {
        use super::format_bytes;
        if self.limit == RefusalLimit::SystemMemory {
            return self.describe_system_memory(job);
        }
        let fit = self.fit_text();
        format!(
            "{} refused before it started: it needs about {}, the idle app holds about {}, \
             and the memory budget is {}. {fit} Set a larger [memory] limit in {} or use a \
             coarser simulation cell. The cell was not changed.",
            job.label(),
            format_bytes(self.need_bytes),
            format_bytes(self.baseline_bytes),
            format_bytes(self.limit_bytes),
            settings_file_text(),
        )
    }

    /// The sentence part that names the finest cell that fits.
    fn fit_text(&self) -> String {
        match self.fit {
            CellFit::Fits(cell_mm) => format!(
                "The finest simulation cell that fits is {} mm; this run asked for {} mm.",
                cell_text_up(cell_mm),
                cell_text_up(self.requested_cell_mm),
            ),
            CellFit::Nothing { need_bytes, .. } => format!(
                "No simulation cell fits: the coarsest grid still needs about {}.",
                super::format_bytes(need_bytes)
            ),
            // A refusal has a limit (the budget or the machine memory), so
            // this arm is not reached.
            CellFit::Unlimited => String::new(),
        }
    }

    /// The sentence of decision O2: the memory limit is `unlimited`, and
    /// the need passes the memory of the machine.
    fn describe_system_memory(&self, job: PreflightJob) -> String {
        use super::format_bytes;
        let fit = self.fit_text();
        format!(
            "{} refused before it started: it needs about {}, and this computer has \
             {} of memory. The memory limit is unlimited, so the simulation cannot be \
             larger than the computer memory. {fit} Use a coarser simulation cell. \
             The cell was not changed.",
            job.label(),
            format_bytes(self.need_bytes),
            format_bytes(self.limit_bytes),
        )
    }
}

/// The settings file that a budget sentence names.
#[must_use]
pub fn settings_file_text() -> String {
    crate::settings::settings_path().map_or_else(
        || "~/.config/rs_cam/settings.toml".to_owned(),
        |path| path.display().to_string(),
    )
}

/// A cell size in mm with three decimals, rounded UP, so that the cell the
/// text names is never finer than the cell that fits.
fn cell_text_up(cell_mm: f64) -> String {
    /// Thousandths of a millimetre: the three decimals of the text.
    const PER_MM: f64 = 1000.0;
    format!("{:.3}", (cell_mm * PER_MM).ceil() / PER_MM)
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
            held_grids: 4,
            snapshot_grids: 0,
            moves: 10,
            trace_samples: 0,
            prefix_snapshot: false,
            display: crate::compute::simulate::SimReadsKind::Viewer,
            model_copy_bytes: 0,
        };
        SimulationNeed::over_largest([&bbox], 0.5, load)
    }

    /// R1: a run that stores a prefix snapshot books the trace a second
    /// time and one more grid, at every cell count.
    #[test]
    fn the_snapshot_is_booked_r1() {
        let load = SimulationLoad {
            simulated_toolpaths: 3,
            setup_groups: 2,
            held_grids: 5,
            snapshot_grids: 0,
            moves: 10,
            trace_samples: 1000,
            prefix_snapshot: false,
            display: crate::compute::simulate::SimReadsKind::Viewer,
            model_copy_bytes: 0,
        };
        let stored = load.with_prefix_snapshot(true);
        let trace = 1000 * super::trace_sample_bytes();
        for cells in [1_u64, 64, 1_000_000] {
            let grid = cells * super::dexel_cell_bytes();
            let without = load.estimate(cells);
            let with = stored.estimate(cells);
            assert_eq!(without.prefix_snapshot, 0);
            assert_eq!(with.prefix_snapshot, trace + grid);
            assert_eq!(with.at_rest(), without.at_rest() + trace + grid);
            assert_eq!(with.total(), without.total() + trace + grid);
        }
        // The split into the fixed part and the part per cell stays exact.
        assert_eq!(stored.fixed_bytes(), load.fixed_bytes() + trace);
        assert_eq!(
            stored.bytes_per_cell(),
            load.bytes_per_cell() + super::dexel_cell_bytes()
        );
        let need = SimulationNeed::over_largest(
            [&BoundingBox3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(100.0, 50.0, 10.0),
            }],
            0.5,
            load,
        );
        assert!(need.with_prefix_snapshot(true).load.prefix_snapshot);
        assert!(!need.with_prefix_snapshot(false).load.prefix_snapshot);
    }

    /// Row 48: a viewer run on a stock that is not at the world origin
    /// makes a moved copy of each deviation model, and the need books each
    /// copy one time, at every cell. A run at the origin makes no copy.
    #[test]
    fn the_need_books_each_moved_model_copy_row48() {
        use crate::compute::simulate::{SimReads, SimulationRequest};
        use std::sync::Arc;

        let models = [20.0, 30.0].map(|size| Arc::new(crate::mesh::make_test_flat(size)));
        let copies: u64 = models.iter().map(|m| super::triangle_mesh_bytes(m)).sum();
        assert!(copies > 0);
        let need = |x: f64, models: &[Arc<crate::mesh::TriangleMesh>]| {
            SimulationNeed::of_request(&SimulationRequest {
                groups: Vec::new(),
                stock_bbox: BoundingBox3 {
                    min: P3::new(x, 0.0, 0.0),
                    max: P3::new(x + 40.0, 40.0, 10.0),
                },
                stock_top_z: 10.0,
                resolution: 0.5,
                spindle_rpm: 18_000,
                rapid_feed_mm_min: 5_000.0,
                reads: SimReads::Viewer {
                    deviation_models: models.to_vec(),
                },
                kinematics: None,
            })
        };
        let (with, without) = (need(5.0, &models), need(5.0, &[]));
        assert_eq!(with.bytes(), without.bytes() + copies);
        assert_eq!(with.load.bytes_per_cell(), without.load.bytes_per_cell());
        assert_eq!(need(0.0, &models).bytes(), need(0.0, &[]).bytes());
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
