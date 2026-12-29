//! Tri-dexel stock representation with tool stamping and toolpath simulation.
//!
//! Replaces the 2.5-D heightmap for volumetric material removal.  The Z-grid
//! is always present; X and Y grids are allocated lazily, at the first stamp
//! whose cut direction resolves to that axis.
//!
//! # The side grids are kernel capability with no shipped caller
//!
//! They are **not** "future work" — they exist, they stamp, and the kernel
//! unit tests in this module and in [`crate::stock::dexel_mesh`] exercise them
//! (`multi_grid_simulation_preserves_z_grid` is the one that pins the
//! Z-grid-preserving contract). What no longer reaches them is production, as
//! of 2026-08-22 (G-LATERALSCRUB).
//!
//! A lateral setup (`FaceUp::{Front,Back,Left,Right}`) is simulated entirely
//! in its own setup-local frame, where the tool axis *is* local Z. The global
//! playback stock was the only object that ever held a lateral
//! [`StockCutDirection`], and it now skips lateral groups outright instead of
//! stamping into a side grid: both producers of a lateral direction are
//! guarded (`compute::simulate`'s `lateral_playback`, and the viz worker's
//! `build_playback_data`, which hands a lateral group `FromTop` plus its own
//! frame), and every other stamp site passes `FromTop` literally.
//!
//! The rendering consequence, stated so nobody reads the code as live:
//! [`crate::stock::dexel_mesh::dexel_stock_to_mesh`]'s two side-grid append branches
//! are **dead in production**. They append OPEN per-segment heightmap surfaces
//! to the Z grid's closed marching-cubes solid with no boolean, so a cut drawn
//! there sits inside an intact block and is occluded by it — which is what
//! G-LATERALSCRUB measured (a groove that removed ~1553 mm3 changed the
//! playback solid by 0.0 mm3). The kernel is kept deliberately: reconciling
//! the three grids is the actual job for 3+2 / 5-axis work, and deleting the
//! grids would mean rebuilding them to do it.

mod band;
mod band_batch;
mod cut_direction;
mod front_query;
mod layer_query;
mod playback;
mod sample_coalesce;
mod simulation;
mod stamping;
pub mod stock_edit;
mod swept;
mod tile_mip;
mod whole_path;

pub use cut_direction::StockCutDirection;
pub(crate) use front_query::CONTACT_TOLERANCE_MM;
pub use layer_query::{LayerProbe, unread_rim_mm};
pub use playback::{PlaybackDispatch, PlaybackDispatchStats};
pub use simulation::{
    ChipThicknessStats, chip_thickness_stats, effective_chip_thickness_mm, peak_chip_thickness_mm,
};
/// The dexel engagement channel's two measurement floors. Re-exported from
/// the (private) stamping kernel because [`crate::stock::sim_measurability`] and its
/// consumers need to cite the numbers they abstain on.
pub use stamping::FRESH_MATERIAL_THRESHOLD_MM;
pub(crate) use stamping::{SUBSAMPLE_OFFSETS_FRAC, sub_sample_pitch_mm};
pub use whole_path::{StampDispatch, StampDispatchStats};

use stamping::{stamp_point_on_grid, stamp_segment_on_grid};

use crate::geo::{BoundingBox3, P3};
use crate::stock::dexel::{DexelAxis, DexelGrid, DexelSegment, SubSampleTop, ray_top};
use crate::stock::material_slot::MaterialSlotTable;
use crate::stock::radial_profile::RadialProfileLUT;

/// What one [`TriDexelStock::apply_drill_op`] call actually removed.
///
/// Exists because the analytic drill kernel has three ways to remove nothing
/// while returning normally — an off-grid hole centre, a zero-diameter tool,
/// and a drill axis this kernel cannot represent — and G-DRILLFLIP showed
/// that "the stock looks unchanged" is a symptom a person has to be watching
/// the viewport to catch. A test can assert `holes_carved` instead, which is
/// the non-vacuity handle the fix's own sentries use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrillRemovalReport {
    /// Holes whose centre landed on the grid and whose footprint was walked.
    pub holes_carved: usize,
    /// Holes whose XY centre fell outside the grid entirely.
    pub holes_off_grid: usize,
    /// The drill axis was not this grid's Z axis (a lateral `FaceUp`), so
    /// nothing was removed. See `apply_drill_op`'s "Lateral setups abstain".
    pub unrepresentable_axis: bool,
}

/// Whose wood can stand at a place of a cell ([`TriDexelStock::wood_place`]).
enum WoodPlace {
    /// The whole place is in the block: the wood of the cell stands there.
    Block,
    /// A part of the place is outside the block, in a cell with added
    /// material up to this Z.
    Added(f64),
    /// A part of the place is outside the block, and the cell has no added
    /// material.
    Outside,
}

/// The wood in the exact footprint of a tool, and whether its height is
/// known ([`TriDexelStock::wood_in_footprint`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FootprintWood {
    /// No sub-sample in the footprint holds wood over the cutter.
    None,
    /// Wood can stand over the cutter, but the cell gives only an upper
    /// limit for its height at the sub-sample.
    Unknown,
    /// Wood of a known height stands over the cutter.
    Known,
}

// ── TriDexelStock ───────────────────────────────────────────────────────

/// Volumetric stock representation using three orthogonal dexel grids.
///
/// For the common top/bottom workflow only the Z-grid is needed.
pub struct TriDexelStock {
    pub z_grid: DexelGrid,
    pub x_grid: Option<DexelGrid>,
    pub y_grid: Option<DexelGrid>,
    pub stock_bbox: BoundingBox3,
    /// G-BOARDRAPID: the bottom (Z) of the stock block. It is the bottom of
    /// `stock_bbox`, but a planner grid can start at another Z
    /// ([`Self::with_block_bottom`]). [`Self::rapid_limit_z`] reads it.
    pub(crate) block_bottom_z: f64,
    /// How the metric simulator schedules its stamp kernel (`PERF_REVIEW.md`
    /// S3). A **schedule only** — every shape produces bit-identical grids,
    /// samples and metrics, so this is safe to set from a bench harness or a
    /// determinism sentry. Defaults to [`StampDispatch::Auto`].
    pub stamp_dispatch: StampDispatch,
    /// What the last metric simulation's whole-toolpath dispatcher did.
    /// Diagnostics for the wave-4 non-vacuity sentries; reset at the start of
    /// every `simulate_toolpath_with_lut_metrics_cancel` and left all-zero when
    /// that run used per-stamp dispatch.
    pub last_stamp_dispatch: StampDispatchStats,
    /// How the **non-metric playback** replay schedules its stamp kernel
    /// (SIM w6). A schedule only — both shapes produce bit-identical grids, and
    /// that matters more here than on the metric side: this is the kernel that
    /// builds `global_stock`.
    ///
    /// **Corrected 2026-08-22:** this sentence used to end "which
    /// `StockSource::FromRemainingStock` generation reads". It does not.
    /// Rest generation reads `SimulationResult::prior_stocks`, and those
    /// snapshots are clones of the **per-setup local** `group_stock`
    /// (`compute/simulate.rs:917`, consumed at `session/compute.rs:1434`).
    /// `global_stock` feeds checkpoints, playback and the S5 prefix memo, and
    /// nothing else. The old wording made this schedule look like it had
    /// generation consequences it does not have — and it was cited as
    /// evidence in a defect write-up before anyone checked it.
    ///
    /// **Narrowed the same day (G-LATERALSCRUB):** and it no longer carries
    /// *every* group. A group whose tool axis is a global X or Y dexel axis is
    /// skipped here entirely — its checkpoint publishes the setup-local stock
    /// plus the transform that frames it — so this schedule governs Z-axis
    /// groups only, which is every group that ever produced a playback cut an
    /// operator could see. Defaults to [`PlaybackDispatch::Auto`].
    pub playback_dispatch: PlaybackDispatch,
    /// What the last non-metric replay's dispatcher did. Diagnostics for the
    /// w6 non-vacuity sentries; reset at the start of every
    /// `simulate_toolpath_with_lut_cancel` and left all-zero when that run was
    /// serial.
    pub last_playback_dispatch: PlaybackDispatchStats,
    /// S1: slot -> material for the added materials. Slot 0 is the stock's
    /// own material (`StockConfig.material`) and is not in the table. Each
    /// segment's [`crate::stock::dexel::DexelSegment::material`] indexes it.
    pub materials: MaterialSlotTable,
}

impl Clone for TriDexelStock {
    fn clone(&self) -> Self {
        Self {
            z_grid: self.z_grid.clone(),
            x_grid: self.x_grid.clone(),
            y_grid: self.y_grid.clone(),
            stock_bbox: self.stock_bbox,
            block_bottom_z: self.block_bottom_z,
            stamp_dispatch: self.stamp_dispatch,
            last_stamp_dispatch: self.last_stamp_dispatch,
            playback_dispatch: self.playback_dispatch,
            last_playback_dispatch: self.last_playback_dispatch,
            materials: self.materials.clone(),
        }
    }
}

impl TriDexelStock {
    /// Create a stock from a bounding box (Z-grid only).
    pub fn from_bounds(bbox: &BoundingBox3, cell_size: f64) -> Self {
        Self {
            z_grid: DexelGrid::z_grid_from_bounds(bbox, cell_size),
            x_grid: None,
            y_grid: None,
            stock_bbox: *bbox,
            block_bottom_z: bbox.min.z,
            stamp_dispatch: StampDispatch::default(),
            last_stamp_dispatch: StampDispatchStats::default(),
            playback_dispatch: PlaybackDispatch::default(),
            last_playback_dispatch: PlaybackDispatchStats::default(),
            materials: MaterialSlotTable::default(),
        }
    }

    /// Create from explicit stock dimensions (matches `Heightmap::from_stock`).
    pub fn from_stock(
        x_min: f64,
        y_min: f64,
        x_max: f64,
        y_max: f64,
        z_min: f64,
        z_max: f64,
        cell_size: f64,
    ) -> Self {
        let bbox = BoundingBox3 {
            min: P3::new(x_min, y_min, z_min),
            max: P3::new(x_max, y_max, z_max),
        };
        Self::from_bounds(&bbox, cell_size)
    }

    /// G-BOARDRAPID: the same stock, for a block that ends at `z`. The 3D
    /// Rough planner builds its grid from the model, which can go below the
    /// block; it states the block bottom here.
    #[must_use]
    pub(crate) fn with_block_bottom(mut self, z: f64) -> Self {
        self.block_bottom_z = z;
        self
    }

    /// G-BOARDFEED: the same stock, with board beside the block. The columns
    /// of the Z grid outside `cols` x `rows` hold no block: they are full up
    /// to the block bottom `z` and no higher. The space below the bottom is
    /// unknown until a cut of the op opens it, so it reads as wood.
    #[must_use]
    pub(crate) fn with_board_beside(
        mut self,
        cols: &std::ops::Range<usize>,
        rows: &std::ops::Range<usize>,
        z: f64,
    ) -> Self {
        for row in 0..self.z_grid.rows {
            for col in 0..self.z_grid.cols {
                if !(rows.contains(&row) && cols.contains(&col)) {
                    self.clear_above_at(row, col, z as f32);
                }
            }
        }
        self.with_block_bottom(z)
    }

    /// Clone the stock state for checkpointing.
    pub fn checkpoint(&self) -> Self {
        self.clone()
    }

    // ── Lazy grid initialization ────────────────────────────────────────

    /// Ensure the grid for `direction` exists, creating it lazily if needed.
    /// Returns a mutable reference to the appropriate grid.
    fn ensure_grid(&mut self, direction: StockCutDirection) -> &mut DexelGrid {
        let bbox = self.stock_bbox;
        let cell_size = self.z_grid.cell_size;
        match direction.grid_axis() {
            DexelAxis::Z => &mut self.z_grid,
            DexelAxis::Y => self
                .y_grid
                .get_or_insert_with(|| DexelGrid::y_grid_from_bounds(&bbox, cell_size)),
            DexelAxis::X => self
                .x_grid
                .get_or_insert_with(|| DexelGrid::x_grid_from_bounds(&bbox, cell_size)),
        }
    }

    // ── Single-position stamp ───────────────────────────────────────────

    /// Stamp a tool at a 3-D position into the grid determined by `direction`.
    ///
    /// The position `(cx, cy, tip_z)` is in global stock coordinates.
    /// For Z-grid (FromTop/FromBottom): the tool footprint is in XY, ray depth is Z.
    /// For Y-grid (FromFront/FromBack): footprint in XZ, depth is Y.
    /// For X-grid (FromLeft/FromRight): footprint in YZ, depth is X.
    pub fn stamp_tool_at(
        &mut self,
        lut: &RadialProfileLUT,
        radius: f64,
        cx: f64,
        cy: f64,
        tip_z: f64,
        direction: StockCutDirection,
    ) {
        let (cu, cv, cd) = direction.decompose(cx, cy, tip_z);
        let from_high = direction.cuts_from_high_side();
        let grid = self.ensure_grid(direction);
        // A single stamp is not part of a replay: it blends on its own
        // (G-SIMSCAN F4, `stamping::cut_cell`).
        grid.end_toolpath();
        stamp_point_on_grid(grid, lut, radius, cu, cv, cd, from_high, None);
    }

    // ── Swept linear segment ────────────────────────────────────────────

    /// Stamp the tool along a linear segment from `start` to `end`.
    ///
    /// Uses closest-point-on-segment to find the cutter height at each cell,
    /// matching the existing heightmap `stamp_linear_segment_lut`.
    pub fn stamp_linear_segment(
        &mut self,
        lut: &RadialProfileLUT,
        radius: f64,
        start: P3,
        end: P3,
        direction: StockCutDirection,
    ) {
        // A single stamp is not part of a replay (G-SIMSCAN F4).
        self.ensure_grid(direction).end_toolpath();
        self.stamp_linear_segment_with_mip(lut, radius, start, end, direction, &mut None);
    }

    /// Start the sub-sample record of a planned cut on the Z grid (row 44).
    ///
    /// The planner of a 3D rough stamps each move that ships with
    /// [`Self::stamp_planned_segment`]. The record joins these stamps as the
    /// simulation joins the moves of one toolpath: a cell that the tool cuts
    /// only in part keeps the lowest cut of each sub-sample, for any count of
    /// moves. The record reads the tops at this call, so change the stock in
    /// another way only before it. A clone of the stock has no record.
    pub(crate) fn begin_planned_cut(&mut self) {
        self.z_grid
            .begin_toolpath(StockCutDirection::FromTop.cuts_from_high_side());
    }

    /// End the record of [`Self::begin_planned_cut`] and release its memory.
    pub(crate) fn end_planned_cut(&mut self) {
        self.z_grid.end_toolpath();
    }

    /// Stamp one planned move from above, and keep the record of
    /// [`Self::begin_planned_cut`]. With `start == end` it stamps one point.
    /// With no record it blends alone, as [`Self::stamp_linear_segment`].
    pub(crate) fn stamp_planned_segment(
        &mut self,
        lut: &RadialProfileLUT,
        radius: f64,
        start: P3,
        end: P3,
    ) {
        self.stamp_linear_segment_with_mip(
            lut,
            radius,
            start,
            end,
            StockCutDirection::FromTop,
            &mut None,
        );
    }

    /// [`Self::stamp_linear_segment`] with the S2 air-skip mip threaded in.
    ///
    /// Private because the mip is an optimisation artefact with a lifetime tied
    /// to one replay of one toolpath, not part of the stock's public surface.
    /// The public entry point passes `None` and behaves exactly as before.
    fn stamp_linear_segment_with_mip(
        &mut self,
        lut: &RadialProfileLUT,
        radius: f64,
        start: P3,
        end: P3,
        direction: StockCutDirection,
        mip: &mut Option<tile_mip::TileMaxTop>,
    ) {
        let s = direction.decompose(start.x, start.y, start.z);
        let e = direction.decompose(end.x, end.y, end.z);
        let from_high = direction.cuts_from_high_side();
        let grid = self.ensure_grid(direction);
        stamp_segment_on_grid(grid, lut, radius, s, e, from_high, mip.as_mut());
    }

    /// Sum of material top-Z values in a circular window around (cx, cy).
    ///
    /// Iterates all Z-grid cells within `radius` of (cx, cy) and sums their
    /// top-Z values (or 0.0 if the ray is empty). This is the tri-dexel
    /// equivalent of adaptive3d's `local_material_sum()` which sums heightmap
    /// cell values in a local radius for engagement tracking.
    pub fn local_material_sum(&self, cx: f64, cy: f64, radius: f64) -> f64 {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        let r_cells = (radius / cs).ceil() as isize;

        // Convert world (cx, cy) to grid cell
        let center_col = ((cx - grid.origin_u) / cs).round() as isize;
        let center_row = ((cy - grid.origin_v) / cs).round() as isize;

        // Same clamp defect as the stamp kernels (see `clamped_cell_bbox`): a
        // disc entirely LEFT of or BELOW the grid gave a negative `center + r`
        // that `as usize` wrapped and `.min` then clamped to the last cell, so
        // the walk covered the whole grid instead of nothing. The distance test
        // rejected every cell, so the sum was right and the work was not.
        let Some((col_min, col_max, row_min, row_max)) = stamping::clamped_cell_bbox(
            center_col - r_cells,
            center_col + r_cells,
            center_row - r_cells,
            center_row + r_cells,
            grid.cols,
            grid.rows,
        ) else {
            return 0.0;
        };

        let r_sq = radius * radius;
        let mut sum = 0.0;

        for row in row_min..=row_max {
            let cell_y = grid.origin_v + row as f64 * cs;
            let dy = cell_y - cy;
            let dy_sq = dy * dy;
            if dy_sq > r_sq {
                continue;
            }
            for col in col_min..=col_max {
                let cell_x = grid.origin_u + col as f64 * cs;
                let dx = cell_x - cx;
                let dist_sq = dx * dx + dy_sq;
                if dist_sq > r_sq {
                    continue;
                }
                if let Some(top) = grid.top_z_at(row, col) {
                    sum += top as f64;
                }
            }
        }
        sum
    }

    /// The covered part (0 to 1) of a square cell of side `cs` by a disc of
    /// squared radius `r_sq`, where `(du, dv)` is the cell centre less the
    /// disc centre. It is the coverage of a point stamp
    /// (`stamping::point_cell_coverage`), for a planner rule that must
    /// predict what one stamp removes from a cell (adaptive3d `one_pass`).
    #[must_use]
    pub(crate) fn disc_cell_coverage(du: f64, dv: f64, r_sq: f64, cs: f64) -> f64 {
        f64::from(crate::stock::dexel::cover_fraction(
            stamping::point_cell_coverage(du, dv, r_sq, cs),
        ))
    }

    /// Whether a disc of squared radius `r_sq` holds the centre of a square
    /// cell of side `cs` with room to spare
    /// (`stamping::point_holds_cell_core`: the four sub-samples of the stamp
    /// nearest the centre are inside). `(du, dv)` is the cell centre less
    /// the disc centre. For a planner rule that follows the stock at the
    /// cell centres (adaptive3d `level_contour::StripTops`).
    #[must_use]
    pub(crate) fn disc_holds_cell_core(du: f64, dv: f64, r_sq: f64, cs: f64) -> bool {
        stamping::point_holds_cell_core(du, dv, r_sq, cs)
    }

    /// The rounding margin (mm) of [`Self::rapid_limit_z`]: a tip this near
    /// the stock bottom is at the bottom. The same-plane margin of an entry
    /// descent (`entry_descent::rapid_to_entry_top`).
    const BOTTOM_PLANE_MARGIN_MM: f64 = 1e-6;

    /// G-BOARDRAPID: the level that holds the rapid of a descent at
    /// `(cx, cy)` to `end_z`, for a tool of `radius`: the stock bottom, or
    /// `f64::NEG_INFINITY` (no limit).
    ///
    /// The law: the space below the stock bottom is unknown until THIS op
    /// cuts it. The board can stand there. No reader calls unknown space air,
    /// and no stage puts a rapid in it. A tip at the exact bottom is not
    /// below it.
    ///
    /// The proof that the op cut the space is wood of this grid below the
    /// block ([`Self::own_cut_below_bottom`]): only the grid of a fresh op
    /// goes there, where it holds wood in the place of the board. With the
    /// proof there is no limit, and the material top of the reader holds the
    /// rapid, as at each other place.
    ///
    /// This is the one owner of the law. A reader takes the `max` of this
    /// level and its material top, and adds its own clearance.
    #[must_use]
    pub fn rapid_limit_z(&self, cx: f64, cy: f64, radius: f64, end_z: f64) -> f64 {
        if end_z < self.block_bottom_z - Self::BOTTOM_PLANE_MARGIN_MM
            && !self.own_cut_below_bottom(cx, cy, radius)
        {
            self.block_bottom_z
        } else {
            f64::NEG_INFINITY
        }
    }

    /// G-BOARDRAPID: did a tool cut every column under the full disc down
    /// below the block bottom, with wood of the grid left under the cut?
    ///
    /// Three things are no proof, and one such cell in the disc is enough
    /// for `false`:
    ///
    /// * a place off the grid;
    /// * a column that no stamp lowered
    ///   ([`crate::stock::dexel::DexelGrid::machined`]): a border clear of a
    ///   planner and an analytic drill hole are no record of a cut;
    /// * a column with no wood below the block. An empty one is a through
    ///   opening of a grid that ends at the block (each prior stock). Its
    ///   stored top can be below the bottom, so the ray is read too.
    fn own_cut_below_bottom(&self, cx: f64, cy: f64, radius: f64) -> bool {
        let grid = &self.z_grid;
        self.every_cell_under_disc(cx, cy, radius, |row, col| {
            grid.machined_at(row, col)
                && f64::from(grid.conservative_top_at(row, col)) < self.block_bottom_z
                && grid
                    .top_z_at(row, col)
                    .is_some_and(|top| f64::from(top) < self.block_bottom_z)
        })
    }

    /// Highest material top over all Z-grid cells intersecting the disc of
    /// `radius` around `(cx, cy)` (world frame). Mirrors the collision
    /// checker's view: a tool descending at this XY can touch material in
    /// any column within its radius. `None` when no intersecting column
    /// holds material.
    ///
    /// Same cell-walk and distance convention as [`Self::local_material_sum`]
    /// (max instead of sum) — see that method's comment for the shared
    /// tri-dexel-vs-heightmap correspondence.
    pub fn max_top_z_in_disc(&self, cx: f64, cy: f64, radius: f64) -> Option<f64> {
        let mut max_top: Option<f64> = None;
        self.for_each_top_in_disc(cx, cy, radius, |_, _, top| {
            max_top = Some(max_top.map_or(top, |m: f64| m.max(top)));
        });
        max_top
    }

    /// Visit each Z-grid cell whose centre is inside the disc of `radius`
    /// around `(cx, cy)` (world frame) and that holds material: `visit`
    /// gets the cell centre `(x, y)` and the material top. The cell walk of
    /// [`Self::max_top_z_in_disc`], which is this walk with a max.
    pub fn for_each_top_in_disc(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        mut visit: impl FnMut(f64, f64, f64),
    ) {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        let r_cells = (radius / cs).ceil() as isize;

        // Convert world (cx, cy) to grid cell
        let center_col = ((cx - grid.origin_u) / cs).round() as isize;
        let center_row = ((cy - grid.origin_v) / cs).round() as isize;

        // See `local_material_sum` — the same wrapping clamp, same fix.
        let Some((col_min, col_max, row_min, row_max)) = stamping::clamped_cell_bbox(
            center_col - r_cells,
            center_col + r_cells,
            center_row - r_cells,
            center_row + r_cells,
            grid.cols,
            grid.rows,
        ) else {
            return;
        };

        let r_sq = radius * radius;
        for row in row_min..=row_max {
            let cell_y = grid.origin_v + row as f64 * cs;
            let dy = cell_y - cy;
            let dy_sq = dy * dy;
            if dy_sq > r_sq {
                continue;
            }
            for col in col_min..=col_max {
                let cell_x = grid.origin_u + col as f64 * cs;
                let dx = cell_x - cx;
                let dist_sq = dx * dx + dy_sq;
                if dist_sq > r_sq {
                    continue;
                }
                if let Some(top) = grid.top_z_at(row, col) {
                    visit(cell_x, cell_y, f64::from(top));
                }
            }
        }
    }

    /// **The reading a clearance ceiling must use.** Highest Z at which
    /// material may stand anywhere under a disc of `radius` around
    /// `(cx, cy)` — see [`crate::stock::dexel::DexelGrid::conservative_top`].
    ///
    /// Differs from [`Self::max_top_z_in_disc`] in both of the ways that
    /// made descent planning resolution-dependent (A/M10):
    ///
    /// 1. it reads the sliver-safe bound rather than the cell-centre column,
    ///    so a rib narrower than one cell cannot be blended out of sight;
    /// 2. it visits every cell whose SQUARE overlaps the disc, not every
    ///    cell whose CENTRE lies inside it — a cell half under the tool
    ///    still holds material under the tool.
    ///
    /// Returns `None` only when the disc lies entirely outside the grid, in
    /// which case the caller has no stock information here and should fall
    /// back to the analytic fresh-stock top.
    pub fn max_conservative_top_z_in_disc(&self, cx: f64, cy: f64, radius: f64) -> Option<f64> {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        // Half a cell of dilation turns "centre inside the disc" into
        // "square overlaps the disc"; the `ceil` then rounds out to whole
        // cells. Both are deliberate over-reach — this query may only ever
        // err high.
        let reach = radius + cs * 0.5;
        let r_cells = (reach / cs).ceil() as isize;

        let center_col = ((cx - grid.origin_u) / cs).round() as isize;
        let center_row = ((cy - grid.origin_v) / cs).round() as isize;

        // This one already had the off-grid guard the other two lacked; it now
        // shares their helper so there is one place the clamp is written.
        let (col_min, col_max, row_min, row_max) = stamping::clamped_cell_bbox(
            center_col - r_cells,
            center_col + r_cells,
            center_row - r_cells,
            center_row + r_cells,
            grid.cols,
            grid.rows,
        )?;

        let reach_sq = reach * reach;
        let mut max_top: Option<f64> = None;

        for row in row_min..=row_max {
            let cell_y = grid.origin_v + row as f64 * cs;
            let dy = cell_y - cy;
            let dy_sq = dy * dy;
            if dy_sq > reach_sq {
                continue;
            }
            for col in col_min..=col_max {
                let cell_x = grid.origin_u + col as f64 * cs;
                let dx = cell_x - cx;
                if dx * dx + dy_sq > reach_sq {
                    continue;
                }
                let top = f64::from(grid.conservative_top_at(row, col));
                max_top = Some(max_top.map_or(top, |m: f64| m.max(top)));
            }
        }
        max_top
    }

    /// G-LIVELINK: is every Z-grid column under a disc of `radius` around
    /// `(cx, cy)` machined ([`crate::stock::dexel::DexelGrid::machined`])?
    ///
    /// It reads the cell set of [`Self::max_conservative_top_z_in_disc`]:
    /// every cell whose square overlaps the disc. That set holds each cell
    /// that [`Self::max_clearance_tip_z_for_profile`] reads. The answer is
    /// `false` when a part of the disc is off the grid: the grid holds no
    /// record there.
    #[must_use]
    pub fn machined_under_disc(&self, cx: f64, cy: f64, radius: f64) -> bool {
        self.every_cell_under_disc(cx, cy, radius, |row, col| self.z_grid.machined_at(row, col))
    }

    /// Does `holds(row, col)` hold for every Z-grid cell whose square
    /// overlaps the disc of `radius` around `(cx, cy)`? `false` when a part
    /// of the disc is off the grid.
    fn every_cell_under_disc(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        holds: impl Fn(usize, usize) -> bool,
    ) -> bool {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        let reach = radius + cs * 0.5;
        let r_cells = (reach / cs).ceil() as isize;
        let center_col = ((cx - grid.origin_u) / cs).round() as isize;
        let center_row = ((cy - grid.origin_v) / cs).round() as isize;
        let (col_lo, col_hi) = (center_col - r_cells, center_col + r_cells);
        let (row_lo, row_hi) = (center_row - r_cells, center_row + r_cells);
        if col_lo < 0 || row_lo < 0 || col_hi >= grid.cols as isize || row_hi >= grid.rows as isize
        {
            return false;
        }
        let reach_sq = reach * reach;
        for row in row_lo..=row_hi {
            let dy = grid.origin_v + row as f64 * cs - cy;
            let dy_sq = dy * dy;
            if dy_sq > reach_sq {
                continue;
            }
            for col in col_lo..=col_hi {
                let dx = grid.origin_u + col as f64 * cs - cx;
                if dx * dx + dy_sq > reach_sq {
                    continue;
                }
                if !holds(row as usize, col as usize) {
                    return false;
                }
            }
        }
        true
    }

    /// G-LIVELINK: copy the Z-grid cells of the inclusive window
    /// (`rows`, `cols`) from `src` into this stock. `src` must have the
    /// grid of this stock (this stock is a clone of it); with another grid
    /// the call copies nothing and returns `false`.
    pub(crate) fn restore_z_window_from(
        &mut self,
        src: &Self,
        rows: std::ops::RangeInclusive<usize>,
        cols: std::ops::RangeInclusive<usize>,
    ) -> bool {
        let (dst, src) = (&mut self.z_grid, &src.z_grid);
        if dst.rows != src.rows || dst.cols != src.cols || dst.rows == 0 || dst.cols == 0 {
            return false;
        }
        let row_hi = (*rows.end()).min(dst.rows - 1);
        let col_hi = (*cols.end()).min(dst.cols - 1);
        let col_lo = *cols.start();
        if col_lo > col_hi {
            return true;
        }
        for row in *rows.start()..=row_hi {
            let span = row * dst.cols + col_lo..=row * dst.cols + col_hi;
            dst.copy_rays_from(src, *span.start()..*span.end() + 1);
            if let (Some(d), Some(s)) = (
                dst.conservative_top.get_mut(span.clone()),
                src.conservative_top.get(span.clone()),
            ) {
                d.copy_from_slice(s);
            }
            if let (Some(d), Some(s)) = (dst.machined.get_mut(span.clone()), src.machined.get(span))
            {
                d.copy_from_slice(s);
            }
        }
        true
    }

    /// **Profile-aware clearance.** Lowest tool TIP Z at `(cx, cy)` from which
    /// nothing standing under the cutter can touch it — the reading a
    /// clearance ceiling should use once the tool's SHAPE is known.
    ///
    /// [`Self::max_conservative_top_z_in_disc`] answers the same question for
    /// a flat cylinder of `radius`: it takes the highest material anywhere in
    /// the disc and requires the tip to clear THAT. That is exact for a flat
    /// endmill and wrong for every other profile, because past its tip the
    /// cutter RISES: material at lateral offset `r` can only strike it if it
    /// stands higher than `height_at_radius(r)` above the tip. So the honest
    /// rule is
    ///
    /// ```text
    /// tip_z >= max over r in [0, radius] of
    ///            [ material_top_at(r) - height_at_radius(r) ]
    /// ```
    ///
    /// which this evaluates cell by cell over exactly the cells
    /// [`Self::max_conservative_top_z_in_disc`] visits.
    ///
    /// # Safety anchor
    ///
    /// For a FLAT endmill `height_at_radius(r) == Some(0.0)` for every `r`
    /// inside its envelope, so every visited cell contributes `cell_top - 0`
    /// and the result is **byte-identical** to
    /// [`Self::max_conservative_top_z_in_disc`] at the same radius. The
    /// generalisation can only ever LOWER the required tip Z, and only where
    /// the tool genuinely rises above its own tip. It is pinned by
    /// `tests/profile_link_ceiling.rs::flat_endmill_profile_ceiling_is_byte_identical`.
    ///
    /// # Cells past the shaft
    ///
    /// `height_at_radius` returns `None` when `r` exceeds the whole envelope
    /// — that radius has no cutter over it at all, so nothing there can
    /// contact, and the cell is SKIPPED rather than clamped. With the search
    /// bound at the envelope radius this can only ever reach the half-cell
    /// dilation ring.
    ///
    /// # Conservatism
    ///
    /// Two deliberate over-reaches are carried through unchanged from
    /// [`Self::max_conservative_top_z_in_disc`]: the sliver-safe
    /// `conservative_top` reading, and the half-cell dilation of the disc.
    /// A third is added here: a cell's material may stand anywhere inside its
    /// square, so the closest it can be to the tool axis is the cell-centre
    /// distance minus the cell's HALF-DIAGONAL. Evaluating the profile at
    /// that lower bound picks the smallest tool height the cell could see,
    /// and therefore the largest lift. This query may only ever err high.
    ///
    /// Returns `None` under exactly the same conditions as
    /// [`Self::max_conservative_top_z_in_disc`] (disc entirely off-grid), plus
    /// the degenerate case where every visited cell lay past the envelope. The
    /// caller then has no usable stock information and should fall back to the
    /// analytic fresh-stock top.
    pub fn max_clearance_tip_z_for_profile(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        cutter: &dyn crate::tool::MillingCutter,
    ) -> Option<f64> {
        self.clearance_scan(cx, cy, radius, cutter, None)
            .map(|(_, high)| high)
    }

    /// **Two-sided clearance** at `(cx, cy)` for the live rapid check
    /// (G-RAPIDPLUNGETOL): `(low, high)`.
    ///
    /// `high` is [`Self::max_clearance_tip_z_for_profile`], byte for byte —
    /// the same cells, the same arithmetic, the same `None`. It errs HIGH.
    ///
    /// `low` errs LOW. It reads only the cells whose WHOLE square lies inside
    /// the footprint — centre distance `d` plus the half-diagonal at or under
    /// `min(radius, lut radius)` — and charges each one its centre ray's
    /// `ray_top` against the tool height at the square's far corner,
    /// `h_lut(d + half_diagonal)`. `ray_top` is an area-weighted mean over the
    /// cell (`ray_blend_above`), and a mean is at most the maximum, so material
    /// stands at `ray_top` or higher somewhere in the square; every point of
    /// the square is inside the footprint and at most `d + half_diagonal`
    /// from the axis, where the cutter is at most `h_lut(d + half_diagonal)`
    /// above its tip. A tip below `low` is therefore below material under the
    /// footprint — up to the coverage-union residue the plan names (several
    /// partial stamps clearing one cell leave its mean above the truth).
    ///
    /// `lut` must be the table the stamps were cut with, so a cell a stamp
    /// left at `z' + h_lut(d')` and re-entered on the same axis reads at most
    /// `z'` (the table is non-decreasing in radius). `low` is `None` when no
    /// inside cell holds material.
    ///
    /// A square that reaches past the block counts for its added material
    /// only (row 23, `wood_place`). `ray_top` is the mean over the whole
    /// square. A cut along the edge takes the part in the block and leaves
    /// the part outside it, so the mean then shows wood that is not there.
    /// The footprint read (`wood_in_footprint`) decides these cells.
    ///
    /// Returns `None` exactly when [`Self::max_clearance_tip_z_for_profile`]
    /// does.
    pub fn clearance_bounds_for_profile(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        cutter: &dyn crate::tool::MillingCutter,
        lut: &RadialProfileLUT,
    ) -> Option<(Option<f64>, f64)> {
        self.clearance_scan(cx, cy, radius, cutter, Some(lut))
    }

    /// The ONE cell loop behind [`Self::max_clearance_tip_z_for_profile`]
    /// (`high`) and [`Self::clearance_bounds_for_profile`] (`low`, only when a
    /// `lut` is given). `high` never reads `lut`, so both callers get the
    /// same `high`.
    fn clearance_scan(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        cutter: &dyn crate::tool::MillingCutter,
        lut: Option<&RadialProfileLUT>,
    ) -> Option<(Option<f64>, f64)> {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        // Same dilation, same `ceil`, same cell set as the flat-disc query —
        // the profile decides WITHIN the disc, it does not resize it.
        let reach = radius + cs * 0.5;
        let r_cells = (reach / cs).ceil() as isize;

        let center_col = ((cx - grid.origin_u) / cs).round() as isize;
        let center_row = ((cy - grid.origin_v) / cs).round() as isize;

        let (col_min, col_max, row_min, row_max) = stamping::clamped_cell_bbox(
            center_col - r_cells,
            center_col + r_cells,
            center_row - r_cells,
            center_row + r_cells,
            grid.cols,
            grid.rows,
        )?;

        let reach_sq = reach * reach;
        // Half the diagonal of one cell: how far inside its own square a
        // cell's material may sit toward the tool axis.
        let half_diag = cs * std::f64::consts::FRAC_1_SQRT_2;
        // `low` reads a cell only when its far corner is inside both the probe
        // radius and the table the stamps were cut with.
        let inner_r = lut.map(|lut| radius.min(lut.radius_sq().sqrt()));
        let mut max_tip_z: Option<f64> = None;
        let mut low: Option<f64> = None;

        for row in row_min..=row_max {
            let cell_y = grid.origin_v + row as f64 * cs;
            let dy = cell_y - cy;
            let dy_sq = dy * dy;
            if dy_sq > reach_sq {
                continue;
            }
            for col in col_min..=col_max {
                let cell_x = grid.origin_u + col as f64 * cs;
                let dx = cell_x - cx;
                let dist_sq = dx * dx + dy_sq;
                if dist_sq > reach_sq {
                    continue;
                }
                let dist = dist_sq.sqrt();
                if let (Some(lut), Some(inner_r)) = (lut, inner_r) {
                    let far = dist + half_diag;
                    if far <= inner_r
                        && let Some(ray) = grid.ray_at(row * grid.cols + col)
                        && let Some(top) = ray_top(ray).map(f64::from)
                        && let Some(h) = lut.height_at_dist_sq((far * far).min(lut.radius_sq()))
                        // Only a cell that raises `low` asks for its place.
                        && low.is_none_or(|m| top - h > m)
                        && let Some(top) = match self.wood_place(ray, cell_x, cell_y, 0.5 * cs) {
                            WoodPlace::Block => Some(top),
                            WoodPlace::Added(added) => Some(top.min(added)),
                            WoodPlace::Outside => None,
                        }
                    {
                        let floor = top - h;
                        low = Some(low.map_or(floor, |m: f64| m.max(floor)));
                    }
                }
                let r_near = (dist - half_diag).max(0.0);
                // `None` = past the whole envelope: no cutter over this cell,
                // so nothing in it can contact. Skip, never clamp.
                let Some(h) = cutter.height_at_radius(r_near) else {
                    continue;
                };
                let top = f64::from(grid.conservative_top_at(row, col));
                let need = top - h;
                max_tip_z = Some(max_tip_z.map_or(need, |m: f64| m.max(need)));
            }
        }
        max_tip_z.map(|high| (low, high))
    }

    /// **Whose wood can stand here?** The one owner of the block extent for
    /// the rapid check: the low channel asks for a cell square, the footprint
    /// read asks for a sub-sample (`half` = 0).
    ///
    /// The cell centres start on the block edge, so the edge cells of a whole
    /// ray reach past the block. The square of half side `half` at `(x, y)`
    /// is in the block when no part of it is past the edge, with the float
    /// slack. A square across the edge is not (see
    /// [`Self::clearance_bounds_for_profile`]). `ray` is the ray of the cell
    /// that holds the square.
    fn wood_place(&self, ray: &[DexelSegment], x: f64, y: f64, half: f64) -> WoodPlace {
        let block = &self.stock_bbox;
        let holds = |at: f64, min: f64, max: f64| {
            let half = half - crate::stock::collision::low_channel_epsilon_mm(at);
            at - half >= min && at + half <= max
        };
        if holds(x, block.min.x, block.max.x) && holds(y, block.min.y, block.max.y) {
            return WoodPlace::Block;
        }
        // The grid is as wide as the first block, but its edge cells can
        // hold added material past the block.
        ray.iter()
            .rfind(|s| !s.material.is_stock())
            .map_or(WoodPlace::Outside, |s| WoodPlace::Added(f64::from(s.exit)))
    }

    /// **Does wood stand in the exact footprint of the tool?** The verdict of
    /// the live rapid check on a sample that its high channel opened (row 5d,
    /// G-RAPIDRIM).
    ///
    /// The high channel charges the whole square of each cell at
    /// `conservative_top`, so it charges the full wall beside a groove to the
    /// tool: a stamp that covers a rim cell in part does not lower the bound.
    /// This read takes the 16 sub-samples of the cell instead, at the points
    /// where the stamps take them, and it reads only the points inside the
    /// disc of `radius` (`d^2 <= r^2`, the rule of the stamp coverage). It
    /// adds no cell margin and no tolerance: the only slack is the float
    /// slack of the low channel.
    ///
    /// - A sub-sample that the running toolpath did not cut reads
    ///   `conservative_top`. That is the wood top in a cell that the earlier
    ///   replays left whole ([`FootprintWood::Known`]). In a cell that an
    ///   earlier toolpath cut in part it is only a limit
    ///   ([`FootprintWood::Unknown`]), so the read stays high.
    /// - A sub-sample that it cut reads its level. The stamp takes that level
    ///   from the tool height at the cell centre, so the read takes the
    ///   higher of the two tool heights: a tool that goes back into its own
    ///   cut reads at or below the cut. For the same reason such a cut leaves
    ///   sub-samples uncut that a curved tool did cut: an uncut sub-sample
    ///   that only the lower of the two heights clears is
    ///   [`FootprintWood::Unknown`].
    /// - A cut level at or under the bottom of the material is a sub-sample
    ///   that is cut through (`union_cut_height_above` stops the level at that
    ///   bottom). It holds no wood, also for a tip below the block (row 23).
    /// - A sub-sample outside the block holds no wood of the block
    ///   (`wood_place`). Added material can stand there, but the grid does
    ///   not keep where it ends: it reads [`FootprintWood::Unknown`].
    ///
    /// The scan stops at the first known wood. Unknown wood does not stop it.
    pub(crate) fn wood_in_footprint(
        &self,
        px: f64,
        py: f64,
        pz: f64,
        radius: f64,
        cutter: &dyn crate::tool::MillingCutter,
    ) -> FootprintWood {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        // The sub-samples of a cell lie less than half a cell from its centre.
        let (u, v) = ((px - grid.origin_u) / cs, (py - grid.origin_v) / cs);
        let reach = radius / cs + 0.5;
        let Some((col_min, col_max, row_min, row_max)) = stamping::clamped_cell_bbox(
            (u - reach).floor() as isize,
            (u + reach).ceil() as isize,
            (v - reach).floor() as isize,
            (v + reach).ceil() as isize,
            grid.cols,
            grid.rows,
        ) else {
            return FootprintWood::None;
        };
        let mut found = FootprintWood::None;
        let r_sq = radius * radius;
        let below = |top: f64, h: f64| {
            let need = top - h;
            pz < need - crate::stock::collision::low_channel_epsilon_mm(need)
        };
        for row in row_min..=row_max {
            for col in col_min..=col_max {
                let bound = f64::from(grid.conservative_top_at(row, col));
                if bound <= pz {
                    continue;
                }
                let ray = grid.ray(row, col);
                let Some(bottom) = ray.first().map(|s| s.enter) else {
                    continue;
                };
                let (cell_x, cell_y) = grid.cell_to_world(row, col);
                // Only the samples of a cell across the edge ask for their place.
                let place = self.wood_place(ray, cell_x, cell_y, 0.5 * cs);
                let whole = matches!(place, WoodPlace::Block);
                let (du, dv) = (cell_x - px, cell_y - py);
                let h_centre = cutter.height_at_radius((du * du + dv * dv).sqrt().min(radius));
                let points = stamping::SUBSAMPLE_OFFSETS_FRAC.iter().flat_map(|&v_off| {
                    stamping::SUBSAMPLE_OFFSETS_FRAC
                        .iter()
                        .map(move |&u_off| (du + u_off * cs, dv + v_off * cs))
                });
                for ((x, y), top) in points.zip(grid.sub_sample_tops(row, col)) {
                    let d_sq = x * x + y * y;
                    if d_sq > r_sq {
                        continue;
                    }
                    // `None` = past the envelope: no cutter over this point.
                    let Some(h) = cutter.height_at_radius(d_sq.sqrt().min(radius)) else {
                        continue;
                    };
                    let level = match top {
                        SubSampleTop::Uncut | SubSampleTop::Unknown => bound,
                        SubSampleTop::Cut(level) if level > bottom => f64::from(level),
                        SubSampleTop::Cut(_) => continue,
                    };
                    if !whole {
                        match self.wood_place(ray, px + x, py + y, 0.0) {
                            WoodPlace::Block => {}
                            WoodPlace::Added(added) => {
                                if below(level.min(added), h) {
                                    found = FootprintWood::Unknown;
                                }
                                continue;
                            }
                            WoodPlace::Outside => continue,
                        }
                    }
                    // The stamp takes the tool height at the cell centre.
                    let own_cut = !below(level, h_centre.map_or(h, |c| c.max(h)));
                    match top {
                        SubSampleTop::Uncut | SubSampleTop::Cut(_) if !own_cut => {
                            return FootprintWood::Known;
                        }
                        SubSampleTop::Uncut | SubSampleTop::Unknown => {
                            if below(level, h) {
                                found = FootprintWood::Unknown;
                            }
                        }
                        SubSampleTop::Cut(_) => {}
                    }
                }
            }
        }
        found
    }

    /// Clear all material above `z` at the given cell on the Z-grid.
    ///
    /// After this call, no material exists above `z` at (row, col).
    /// Used for border clearing in adaptive3d where cells outside the mesh
    /// footprint are set to the surface height.
    pub fn clear_above_at(&mut self, row: usize, col: usize, z: f32) {
        let idx = row * self.z_grid.cols + col;
        self.z_grid.ray_mut_at(idx).subtract_above(z);
        // A/M10: a whole-cell clear is exactly the case the sliver-safe
        // bound trusts — no partial coverage, no sub-cell remainder.
        // G-LIVELINK: this door is not a tool (a planner border clear), so
        // the cell is not marked machined.
        self.z_grid.lower_conservative_top_no_cut(idx, z);
    }

    /// Clear all material **below** `z` at the given cell on the Z-grid.
    ///
    /// The mirror of [`Self::clear_above_at`], for a tool entering from the
    /// low side of the ray axis (`StockCutDirection::cuts_from_high_side()`
    /// is false). After this call, no material exists below `z` at
    /// (row, col).
    ///
    /// # Why this does not touch `conservative_top`
    ///
    /// `conservative_top` is a sliver-safe **upper** bound on material height
    /// anywhere in the cell. Subtracting from below cannot raise any ray's
    /// top, so the existing bound stays valid without being rewritten. When
    /// the subtraction empties the ray outright the bound is left loose — it
    /// still reports the pre-clear height for a cell that now holds nothing.
    /// That errs toward *more* material than is really there, which is the
    /// safe direction for every consumer of the bound (the rapid-collision
    /// scan and the air-skip test both treat a higher bound as "check this
    /// cell"), so it costs work, never safety. Lowering it to the surviving
    /// `ray_top` would be tighter but is **not** sliver-safe: that is a
    /// cell-centre sample, and the bound's contract is over the whole cell.
    pub(crate) fn clear_below_at(&mut self, row: usize, col: usize, z: f32) {
        let idx = row * self.z_grid.cols + col;
        self.z_grid.ray_mut_at(idx).subtract_below(z);
    }

    /// Analytical drill removal — DEXEL roadmap §6.E Step 3.
    ///
    /// Bypasses per-segment stamping for drilling cycles. For each hole,
    /// walks cells inside the tool's XY footprint and clips each ray's
    /// material to the tip envelope:
    ///
    /// `z_cut(r) = bottom_z ± h(r)` where `h(r)` is the cone-tip
    /// protrusion beyond the deepest point. `ToolProfile::Flat` uses
    /// `h(r) = 0`; coned profiles use `h(r) = r / tan(half_angle)`.
    ///
    /// Idempotent and composable with prior stamping: any cell whose
    /// existing material is already clear of `z_cut(r)` is left untouched.
    /// A subsequent milling op sees the post-drill ray state because the
    /// kernel mutates the dexel in place.
    ///
    /// # `direction` is not decoration — G-DRILLFLIP (2026-08-21)
    ///
    /// A [`crate::ops::drill_op::DrillHole`] carries **no axis**: it is an XY
    /// centre plus a `top_z`/`bottom_z` pair, which describes a hole only
    /// relative to whatever frame the caller is holding. In setup-local
    /// coordinates the tool always advances along −Z, so this kernel used to
    /// hardcode "remove everything above the tip envelope" and take no
    /// direction at all.
    ///
    /// That is wrong for the **global** stock. `group_drill_op_to_global`
    /// maps a `FaceUp::Bottom` setup's holes through `z → H − z`, which
    /// inverts them: a hole entered at local `top_z` 10 and bottomed at 4
    /// arrives as `top_z` 0, `bottom_z` 6 in a 10 mm blank. Removing above
    /// `bottom_z` then clears 6..10 — the exact **complement** of the 0..6
    /// the hole occupies. The failure has two faces, and the quiet one is
    /// worse:
    ///
    /// * A pin drill that breaks through (`bottom_z` below the far face, to
    ///   penetrate the spoilboard) maps to a `bottom_z` *above* the blank, so
    ///   the clear is a no-op and no hole appears at all. This is the visible
    ///   face — it is how the defect was found, by watching the viewport.
    /// * A blind hole maps to a `bottom_z` still inside the blank, so a
    ///   plausible-looking hole appears — in the wrong half of the stock.
    ///
    /// **Scope, corrected 2026-08-22.** The first version of this note said
    /// the global stock is what `StockSource::FromRemainingStock` reads and
    /// that a rest pass would therefore plan against fiction. **That is
    /// wrong.** Rest generation reads `prior_stocks`, which are clones of the
    /// per-setup **local** `group_stock` — and the local stock's drill removal
    /// was always correct, because setup-local Z is always the tool axis.
    /// G-DRILLFLIP was a checkpoint / playback / screenshot defect: what the
    /// operator sees, not what the next operation plans against. The claim was
    /// inherited from a stale comment on `playback_dispatch` above, repeated
    /// without checking, and both are now fixed.
    ///
    /// So the axis has to be supplied by whoever knows the frame.
    /// [`StockCutDirection::cuts_from_high_side`] is exactly that fact and
    /// already rides along both call paths (the per-setup stock is always
    /// `FromTop`; the global stock and playback both carry the group's
    /// `cut_direction()`), so it is the parameter rather than a new field on
    /// `DrillOp` — the direction belongs to the frame, not to the operation.
    ///
    /// # Lateral setups abstain
    ///
    /// `FaceUp::{Front,Back,Left,Right}` put the drill axis along global X or
    /// Y, and `DrillHole` cannot express that: `group_drill_op_to_global`
    /// keeps the mapped `top`'s XY and the mapped `bottom`'s Z, so for a
    /// lateral transform the hole's real axis is discarded before it ever
    /// reaches this kernel. Rather than carve a fabricated Z-axis hole, those
    /// directions remove nothing and report it in the returned
    /// [`DrillRemovalReport`].
    ///
    /// **G-DRILLLATERAL closed as unreachable, 2026-08-22 (G-LATERALSCRUB).**
    /// No shipped path passes a lateral direction to this function any more.
    /// A lateral setup's drilling is simulated in its setup-local frame, where
    /// the axis is always Z and `direction` is the `FromTop` constant; the
    /// global playback stock — the only caller that ever resolved a group's
    /// `cut_direction()` here — now skips lateral groups outright, because its
    /// side grids never reconcile with the Z-grid solid. Both producers of a
    /// lateral direction are guarded, and every other call site passes
    /// `FromTop` literally or is `cfg(test)`.
    ///
    /// The abstention arm **stays** regardless: it is this kernel's honesty
    /// contract, not a workaround. A caller that hands it an axis it cannot
    /// represent must be told, rather than shown a fabricated Z-axis hole —
    /// and `drill_flip_removal_g_drillflip` keeps asserting exactly that. The
    /// contract becomes load-bearing again the day a 3+2 / 5-axis path stamps
    /// the side grids for real; the fix then is still to give `DrillHole` two
    /// 3-D endpoints, not to patch this function.
    pub fn apply_drill_op(
        &mut self,
        drill_op: &crate::ops::drill_op::DrillOp,
        direction: StockCutDirection,
    ) -> DrillRemovalReport {
        let mut report = DrillRemovalReport::default();
        if direction.grid_axis() != DexelAxis::Z {
            report.unrepresentable_axis = true;
            return report;
        }
        let from_high = direction.cuts_from_high_side();
        let radius_mm = drill_op.tool_diameter_mm * 0.5;
        if radius_mm <= 0.0 {
            return report;
        }
        let half_angle = drill_op.tool_profile.cone_half_angle_rad();
        let inv_tan = if matches!(
            drill_op.tool_profile,
            crate::ops::drill_op::ToolProfile::Flat
        ) || half_angle <= 0.0
        {
            None
        } else {
            // h(r) = r / tan(half_angle) = r * (1 / tan(α))
            Some(1.0 / half_angle.tan())
        };

        let radius_sq = radius_mm * radius_mm;
        let cell_size = self.z_grid.cell_size;
        let cell_radius = (radius_mm / cell_size).ceil() as isize + 1;

        for hole in &drill_op.holes {
            let Some((center_row, center_col)) = self.z_grid.world_to_cell(hole.xy[0], hole.xy[1])
            else {
                report.holes_off_grid += 1;
                continue;
            };
            report.holes_carved += 1;
            let center_row = center_row as isize;
            let center_col = center_col as isize;

            for dr in -cell_radius..=cell_radius {
                let row = center_row + dr;
                if row < 0 || row >= self.z_grid.rows as isize {
                    continue;
                }
                for dc in -cell_radius..=cell_radius {
                    let col = center_col + dc;
                    if col < 0 || col >= self.z_grid.cols as isize {
                        continue;
                    }
                    let (cell_x, cell_y) = self.z_grid.cell_to_world(row as usize, col as usize);
                    let dx = cell_x - hole.xy[0];
                    let dy = cell_y - hole.xy[1];
                    let r_sq = dx * dx + dy * dy;
                    if r_sq > radius_sq {
                        continue;
                    }
                    // The cone opens back toward the tool, so its
                    // protrusion is measured *against* the advance
                    // direction: above the tip when drilling down, below it
                    // when drilling up.
                    let z_cut = match inv_tan {
                        None => hole.bottom_z,
                        Some(inv_tan) => {
                            let r = r_sq.sqrt();
                            if from_high {
                                hole.bottom_z + r * inv_tan
                            } else {
                                hole.bottom_z - r * inv_tan
                            }
                        }
                    };
                    if from_high {
                        self.clear_above_at(row as usize, col as usize, z_cut as f32);
                    } else {
                        self.clear_below_at(row as usize, col as usize, z_cut as f32);
                    }
                }
            }
        }
        report
    }
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::ids::ToolpathId;
    use crate::stock::dexel::{ray_bottom, ray_top};
    use crate::stock::radial_profile::RadialProfileLUT;
    use crate::tool::{BallEndmill, FlatEndmill, MillingCutter};
    use crate::toolpath::Toolpath;

    /// Helper: create a TriDexelStock with the given dimensions.
    fn make_stock(
        x_min: f64,
        y_min: f64,
        x_max: f64,
        y_max: f64,
        z_min: f64,
        z_max: f64,
        cell_size: f64,
    ) -> TriDexelStock {
        TriDexelStock::from_stock(x_min, y_min, x_max, y_max, z_min, z_max, cell_size)
    }

    // ── The exact footprint read of the rapid check (row 5d) ────────────

    /// A 6 mm flat tool cuts a groove along X at y 10, floor z 5, in a 10 mm
    /// block. Inside the running replay the read finds no wood over the own
    /// groove, and it finds the wall from cell / 4 of entry. Without the
    /// record the rim cells read their bound: wood, as an unknown sliver.
    #[test]
    fn wood_in_footprint_reads_the_samples_of_the_running_cut() {
        let cs = 0.2;
        let mut stock = make_stock(0.0, 0.0, 30.0, 20.0, 0.0, 10.0, cs);
        let cutter = FlatEndmill::new(6.0, 25.0);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(5.03, 10.07, 12.0));
        tp.feed_to(P3::new(5.03, 10.07, 5.0), 500.0);
        tp.feed_to(P3::new(25.03, 10.07, 5.0), 1000.0);
        stock.simulate_toolpath(&tp, &cutter, StockCutDirection::FromTop);
        // The playback walk keeps its record until the next toolpath.
        let wood =
            |s: &TriDexelStock, y: f64, z: f64| s.wood_in_footprint(15.0, y, z, 3.0, &cutter);
        let (none, known) = (FootprintWood::None, FootprintWood::Known);
        assert_eq!(wood(&stock, 10.07, 5.0), none, "the own cut holds no wood");
        assert_eq!(wood(&stock, 10.07, 5.5), none, "nor 0.5 mm above its floor");
        assert_eq!(
            wood(&stock, 10.07, 4.9),
            known,
            "the floor is wood below the cut"
        );
        assert_eq!(
            wood(&stock, 10.07 + cs / 4.0, 5.5),
            known,
            "a wall entry of cell / 4"
        );
        assert_eq!(
            wood(&stock, 10.07 + cs / 4.0, 10.0),
            none,
            "no wood above the block"
        );
        stock.z_grid.end_toolpath();
        assert_eq!(
            wood(&stock, 10.07, 5.5),
            FootprintWood::Unknown,
            "no record: the bound decides"
        );
        assert_eq!(
            wood(&stock, 10.07 + 2.0 * cs, 5.5),
            known,
            "no record, but a cell that is whole stands in the disc"
        );
    }

    // ── Basic construction ──────────────────────────────────────────────

    #[test]
    fn from_bounds_dimensions_correct() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, -5.0),
            max: P3::new(10.0, 10.0, 5.0),
        };
        let stock = TriDexelStock::from_bounds(&bbox, 1.0);
        // 10mm / 1mm cell + 1 = 11 rows and cols
        assert_eq!(stock.z_grid.rows, 11);
        assert_eq!(stock.z_grid.cols, 11);
    }

    // ── Single stamp equivalence ────────────────────────────────────────

    #[test]
    fn stamp_flat_endmill_cuts_correctly() {
        let tool = FlatEndmill::new(10.0, 25.0); // radius 5
        let mut stock = make_stock(-10.0, -10.0, 10.0, 10.0, 0.0, 5.0, 0.5);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            0.0,
            0.0,
            2.0,
            StockCutDirection::FromTop,
        );

        // Center cell: flat endmill tip at z=2, so top should be 2.0.
        let (cr, cc) = stock.z_grid.world_to_cell(0.0, 0.0).unwrap();
        let center_z = ray_top(stock.z_grid.ray(cr, cc)).unwrap() as f64;
        assert!((center_z - 2.0).abs() < 0.01, "center z={center_z:.4}");

        // Cell outside tool radius: should still be at stock top (5.0).
        let (or, oc) = stock.z_grid.world_to_cell(-8.0, -8.0).unwrap();
        let outer_z = ray_top(stock.z_grid.ray(or, oc)).unwrap() as f64;
        assert!((outer_z - 5.0).abs() < 0.01, "outer z={outer_z:.4}");
    }

    #[test]
    fn stamp_ball_endmill_cuts_correctly() {
        let tool = BallEndmill::new(6.0, 25.0); // radius 3
        let mut stock = make_stock(-10.0, -10.0, 10.0, 10.0, 0.0, 5.0, 0.5);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            0.0,
            0.0,
            1.0,
            StockCutDirection::FromTop,
        );

        // Center cell: ball tip at z=1, so top should be 1.0.
        let (cr, cc) = stock.z_grid.world_to_cell(0.0, 0.0).unwrap();
        let center_z = ray_top(stock.z_grid.ray(cr, cc)).unwrap() as f64;
        assert!((center_z - 1.0).abs() < 0.02, "center z={center_z:.4}");

        // Cell at tool radius edge (3mm away): ball profile rises to tip_z + r = 4.0,
        // but clipped to stock top 5.0, so should be near 4.0.
        let (er, ec) = stock.z_grid.world_to_cell(3.0, 0.0).unwrap();
        let edge_z = ray_top(stock.z_grid.ray(er, ec)).unwrap() as f64;
        assert!(edge_z > 3.5 && edge_z <= 5.0, "edge z={edge_z:.4}");

        // Cell outside tool radius: still at stock top.
        let (or, oc) = stock.z_grid.world_to_cell(-8.0, -8.0).unwrap();
        let outer_z = ray_top(stock.z_grid.ray(or, oc)).unwrap() as f64;
        assert!((outer_z - 5.0).abs() < 0.01, "outer z={outer_z:.4}");
    }

    // ── Linear segment equivalence ──────────────────────────────────────

    #[test]
    fn linear_segment_flat_cuts_correctly() {
        let tool = FlatEndmill::new(4.0, 20.0); // radius 2
        let mut stock = make_stock(-5.0, -5.0, 15.0, 5.0, 0.0, 5.0, 0.5);

        let start = P3::new(0.0, 0.0, 2.0);
        let end = P3::new(10.0, 0.0, 2.0);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_linear_segment(&lut, tool.radius(), start, end, StockCutDirection::FromTop);

        // Along the path center (y=0): z should be at tip_z = 2.0.
        for x in [0.0, 5.0, 10.0] {
            let (r, c) = stock.z_grid.world_to_cell(x, 0.0).unwrap();
            let z = ray_top(stock.z_grid.ray(r, c)).unwrap() as f64;
            assert!((z - 2.0).abs() < 0.02, "x={x} z={z:.4}");
        }

        // Outside tool radius (y=4): should still be stock top (5.0).
        let (r, c) = stock.z_grid.world_to_cell(5.0, 4.0).unwrap();
        let z = ray_top(stock.z_grid.ray(r, c)).unwrap() as f64;
        assert!((z - 5.0).abs() < 0.01, "outside z={z:.4}");
    }

    #[test]
    fn linear_segment_ball_diagonal_cuts_correctly() {
        let tool = BallEndmill::new(6.0, 25.0); // radius 3
        let mut stock = make_stock(0.0, 0.0, 30.0, 30.0, -5.0, 5.0, 0.25);

        let start = P3::new(5.0, 5.0, -1.0);
        let end = P3::new(25.0, 25.0, -1.0);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_linear_segment(&lut, tool.radius(), start, end, StockCutDirection::FromTop);

        // Midpoint of the diagonal (15,15): ball tip at z=-1, so center z = -1.0.
        let (r, c) = stock.z_grid.world_to_cell(15.0, 15.0).unwrap();
        let z = ray_top(stock.z_grid.ray(r, c)).unwrap() as f64;
        assert!((z - (-1.0)).abs() < 0.02, "midpoint z={z:.4}");

        // Far from the path (0,0): should still be stock top (5.0).
        let (r, c) = stock.z_grid.world_to_cell(0.0, 0.0).unwrap();
        let z = ray_top(stock.z_grid.ray(r, c)).unwrap() as f64;
        assert!((z - 5.0).abs() < 0.01, "corner z={z:.4}");
    }

    // ── Toolpath simulation equivalence ─────────────────────────────────

    #[test]
    fn simulate_toolpath_cuts_correctly() {
        let tool = FlatEndmill::new(4.0, 20.0); // radius 2
        let mut stock = make_stock(-5.0, -5.0, 15.0, 5.0, -5.0, 0.0, 0.5);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.feed_to(P3::new(0.0, 0.0, -3.0), 500.0);
        tp.feed_to(P3::new(10.0, 0.0, -3.0), 1000.0);

        stock.simulate_toolpath(&tp, &tool, StockCutDirection::FromTop);

        // Along the path (y=0): plunge to z=-3, then cut at z=-3 to x=10.
        for x in [0.0, 5.0, 10.0] {
            let (r, c) = stock.z_grid.world_to_cell(x, 0.0).unwrap();
            let z = ray_top(stock.z_grid.ray(r, c)).unwrap() as f64;
            assert!((z - (-3.0)).abs() < 0.02, "x={x} z={z:.4}");
        }

        // Far from the path: should still be stock top (0.0).
        let (r, c) = stock.z_grid.world_to_cell(-4.0, -4.0).unwrap();
        let z = ray_top(stock.z_grid.ray(r, c)).unwrap() as f64;
        assert!((z - 0.0).abs() < 0.01, "outside z={z:.4}");
    }

    // ── Bottom cuts ─────────────────────────────────────────────────────

    #[test]
    fn bottom_cut_removes_from_below() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(-10.0, -10.0, 10.0, 10.0, 0.0, 10.0, 0.5);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // Tip at z=3 from below: flat endmill surface at z=3, remove below.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            0.0,
            0.0,
            3.0,
            StockCutDirection::FromBottom,
        );

        let ray = stock.z_grid.ray(
            stock.z_grid.world_to_cell(0.0, 0.0).unwrap().0,
            stock.z_grid.world_to_cell(0.0, 0.0).unwrap().1,
        );
        // Bottom should now be at 3.0, top still at 10.0.
        assert!((ray_bottom(ray).unwrap() - 3.0).abs() < 0.01);
        assert!((ray_top(ray).unwrap() - 10.0).abs() < 0.01);
    }

    #[test]
    fn top_then_bottom_cut() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(-10.0, -10.0, 10.0, 10.0, 0.0, 10.0, 0.5);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // Top cut: remove above z=7
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            0.0,
            0.0,
            7.0,
            StockCutDirection::FromTop,
        );
        // Bottom cut: remove below z=3
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            0.0,
            0.0,
            3.0,
            StockCutDirection::FromBottom,
        );

        let (r, c) = stock.z_grid.world_to_cell(0.0, 0.0).unwrap();
        let ray = stock.z_grid.ray(r, c);
        assert!((ray_bottom(ray).unwrap() - 3.0).abs() < 0.01);
        assert!((ray_top(ray).unwrap() - 7.0).abs() < 0.01);
    }

    // ── Rapids don't cut ────────────────────────────────────────────────

    #[test]
    fn rapids_dont_cut() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(-10.0, -10.0, 10.0, 10.0, 0.0, 5.0, 1.0);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.rapid_to(P3::new(5.0, 5.0, 0.0));

        stock.simulate_toolpath(&tp, &tool, StockCutDirection::FromTop);

        // All rays should still have full stock.
        for ray in stock.z_grid.rays() {
            assert_eq!(ray.len(), 1);
            assert!((ray[0].exit - 5.0).abs() < 1e-4);
        }
    }

    // ── Range simulation ────────────────────────────────────────────────

    #[test]
    fn simulate_range_partial() {
        let tool = FlatEndmill::new(4.0, 20.0);
        let mut stock = TriDexelStock::from_stock(-5.0, -5.0, 15.0, 5.0, -5.0, 0.0, 0.5);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.feed_to(P3::new(0.0, 0.0, -3.0), 500.0);
        tp.feed_to(P3::new(5.0, 0.0, -3.0), 1000.0);
        tp.feed_to(P3::new(10.0, 0.0, -3.0), 1000.0);

        // Simulate only the first two cutting moves.
        stock.simulate_toolpath_range(&tp, &tool, StockCutDirection::FromTop, 0, 3);

        // x=2.5 should be cut (in first segment)
        let (r, c) = stock.z_grid.world_to_cell(2.5, 0.0).unwrap();
        assert!(ray_top(stock.z_grid.ray(r, c)).unwrap() < 0.0);

        // x=7.5 should be uncut (in third segment, not simulated)
        let (r, c) = stock.z_grid.world_to_cell(7.5, 0.0).unwrap();
        assert!((ray_top(stock.z_grid.ray(r, c)).unwrap() - 0.0).abs() < 1e-4);
    }

    // ── Checkpoint ──────────────────────────────────────────────────────

    #[test]
    fn checkpoint_is_independent_copy() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(-10.0, -10.0, 10.0, 10.0, 0.0, 5.0, 0.5);

        let saved = stock.checkpoint();

        // Cut the original.
        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            0.0,
            0.0,
            2.0,
            StockCutDirection::FromTop,
        );

        // Saved should still be at stock top.
        let (r, c) = saved.z_grid.world_to_cell(0.0, 0.0).unwrap();
        assert!((ray_top(saved.z_grid.ray(r, c)).unwrap() - 5.0).abs() < 1e-4);
    }

    // ── Phase 6: Side-face grid tests ──────────────────────────────────

    #[test]
    fn stamp_from_back_creates_y_grid_and_cuts() {
        let tool = FlatEndmill::new(10.0, 25.0); // radius 5
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 1.0);

        assert!(stock.y_grid.is_none(), "Y-grid should not exist yet");

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // Stamp from back (+Y side): tool center at global (10, ?, 10)
        // decompose for Y-grid: u=x=10, v=z=10, depth=y
        // FromBack = subtract_above (high-Y side), tip_y = 15
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            10.0,
            15.0, // global Y: tool tip Y
            10.0, // global Z
            StockCutDirection::FromBack,
        );

        assert!(stock.y_grid.is_some(), "Y-grid should be lazily created");
        let y_grid = stock.y_grid.as_ref().unwrap();

        // Y-grid: u=X, v=Z. Cell at (x=10, z=10) should be shortened from above.
        let (row, col) = y_grid.world_to_cell(10.0, 10.0).unwrap();
        let ray = y_grid.ray(row, col);
        // Original ray: [0, 20]. After subtract_above at y=15+0 (flat endmill h=0 at center),
        // ray should be [0, 15].
        assert!(
            ray_top(ray).unwrap() < 20.0,
            "Y-grid ray should be shortened"
        );
        assert!((ray_top(ray).unwrap() - 15.0).abs() < 0.1);

        // Z-grid should be untouched.
        let (zr, zc) = stock.z_grid.world_to_cell(10.0, 10.0).unwrap();
        assert!((ray_top(stock.z_grid.ray(zr, zc)).unwrap() - 20.0).abs() < 0.01);
    }

    #[test]
    fn stamp_from_front_creates_y_grid_and_cuts() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 1.0);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // FromFront: tool enters from -Y (low Y). subtract_below.
        // Tool tip at global y=5, center at (10, 5, 10).
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            10.0,
            5.0,  // global Y: tool tip
            10.0, // global Z
            StockCutDirection::FromFront,
        );

        let y_grid = stock.y_grid.as_ref().unwrap();
        let (row, col) = y_grid.world_to_cell(10.0, 10.0).unwrap();
        let ray = y_grid.ray(row, col);
        // subtract_below at y=5: ray bottom should be at 5.
        assert!((ray_bottom(ray).unwrap() - 5.0).abs() < 0.1);
        assert!((ray_top(ray).unwrap() - 20.0).abs() < 0.01); // top unchanged
    }

    #[test]
    fn stamp_from_left_creates_x_grid_and_cuts() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 1.0);

        assert!(stock.x_grid.is_none());

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // FromLeft: tool enters from -X. subtract_below on X-grid.
        // decompose: u=Y, v=Z, depth=X. Tool at global (5, 10, 10).
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            5.0,  // global X: tool tip
            10.0, // global Y
            10.0, // global Z
            StockCutDirection::FromLeft,
        );

        assert!(stock.x_grid.is_some(), "X-grid should be lazily created");
        let x_grid = stock.x_grid.as_ref().unwrap();

        // X-grid: u=Y, v=Z. Cell at (y=10, z=10).
        let (row, col) = x_grid.world_to_cell(10.0, 10.0).unwrap();
        let ray = x_grid.ray(row, col);
        // subtract_below at x=5: ray bottom at 5, top at 20.
        assert!((ray_bottom(ray).unwrap() - 5.0).abs() < 0.1);
        assert!((ray_top(ray).unwrap() - 20.0).abs() < 0.01);
    }

    #[test]
    fn stamp_from_right_creates_x_grid_and_cuts() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 1.0);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // FromRight: tool enters from +X. subtract_above on X-grid.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            15.0, // global X: tool tip
            10.0, // global Y
            10.0, // global Z
            StockCutDirection::FromRight,
        );

        let x_grid = stock.x_grid.as_ref().unwrap();
        let (row, col) = x_grid.world_to_cell(10.0, 10.0).unwrap();
        let ray = x_grid.ray(row, col);
        // subtract_above at x=15: ray top at 15, bottom at 0.
        assert!((ray_top(ray).unwrap() - 15.0).abs() < 0.1);
        assert!((ray_bottom(ray).unwrap() - 0.0).abs() < 0.01);
    }

    #[test]
    fn linear_segment_on_y_grid() {
        let tool = FlatEndmill::new(4.0, 20.0); // radius 2
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 0.5);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // Sweep along X at global (x, y=15, z=10) from x=2 to x=18.
        // FromBack stamps on Y-grid. decompose: u=x, v=z, depth=y
        let start = P3::new(2.0, 15.0, 10.0);
        let end = P3::new(18.0, 15.0, 10.0);
        stock.stamp_linear_segment(&lut, tool.radius(), start, end, StockCutDirection::FromBack);

        let y_grid = stock.y_grid.as_ref().unwrap();
        // Check a cell along the swept path: (x=10, z=10).
        let (row, col) = y_grid.world_to_cell(10.0, 10.0).unwrap();
        let ray = y_grid.ray(row, col);
        assert!(ray_top(ray).unwrap() < 20.0, "Y-grid ray should be cut");
        assert!((ray_top(ray).unwrap() - 15.0).abs() < 0.1);
    }

    #[test]
    fn multi_grid_simulation_preserves_z_grid() {
        // Simulate a Top setup, then a Front setup.
        // The Z-grid cuts from setup 1 should be unaffected by setup 2.
        let tool = FlatEndmill::new(6.0, 20.0); // radius 3

        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 30.0, 30.0, 0.0, 20.0, 1.0);

        // Setup 1: Top cut — stamp at center.
        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            15.0,
            15.0,
            12.0, // cut Z-grid to z=12
            StockCutDirection::FromTop,
        );

        let (zr, zc) = stock.z_grid.world_to_cell(15.0, 15.0).unwrap();
        let z_top_before = ray_top(stock.z_grid.ray(zr, zc)).unwrap();
        assert!((z_top_before - 12.0).abs() < 0.1);

        // Setup 2: FromBack cut — stamp on Y-grid.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            15.0,
            25.0, // global Y (depth for Y-grid)
            10.0, // global Z
            StockCutDirection::FromBack,
        );

        // Z-grid should be unchanged.
        let z_top_after = ray_top(stock.z_grid.ray(zr, zc)).unwrap();
        assert!(
            (z_top_after - z_top_before).abs() < 1e-6,
            "Z-grid should not be affected by Y-grid stamping"
        );

        // Y-grid should have cuts.
        let y_grid = stock.y_grid.as_ref().unwrap();
        let (yr, yc) = y_grid.world_to_cell(15.0, 10.0).unwrap();
        assert!(ray_top(y_grid.ray(yr, yc)).unwrap() < 30.0);
    }

    #[test]
    fn checkpoint_preserves_side_grids() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 1.0);

        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        // Create Y-grid via stamp.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            10.0,
            15.0,
            10.0,
            StockCutDirection::FromBack,
        );

        let saved = stock.checkpoint();

        // Cut more on the original.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            10.0,
            10.0,
            10.0,
            StockCutDirection::FromBack,
        );

        // Saved Y-grid should be unaffected by the second cut.
        let saved_y = saved.y_grid.as_ref().unwrap();
        let (row, col) = saved_y.world_to_cell(10.0, 10.0).unwrap();
        assert!(
            (ray_top(saved_y.ray(row, col)).unwrap() - 15.0).abs() < 0.1,
            "Checkpoint Y-grid should reflect only the first cut"
        );
    }

    #[test]
    fn simulate_toolpath_on_y_grid() {
        let tool = FlatEndmill::new(4.0, 20.0);
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 20.0, 0.5);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(5.0, 25.0, 10.0)); // approach from outside
        tp.feed_to(P3::new(5.0, 15.0, 10.0), 1000.0); // plunge into stock
        tp.feed_to(P3::new(15.0, 15.0, 10.0), 1000.0); // cut along X

        stock.simulate_toolpath(&tp, &tool, StockCutDirection::FromBack);

        assert!(stock.y_grid.is_some());
        let y_grid = stock.y_grid.as_ref().unwrap();
        // Cell at (x=10, z=10) should be cut.
        let (row, col) = y_grid.world_to_cell(10.0, 10.0).unwrap();
        assert!(ray_top(y_grid.ray(row, col)).unwrap() < 20.0);
    }

    // ── Query helper tests ─────────────────────────────────────────────

    #[test]
    fn test_local_material_sum() {
        // 10x10 stock, z 0..5, cell_size=1. All cells have top=5.
        let stock = TriDexelStock::from_stock(0.0, 0.0, 10.0, 10.0, 0.0, 5.0, 1.0);

        // Sum in a radius of 1.5 around the center (5, 5).
        // Cells within radius 1.5 of (5,5): the center plus 4 axis-neighbors
        // plus 4 diagonal neighbors (dist = sqrt(2) ~= 1.414 < 1.5).
        // That's 9 cells, each with top=5 => sum = 45.
        let sum = stock.local_material_sum(5.0, 5.0, 1.5);
        assert!((sum - 45.0).abs() < 1e-6, "Expected 45.0, got {sum}");
    }

    #[test]
    fn test_local_material_sum_after_stamp() {
        let tool = FlatEndmill::new(4.0, 20.0); // radius 2
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 10.0, 10.0, 0.0, 5.0, 1.0);

        // Before stamping: sum around center should reflect full stock.
        let sum_before = stock.local_material_sum(5.0, 5.0, 3.0);

        // Stamp tool at center, cutting to z=2.
        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            5.0,
            5.0,
            2.0,
            StockCutDirection::FromTop,
        );

        let sum_after = stock.local_material_sum(5.0, 5.0, 3.0);

        // The stamp removed material, so sum should decrease.
        assert!(
            sum_after < sum_before,
            "Sum should decrease after stamp: before={sum_before}, after={sum_after}"
        );
    }

    #[test]
    fn test_max_top_z_in_disc_stepped_stock() {
        // 10x10 stock, z 0..10, cell_size=1. Step: the right half
        // (col >= cols/2) is lowered to top=3; the left half stays at
        // top=10 (fresh, unstamped).
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 10.0, 10.0, 0.0, 10.0, 1.0);
        let rows = stock.z_grid.rows;
        let cols = stock.z_grid.cols;
        for row in 0..rows {
            for col in (cols / 2)..cols {
                stock.clear_above_at(row, col, 3.0);
            }
        }

        // Querying at the midpoint between the last tall column and the
        // first lowered column, with a disc wide enough to reach both,
        // must report the TALL side's top, not the local (lowered)
        // column's top — mirroring the collision checker's view that a
        // tool can touch material anywhere within its footprint, not just
        // at its center.
        let cs = stock.z_grid.cell_size;
        let last_tall_col = cols / 2 - 1;
        let midpoint_x = stock.z_grid.origin_u + (last_tall_col as f64 + 0.5) * cs;
        let at_boundary = stock.max_top_z_in_disc(midpoint_x, 5.0, 0.6);
        assert!(
            (at_boundary.unwrap_or(0.0) - 10.0).abs() < 1e-6,
            "expected the disc straddling the step to see the tall side's top (10.0), got {at_boundary:?}"
        );

        // Deep inside the lowered side (disc doesn't reach the step),
        // the query should report the lowered top.
        let deep_low = stock.max_top_z_in_disc(9.0, 5.0, 0.4);
        assert!(
            (deep_low.unwrap_or(0.0) - 3.0).abs() < 1e-6,
            "expected the lowered side's top (3.0), got {deep_low:?}"
        );

        // Deep inside the tall side, the query should report the tall top.
        let deep_tall = stock.max_top_z_in_disc(1.0, 5.0, 0.4);
        assert!(
            (deep_tall.unwrap_or(0.0) - 10.0).abs() < 1e-6,
            "expected the tall side's top (10.0), got {deep_tall:?}"
        );
    }

    /// G-BOARDRAPID (SAFETY): the proof of [`TriDexelStock::rapid_limit_z`]
    /// holds for the full disc. A block of Z0 to Z10 on a planner grid that
    /// goes down to Z-8; a 6 mm tool cut the slot y 16..24 to Z-3, through
    /// both grid ends in X.
    #[test]
    fn one_cell_with_no_proof_holds_the_rapid_g_boardrapid() {
        let mut cut =
            TriDexelStock::from_stock(0.0, 0.0, 40.0, 40.0, -8.0, 10.0, 0.5).with_block_bottom(0.0);
        let lut = RadialProfileLUT::from_cutter(&FlatEndmill::new(6.0, 25.0), 256);
        for y in [19.0, 20.0, 21.0] {
            cut.stamp_linear_segment(
                &lut,
                3.0,
                P3::new(-5.0, y, -3.0),
                P3::new(45.0, y, -3.0),
                StockCutDirection::FromTop,
            );
        }
        let limit = |s: &TriDexelStock, x: f64, y: f64| s.rapid_limit_z(x, y, 3.0, -6.0);
        assert_eq!(limit(&cut, 20.0, 20.0), f64::NEG_INFINITY, "the own cut");
        assert_eq!(cut.rapid_limit_z(20.0, 35.0, 3.0, 0.0), f64::NEG_INFINITY);

        // The centre is in the own cut, a part of the disc is over the board.
        assert_eq!(limit(&cut, 20.0, 22.0), 0.0);

        // The disc goes past the grid. The material top does not show it.
        assert_eq!(limit(&cut, 1.0, 20.0), 0.0);
        assert!(cut.max_conservative_top_z_in_disc(1.0, 20.0, 3.0).unwrap() < 0.0);

        // Columns that a planner cleared, and that no tool cut.
        let mut cleared = cut.clone();
        for row in 0..cleared.z_grid.rows {
            for col in 0..cleared.z_grid.cols {
                cleared.clear_above_at(row, col, -3.0);
            }
        }
        assert_eq!(limit(&cleared, 20.0, 20.0), f64::NEG_INFINITY);
        assert_eq!(limit(&cleared, 20.0, 22.0), 0.0);

        // One empty column in the own cut.
        let mut open = cut.clone();
        let (row, col) = open.z_grid.world_to_cell(21.0, 20.0).unwrap();
        open.z_grid.ray_mut(row, col).clear();
        assert_eq!(limit(&open, 20.0, 20.0), 0.0);
    }

    #[test]
    fn test_clear_above_at() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 10.0, 1.0);

        // Clear above z=6 at cell (2, 2).
        stock.clear_above_at(2, 2, 6.0);

        let ray = stock.z_grid.ray(2, 2);
        assert_eq!(ray_top(ray), Some(6.0));

        // Neighboring cell should be untouched.
        let neighbor = stock.z_grid.ray(2, 1);
        assert_eq!(ray_top(neighbor), Some(10.0));
    }

    #[test]
    fn test_clear_above_at_empty_ray() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 10.0, 1.0);

        // Clear the ray entirely first.
        stock.z_grid.ray_mut(1, 1).clear();
        assert!(stock.z_grid.ray(1, 1).is_empty());

        // clear_above_at on an empty ray should not panic.
        stock.clear_above_at(1, 1, 5.0);
        assert!(stock.z_grid.ray(1, 1).is_empty());
    }

    #[test]
    fn test_fused_metrics_positive_values() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 50.0, 20.0, 0.0, 10.0, 0.5);
        let flat = FlatEndmill::new(6.35, 25.0);
        let never_cancel = || false;
        let mut tp = crate::toolpath::Toolpath::new();
        tp.rapid_to(P3::new(5.0, 10.0, 15.0));
        tp.feed_to(P3::new(5.0, 10.0, -2.0), 500.0);
        tp.feed_to(P3::new(40.0, 10.0, -2.0), 1000.0);

        let samples = stock
            .simulate_toolpath_with_metrics_with_cancel(
                &tp,
                &flat,
                StockCutDirection::FromTop,
                ToolpathId::from_raw(0),
                18000,
                2,
                5000.0,
                1.0,
                None,
                &[],
                &[],
                true,
                &never_cancel,
            )
            .unwrap();

        let cutting: Vec<_> = samples.iter().filter(|s| s.is_cutting).collect();
        assert!(!cutting.is_empty(), "should have cutting samples");
        for s in &cutting {
            assert!(s.axial_doc_mm >= 0.0, "axial_doc must be non-negative");
            assert!(
                s.engagement.radial_woc_fraction >= 0.0,
                "engagement must be non-negative"
            );
            assert!(
                s.removed_volume_est_mm3 >= 0.0,
                "volume must be non-negative"
            );
        }
        // At least the first cutting move should have positive engagement.
        let first_cut = cutting.iter().find(|s| s.removed_volume_est_mm3 > 0.0);
        assert!(
            first_cut.is_some(),
            "should have at least one sample with material removal"
        );
    }

    #[test]
    fn test_fused_metrics_ball_endmill() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 30.0, 10.0, 0.0, 10.0, 0.5);
        let ball = BallEndmill::new(6.0, 25.0);
        let never_cancel = || false;
        let mut tp = crate::toolpath::Toolpath::new();
        tp.rapid_to(P3::new(3.0, 5.0, 15.0));
        tp.feed_to(P3::new(3.0, 5.0, -2.0), 500.0);
        tp.feed_to(P3::new(25.0, 5.0, -2.0), 1000.0);

        let samples = stock
            .simulate_toolpath_with_metrics_with_cancel(
                &tp,
                &ball,
                StockCutDirection::FromTop,
                ToolpathId::from_raw(0),
                18000,
                2,
                5000.0,
                1.0,
                None,
                &[],
                &[],
                true,
                &never_cancel,
            )
            .unwrap();

        // Should have some cutting samples with positive metrics.
        let has_material_removal = samples.iter().any(|s| s.removed_volume_est_mm3 > 0.0);
        assert!(has_material_removal, "ball endmill should remove material");
    }

    #[test]
    fn test_fused_metrics_degenerate_segment() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 10.0, 10.0, 0.0, 10.0, 1.0);
        let flat = FlatEndmill::new(6.0, 25.0);
        let never_cancel = || false;

        // Toolpath with zero-length cutting move (same start and end).
        let mut tp = crate::toolpath::Toolpath::new();
        tp.rapid_to(P3::new(5.0, 5.0, 15.0));
        tp.feed_to(P3::new(5.0, 5.0, -2.0), 500.0);
        tp.feed_to(P3::new(5.0, 5.0, -2.0), 1000.0); // zero-length

        // Should not panic.
        let samples = stock
            .simulate_toolpath_with_metrics_with_cancel(
                &tp,
                &flat,
                StockCutDirection::FromTop,
                ToolpathId::from_raw(0),
                18000,
                2,
                5000.0,
                1.0,
                None,
                &[],
                &[],
                true,
                &never_cancel,
            )
            .unwrap();

        for s in &samples {
            assert!(s.removed_volume_est_mm3 >= 0.0);
        }
    }
}
