//! The one grid-cap source (B2 of `planning/memory_budget_2026-10-01/PLAN.md`).
//!
//! The simulation grid has NO cap (sim perf item A, 2026-12-10, operator
//! ruling O1). [`crate::stock::dexel::DexelGrid::from_bounds`] builds the
//! grid at the cell it is given, raised only to [`MIN_CELL_MM`]. The budget
//! preflight (`super::estimate::admit`) decides whether a simulation fits:
//! it refuses, or it raises the display stride. No code coarsens a
//! simulation grid.
//!
//! Three policy caps stay. Each protects a grid that is not the simulation
//! grid, and each is a stated debt (no derivation):
//!
//! - [`GridCapRole::AutoResolution`] is the target of the `Auto` resolution
//!   rule (`session/rest_stock.rs`). A change moves the cell of every `Auto`
//!   project, so the stock bits of each such job.
//! - [`GridCapRole::EntryReplay`] caps the transient prism that
//!   `dressup::OwnStockReplay` builds beside the session's own grids. Its
//!   reads are conservative, so a coarse cell costs air time, never a
//!   collision.
//! - [`GridCapRole::TransientGrid`] caps a transient grid of generation:
//!   the feed-optimisation stock (`session/compute.rs`) and the adaptive 3D
//!   planner stock (`adaptive3d/path.rs`). No estimate counts these grids,
//!   so without the cap a sheet job allocates them at full size.
//!
//! The values are the legacy values (8 M of `session/rest_stock.rs:63`,
//! 4 M of `dressup/mod.rs`, 16 M of `stock/dexel.rs` before B2), so every
//! caller of a policy cap gets bit-identical cell sizes. A configured
//! [`super::MemoryBudget`] does NOT change these caps.

/// The smallest cell size, in mm, a dexel grid accepts. A smaller or
/// non-positive request is raised to it, which avoids a division by zero.
pub const MIN_CELL_MM: f64 = 1e-6;

/// The `Auto` resolution cap: the legacy 8 M of `session/rest_stock.rs:63`.
/// Policy, no derivation.
const AUTO_RESOLUTION_CELLS: usize = 8_000_000;

/// The entry replay cap: the legacy 4 M of `dressup/mod.rs`
/// (`OwnStockReplay::MAX_CELLS`). Policy, no derivation.
const ENTRY_REPLAY_CELLS: usize = 4_000_000;

/// The transient generation grid cap: the legacy 16 M of `stock/dexel.rs`
/// (`DexelGrid::MAX_GRID_CELLS`, the old ceiling of every grid). Policy, no
/// derivation, and no estimate term.
const TRANSIENT_GRID_CELLS: usize = 16_000_000;

/// What a grid cap protects. The simulation grid has no role: the budget
/// preflight decides whether it fits. See the module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridCapRole {
    /// The target of the project `Auto` resolution rule.
    AutoResolution,
    /// The transient prism of the entry-descent replay.
    EntryReplay,
    /// A transient grid of generation (the feed-optimisation stock and the
    /// adaptive 3D planner stock).
    TransientGrid,
}

impl GridCapRole {
    /// The most columns a grid in this role may hold.
    #[must_use]
    pub const fn cell_cap(self) -> usize {
        match self {
            Self::AutoResolution => AUTO_RESOLUTION_CELLS,
            Self::EntryReplay => ENTRY_REPLAY_CELLS,
            Self::TransientGrid => TRANSIENT_GRID_CELLS,
        }
    }

    /// The cell a grid of this role uses over a `extent_u` x `extent_v`
    /// area: the request raised to [`MIN_CELL_MM`], then coarsened to
    /// [`cell_for_cap`] when its grid holds more than [`Self::cell_cap`]
    /// columns.
    ///
    /// For [`Self::TransientGrid`] this is the arithmetic of the legacy
    /// `DexelGrid::clamp_cell_size` (16 M), so a caller that passes the
    /// result to `from_bounds` gets the grid of before item A, bit for bit.
    #[must_use]
    pub fn capped_cell(self, cell_mm: f64, extent_u: f64, extent_v: f64) -> f64 {
        let floored = floor_cell(cell_mm);
        let cap = self.cell_cap();
        if grid_cells(extent_u, extent_v, floored) > cap {
            cell_for_cap(extent_u, extent_v, cap)
        } else {
            floored
        }
    }
}

/// The cell size, in mm, at which a `extent_u` x `extent_v` area holds
/// `cap_cells` square cells: `sqrt(area / cap_cells)`.
///
/// This is the one formula the caps use. It ignores the `+ 1` edge column
/// of [`grid_cells`], so a grid at this cell can hold slightly more than
/// `cap_cells` columns. That is the legacy behaviour of every caller, and
/// it stays.
#[must_use]
pub fn cell_for_cap(extent_u: f64, extent_v: f64, cap_cells: usize) -> f64 {
    ((extent_u * extent_v) / cap_cells as f64).sqrt()
}

/// The cell raised to [`MIN_CELL_MM`].
///
/// A NaN request stays NaN, as in the legacy `DexelGrid::clamp_cell_size`;
/// [`grid_cells`] then counts one column.
#[must_use]
pub fn floor_cell(cell_mm: f64) -> f64 {
    if cell_mm < MIN_CELL_MM {
        MIN_CELL_MM
    } else {
        cell_mm
    }
}

/// The number of columns a dexel grid holds over a `footprint_w` x
/// `footprint_d` footprint at `cell_mm`.
///
/// Same rounding as `DexelGrid::from_bounds` (`stock/dexel.rs`):
/// `cols = ceil(w / cell) + 1` and `rows = ceil(d / cell) + 1`, with the
/// cell raised to [`MIN_CELL_MM`] first. The product saturates instead of
/// wrapping. With no grid cap, this is also the count that `from_bounds`
/// allocates, so the estimator reads it directly.
#[must_use]
pub fn grid_cells(footprint_w: f64, footprint_d: f64, cell_mm: f64) -> usize {
    let cell = floor_cell(cell_mm);
    let cols = ((footprint_w / cell).ceil() as usize).saturating_add(1);
    let rows = ((footprint_d / cell).ceil() as usize).saturating_add(1);
    rows.saturating_mul(cols)
}
