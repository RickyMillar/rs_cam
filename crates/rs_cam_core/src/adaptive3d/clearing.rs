//! 3D Z-level clearing engine for adaptive3d: region detection,
//! per-level contour-parallel and curvature-adaptive clearing,
//! stamping, and waterline cleanup.

use crate::dexel_stock::{StockCutDirection, TriDexelStock};
use crate::geo::{P2, P3};
use crate::geometry::contour_extract::marching_squares_bool_grid;
use crate::interrupt::{CancelCheck, Cancelled, check_cancel};
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::ops::waterline::waterline_contours_with_cancel;
use crate::stock::radial_profile::RadialProfileLUT;
use crate::surface::slope::{SlopeMap, SurfaceHeightmap};
use crate::tool::MillingCutter;
use crate::trace::debug_trace::{DebugSpanKind, ToolpathDebugContext};
use std::collections::VecDeque;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use tracing::debug;

use super::centre_clip::{CentreClip, clip_segment};
use super::path::{
    Adaptive3dSegment, EntryBore, PassLoadRead, RAPID_DESCENT_BUFFER_MM, RapidFloor, StayDownProof,
    descent_start_z, drape_point,
};
use super::search::is_clear_path_3d;
use super::{
    Adaptive3dRuntimeEvent, ClearingStrategy3d, ZLevelPlanMetrics, stock_has_material_above,
    stock_top_z_at,
};

// ── Constants ─────────────────────────────────────────────────────────

/// Minimum cell count of remaining material at a Z level for the planner
/// to bother running the clearing pass. Below this we treat the level as
/// "done" and move on.
///
/// Absolute count (not fraction) — at small `depth_per_pass` a thin
/// per-level slab contributes few cells even when there's a real island
/// to clear, so a fraction-based gate (the historical `remaining < 0.005`)
/// would skip it. Matches `min_cells = 4` in `detect_material_regions`.
pub(super) const MIN_CELLS_TO_CLEAR: u64 = 4;

/// The fallback for a non-finite or non-positive `trochoid_cap_mult`. The
/// slice's 2D planner (`PathStrategy2d::Agent`) does not read the cap; the
/// removed ContourSpiral strategy read it (removal step R4). The value is
/// the default of the load-only `Adaptive3dConfig::trochoid_cap_mult`.
const TROCHOID_CAP_MULT_3D: f64 = 1.6;

/// The trochoid cap the planner holds for a configured value: the value
/// when finite and positive, else [`TROCHOID_CAP_MULT_3D`]. K7 (feeds
/// contract P9): the pre-sim power case `PlannerCap` reads this one rule.
pub(crate) fn effective_trochoid_cap_mult(configured: f64) -> f64 {
    if configured.is_finite() && configured > 0.0 {
        configured
    } else {
        TROCHOID_CAP_MULT_3D
    }
}

// ── Region detection ──────────────────────────────────────────────────

/// A connected region of material detected by flood fill on the heightmap.
pub(super) struct MaterialRegion {
    pub(super) row_min: usize,
    pub(super) row_max: usize,
    pub(super) col_min: usize,
    pub(super) col_max: usize,
    pub(super) cell_count: usize,
    pub(super) surface_z_min: f64,
    pub(super) surface_z_max: f64,
    /// The flood-fill id of the region in the label grid of
    /// [`detect_material_regions_labeled`].
    pub(super) bfs_label: usize,
}

/// Detect connected material regions via 8-connected BFS flood fill.
///
/// A cell "has material" if the top-Z of the dexel ray exceeds
/// `surface_z + stock_to_leave + 0.01`.
/// Regions with fewer than `min_cells` (default 4) are filtered out.
/// Returns regions sorted by cell_count descending (largest first).
/// The unit tests read this form; the planner reads
/// [`detect_material_regions_labeled`].
#[cfg(test)]
pub(super) fn detect_material_regions(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    stock_to_leave: f64,
) -> Vec<MaterialRegion> {
    detect_material_regions_labeled(material_stock, surface_hm, stock_to_leave).0
}

/// [`detect_material_regions`] and its flood-fill label grid (row-major,
/// one id per cell; `usize::MAX` is a cell with no material). Each region
/// carries its id in `bfs_label`. The By Area overlay reads the grid.
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code; every index is below rows * cols."
)]
pub(super) fn detect_material_regions_labeled(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    stock_to_leave: f64,
) -> (Vec<MaterialRegion>, Vec<usize>) {
    let rows = material_stock.z_grid.rows;
    let cols = material_stock.z_grid.cols;
    let min_cells = 4usize;

    // Label grid: 0 = unlabeled, usize::MAX = no-material
    let mut labels = vec![0usize; rows * cols];

    // Mark cells that have no material
    for row in 0..rows {
        for col in 0..cols {
            let surf_z = surface_hm.z_or_bbox_floor_at(row, col);
            let floor = surf_z + stock_to_leave + 0.01;
            if !stock_has_material_above(material_stock, row, col, floor) {
                labels[row * cols + col] = usize::MAX;
            }
        }
    }

    let mut regions = Vec::new();
    let mut region_id = 1usize;
    let mut queue = VecDeque::new();

    for start_row in 0..rows {
        for start_col in 0..cols {
            let idx = start_row * cols + start_col;
            if labels[idx] != 0 {
                continue; // Already labeled or no material
            }

            // BFS flood fill for this region
            let mut rmin = start_row;
            let mut rmax = start_row;
            let mut cmin = start_col;
            let mut cmax = start_col;
            let mut count = 0usize;
            let mut sz_min = f64::INFINITY;
            let mut sz_max = f64::NEG_INFINITY;

            labels[idx] = region_id;
            queue.push_back((start_row, start_col));

            while let Some((r, c)) = queue.pop_front() {
                count += 1;
                rmin = rmin.min(r);
                rmax = rmax.max(r);
                cmin = cmin.min(c);
                cmax = cmax.max(c);
                let sz = surface_hm.z_or_bbox_floor_at(r, c);
                sz_min = sz_min.min(sz);
                sz_max = sz_max.max(sz);

                // 8-connected neighbors
                for dr in [-1i32, 0, 1] {
                    for dc in [-1i32, 0, 1] {
                        if dr == 0 && dc == 0 {
                            continue;
                        }
                        let nr = r as i32 + dr;
                        let nc = c as i32 + dc;
                        if nr < 0 || nr >= rows as i32 || nc < 0 || nc >= cols as i32 {
                            continue;
                        }
                        let nr = nr as usize;
                        let nc = nc as usize;
                        let ni = nr * cols + nc;
                        if labels[ni] == 0 {
                            labels[ni] = region_id;
                            queue.push_back((nr, nc));
                        }
                    }
                }
            }

            if count >= min_cells {
                regions.push(MaterialRegion {
                    row_min: rmin,
                    row_max: rmax,
                    col_min: cmin,
                    col_max: cmax,
                    cell_count: count,
                    surface_z_min: sz_min,
                    surface_z_max: sz_max,
                    bfs_label: region_id,
                });
            }

            region_id += 1;
        }
    }

    // Sort largest first
    regions.sort_by_key(|a| std::cmp::Reverse(a.cell_count));
    (regions, labels)
}

/// The cells that one By Area job owns (PLAN §3.2).
///
/// `owned` holds one flag per planner cell (row-major, `rows * cols`). The
/// row/col bound encloses every owned cell, so a loop can skip the rest of
/// the grid. The mask confines a job to its cells, not to its bounding box:
/// a cell of another job inside the box is not owned.
pub(super) struct AreaMask {
    /// The job id: the 0-based index of the job in the planner order.
    pub(super) job: usize,
    pub(super) owned: Vec<bool>,
    pub(super) cols: usize,
    pub(super) row_min: usize,
    pub(super) row_max: usize,
    pub(super) col_min: usize,
    pub(super) col_max: usize,
    /// The number of owned cells.
    pub(super) owned_count: usize,
}

impl AreaMask {
    /// The mask of every cell whose flag in `owned` is true. `None` when
    /// no cell is owned.
    pub(super) fn from_owned(job: usize, owned: Vec<bool>, cols: usize) -> Option<Self> {
        let mut bound: Option<(usize, usize, usize, usize)> = None;
        let mut owned_count = 0usize;
        for (i, _) in owned.iter().enumerate().filter(|(_, o)| **o) {
            let (row, col) = (i / cols.max(1), i % cols.max(1));
            owned_count += 1;
            bound = Some(match bound {
                None => (row, row, col, col),
                Some((r0, r1, c0, c1)) => (r0.min(row), r1.max(row), c0.min(col), c1.max(col)),
            });
        }
        let (row_min, row_max, col_min, col_max) = bound?;
        Some(Self {
            job,
            owned,
            cols,
            row_min,
            row_max,
            col_min,
            col_max,
            owned_count,
        })
    }

    /// True when the job owns the cell at `(row, col)`.
    pub(super) fn owns(&self, row: usize, col: usize) -> bool {
        self.owned
            .get(row * self.cols + col)
            .copied()
            .unwrap_or(false)
    }

    /// The number of owned cells that have material above the effective
    /// floor at `z_level`. This is the count of `true` cells in the grid of
    /// [`build_material_bool_grid`] with this mask: the level gate reads
    /// the same test that the rings read (PLAN §3.4).
    pub(super) fn material_cells(
        &self,
        material_stock: &TriDexelStock,
        surface_hm: &SurfaceHeightmap,
        z_level: f64,
        stock_to_leave: f64,
    ) -> u64 {
        let mut count = 0u64;
        for row in self.row_min..=self.row_max {
            for col in self.col_min..=self.col_max {
                if self.owns(row, col)
                    && cell_has_material(
                        material_stock,
                        surface_hm,
                        row,
                        col,
                        z_level,
                        stock_to_leave,
                    )
                {
                    count += 1;
                }
            }
        }
        count
    }
}

/// The per-cell material test of the level grid: material stands above
/// `max(surface + stock_to_leave, z_level)`.
pub(super) fn cell_has_material(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    row: usize,
    col: usize,
    z_level: f64,
    stock_to_leave: f64,
) -> bool {
    let surf_z = surface_hm.z_or_bbox_floor_at(row, col);
    let effective_floor = super::intended_floor::level_floor_z(surf_z, stock_to_leave, z_level);
    stock_has_material_above(material_stock, row, col, effective_floor + 0.01)
}

/// The level gate: the number of cells with material to cut at
/// `z_level`, and the fraction for the debug counters.
///
/// - With a mask, the count is [`AreaMask::material_cells`]: every owned
///   cell with material above its effective floor. A job of high ground or
///   a job whose floor is between two levels still has cells to cut.
/// - Without a mask (Global), the count is the same test on every cell of
///   the grid. A level below every floor still drapes onto the floors, so
///   the gate must not ask for a floor at or below the level.
fn level_gate(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    stock_to_leave: f64,
    mask: Option<&AreaMask>,
) -> (u64, f64) {
    match mask {
        Some(m) => {
            let cells = m.material_cells(material_stock, surface_hm, z_level, stock_to_leave);
            (cells, cells as f64 / m.owned_count.max(1) as f64)
        }
        None => {
            let grid = &material_stock.z_grid;
            let mut cells = 0u64;
            for row in 0..grid.rows {
                for col in 0..grid.cols {
                    if cell_has_material(
                        material_stock,
                        surface_hm,
                        row,
                        col,
                        z_level,
                        stock_to_leave,
                    ) {
                        cells += 1;
                    }
                }
            }
            (cells, cells as f64 / (grid.rows * grid.cols).max(1) as f64)
        }
    }
}

// ── Z-level clearing helper ──────────────────────────────────────────

/// Parameters for a single Z-level clearing pass, extracted to avoid
/// threading dozens of locals through the helper.
pub(super) struct ClearZLevelContext<'a> {
    pub(super) mesh: &'a TriangleMesh,
    pub(super) index: &'a SpatialIndex,
    pub(super) cutter: &'a dyn MillingCutter,
    /// The chord-lift probe (`Adaptive3dGeometry::gouge_probe`), G-DRAPEGAP.
    /// `None`: no chord lift.
    pub(super) probe: Option<&'a dyn MillingCutter>,
    /// The table of the cut and link stamps (`PlannerLuts::cut`, G-SIMCORE).
    pub(super) lut: &'a RadialProfileLUT,
    /// The table of the entry stamps (`PlannerLuts::entry`, G-SIMCORE).
    pub(super) entry_lut: &'a RadialProfileLUT,
    pub(super) debug: Option<ToolpathDebugContext>,
    pub(super) tool_radius: f64,
    pub(super) stepover: f64,
    pub(super) stock_to_leave: f64,
    pub(super) depth_per_pass: f64,
    pub(super) tolerance: f64,
    /// The RDP tolerance of a cut, for the stamp
    /// (`Adaptive3dGeometry::cut_simplify_tolerance`, G-PLANSIMGAP). Every
    /// `push_segment_with_stamp` reads this, never `tolerance`.
    pub(super) cut_tolerance: f64,
    /// Op cutting feed (mm/min) — used for the feed-vs-rapid air-run
    /// crossover, not for emission (segments carry no feeds here).
    pub(super) feed_rate: f64,
    /// Op plunge feed (mm/min) — same crossover use.
    pub(super) plunge_rate: f64,
    pub(super) step_len: f64,
    pub(super) max_link_dist: f64,
    /// Safe-Z used by `segments_to_toolpath` for retracts and the start
    /// of peck-plunges in `Adaptive3dSegment::Rapid`. Plumbed into the
    /// clearing layer so the planner can mirror those plunge stamps in
    /// its internal dexel state (parity with the simulator replay).
    pub(super) safe_z: f64,
    pub(super) clearing_strategy: ClearingStrategy3d,
    /// Load-only: passed to the slice's 2D params, which do not read it
    /// (`PathStrategy2d::Agent`).
    pub(super) trochoid_cap_mult: f64,
    /// Load-only: passed to the slice's 2D params, which do not read it
    /// (`KeepDownLinks::WithinPassLoad`, `adaptive::path::pass_load_for`).
    pub(super) engagement_measure: crate::adaptive::EngagementMeasure,
    /// Minimum corner radius for `blend_corners_3d` — needed inside
    /// `stamp_emitted_segment` so the planner stamps the SAME path the
    /// simulator will replay (segments_to_toolpath blends Cut paths
    /// before emitting feeds).
    pub(super) min_cutting_radius: f64,
    /// F-038: minimum forecast horizontal cutting length (mm) a marching-
    /// squares region must produce in its 2D adaptive sub-pass before the
    /// slice commits an entry plunge to it. Set to 0.0 to
    /// disable. See `clear_one_region` for the apply site. Row 34: on
    /// remaining stock the wood of the cut counts too
    /// (`level_contour::contour_cut_worth_mm`).
    pub(super) min_region_cut_length_mm: f64,
    /// The disc radius of an entry's rapid floor read; see
    /// `path.rs::entry_floor_radius`.
    pub(super) entry_floor_radius: f64,
    /// Row 22: the nominal top of the planner stock when the planner built it
    /// itself, `None` for a stock of before the op. A floor read at this top
    /// is not a measure (`dressup::top_is_measured`).
    pub(super) fresh_top: Option<f64>,
    /// P22b (ruling Q1, option (a)): the helix bore rule of the op
    /// (`path.rs::entry_bore_rule`), or `None`.
    pub(super) entry_bore: Option<EntryBoreRule>,
    /// P39: the ramp rule of the op (`path.rs::entry_ramp_rule`), or `None`
    /// when its entries do not ramp.
    pub(super) entry_ramp: Option<super::entry_ramp::RampRule>,
    /// The resolved stay-down distance (`path.rs::resolved_stay_down_mm`).
    /// The planner writes a keep-down stock proof only inside it.
    pub(super) stay_down_mm: f64,
    /// The boundary clip's containment (G-BOUNDARYPHANTOM); see
    /// [`StampDrape::centre_clip`].
    pub(super) centre_clip: Option<&'a CentreClip>,
    /// The stay-down clearance (`params.linking.stay_down_clearance_mm`,
    /// at least 0): the dexel allowance of the step split and the routed
    /// keep-down travel.
    pub(super) stay_down_clearance_mm: f64,
    /// The step split in force ([`super::StepSplit`];
    /// `super::effective_step_split`).
    pub(super) step_split: super::StepSplit,
    /// The routed keep-down travel in force ([`super::KeepDownRoute`];
    /// `super::effective_keep_down_route`).
    pub(super) keep_down_route: super::KeepDownRoute,
    /// Geodesic Adaptive (research C38 §11, G-CLIPAIR): the boundary mask
    /// of the region grid, when the boundary clear kept the reachable band.
    pub(super) region_clip: Option<super::outer_band::RegionClip>,
    /// Geodesic Adaptive (research C38 §16): the pieces the arm left to the
    /// rest pass (the field does not apply, or the F-038 forecast skipped
    /// them), each with its Z level. The waterline cleanup of that level
    /// skips a contour inside one.
    pub(super) left_pieces: std::cell::RefCell<Vec<(f64, crate::polygon::Polygon2)>>,
    /// P37: every region or piece the plan held as material and did not
    /// plan (`left_stock::LeftWhy`), each with its level. Evidence for
    /// the finding `geom.rough_left_stock`; no planner stage reads it.
    pub(super) unplanned: std::cell::RefCell<Vec<super::left_stock::Unplanned>>,
    /// P37: the cut groups the F-038 group filter dropped.
    pub(super) dropped_cut_groups: std::cell::Cell<usize>,
    /// P22f-1: the opening decision of each region at each level
    /// (`grown_outlines`), in plan order; `Produced::region_openings`.
    pub(super) region_openings: std::cell::RefCell<Vec<super::RegionOpening>>,
    /// P22f-2a probe (`path::debug_level_plan_probe`): `Some` only on a probe
    /// run. The 2D plans of the level fill `pending` (test-support builds);
    /// the level end reads them against the planner stock into `done`.
    pub(super) level_probe: Option<std::cell::RefCell<LevelProbeBuffer>>,
    /// C4 (`Adaptive3dLinking::level_contour`): the reach band and its
    /// contour on each level. `None`: the option is off, or the rough has
    /// no band.
    pub(super) band_edge: std::cell::RefCell<Option<super::level_contour::BandEdge>>,
    /// The rest region filter (`Adaptive3dLinking::rest_region_filter`).
    /// `build_material_bool_grid` applies it to each grid it builds.
    /// `None`: every region is cut.
    pub(super) rest_region_filter: Option<super::RestRegionFilter>,
    /// P41: the one-pass rule and its record (`one_pass.rs`).
    /// `build_material_bool_grid` applies it to each grid it builds, and
    /// `waterline_cleanup` to each contour point.
    pub(super) one_pass: super::one_pass::OnePass,
    /// P42: the wall pass of each level (`level_contour::region_wall_pass`),
    /// on with the one-pass rule (`OnePassHold`; P43: its `rule` says which
    /// read and which line). `None`: no wall pass.
    pub(super) wall_pass: Option<super::level_contour::WallPass>,
}

impl ClearZLevelContext<'_> {
    /// The tool of the one-pass read: the table of the cut stamp and the
    /// tool radius.
    pub(super) fn one_pass_tool(&self) -> super::one_pass::OnePassTool<'_> {
        super::one_pass::OnePassTool {
            lut: self.lut,
            radius: self.tool_radius,
        }
    }
}

// ── Contour-parallel clearing ─────────────────────────────────────────

/// Build a padded boolean grid of material cells at a given Z level.
///
/// A cell is `true` if the stock has material above the effective floor
/// (max of surface_z + stock_to_leave, z_level). The grid is padded with
/// a 1-cell false border so marching squares and EDT detect edge boundaries.
/// With a mask, only the owned cells can be `true`.
///
/// P41: a material cell whose tool would take more than one Depth/Pass plus
/// the stay-down clearance from one stock cell is `false` (`one_pass`), so
/// no plan of the level drives the tool there.
///
/// Returns `(padded_grid, padded_rows, padded_cols, origin_x, origin_y, cell_size)`.
#[expect(
    clippy::indexing_slicing,
    reason = "padded grid indices bounded by loop ranges"
)]
fn build_material_bool_grid(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    stock_to_leave: f64,
    mask: Option<&AreaMask>,
    rest_filter: Option<&super::RestRegionFilter>,
    one_pass: (
        &super::one_pass::OnePass,
        super::one_pass::OnePassTool<'_>,
        Option<&CentreClip>,
    ),
) -> (Vec<bool>, usize, usize, f64, f64, f64) {
    let grid = &material_stock.z_grid;
    let rows = grid.rows;
    let cols = grid.cols;
    let cell_size = grid.cell_size;
    let origin_u = grid.origin_u;
    let origin_v = grid.origin_v;

    // Build padded boolean grid (1-cell false border so marching squares
    // detects edge boundaries).
    let padded_rows = rows + 2;
    let padded_cols = cols + 2;
    let mut padded_grid = vec![false; padded_rows * padded_cols];

    for row in 0..rows {
        for col in 0..cols {
            // Skip the cells that the job does not own.
            if let Some(m) = mask
                && !m.owns(row, col)
            {
                continue;
            }

            if cell_has_material(
                material_stock,
                surface_hm,
                row,
                col,
                z_level,
                stock_to_leave,
            ) {
                // +1 offset for the border padding
                padded_grid[(row + 1) * padded_cols + (col + 1)] = true;
            }
        }
    }

    // P41: the one-pass rule, before the rest region filter (the filter
    // reads the regions that the level can cut).
    let (rule, tool, centre_clip) = one_pass;
    let held = rule.hold_off(
        &mut padded_grid,
        padded_cols,
        material_stock,
        super::one_pass::LevelFloor {
            surface_hm,
            z_level,
            stock_to_leave,
            centre_clip,
        },
        tool,
    );
    if held > 0 {
        debug!(
            z = z_level,
            held, "One-pass rule: centres held off stock more than one pass above the cutter"
        );
    }

    // The rest region filter: ONE place for every strategy and the
    // Contour Parallel cleanup. A region that is too large is skipped at
    // this level, whole.
    if let Some(filter) = rest_filter {
        let skipped = super::rest_region_filter::skip_large_regions(
            &mut padded_grid,
            padded_rows,
            padded_cols,
            cell_size,
            filter,
        );
        if skipped > 0 {
            debug!(
                z = z_level,
                skipped, "Rest region filter: skipped the regions over the bound"
            );
        }
    }

    (
        padded_grid,
        padded_rows,
        padded_cols,
        origin_u - cell_size,
        origin_v - cell_size,
        cell_size,
    )
}

/// The outlines, with their holes, of a padded cell grid. The origin is the
/// origin of the PADDED grid. The outlines are in the space of the cells: for
/// the grid of [`build_material_bool_grid`] that is tool-centre space.
pub(super) fn grid_outlines(
    padded: &[bool],
    rows: usize,
    cols: usize,
    origin_x: f64,
    origin_y: f64,
    cell: f64,
) -> Vec<crate::polygon::Polygon2> {
    crate::polygon::detect_containment(
        marching_squares_bool_grid(padded, rows, cols, origin_x, origin_y, cell)
            .into_iter()
            .filter(|ring| ring.len() >= 3)
            .map(crate::polygon::Polygon2::new)
            .collect(),
    )
}

/// The cells of `mask` (a padded cell grid) that belong to a piece with one or
/// more cells of `deeper`: a 4-connected flood from those cells. A ring of a
/// piece that the flood does not reach has no ring inside it.
fn cells_with_a_ring_inside(mask: &[bool], deeper: &[bool], cols: usize) -> Vec<bool> {
    let mut reached = vec![false; mask.len()];
    let mut open: Vec<usize> = (0..deeper.len())
        .filter(|&i| deeper.get(i) == Some(&true))
        .collect();
    while let Some(i) = open.pop() {
        if mask.get(i) != Some(&true) {
            continue;
        }
        let Some(cell) = reached.get_mut(i) else {
            continue;
        };
        if std::mem::replace(cell, true) {
            continue;
        }
        // The padding is `false`, so no cell of `mask` is at a row end.
        open.extend([i.wrapping_sub(cols), i.wrapping_sub(1), i + 1, i + cols]);
    }
    reached
}

/// Stamp dexel stock along a 3D cutting path with **swept** segment
/// stamps between consecutive points.
///
/// Mirrors how `simulate_toolpath_with_metrics_with_cancel` replays a
/// `Cut` — each consecutive pair becomes a `stamp_linear_segment` (a
/// stadium-swept stamp). Earlier this function point-stamped at each
/// path point with `stamp_tool_at`, which over-removes on sloped Cut
/// segments where the deeper-Z cylinder dominates the cylinder union
/// at midpoints (Bug 1 in the planner-↔-simulator parity work).
fn stamp_along_path(
    material_stock: &mut TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    path: &[P3],
) {
    if path.len() < 2 {
        if let Some(p) = path.first() {
            material_stock.stamp_tool_at(
                lut,
                tool_radius,
                p.x,
                p.y,
                p.z,
                StockCutDirection::FromTop,
            );
        }
        return;
    }
    for pair in path.windows(2) {
        if let [a, b] = pair {
            material_stock.stamp_linear_segment(
                lut,
                tool_radius,
                *a,
                *b,
                StockCutDirection::FromTop,
            );
        }
    }
}

/// The mesh geometry `segments_to_toolpath` needs in order to drape an
/// emitted move up to `surface + stock_to_leave` (the `fad3a56` gouge
/// guard). Carried into the planner's mirror stamp so both sides see the
/// same path.
///
/// Every field is already on [`ClearZLevelContext`]; the struct exists
/// only so the mirror can be handed the same four values from
/// `waterline_cleanup`, which has no context.
pub(super) struct StampDrape<'a> {
    pub(super) mesh: &'a TriangleMesh,
    pub(super) index: &'a SpatialIndex,
    pub(super) cutter: &'a dyn MillingCutter,
    /// The chord-lift probe, as the emitter's (G-DRAPEGAP).
    pub(super) probe: Option<&'a dyn MillingCutter>,
    pub(super) stock_to_leave: f64,
    /// The disc radius of the entry rapid floor read (`plan_entry`).
    pub(super) entry_floor_radius: f64,
    /// Row 22: as `ClearZLevelContext::fresh_top`.
    pub(super) fresh_top: Option<f64>,
    /// The stay-down distance inside which `plan_entry` writes a keep-down
    /// stock proof. `0.0` writes none.
    pub(super) stay_down_mm: f64,
    /// The containment of the session's post-generation boundary clip, or
    /// `None` with no boundary. Every pushed segment passes it first, so the
    /// planner stamps only what the clip keeps (G-BOUNDARYPHANTOM).
    pub(super) centre_clip: Option<&'a CentreClip>,
    /// The routed keep-down travel at an entry ([`routed_entry`]), and the
    /// stay-down clearance it reads. `Off` for the waterline.
    pub(super) keep_down_route: super::KeepDownRoute,
    pub(super) stay_down_clearance_mm: f64,
    /// The table of the entry stamps (`Rapid`, `RapidWithFloor`): the
    /// envelope, because the shipped entry of a non-centre-cutting tool cuts
    /// the core column (`PlannerLuts::entry`, G-SIMCORE).
    pub(super) entry_lut: &'a RadialProfileLUT,
    /// P22b: the bore rule and the tool-centre region that a bore must stay
    /// inside at this level, or `None` (no bore: an op with no rule, and
    /// every door outside the Geodesic level sink and the Contour Parallel
    /// level).
    pub(super) bore: Option<BoreAt<'a>>,
    /// P39: the ramp rule of the op, or `None` when its entries do not
    /// ramp. `plan_entry` chooses the legs of each ramp entry with it.
    pub(super) ramp: Option<super::entry_ramp::RampRule>,
    /// G-DROPFEED: the op cutting feed and the op plunge rate (mm/min). The
    /// stamp of a cut or of a link reads the wood under each move that goes down faster
    /// than the plunge rate at this feed ([`meets_wood`]).
    pub(super) feed_rate: f64,
    pub(super) plunge_rate: f64,
}

/// P22b (ruling Q1, option (a)): the helix bore of an op that states a helix
/// entry and that `path.rs::entry_bore_rule` gives a bore: Geodesic Adaptive,
/// and Contour Parallel with a tool that does not cut at its centre (row 43).
/// Every value comes from the op's helix entry
/// (`Adaptive3dConfig::helix_radius_for`, the core floor included) and the
/// tool body (`dressup::helix_core_floor_mm`).
#[derive(Debug, Clone, Copy)]
pub(super) struct EntryBoreRule {
    /// The helix radius the op asks for (mm), before the per-entry fit.
    pub(super) helix_radius: f64,
    /// The helix pitch (mm per turn).
    pub(super) pitch: f64,
    /// The core floor of the tool (mm), 0 for a tool that cuts at its
    /// centre.
    pub(super) core_floor_mm: f64,
    /// The entry clearance (mm) above the contact top, as the emitter's.
    pub(super) entry_clearance_mm: f64,
    /// The angle (degrees) of the ramp where no helix fits: the op's own
    /// ramp angle (P29-8, `feeds::entry_rule::ResolvedEntry`).
    pub(super) fallback_ramp_angle_deg: f64,
}

/// The bore rule and the region a bore must stay inside.
#[derive(Clone, Copy)]
pub(super) struct BoreAt<'a> {
    pub(super) rule: &'a EntryBoreRule,
    /// The region, in tool-centre space.
    /// - Geodesic Adaptive: the pieces (`adaptive::bore_region`) of the
    ///   outlines the 2D plan planned so far at this level, the region its
    ///   `LinkLoad::entry_hole` read.
    /// - Contour Parallel: the outlines of the material grid of the level
    ///   ([`grid_outlines`]).
    pub(super) region: &'a [crate::polygon::Polygon2],
    /// The bore ends with one turn at the level (the floor lap). `false` only
    /// at a ring of Contour Parallel between two rings (row 43): the ring
    /// inside it cuts the wood under the last turn. No ring does that for the
    /// innermost ring of a piece: a core tool left a post there. A lap at each
    /// ring made a job of two pockets 12 s slower than before the bore rule
    /// (stepover 5.5 mm, Global order).
    pub(super) floor_lap: bool,
}

impl BoreAt<'_> {
    /// The entry of `entry`: a helix bore where one fits, else the
    /// fallback (ruling Q1).
    fn entry_bore(&self, entry: P3) -> EntryBore {
        let centre = P2::new(entry.x, entry.y);
        let rule = self.rule;
        match crate::adaptive::Bore::at(self.region, centre, rule.helix_radius, rule.core_floor_mm)
        {
            Some(bore) => EntryBore::Helix {
                radius: bore.helix_radius,
                pitch: rule.pitch,
                floor_lap: self.floor_lap,
            },
            None => EntryBore::Fallback {
                fit_mm: crate::adaptive::Bore::fit_mm(self.region, centre, rule.helix_radius),
                core_floor_mm: rule.core_floor_mm,
                ramp_angle_deg: rule.fallback_ramp_angle_deg,
            },
        }
    }
}

impl<'a> ClearZLevelContext<'a> {
    /// The pass ceiling `c` (the radial fraction of `PassLoad::swept_width`)
    /// that a load read of this op is set against: the step split of the
    /// Geodesic cut, the feed cap of a contour run and the perimeter sweep.
    pub(super) fn pass_ceiling(&self) -> f64 {
        crate::ops::adaptive_shared::radial_woc_fraction_from_leading_arc(
            crate::adaptive::pass_engagement_limit(self.stepover, self.tool_radius),
        )
    }

    /// Row 27: the load read that a cut asks of the stamp
    /// ([`Adaptive3dSegment::cut_with_load`]).
    fn pass_load_read(&self) -> PassLoadRead {
        PassLoadRead {
            ceiling: self.pass_ceiling(),
            depth_per_pass: self.depth_per_pass,
            factors: Vec::new(),
        }
    }

    pub(super) fn stamp_drape(&self) -> StampDrape<'_> {
        StampDrape {
            mesh: self.mesh,
            index: self.index,
            cutter: self.cutter,
            probe: self.probe,
            stock_to_leave: self.stock_to_leave,
            entry_floor_radius: self.entry_floor_radius,
            fresh_top: self.fresh_top,
            stay_down_mm: self.stay_down_mm,
            centre_clip: self.centre_clip,
            keep_down_route: self.keep_down_route,
            stay_down_clearance_mm: self.stay_down_clearance_mm,
            entry_lut: self.entry_lut,
            bore: None,
            ramp: self.entry_ramp,
            feed_rate: self.feed_rate,
            plunge_rate: self.plunge_rate,
        }
    }

    /// [`Self::stamp_drape`] with the level sink's bore region (P22b).
    pub(super) fn stamp_drape_with_bore<'b>(
        &'b self,
        region: &'b [crate::polygon::Polygon2],
    ) -> StampDrape<'b> {
        StampDrape {
            bore: self.entry_bore.as_ref().map(|rule| BoreAt {
                rule,
                region,
                floor_lap: true,
            }),
            ..self.stamp_drape()
        }
    }
}

/// Where the planner stands between two segments.
///
/// G-PHANTOMSTAMP: two positions, because the emitter moves the tool to a
/// point the raw segment does not name. `last_pos` is the raw end of the
/// last stamped segment: the keep-down proof's `from`, the link gates and
/// the region order read it, as before. `tool_pos` is where
/// `segments_to_toolpath` leaves the tool after that same segment (a draped
/// entry, the last blended cut point, the draped link end); the `Cut` and
/// `Link` mirrors stamp their first feed from it, as the emitter feeds it.
#[derive(Debug, Clone, Default)]
pub(super) struct PlannerCursor {
    pub(super) last_pos: Option<P3>,
    pub(super) tool_pos: Option<P3>,
    /// P36 B: the fed chain of the tool, for the core dwell rule
    /// (`tool::body::FedLead`). The stamp of a cut and of a link reads and
    /// extends it as the emitter does with its own lead, so the stamp is
    /// the path that ships.
    pub(super) lead: crate::tool::body::FedLead,
    /// G-BOUNDARYPHANTOM: the boundary clip dropped a segment (or a cut's
    /// tail) since the last pushed one, so the tool is not where the next
    /// segment starts and its first piece needs an entry
    /// (`centre_clip::clip_segment`).
    pub(super) clip_gap: bool,
    /// G-CENTRECUT: the style emitter refused an entry of a tool with a
    /// core (`plan_entry` gives `None`). The planner then drops each cut
    /// and link, unstamped, up to the next entry that it admits; the level
    /// sink moves the entry of a cut along the cut to the first point that
    /// it admits (`LevelSink::reenter_cut`).
    pub(super) core_blocked: bool,
    /// Repair 5: the chords that the cuts of `complete_level` fed, as the
    /// stamp of each cut records them.
    pub(super) shipped: super::complete_level::ShippedLines,
}

impl PlannerCursor {
    /// G-CENTRECUT: does the planner drop `segment` (unstamped, not pushed)
    /// because an entry before it has no core-legal descent?
    fn drops(&self, segment: &Adaptive3dSegment) -> bool {
        match segment {
            Adaptive3dSegment::Cut { .. } | Adaptive3dSegment::Link { .. } => self.core_blocked,
            Adaptive3dSegment::Rapid(_)
            | Adaptive3dSegment::RapidWithFloor { .. }
            | Adaptive3dSegment::Marker(_) => false,
        }
    }
}

/// Mirror in the planner's `material_stock` the swept-tube stamps that
/// the simulator will produce when it replays the toolpath emitted by
/// `segments_to_toolpath` for `segment`, and return where the emitter
/// leaves the tool after it (`None`: the emitter emits no move for it).
///
/// `tool_pos` is where the emitter's tool stands BEFORE `segment`
/// ([`PlannerCursor::tool_pos`]): a `Link` and a `Cut` feed from it.
///
/// `safe_z` / `tolerance` / `min_cutting_radius` match
/// `Adaptive3dParams`. The invariant this function exists to hold is
/// that it applies **every** transformation `segments_to_toolpath`
/// applies, so the planner stamps the SAME path the simulator will
/// replay. Today that is three transformations, in the emitter's order:
///
/// 1. `drape_path_to_leave` / `drape_point` — the `fad3a56` gouge guard,
///    which densifies to `<= cutter.radius()` and raises every point to
///    `drop_cutter(x, y) + stock_to_leave`;
/// 2. `simplify_path_3d` (RDP at `tolerance`, which callers pass as
///    `Adaptive3dGeometry::cut_simplify_tolerance`: the segment merge
///    happens here, not after the planner — G-PLANSIMGAP);
/// 3. `blend_corners_3d` (at `min_cutting_radius`);
/// 4. `lift_chords_to_leave` — G-DRAPEGAP (2026-11-02): the chord interiors
///    hold the leave to within half the chord tolerance.
///
/// Since G-DRAPEGAP the emitter and this function call ONE pipeline,
/// `path::emitted_cut_path` (links: `path::emitted_link_path`), so a new
/// step goes there and reaches both. `fad3a56` once added (1) to the
/// emitter and not here, and the planner spent seven weeks believing it had
/// removed material its own emitted toolpath leaves standing — see
/// `planning/review_2026-08-04/ADAPTIVE3D_RED_BASELINE.md` §3.
/// C4's band state is lowered along it, as the stamp is.
pub(super) fn shipped_cut_path(
    path: &[P3],
    tolerance: f64,
    min_cutting_radius: f64,
    drape: &StampDrape<'_>,
    tool_pos: Option<P3>,
    lead: &mut crate::tool::body::FedLead,
) -> Vec<P3> {
    super::path::emitted_cut_path(
        path,
        drape.mesh,
        drape.index,
        drape.cutter,
        drape.probe,
        drape.stock_to_leave,
        tolerance,
        min_cutting_radius,
        tool_pos,
        lead,
    )
}

/// G-DROPFEED: does the move from `from` to `to` meet wood? It does when a
/// column that the tool touches past `from` stands over the cutter there (the
/// tip plus the profile height) by more than the dexel noise
/// ([`LINK_DESCENT_NOISE_MM`], as the rule of a link that goes down).
///
/// The read is the conservative column top, as the rapid floor of
/// [`plan_entry`]: a cell-centre top shows no wood in a strip that is
/// narrower than one planner cell. So a move beside a cut edge can read wood
/// that it does not touch. The conservative top also keeps the highest Z of a
/// sloped sweep, so a slope that the tool cuts a second time can read as wood.
/// Both errors slow a move; they never hide wood over the noise.
fn meets_wood(
    stock: &TriDexelStock,
    from: P3,
    to: P3,
    radius: f64,
    cutter: &dyn MillingCutter,
) -> bool {
    let along = to - from;
    let step = (stock.z_grid.cell_size * 0.5).max(1e-3);
    let n = (along.xy().norm() / step).ceil().max(1.0) as usize;
    (1..=n).any(|k| {
        let p = from + along * (k as f64 / n as f64);
        stock
            .max_clearance_tip_z_for_profile(p.x, p.y, radius, cutter)
            .is_some_and(|clear| clear > p.z + LINK_DESCENT_NOISE_MM)
    })
}

/// G-DROPFEED: stamp the polyline `fed` that the emitter feeds for a cut or for
/// a link (`path::emit_fed_moves`), one move for each pair. The answer has one
/// flag for each move, `true` where a fast descent goes down into wood. The
/// read of a move comes before its own stamp and after the stamps of the moves
/// before it. With `load` (row 27) each move also gets the feed factor of its
/// load ([`shipped_loads`]).
fn stamp_fed_moves(
    material_stock: &mut TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    drape: &StampDrape<'_>,
    fed: &[P3],
    load: Option<&mut PassLoadRead>,
) -> Vec<bool> {
    // On the stock before the first stamp of this cut: the read itself takes
    // out what the moves before a move cut.
    if let Some(read) = load {
        read.factors = shipped_loads(material_stock, lut, tool_radius, read.depth_per_pass, fed)
            .into_iter()
            .map(|load| capped_step_factor(read.ceiling, load, None))
            .collect();
    }
    let descents: Vec<bool> = fed
        .windows(2)
        .map(|pair| {
            let &[from, to] = pair else { return false };
            let into_wood = crate::feeds::entry_rule::descent_feed(from, to, drape.plunge_rate)
                .is_some_and(|held| held < drape.feed_rate)
                && meets_wood(material_stock, from, to, tool_radius, drape.cutter);
            stamp_along_path(material_stock, lut, tool_radius, pair);
            into_wood
        })
        .collect();
    if descents.is_empty() {
        stamp_along_path(material_stock, lut, tool_radius, fed);
    }
    descents
}

#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn stamp_emitted_segment(
    material_stock: &mut TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    tool_pos: Option<P3>,
    lead: &mut crate::tool::body::FedLead,
    segment: &mut Adaptive3dSegment,
    safe_z: f64,
    tolerance: f64,
    min_cutting_radius: f64,
    drape: &StampDrape<'_>,
    shipped: &mut super::complete_level::ShippedLines,
) -> Option<P3> {
    match segment {
        Adaptive3dSegment::Cut {
            path,
            descents,
            load,
        } => {
            // G-PHANTOMSTAMP: the emitter skips a cut of fewer than two
            // points (`if path.len() < 2 { continue; }`), so its mirror
            // stamps nothing and the tool does not move.
            if path.len() < 2 {
                return None;
            }
            // The emitter's ONE pipeline (`path::emitted_cut_path`: drape,
            // RDP, blend, chord lift), so the planner's swept stamps cover
            // the SAME tubes the simulator will stamp from the emitted
            // feeds.
            let blended =
                shipped_cut_path(path, tolerance, min_cutting_radius, drape, tool_pos, lead);
            // G-PHANTOMSTAMP: the emitter feeds `blended.iter().skip(1)`
            // from where the tool stands, not from `blended[0]`. Stamp the
            // same polyline: the tool position, then `blended[1..]`. With
            // no tool position (nothing emitted yet) `blended[0]` stands in.
            let mut fed: Vec<P3> = Vec::with_capacity(blended.len());
            fed.extend(tool_pos.or_else(|| blended.first().copied()));
            fed.extend(blended.iter().skip(1).copied());
            *descents =
                stamp_fed_moves(material_stock, lut, tool_radius, drape, &fed, load.as_mut());
            shipped.record(&fed);
            blended.last().copied()
        }
        Adaptive3dSegment::Rapid(entry) => {
            // Toolpath: rapid lift to safe_z, rapid XY at safe_z,
            // peck-plunge from safe_z down to entry.z. Only the
            // peck-plunge feeds get stamped — and the net swept-tube
            // of the interleaved peck/retract feeds is just the full
            // vertical descent from safe_z to entry.
            //
            // The emitter shadow-rebinds `entry` through `drape_point`
            // on this arm before it plunges, so the descent stops at the
            // draped Z, not the raw one. Mirror that. The `RapidWithFloor`
            // arm below gets the same rebind, as in the emitter.
            let entry = drape_point(
                entry,
                drape.mesh,
                drape.index,
                drape.cutter,
                drape.stock_to_leave,
            );
            let start = P3::new(entry.x, entry.y, safe_z);
            // G-SIMCORE: the entry model is a vertical descent; the shipped
            // entry cuts the core column, so it stamps the envelope.
            material_stock.stamp_linear_segment(
                drape.entry_lut,
                tool_radius,
                start,
                entry,
                StockCutDirection::FromTop,
            );
            Some(emitted_entry_end(entry, safe_z))
        }
        Adaptive3dSegment::RapidWithFloor {
            entry,
            rapid_floor,
            contact_z,
            core_top_z,
            bore,
            ramp,
            ..
        } => {
            // Toolpath: rapid descent from safe_z (or a keep-down link) down
            // to ~rapid_floor (cleared air, no stamp), then the style entry
            // from there to entry. `descent_start_z` is the emitter's own
            // descent floor, so we don't stamp BELOW entry.z
            // (which would happen if rapid_floor < entry.z, e.g. previous
            // pass already cut DEEPER than this entry — clearing function
            // sampled the post-stamp top).
            //
            // The emitter drapes this entry as it drapes a plain `Rapid`
            // (the `fad3a56` gouge guard); mirror that too.
            let entry = &drape_point(
                entry,
                drape.mesh,
                drape.index,
                drape.cutter,
                drape.stock_to_leave,
            );
            let descent_floor = descent_start_z(Some(*rapid_floor), safe_z, entry.z);
            let start = P3::new(entry.x, entry.y, descent_floor);
            // P22b: a helix bore stamps the moves the emitter writes for it
            // (`path::emit_bore_helix`, its floor lap included) with the cut
            // table, as a cut: the stamp is the path that ships (G-SIMCORE).
            if let (
                EntryBore::Helix {
                    radius,
                    pitch,
                    floor_lap,
                },
                Some(at),
            ) = (bore, drape.bore.as_ref())
                && descent_floor > entry.z + 1e-6
            {
                let frame = planner_entry_frame(drape, at.rule.entry_clearance_mm, tolerance);
                let mut helix = crate::toolpath::Toolpath::new();
                let _refusal = super::path::emit_bore_helix(
                    &mut helix,
                    &frame,
                    entry,
                    descent_floor,
                    (
                        rapid_floor.z,
                        rapid_floor.measured,
                        Some(*contact_z),
                        *core_top_z,
                    ),
                    *radius,
                    *pitch,
                    *floor_lap,
                    0.0,
                );
                let mut fed = Vec::with_capacity(helix.moves.len() + 1);
                fed.push(start);
                fed.extend(helix.moves.iter().map(|m| m.target));
                stamp_along_path(material_stock, lut, tool_radius, &fed);
                // G-ENTRYEND: the next segment feeds from the last emitted
                // move, which the core rule can hold above `entry`.
                return fed.last().copied();
            }
            // P39: a planned ramp stamps the moves the emitter writes for it
            // (`entry_ramp::emit`), as a cut: the stamp is the path that
            // ships. The next entry of the op then reads the slot.
            if let super::entry_ramp::EntryRamp::Legs { legs, rule } = ramp
                && descent_floor > entry.z + 1e-6
            {
                let frame = planner_entry_frame(drape, rule.entry_clearance_mm, tolerance);
                let mut legs_tp = crate::toolpath::Toolpath::new();
                let _refusal = super::entry_ramp::emit(
                    &mut legs_tp,
                    &frame,
                    entry,
                    descent_floor,
                    (
                        rapid_floor.z,
                        rapid_floor.measured,
                        Some(*contact_z),
                        *core_top_z,
                    ),
                    *legs,
                    rule.angle_deg,
                    0.0,
                );
                let mut fed = Vec::with_capacity(legs_tp.moves.len() + 1);
                fed.push(start);
                fed.extend(legs_tp.moves.iter().map(|m| m.target));
                stamp_along_path(material_stock, lut, tool_radius, &fed);
                // G-ENTRYEND: as the bore above.
                return fed.last().copied();
            }
            // G-SIMCORE: as the `Rapid` arm, the envelope.
            material_stock.stamp_linear_segment(
                drape.entry_lut,
                tool_radius,
                start,
                *entry,
                StockCutDirection::FromTop,
            );
            Some(emitted_entry_end(*entry, descent_floor))
        }
        Adaptive3dSegment::Link { target, descents } => {
            // Toolpath: feed from the tool position to target, draped to
            // hold the leave as the emitter drapes it. G-PHANTOMSTAMP: the
            // emitter's `from` is its tool position (`tp.moves.last()`),
            // falling back to the target itself when nothing was emitted.
            let from = tool_pos.unwrap_or(*target);
            let draped = super::path::emitted_link_path(
                from,
                *target,
                drape.mesh,
                drape.index,
                drape.cutter,
                drape.probe,
                drape.stock_to_leave,
                tolerance,
                lead,
            );
            let mut fed: Vec<P3> = Vec::with_capacity(draped.len());
            fed.push(from);
            fed.extend(draped.iter().skip(1).copied());
            *descents = stamp_fed_moves(material_stock, lut, tool_radius, drape, &fed, None);
            draped.last().copied()
        }
        Adaptive3dSegment::Marker(_) => None,
    }
}

/// The [`super::path::EntryFrame`] of a planner copy of an entry emitter:
/// the emitter's frame, with no feed (the feed does not move a point of the
/// helix or of the ramp).
fn planner_entry_frame<'a>(
    drape: &StampDrape<'a>,
    entry_clearance_mm: f64,
    tolerance: f64,
) -> super::path::EntryFrame<'a> {
    super::path::EntryFrame {
        mesh: drape.mesh,
        index: drape.index,
        cutter: drape.cutter,
        stock_to_leave: drape.stock_to_leave,
        entry_clearance_mm,
        ramp_feed: None,
        core: crate::tool::body::core_of(drape.cutter),
        chord_lift: super::path::EntryFrame::chord_lift(drape.probe, tolerance),
    }
}

/// Where `segments_to_toolpath` leaves the tool after an entry that the
/// planner stamps as a vertical descent (`stamp_emitted_segment`, the
/// `Rapid` arm and the envelope): at the draped `entry` when the style
/// emitter ran (`descent_floor > entry.z + 1e-6`), else at the descent floor
/// over the entry XY, where the rapid (or the keep-down link) stopped.
///
/// The peck ladder and each plunge end at `entry`. A helix or a ramp ends
/// there too, unless the chord lift raised one of its points and the tool
/// has a centre core: the core rule then can hold the last move above
/// `entry` (`dressup::entry_descent::hold_entry_chords`). So the bore and
/// the planned ramp read the end of their own stamped path (G-ENTRYEND).
/// This function does not see such a hold on a helix or a ramp that the
/// planner stamps as a vertical descent.
fn emitted_entry_end(entry: P3, descent_floor: f64) -> P3 {
    if descent_floor > entry.z + 1e-6 {
        entry
    } else {
        P3::new(entry.x, entry.y, descent_floor)
    }
}

/// Read an entry's rapid floor and its keep-down proof from the planner
/// stock, BEFORE the entry is stamped.
///
/// - The floor is the conservative stock top over a disc of
///   `drape.entry_floor_radius` at the entry XY: the highest the material
///   can stand anywhere under the tool (and under the helix turns). Above it
///   the emitter rapids; below it the entry style emitter feeds. This is the
///   read the descent optimiser uses (A/M10), so a rib narrower than one cell
///   cannot hide from it.
/// - The proof ([`StayDownProof`]) is the conservative stock top on the
///   swept tool disc from the previous planner position to the entry. It is
///   written only inside the stay-down distance.
///
/// With no stock under the disc (off the grid), the entry stays a plain
/// `Rapid`: the emitter then feeds from safe Z and takes no keep-down link.
///
/// G-CENTRECUT (operator rule 2026-12-19: "the r18 should always ramp or
/// helix a big enough area to cut that center core"): a tool that does not
/// cut at its centre never plunges its core. Where the style emitter of
/// the entry refuses the draped entry ([`core_entry_refused`]), the entry
/// has no core-legal descent to the level floor: the return is `None`, and
/// the caller leaves the region at this level ([`PlannerCursor`]).
fn plan_entry(
    material_stock: &TriDexelStock,
    tool_radius: f64,
    last_pos: Option<P3>,
    entry: P3,
    safe_z: f64,
    tolerance: f64,
    drape: &StampDrape<'_>,
) -> Option<Adaptive3dSegment> {
    // P22b: the bore of a helix entry with a bore rule; the floor read
    // covers its hole (`R + radius`) instead of the op-wide disc.
    let bore = drape
        .bore
        .map_or(EntryBore::OpStyle, |at| at.entry_bore(entry));
    let floor_radius = match bore {
        EntryBore::Helix { radius, .. } => tool_radius + radius,
        EntryBore::Fallback { .. } => tool_radius,
        EntryBore::OpStyle => drape.entry_floor_radius,
    };
    let Some(rapid_floor_z) =
        material_stock.max_conservative_top_z_in_disc(entry.x, entry.y, floor_radius)
    else {
        return Some(Adaptive3dSegment::Rapid(entry));
    };
    let stay_down = last_pos.and_then(|from| {
        let dx = entry.x - from.x;
        let dy = entry.y - from.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if drape.stay_down_mm <= 0.0 || dist > drape.stay_down_mm {
            return None;
        }
        Some(StayDownProof {
            from,
            ceiling_z: super::keep_down::corridor_ceiling_z(
                material_stock,
                from,
                entry,
                tool_radius,
            ),
        })
    });
    // The helix or ramp starts above the cell-centre read; the rapid floor
    // keeps the sliver-safe one.
    let contact_z = material_stock
        .max_top_z_in_disc(entry.x, entry.y, floor_radius)
        .map_or(rapid_floor_z, |z| z.min(rapid_floor_z));
    // P39: an entry that ramps gets its legs here, where the stock, the
    // model and the centre boundary are in scope, and the two reads cover
    // the swept footprint of the legs (never under the disc reads).
    let ramp_rule = match bore {
        EntryBore::OpStyle => drape.ramp,
        EntryBore::Fallback { ramp_angle_deg, .. } => {
            drape.bore.map(|at| super::entry_ramp::RampRule {
                angle_deg: ramp_angle_deg,
                entry_clearance_mm: at.rule.entry_clearance_mm,
            })
        }
        EntryBore::Helix { .. } => None,
    };
    let planned = ramp_rule.map(|rule| {
        let draped = drape_point(
            &entry,
            drape.mesh,
            drape.index,
            drape.cutter,
            drape.stock_to_leave,
        );
        super::entry_ramp::plan(material_stock, tool_radius, draped, rule, drape)
    });
    let ramp = planned
        .as_ref()
        .map_or(super::entry_ramp::EntryRamp::OpStyle, |p| p.ramp);
    let (rapid_floor_z, contact_z) = match planned.and_then(|p| p.footprint_tops) {
        Some((floor, contact)) => {
            let floor = rapid_floor_z.max(floor);
            (floor, contact_z.max(contact).min(floor))
        }
        None => (rapid_floor_z, contact_z),
    };
    // G-BOARDRAPID: an entry into unknown space below the stock bottom keeps
    // its rapid above the bottom. The contact start does not move.
    let rapid_floor = RapidFloor {
        z: rapid_floor_z.max(material_stock.rapid_limit_z(entry.x, entry.y, floor_radius, entry.z)),
        // Row 22: the read of the wood, before the limit.
        measured: crate::dressup::top_is_measured(rapid_floor_z, drape.fresh_top),
    };
    // P22-0c-3: the wood under the core disc, for the static plunge check.
    let core_top_z = crate::tool::body::core_of(drape.cutter).and_then(|core| {
        crate::stock::contact::core_material_top(material_stock, &core, entry.x, entry.y)
    });
    let reads = EntryReads {
        rapid_floor,
        contact_z,
        core_top_z,
        bore,
        ramp,
        ramp_rule,
    };
    if core_entry_refused(&entry, &reads, safe_z, tolerance, drape) {
        return None;
    }
    Some(Adaptive3dSegment::RapidWithFloor {
        entry,
        rapid_floor,
        contact_z,
        core_top_z,
        stay_down,
        bore,
        ramp,
    })
}

/// The reads of one entry that its style emitter takes
/// (`path::segments_to_toolpath`, the `RapidWithFloor` arm).
struct EntryReads {
    rapid_floor: RapidFloor,
    contact_z: f64,
    core_top_z: Option<f64>,
    bore: EntryBore,
    ramp: super::entry_ramp::EntryRamp,
    /// The ramp rule of the entry, or `None` when it does not ramp.
    ramp_rule: Option<super::entry_ramp::RampRule>,
}

/// The planner copy of the style emitter of an entry at `entry` (draped),
/// as `path::segments_to_toolpath` writes it into `tp`: the bore helix
/// (`path::emit_bore_helix`) or the ramp (`entry_ramp::emit`). Returns
/// `None` when the emitter writes no style entry here (the column is open,
/// or the entry is not a bore and does not ramp), else `Some` with the
/// G-CENTRECUT refusal of the emitter.
fn emit_style_entry(
    tp: &mut crate::toolpath::Toolpath,
    entry: &P3,
    reads: &EntryReads,
    safe_z: f64,
    tolerance: f64,
    drape: &StampDrape<'_>,
) -> Option<Option<crate::compute::tool_config::NonCentreCuttingRefusal>> {
    let descent_floor = descent_start_z(Some(reads.rapid_floor), safe_z, entry.z);
    if descent_floor <= entry.z + 1e-6 {
        return None;
    }
    let tops = (
        reads.rapid_floor.z,
        reads.rapid_floor.measured,
        Some(reads.contact_z),
        reads.core_top_z,
    );
    if let (
        EntryBore::Helix {
            radius,
            pitch,
            floor_lap,
        },
        Some(at),
    ) = (reads.bore, drape.bore.as_ref())
    {
        let frame = planner_entry_frame(drape, at.rule.entry_clearance_mm, tolerance);
        return Some(super::path::emit_bore_helix(
            tp,
            &frame,
            entry,
            descent_floor,
            tops,
            radius,
            pitch,
            floor_lap,
            0.0,
        ));
    }
    let rule = reads.ramp_rule?;
    let legs = match reads.ramp {
        super::entry_ramp::EntryRamp::Legs { legs, .. } => legs,
        // The emitter's ramp along +X (`segments_to_toolpath`).
        super::entry_ramp::EntryRamp::OpStyle => crate::dressup::RampLegs::along((1.0, 0.0)),
        // The peck ladder of a centre-cutting tool: no refusal.
        super::entry_ramp::EntryRamp::Peck => return None,
    };
    let frame = planner_entry_frame(drape, rule.entry_clearance_mm, tolerance);
    Some(super::entry_ramp::emit(
        tp,
        &frame,
        entry,
        descent_floor,
        tops,
        legs,
        rule.angle_deg,
        0.0,
    ))
}

/// G-CENTRECUT: does the style emitter of a tool with a core refuse the
/// entry at `entry`, draped to the level floor?
///
/// The emitter refuses where no ramp or helix at the core limit gets down
/// to the entry (`dressup::emit_ramp`: every direction of the descent
/// replan fails, as at the bottom of a pit whose walls rise faster than the
/// ramp). It then plunges the core straight into the wood. A centre-cutting
/// tool never refuses (`false`), so its plan stays bit for bit.
fn core_entry_refused(
    entry: &P3,
    reads: &EntryReads,
    safe_z: f64,
    tolerance: f64,
    drape: &StampDrape<'_>,
) -> bool {
    if crate::tool::body::core_of(drape.cutter).is_none() {
        return false;
    }
    let draped = drape_point(
        entry,
        drape.mesh,
        drape.index,
        drape.cutter,
        drape.stock_to_leave,
    );
    let mut scratch = crate::toolpath::Toolpath::new();
    matches!(
        emit_style_entry(&mut scratch, &draped, reads, safe_z, tolerance, drape),
        Some(Some(_))
    )
}

/// The planner's link gate: may the tool feed from `lp` to `first` at
/// depth instead of an entry? The distance cap is
/// `path.rs::default_max_link_dist`; `is_clear_path_3d` admits a bite of one
/// Depth/Pass (a side entry cuts like a cut); a link that goes down must go
/// through air (`link_footprint_ok`).
pub(super) fn side_link_ok(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    lp: P3,
    first: P3,
) -> bool {
    let dx = first.x - lp.x;
    let dy = first.y - lp.y;
    (dx * dx + dy * dy).sqrt() < ctx.max_link_dist
        && is_clear_path_3d(
            material_stock,
            surface_hm,
            lp,
            first,
            ctx.stock_to_leave,
            ctx.depth_per_pass,
        )
        && link_footprint_ok(
            material_stock,
            lp,
            first,
            ctx.tool_radius,
            ctx.depth_per_pass,
        )
}

/// The footprint rule of a planner `Link`.
///
/// `is_clear_path_3d` reads the tool CENTRE line only. This test reads the
/// whole tool footprint (cell centres inside `radius` minus one cell, so the
/// wall that the tool just cut beside is not read as a bite) along the link:
///
/// - A level link (drop within the dexel noise) may bite at most `max_bite`
///   (one Depth/Pass) above the link line: a side entry cuts like a cut.
/// - A link that goes down may bite nothing: a steep link into stock is a
///   plunge at the cutting feed.
fn link_footprint_ok(stock: &TriDexelStock, from: P3, to: P3, radius: f64, max_bite: f64) -> bool {
    let bite = if to.z >= from.z - LINK_DESCENT_NOISE_MM {
        max_bite.max(0.0) + LINK_DESCENT_NOISE_MM
    } else {
        LINK_DESCENT_NOISE_MM
    };
    let cs = stock.z_grid.cell_size;
    let probe = (radius - cs).max(cs);
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let n = ((dx * dx + dy * dy).sqrt() / (cs * 0.5)).ceil().max(1.0) as usize;
    (0..=n).all(|k| {
        let t = k as f64 / n as f64;
        let z = from.z + (to.z - from.z) * t;
        stock
            .max_top_z_in_disc(from.x + dx * t, from.y + dy * t, probe)
            .is_none_or(|top| top <= z + bite)
    })
}

/// Dexel noise on a link height reading (the value
/// `search.rs::is_clear_path_3d` uses).
const LINK_DESCENT_NOISE_MM: f64 = 0.5;

/// [`super::StepSplit::StockDepth`]: the deepest axial engagement (mm) of a
/// feed move from `p` to `q` with a tool of `radius`: at each sample along
/// the move (every half cell, as `keep_down::corridor_ceiling_z`), the
/// conservative stock top over the disc less the tool's Z there.
/// `NEG_INFINITY` when the move is off the grid.
pub(super) fn step_axial_depth(stock: &TriDexelStock, p: P3, q: P3, radius: f64) -> f64 {
    let dx = q.x - p.x;
    let dy = q.y - p.y;
    let len = (dx * dx + dy * dy).sqrt();
    let step = (stock.z_grid.cell_size * 0.5).max(1e-3);
    let n = (len / step).ceil().max(1.0) as usize;
    (0..=n)
        .filter_map(|k| {
            let t = k as f64 / n as f64;
            let z = p.z + t * (q.z - p.z);
            stock
                .max_conservative_top_z_in_disc(p.x + dx * t, p.y + dy * t, radius)
                .map(|top| top - z)
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// The answer of [`step_verdict`] for one lifted step of a slice cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum StepVerdict {
    /// The step stays in the run, at the feed of the run.
    Cut,
    /// The step is a cut of its own, at `factor` of the cut feed.
    Capped {
        factor: f64,
        source: super::FeedCapSource,
    },
    /// The run ends, and an entry replaces the step.
    Split,
}

/// What [`step_verdict`] reads of one lifted step.
#[derive(Debug, Clone, Copy)]
pub(super) struct StepRead {
    /// The path shape flags the step: a large Z change, or a steep slope.
    pub(super) shape_split: bool,
    /// The step meets stock deeper than one Depth/Pass plus the clearance
    /// ([`step_axial_depth`]). Read only on a `shape_split` step.
    pub(super) deep: bool,
    /// The chip-area load ([`step_load`]). 0: no stock stands over the dexel
    /// allowance.
    pub(super) load: f64,
    /// The pass ceiling `c`.
    pub(super) ceiling: f64,
    /// Both ends lie in one engaged run: no engagement change at the step.
    pub(super) in_engaged_run: bool,
    /// The answer of [`capped_step_factor`].
    pub(super) factor: f64,
    /// The factor of the open 2D cap.
    pub(super) outer: Option<f64>,
}

/// The ONE rule of a lifted step of a Geodesic Adaptive slice under
/// [`super::StepSplit::StockDepth`]: cut it, cut it at a capped feed, or
/// replace it with an entry. The first rule that holds decides:
///
/// 1. Not in one engaged run: split a step that the shape flags and that is
///    `deep` or over the ceiling (D43), else cut.
/// 2. Split a `deep` step that the shape flags, and every step over a full
///    slot ([`crate::adaptive::path::FULL_SLOT_LOAD`]). A flat step has no
///    depth test: it stays at the level, and the conservative disc depth
///    reads the columns that a wall-side disc only grazes.
/// 3. Cut a step at or under the ceiling.
/// 4. Cap a step over the ceiling (D65, P22f-2a). A flat step whose factor is
///    the open 2D cap gets no second cap.
pub(super) fn step_verdict(read: &StepRead) -> StepVerdict {
    let over = read.load > read.ceiling;
    if !read.in_engaged_run {
        return if read.shape_split && (read.deep || over) {
            StepVerdict::Split
        } else {
            StepVerdict::Cut
        };
    }
    if (read.shape_split && read.deep) || read.load > crate::adaptive::path::FULL_SLOT_LOAD {
        return StepVerdict::Split;
    }
    if !over {
        return StepVerdict::Cut;
    }
    if read.shape_split {
        StepVerdict::Capped {
            factor: read.factor,
            source: super::FeedCapSource::CappedSplit3d,
        }
    } else if read.outer.is_none_or(|outer| read.factor < outer) {
        StepVerdict::Capped {
            factor: read.factor,
            source: super::FeedCapSource::StockRead3d,
        }
    } else {
        StepVerdict::Cut
    }
}

/// D65: the feed factor of a draped step admitted as a capped cut (Geodesic
/// Adaptive): the load factor `c / L` (`geodesic::feed_caps`'s law), at
/// most the 2D cap `outer` of the cut it lies on. Never above 1. The descent
/// rate has its own owner ([`stamp_emitted_segment`], G-DROPFEED).
pub(super) fn capped_step_factor(ceiling: f64, load: f64, outer: Option<f64>) -> f64 {
    let factor = if load > 0.0 { ceiling / load } else { 1.0 };
    factor.min(outer.unwrap_or(1.0)).min(1.0)
}

/// The travel that one load read covers, in cells. In two cells of travel
/// each lateral strip of one cell gets a cell at each heading, so no strip
/// reads empty in solid wood. The exception is a few strips at the rim of a
/// wide tool, where the front of the tool is oblique to the strip.
const LOAD_WINDOW_CELLS: f64 = 2.0;

/// One step of an open [`LoadWindow`].
struct LoadStep {
    /// The index of the move that holds the step.
    of_move: usize,
    travel: f64,
    /// The lateral strip of a cell, and the wood over the cutter there.
    lost: Vec<(i64, f64)>,
}

/// The ONE window of the load reads ([`shipped_loads`], [`step_load_on`]):
/// the last steps of the tool that together cover [`LOAD_WINDOW_CELLS`].
struct LoadWindow {
    length: f64,
    travel: f64,
    steps: std::collections::VecDeque<LoadStep>,
}

impl LoadWindow {
    fn new(cell_size: f64) -> Self {
        Self {
            length: LOAD_WINDOW_CELLS * cell_size,
            travel: 0.0,
            steps: std::collections::VecDeque::new(),
        }
    }

    /// A next step of `travel` makes the first step leave the window.
    fn drops_at(&self, travel: f64) -> bool {
        self.steps
            .front()
            .is_some_and(|first| self.travel + travel - first.travel >= self.length - 1e-9)
    }

    /// Add a step, and drop the steps that the window does not need.
    fn push(&mut self, step: LoadStep) {
        self.travel += step.travel;
        self.steps.push_back(step);
        while self.drops_at(0.0)
            && let Some(first) = self.steps.front()
        {
            self.travel -= first.travel;
            self.steps.pop_front();
        }
    }

    fn is_whole(&self) -> bool {
        self.travel >= self.length - 1e-9
    }

    fn clear(&mut self) {
        self.steps.clear();
        self.travel = 0.0;
    }

    /// The deepest wood of each lateral strip that has wood, in the order of
    /// the strips.
    fn deepest(&self) -> impl Iterator<Item = (i64, f64)> + use<> {
        let lost = || self.steps.iter().flat_map(|step| &step.lost);
        let first = lost().map(|&(strip, _)| strip).min().unwrap_or(0);
        let last = lost().map(|&(strip, _)| strip).max().unwrap_or(first);
        let mut depths = vec![0.0_f64; (last - first) as usize + 1];
        for &(strip, depth) in lost() {
            if let Some(deepest) = depths.get_mut((strip - first) as usize) {
                *deepest = deepest.max(depth);
            }
        }
        (first..).zip(depths).filter(|&(_, depth)| depth > 0.0)
    }
}

/// The column tops that one planner step meets, each cut down by the samples
/// of the step so far. A dense block, because the planner reads each step.
struct StepTops<'a> {
    top_at: &'a dyn Fn(usize, usize) -> f64,
    row0: usize,
    col0: usize,
    cols: usize,
    /// NaN: not read yet.
    tops: Vec<f64>,
}

impl<'a> StepTops<'a> {
    /// The block that a tool of `radius` covers from `a` to `b`.
    fn new(
        grid: &crate::stock::dexel::DexelGrid,
        top_at: &'a dyn Fn(usize, usize) -> f64,
        radius: f64,
        a: (f64, f64),
        b: (f64, f64),
    ) -> Self {
        let cs = grid.cell_size;
        let span = |a: f64, b: f64, origin: f64, len: usize| {
            let low = ((a.min(b) - radius - origin) / cs).floor().max(0.0) as usize;
            let high = ((a.max(b) + radius - origin) / cs).ceil().max(0.0) as usize;
            (low, (high + 1).min(len).saturating_sub(low))
        };
        let (col0, cols) = span(a.0, b.0, grid.origin_u, grid.cols);
        let (row0, rows) = span(a.1, b.1, grid.origin_v, grid.rows);
        Self {
            top_at,
            row0,
            col0,
            cols,
            tops: vec![f64::NAN; rows * cols],
        }
    }

    /// The top of the column now; then the tool cuts it down to `z`.
    fn cut(&mut self, (row, col): (usize, usize), z: f64) -> f64 {
        let at = (row - self.row0) * self.cols + (col - self.col0);
        let Some(held) = self.tops.get_mut(at) else {
            return (self.top_at)(row, col).min(z);
        };
        let top = if held.is_nan() {
            (self.top_at)(row, col)
        } else {
            *held
        };
        *held = top.min(z);
        top
    }
}

/// Call `f` for each grid cell under the tool at (`x`, `y`), with its row and
/// column, its offset from the tool axis, and the square of that offset.
fn for_cells_under_tool(
    grid: &crate::stock::dexel::DexelGrid,
    tool_radius: f64,
    (x, y): (f64, f64),
    mut f: impl FnMut((usize, usize), (f64, f64), f64),
) {
    let cs = grid.cell_size;
    let r_cells = (tool_radius / cs).ceil() as isize;
    let col0 = ((x - grid.origin_u) / cs).round() as isize;
    let row0 = ((y - grid.origin_v) / cs).round() as isize;
    let on_grid = |at: isize, len: usize| {
        let low = (at - r_cells).max(0) as usize;
        low..((at + r_cells + 1).max(0) as usize).min(len)
    };
    for row in on_grid(row0, grid.rows) {
        let ey = grid.origin_v + row as f64 * cs - y;
        for col in on_grid(col0, grid.cols) {
            let ex = grid.origin_u + col as f64 * cs - x;
            let d_sq = ex * ex + ey * ey;
            if d_sq > tool_radius * tool_radius {
                continue;
            }
            f((row, col), (ex, ey), d_sq);
        }
    }
}

/// Row 27: the chip-area load of each fed move of the shipped polyline `fed`,
/// on the stock before the cut
/// ([`crate::tool_load::load_fraction::chip_load_fraction`]).
///
/// The tool goes along `fed` in steps of half a cell. Each step takes its wood
/// out of a local copy of the columns it meets, so a move sees the cuts of the
/// moves before it. The depth of a strip is the wood that the strip loses in
/// one window ([`LoadWindow`]) over the travel of the window. A window
/// counts for the move that holds the largest part of its travel (for each of
/// them if they are equal), and the load of a move is the highest load of its
/// windows. So a steep descent does not slow the long move after it. A move
/// that no window counts for takes the highest load of the windows that it
/// lies in: no move goes without a read.
///
/// [`step_load`] does not serve here: it reads one planner step, where the
/// wood of the run before the step can still stand, so it takes the deepest
/// wood of a strip and not the wood that the strip loses.
fn shipped_loads(
    stock: &TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    depth_per_pass: f64,
    fed: &[P3],
) -> Vec<f64> {
    let grid = &stock.z_grid;
    let cs = grid.cell_size;
    let moves = fed.len().saturating_sub(1);
    if cs <= 0.0 {
        return vec![0.0; moves];
    }
    // The highest load of the windows that count for a move, and of the
    // windows that a move lies in.
    let mut own: Vec<Option<f64>> = vec![None; moves];
    let mut touched = vec![0.0_f64; moves];
    let mut tops: std::collections::HashMap<(usize, usize), f64> = std::collections::HashMap::new();
    let mut window = LoadWindow::new(cs);
    // The wood of the window, over its travel or over `length` if it is longer.
    let mut close = |window: &LoadWindow| {
        let steps = &window.steps;
        let travel = if window.is_whole() {
            window.travel
        } else {
            window.length
        };
        let mut strips: std::collections::BTreeMap<i64, f64> = std::collections::BTreeMap::new();
        for (strip, lost) in steps.iter().flat_map(|step| &step.lost) {
            *strips.entry(*strip).or_insert(0.0) += lost * cs / travel;
        }
        let load = crate::tool_load::load_fraction::chip_load_fraction(
            depth_per_pass,
            2.0 * tool_radius,
            strips,
            cs,
        );
        let mut parts: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
        for step in steps {
            *parts.entry(step.of_move).or_insert(0.0) += step.travel;
        }
        let largest = parts.values().copied().fold(0.0, f64::max);
        for (k, part) in parts {
            if let Some(held) = touched.get_mut(k) {
                *held = held.max(load);
            }
            if part >= largest - 1e-9
                && let Some(held) = own.get_mut(k)
            {
                *held = Some(held.map_or(load, |h| h.max(load)));
            }
        }
    };
    for (k, pair) in fed.windows(2).enumerate() {
        let &[p, q] = pair else { continue };
        let (dx, dy, dz) = (q.x - p.x, q.y - p.y, q.z - p.z);
        let xy = dx.hypot(dy);
        // The feed holds along the 3D length, so the wood is per 3D travel.
        let len = xy.hypot(dz);
        // A move with no XY length has no heading and no chip area; its rate
        // is the plunge. It ends the window.
        let level = xy > 1e-9;
        let (nx, ny) = if level {
            (-dy / xy, dx / xy)
        } else {
            (0.0, 0.0)
        };
        if !level {
            if !window.is_whole() {
                close(&window);
            }
            window.clear();
        }
        let n = (len / (cs * 0.5)).ceil().max(1.0) as usize;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let (x, y, z) = (p.x + dx * t, p.y + dy * t, p.z + dz * t);
            let mut lost: Vec<(i64, f64)> = Vec::new();
            for_cells_under_tool(grid, tool_radius, (x, y), |(row, col), (ex, ey), d_sq| {
                let Some(h) = lut.height_at_dist_sq(d_sq) else {
                    return;
                };
                let top = tops
                    .entry((row, col))
                    .or_insert_with(|| super::stock_top_z_at(stock, row, col));
                if *top > z + h {
                    if level {
                        let strip = ((ex * nx + ey * ny) / cs).round() as i64;
                        lost.push((strip, *top - (z + h)));
                    }
                    *top = z + h;
                }
            });
            if !level {
                continue;
            }
            window.push(LoadStep {
                of_move: k,
                travel: len / n as f64,
                lost,
            });
            if window.is_whole() {
                close(&window);
            }
        }
    }
    // A cut shorter than one window: its wood over the whole window.
    if !window.is_whole() {
        close(&window);
    }
    own.into_iter()
        .zip(touched)
        .map(|(own, touched)| own.unwrap_or(touched))
        .collect()
}

/// The cutter and the pass a step's load is read against: the cutter's
/// radial profile, its diameter, and the op's Depth/Pass.
pub(super) struct StepLoadCutter<'a> {
    pub(super) lut: &'a RadialProfileLUT,
    pub(super) diameter: f64,
    pub(super) depth_per_pass: f64,
}

/// How far a step load reads past the end of its move (row 56).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadReach {
    /// To the end of the move. For a reader that gives the highest load of
    /// many moves to a whole run (`level_contour::run_feed_cap`): wood in
    /// front of one short move, which the run turns away from, must not slow
    /// the whole run.
    Move,
    /// At least one whole [`LoadWindow`]: from the end of a shorter move the
    /// tool goes on level along the same heading. For a reader that decides
    /// one step ([`step_verdict`]): most planner steps are shorter than the
    /// window, and a part of a window under-reads a slot.
    WholeWindow,
}

/// [`super::StepSplit::StockDepth`]: the highest chip-area load of a feed
/// move from `p` to `q` with a tool of `radius`, read on the 3D planner stock
/// by the one load ([`crate::tool_load::load_fraction::chip_load_fraction`]).
/// At each sample along the move (every half cell, as [`step_axial_depth`]),
/// each grid cell inside the disc whose stock stands above the cutter there
/// (its tip plus the profile height at the cell, plus `clearance`, the
/// dexel allowance) engages its depth above the cutter; the cells are binned
/// in lateral strips one cell apart across the move's XY heading. A strip
/// holds its deepest wood over the last [`LoadWindow`] of travel (row 56): one
/// sample alone meets half a cell of new wood, where some strips hold no cell
/// centre. The read covers at least one window ([`LoadReach::WholeWindow`]).
/// A cell an earlier sample of this move passed within R
/// counts at most at that sample's Z (an earlier sample cut it down to its
/// own Z, and no lower): a descent sweeps nothing below its own path, so the
/// stock it descends into still counts. 0 for a move with no XY length (its
/// depth is [`step_axial_depth`]'s).
pub(super) fn step_load(
    stock: &TriDexelStock,
    p: P3,
    q: P3,
    radius: f64,
    clearance: f64,
    cutter: &StepLoadCutter<'_>,
) -> f64 {
    step_load_on(
        stock,
        &|row, col| super::stock_top_z_at(stock, row, col),
        p,
        q,
        radius,
        clearance,
        cutter,
        LoadReach::WholeWindow,
    )
}

/// [`step_load`] with the column top of each cell read by `top_at` in place
/// of the planner stock, and with the caller's `reach`. C4's contour on each
/// level reads the planner stock together with the reach band, which the
/// boundary clear took out of it.
#[expect(
    clippy::too_many_arguments,
    reason = "the inputs of step_load, the column read and the reach"
)]
pub(super) fn step_load_on(
    stock: &TriDexelStock,
    top_at: &dyn Fn(usize, usize) -> f64,
    p: P3,
    q: P3,
    radius: f64,
    clearance: f64,
    cutter: &StepLoadCutter<'_>,
    reach: LoadReach,
) -> f64 {
    step_load_on_with(stock, top_at, p, q, radius, clearance, cutter, reach, None)
}

/// The worst-window read of a step (P22f-2c, P22f-2d probes): the lateral
/// strips (index, deepest standing depth) and each counted cell (strip,
/// centre x, centre y, distance from the tool axis, column top, cutter floor
/// there).
#[derive(Debug, Clone, Default)]
pub(super) struct WorstSample {
    pub(super) strips: Vec<(i64, f64)>,
    pub(super) cells: Vec<(i64, f64, f64, f64, f64, f64)>,
}

/// [`step_load_on`], and with `worst` the read of the window that gives the
/// load (P22f-2c probe).
#[expect(
    clippy::too_many_arguments,
    reason = "the inputs of step_load_on and one optional out-parameter"
)]
fn step_load_on_with(
    stock: &TriDexelStock,
    top_at: &dyn Fn(usize, usize) -> f64,
    p: P3,
    q: P3,
    radius: f64,
    clearance: f64,
    cutter: &StepLoadCutter<'_>,
    reach: LoadReach,
    mut worst: Option<&mut WorstSample>,
) -> f64 {
    let grid = &stock.z_grid;
    let cs = grid.cell_size;
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 || cs <= 0.0 {
        return 0.0;
    }
    let (nx, ny) = (-dy / len, dx / len);
    let n = (len / (cs * 0.5).max(1e-3)).ceil().max(1.0) as usize;
    let step_travel = len / n as f64;
    let mut window = LoadWindow::new(cs);
    let last = match reach {
        LoadReach::Move => n,
        LoadReach::WholeWindow => n.max((window.length / step_travel - 1e-9).ceil() as usize),
    };
    let end = last as f64 / n as f64;
    let mut tops = StepTops::new(
        grid,
        top_at,
        radius,
        (p.x, p.y),
        (p.x + dx * end, p.y + dy * end),
    );
    let mut cells = std::collections::VecDeque::new();
    let mut highest = 0.0_f64;
    for k in 0..=last {
        let t = k as f64 / n as f64;
        let (x, y) = (p.x + dx * t, p.y + dy * t);
        let z = p.z + t.min(1.0) * (q.z - p.z);
        let mut lost: Vec<(i64, f64)> = Vec::new();
        let mut sample = Vec::new();
        for_cells_under_tool(grid, radius, (x, y), |(row, col), (ex, ey), d_sq| {
            let top = tops.cut((row, col), z);
            // The profile is at or over the tip, so most columns stop here.
            if top <= z + clearance {
                return;
            }
            let Some(h) = cutter.lut.height_at_dist_sq(d_sq) else {
                return;
            };
            let floor = z + h;
            if top <= floor + clearance {
                return;
            }
            let strip = ((ex * nx + ey * ny) / cs).round() as i64;
            lost.push((strip, top - floor));
            if worst.is_some() {
                sample.push((strip, x + ex, y + ey, ex.hypot(ey), top, floor));
            }
        });
        let travel = if k == 0 { 0.0 } else { step_travel };
        window.push(LoadStep {
            of_move: 0,
            travel,
            lost,
        });
        if worst.is_some() {
            cells.push_back(sample);
            while cells.len() > window.steps.len() {
                cells.pop_front();
            }
        }
        // The load can only rise until a step leaves the window, so only the
        // window before that, and the last one, can hold the highest load.
        if k < last && !window.drops_at(step_travel) {
            continue;
        }
        let load = crate::tool_load::load_fraction::chip_load_fraction(
            cutter.depth_per_pass,
            cutter.diameter,
            window.deepest(),
            cs,
        );
        if load > highest
            && let Some(out) = worst.as_deref_mut()
        {
            out.strips = window.deepest().collect();
            out.cells = cells.iter().flatten().copied().collect();
        }
        highest = highest.max(load);
    }
    highest
}

/// P22f-2c probe (test-support only): the inputs of the 3D stock read at
/// the planner steps that lie on named emitted moves, so a test can set
/// them beside the simulated samples of the same moves. Armed by the test;
/// no product reader.
#[cfg(feature = "test-support")]
pub mod step_probe {
    use crate::geo::{P2, P3, point_to_segment_distance};

    /// One planner step's stock read.
    #[derive(Debug, Clone)]
    pub struct StepRead {
        /// The index of the armed target the step lies on.
        pub target: usize,
        pub prev: P3,
        pub curr: P3,
        /// The shape rule flags it (`|dz|` or slope over its limits).
        pub shape_split: bool,
        /// `step_axial_depth`: the conservative stock depth over the disc.
        pub axial_depth: f64,
        /// `step_load` and the pass ceiling `c` it is read against.
        pub load: f64,
        pub ceiling: f64,
        pub clearance: f64,
        /// The planner stock cell and the Depth/Pass the load normalises by.
        pub cell_mm: f64,
        pub depth_per_pass: f64,
        /// The lateral strips (index, deepest standing depth above the
        /// cutter) of the window that gives the load.
        pub worst_strips: Vec<(i64, f64)>,
        /// Each counted cell of that window (P22f-2d): strip, centre x,
        /// centre y, distance from the tool axis, column top, cutter floor.
        pub worst_cells: Vec<(i64, f64, f64, f64, f64, f64)>,
    }

    struct Armed {
        targets: Vec<(P3, P3)>,
        reach: f64,
        reads: Vec<StepRead>,
    }

    static PROBE: std::sync::Mutex<Option<Armed>> = std::sync::Mutex::new(None);

    /// Arm the probe: record each planner step whose two ends lie within
    /// `reach` (XY) of one of the target segments.
    pub fn arm(targets: Vec<(P3, P3)>, reach: f64) {
        if let Ok(mut guard) = PROBE.lock() {
            *guard = Some(Armed {
                targets,
                reach,
                reads: Vec::new(),
            });
        }
    }

    /// Disarm the probe and hand back its reads.
    pub fn take() -> Vec<StepRead> {
        PROBE
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .map(|armed| armed.reads)
            .unwrap_or_default()
    }

    /// The target a step lies on, when the probe is armed.
    pub(super) fn target_of(prev: P3, curr: P3) -> Option<usize> {
        let guard = PROBE.lock().ok()?;
        let armed = guard.as_ref()?;
        let near = |p: P3, a: P3, b: P3| {
            point_to_segment_distance(&P2::new(p.x, p.y), &P2::new(a.x, a.y), &P2::new(b.x, b.y))
                <= armed.reach
        };
        armed
            .targets
            .iter()
            .position(|&(a, b)| near(prev, a, b) && near(curr, a, b))
    }

    pub(super) fn record(read: StepRead) {
        if let Ok(mut guard) = PROBE.lock()
            && let Some(armed) = guard.as_mut()
        {
            armed.reads.push(read);
        }
    }
}

/// Helper to push a segment and stamp its simulator-equivalent swept
/// material removal in one call.
///
/// With a boundary the segment first passes the clip
/// (`centre_clip::clip_segment`): the planner pushes and stamps only the
/// pieces the session's boundary clip keeps (G-BOUNDARYPHANTOM).
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn push_segment_with_stamp(
    segments: &mut Vec<Adaptive3dSegment>,
    material_stock: &mut TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    cursor: &mut PlannerCursor,
    segment: Adaptive3dSegment,
    safe_z: f64,
    tolerance: f64,
    min_cutting_radius: f64,
    drape: &StampDrape<'_>,
) {
    let Some(clip) = drape.centre_clip else {
        push_segment_with_stamp_unclipped(
            segments,
            material_stock,
            lut,
            tool_radius,
            cursor,
            segment,
            safe_z,
            tolerance,
            min_cutting_radius,
            drape,
        );
        return;
    };
    for piece in clip_segment(clip, cursor, segment) {
        push_segment_with_stamp_unclipped(
            segments,
            material_stock,
            lut,
            tool_radius,
            cursor,
            piece,
            safe_z,
            tolerance,
            min_cutting_radius,
            drape,
        );
    }
}

/// G-CENTRECUT: the regions of the level at `z_level` without the parts
/// that lie under a region that a higher level left because no entry had a
/// core-legal descent (`LeftWhy::NoCoreEntry`). The core cannot reach the
/// lower level there either: the wood of the higher level stands, and a cut
/// under it would take more than one Depth/Pass. Each such part is a left
/// piece with the same reason at this level. A tool that cuts at its
/// centre never leaves a region so, and keeps `regions`.
pub(super) fn leave_no_core_entry_parts(
    ctx: &ClearZLevelContext<'_>,
    z_level: f64,
    regions: Vec<crate::polygon::Polygon2>,
) -> Vec<crate::polygon::Polygon2> {
    let blocked: Vec<crate::polygon::Polygon2> = ctx
        .unplanned
        .borrow()
        .iter()
        .filter(|u| u.why == super::LeftWhy::NoCoreEntry && u.z_level > z_level + 1e-9)
        .map(|u| u.outline.clone())
        .collect();
    if blocked.is_empty() {
        return regions;
    }
    let blocked = crate::polygon::Polygon2::union_all(&blocked);
    let mut kept = Vec::with_capacity(regions.len());
    for (region_idx, region) in regions.iter().enumerate() {
        let left: Vec<crate::polygon::Polygon2> = blocked
            .iter()
            .flat_map(|b| region.intersection(b))
            .filter(|piece| piece.area() > 0.0)
            .collect();
        if left.is_empty() {
            kept.push(region.clone());
            continue;
        }
        for piece in &left {
            leave_piece(ctx, z_level, region_idx, piece, super::LeftWhy::NoCoreEntry);
        }
        kept.extend(
            crate::polygon::difference_all(std::slice::from_ref(region), &blocked)
                .into_iter()
                .filter(|piece| piece.area() > 0.0),
        );
    }
    kept
}

/// [`push_segment_with_stamp`] for a segment that has passed the clip.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn push_segment_with_stamp_unclipped(
    segments: &mut Vec<Adaptive3dSegment>,
    material_stock: &mut TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    cursor: &mut PlannerCursor,
    segment: Adaptive3dSegment,
    safe_z: f64,
    tolerance: f64,
    min_cutting_radius: f64,
    drape: &StampDrape<'_>,
) {
    // An entry the routed keep-down travel can replace goes out as the
    // route (`KeepDownRoute::Off`, every shipped strategy: never).
    if let Adaptive3dSegment::Rapid(entry) | Adaptive3dSegment::RapidWithFloor { entry, .. } =
        &segment
        && let Some(route) = routed_entry(material_stock, tool_radius, cursor, *entry, drape)
    {
        // The route stands for the entry: a free disc, so no core refusal.
        cursor.core_blocked = false;
        for piece in route {
            let piece = stamp_and_advance(
                material_stock,
                lut,
                tool_radius,
                cursor,
                piece,
                safe_z,
                tolerance,
                min_cutting_radius,
                drape,
            );
            segments.extend(piece);
        }
        return;
    }
    let segment = stamp_and_advance(
        material_stock,
        lut,
        tool_radius,
        cursor,
        segment,
        safe_z,
        tolerance,
        min_cutting_radius,
        drape,
    );
    segments.extend(segment);
}

/// The segments of a routed keep-down travel that replaces the entry
/// `entry` (`keep_down::keep_down_route`), or `None`: the travel is off,
/// the tool has no position, or no route holds.
///
/// - The travel runs at the entry's Z as `Link`s (cut feed), over cells
///   whose whole tool disc stands at most the stay-down clearance above it:
///   the full-disc proof.
/// - §16.7: only an entry whose own disc is free (it cuts nothing) is
///   replaced: a keep-down travel replaces the travel, never the entry's
///   cut. The route ends on the entry, with no side leg.
/// - The route's length is held to the stay-down distance (`stay_down_mm`),
///   the one keep-down dial (CUT-05).
/// - A tool standing above the travel's Z drops to it only when its disc
///   there is free (through air); a tool below it rises at its own XY
///   first.
fn routed_entry(
    stock: &TriDexelStock,
    tool_radius: f64,
    cursor: &PlannerCursor,
    entry: P3,
    drape: &StampDrape<'_>,
) -> Option<Vec<Adaptive3dSegment>> {
    let clearance = match drape.keep_down_route {
        super::KeepDownRoute::Off => return None,
        super::KeepDownRoute::CutFeed => drape.stay_down_clearance_mm,
    };
    let from = cursor.tool_pos?;
    if drape.stay_down_mm <= 0.0 {
        return None;
    }
    let travel_z = entry.z;
    let ceiling_z = entry.z + clearance;
    let free_at = |p: P2| {
        stock
            .max_conservative_top_z_in_disc(p.x, p.y, tool_radius)
            .is_none_or(|top| top <= ceiling_z)
    };
    // A tool above the travel drops to it only through air; a tool below
    // it rises at its own XY first (a rise cuts nothing).
    if from.z > travel_z + clearance && !free_at(P2::new(from.x, from.y)) {
        return None;
    }
    // §16.7: a keep-down travel replaces the travel, never the entry's cut.
    // An entry whose own footprint (the entry floor disc, `plan_entry`'s
    // read: the tool, or the helix's sweep) is not free cuts its column;
    // it stays.
    let entry_free = stock
        .max_conservative_top_z_in_disc(entry.x, entry.y, drape.entry_floor_radius)
        .is_none_or(|top| top <= ceiling_z);
    if !entry_free {
        return None;
    }
    let allowed = |p: P2| drape.centre_clip.is_none_or(|c| c.contains(p.x, p.y));
    // The route ends on the free cell of the entry (within one cell of its
    // point); the last move to the entry point runs between two free discs.
    let side_ok = |_: P2| true;
    let req = super::keep_down::RouteRequest {
        from: P2::new(from.x, from.y),
        to: P2::new(entry.x, entry.y),
        radius: tool_radius,
        ceiling_z,
        max_len: drape.stay_down_mm,
        side_max: stock.z_grid.cell_size,
        side_ok: &side_ok,
        allowed: &allowed,
    };
    let path = super::keep_down::straight_runs(&super::keep_down::keep_down_route(stock, &req)?);
    let last = *path.last()?;
    let mut out: Vec<Adaptive3dSegment> = Vec::with_capacity(path.len() + 2);
    if from.z < travel_z - 1e-9 {
        out.push(Adaptive3dSegment::link(P3::new(from.x, from.y, travel_z)));
    }
    for p in &path {
        out.push(Adaptive3dSegment::link(P3::new(p.x, p.y, travel_z)));
    }
    // The last move: to the entry point at the travel's Z (both discs free).
    if (entry.x - last.x).hypot(entry.y - last.y) > 1e-9 {
        out.push(Adaptive3dSegment::link(entry));
    }
    Some(out)
}

/// Plan an entry (its floor and keep-down proof), stamp the segment into the
/// planner stock and move the cursor past it. Returns the segment to emit,
/// or `None` (G-CENTRECUT): the entry has no core-legal descent, or the
/// segment comes after such an entry ([`PlannerCursor::drops`]). The
/// planner does not stamp or push a dropped segment, and the cursor does
/// not move, so the stock stays for a later op.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn stamp_and_advance(
    material_stock: &mut TriDexelStock,
    lut: &RadialProfileLUT,
    tool_radius: f64,
    cursor: &mut PlannerCursor,
    segment: Adaptive3dSegment,
    safe_z: f64,
    tolerance: f64,
    min_cutting_radius: f64,
    drape: &StampDrape<'_>,
) -> Option<Adaptive3dSegment> {
    if cursor.drops(&segment) {
        return None;
    }
    // Every entry the planner emits passes this door, so every entry gets
    // its floor and its keep-down proof from the same stock read.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "pass-through: every other variant keeps its own value (named: Adaptive3dSegment::Rapid, Adaptive3dSegment::RapidWithFloor)"
    )]
    let mut segment = match segment {
        Adaptive3dSegment::Rapid(entry) | Adaptive3dSegment::RapidWithFloor { entry, .. } => {
            let Some(planned) = plan_entry(
                material_stock,
                tool_radius,
                cursor.last_pos,
                entry,
                safe_z,
                tolerance,
                drape,
            ) else {
                tracing::info!(
                    x = %format!("{:.2}", entry.x),
                    y = %format!("{:.2}", entry.y),
                    z = %format!("{:.2}", entry.z),
                    "G-CENTRECUT entry refused: no core-legal descent"
                );
                cursor.core_blocked = true;
                return None;
            };
            cursor.core_blocked = false;
            planned
        }
        other => other,
    };
    let emitted_end = stamp_emitted_segment(
        material_stock,
        lut,
        tool_radius,
        cursor.tool_pos,
        &mut cursor.lead,
        &mut segment,
        safe_z,
        tolerance,
        min_cutting_radius,
        drape,
        &mut cursor.shipped,
    );
    // Move the cursor to the segment's terminal XYZ. G-PHANTOMSTAMP: a cut
    // the emitter skips (fewer than two points) moves neither position.
    match &segment {
        Adaptive3dSegment::Cut { path, .. } => {
            if path.len() >= 2
                && let Some(p) = path.last()
            {
                cursor.last_pos = Some(*p);
            }
        }
        Adaptive3dSegment::Rapid(entry) | Adaptive3dSegment::RapidWithFloor { entry, .. } => {
            cursor.last_pos = Some(*entry);
        }
        Adaptive3dSegment::Link { target, .. } => {
            cursor.last_pos = Some(*target);
        }
        Adaptive3dSegment::Marker(_) => {}
    }
    if emitted_end.is_some() {
        cursor.tool_pos = emitted_end;
    }
    Some(segment)
}

/// Clear a Z level using EDT-based contour-parallel strategy.
///
/// 1. Build a boolean material grid at the given z_level.
/// 2. Compute a Euclidean Distance Transform on the inverted (air) grid,
///    giving distance-to-nearest-air for each material cell.
/// 3. Threshold the EDT at successive stepover intervals to produce
///    concentric contour rings via marching squares.
/// 4. Surface-drape each 2D contour to 3D using the surface heightmap.
/// 5. Stamp dexel stock along each cutting path.
///
/// This replaces the polygon-offset approach which hung on fine tools
/// due to iterative `offset_polygon` on high-vertex polygons.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn clear_z_level_contour_parallel(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &mut TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    segments: &mut Vec<Adaptive3dSegment>,
    cursor: &mut PlannerCursor,
    area_mask: Option<&AreaMask>,
    cancel: &dyn CancelCheck,
) -> Result<(), Cancelled> {
    // Check material remaining — skip if negligible. Gate on absolute
    // cell count, not fraction: at small DPP a real island contributes
    // very few cells per level, and a fraction-based gate would skip it.
    let (remaining_cells, _) = level_gate(
        material_stock,
        surface_hm,
        z_level,
        ctx.stock_to_leave,
        area_mask,
    );
    if remaining_cells < MIN_CELLS_TO_CLEAR {
        debug!(
            z = z_level,
            cells = remaining_cells,
            "CP: skipping — no material remaining"
        );
        return Ok(());
    }

    // 1. Build boolean material grid (material = true)
    let (material_grid, rows, cols, origin_x, origin_y, cell_size) = build_material_bool_grid(
        material_stock,
        surface_hm,
        z_level,
        ctx.stock_to_leave,
        area_mask,
        ctx.rest_region_filter.as_ref(),
        (&ctx.one_pass, ctx.one_pass_tool(), ctx.centre_clip),
    );

    let mat_count = material_grid.iter().filter(|&&b| b).count();
    // Check if any material exists
    if mat_count == 0 {
        debug!(z = z_level, "CP: skipping — empty material grid");
        return Ok(());
    }

    // Row 43: a helix entry of the level must fit inside the region that the
    // grid holds. The grid holds tool-centre positions, so it takes no inset.
    let bore_region = if ctx.entry_bore.is_some() {
        grid_outlines(&material_grid, rows, cols, origin_x, origin_y, cell_size)
    } else {
        Vec::new()
    };

    // 2. Compute EDT on the INVERTED grid (air = true as source).
    //    This gives distance to nearest air cell for each material cell.
    //    Material cells near the boundary have small distance.
    //    Interior material cells have large distance.
    let air_grid: Vec<bool> = material_grid.iter().map(|&b| !b).collect();
    let edt = crate::geometry::grid_field::distance_transform_2d(&air_grid, rows, cols);

    // 3. Find max distance (determines number of offset levels)
    let max_dist = edt.iter().copied().fold(0.0f64, f64::max);

    // 4. Generate contours at each stepover threshold
    let tool_radius_cells = ctx.tool_radius / cell_size;
    let stepover_cells = ctx.stepover / cell_size;

    debug!(
        z = z_level,
        remaining_cells,
        mat_count,
        rows,
        cols,
        max_dist_cells = max_dist,
        tool_radius_cells = tool_radius_cells,
        stepover_cells = stepover_cells,
        "Contour-parallel EDT: generating offset contours"
    );

    // The starting threshold determines the outermost contour offset. For wide
    // material regions (max_dist >> tool_radius), start at tool_radius_cells so
    // the tool's outer edge just reaches the boundary. For narrower or annular
    // regions, start lower so contours exist even in the narrowest sections where
    // EDT is small. Using min(tool_radius, stepover * 0.5) keeps the first
    // contour close enough to the boundary that even 2-3-cell-wide strips of
    // material have cells above the threshold.
    let mut threshold = tool_radius_cells.min(stepover_cells * 0.5).max(1.0);
    let mut first_ring = true;
    while threshold < max_dist {
        check_cancel(cancel)?;

        // Threshold the EDT: cells with distance > threshold are "inside" the offset
        let mask: Vec<bool> = edt.iter().map(|&d| d > threshold).collect();
        let loops = marching_squares_bool_grid(&mask, rows, cols, origin_x, origin_y, cell_size);
        let ring_inside = if ctx.entry_bore.is_some() {
            let deeper: Vec<bool> = edt
                .iter()
                .map(|&d| d > threshold + stepover_cells)
                .collect();
            cells_with_a_ring_inside(&mask, &deeper, cols)
        } else {
            Vec::new()
        };

        for loop_pts in &loops {
            if loop_pts.len() < 3 {
                continue;
            }
            // A ring point is midway between a cell of the piece and an air
            // cell. The quarter cell takes a rounding error at a cell centre.
            let has_ring_inside = loop_pts.first().is_some_and(|p| {
                let (x, y) = ((p.x - origin_x) / cell_size, (p.y - origin_y) / cell_size);
                let at = |col: f64, row: f64| {
                    ring_inside.get(row as usize * cols + col as usize) == Some(&true)
                };
                at((x + 0.25).floor(), (y + 0.25).floor())
                    || at((x - 0.25).ceil(), (y - 0.25).ceil())
            });

            // Each ring cuts at its level, or on the surface (plus the stock
            // to leave) where the surface is above the level. G-A (operator
            // ruling D-3, 2026-10-28): the Z Blend lerp toward the surface is
            // gone; it cut inner rings deeper than one Depth/Pass.
            let mut path_3d: Vec<P3> = Vec::with_capacity(loop_pts.len());
            for p in loop_pts {
                let surf_z = surface_hm.z_or_bbox_floor_at_world(p.x, p.y);
                let target_z = if surf_z == f64::NEG_INFINITY {
                    z_level
                } else {
                    surf_z + ctx.stock_to_leave // actual terrain — may be below z_level
                };
                let z = z_level.max(target_z);
                path_3d.push(P3::new(p.x, p.y, z));
            }

            // Pick the entry point that requires the shallowest plunge
            // through fresh material. The natural starting point of the
            // marching-squares contour is wherever the algorithm's pixel
            // walk happened to begin, which can land on full-height stock
            // for a deeper Z-level pass — leading to a deep vertical
            // plunge through material from safe_z down to z_level.
            //
            // Rotating the closed loop so the point with the *lowest
            // current stock_top* is first means the plunge passes through
            // mostly already-cleared air, then bites only the depth-of-cut
            // worth of material at the bottom. Same total cut area, same
            // contour shape — just a kinder entry XY for closed loops.
            //
            // Only applies to closed contour loops (>= 3 pts); open
            // single-segment cleanup paths are left alone.
            if path_3d.len() >= 3 {
                let stock_top_at_path_idx = |idx: usize| -> f64 {
                    #[expect(
                        clippy::indexing_slicing,
                        reason = "idx < path_3d.len() by construction"
                    )]
                    let p = &path_3d[idx];
                    match material_stock.z_grid.world_to_cell(p.x, p.y) {
                        Some((row, col)) => stock_top_z_at(material_stock, row, col),
                        None => f64::INFINITY,
                    }
                };
                let best = (0..path_3d.len()).min_by(|&a, &b| {
                    let ta = stock_top_at_path_idx(a);
                    let tb = stock_top_at_path_idx(b);
                    ta.partial_cmp(&tb).unwrap_or(std::cmp::Ordering::Equal)
                });
                if let Some(idx) = best
                    && idx > 0
                {
                    path_3d.rotate_left(idx);
                }
            }

            // Emit entry (link or rapid) + cut segment
            if let Some(first) = path_3d.first() {
                // Stay-down link if close to previous position AND the link
                // path is clear of material. Without the is_clear_path_3d
                // gate, z_blend=true produced Link moves that crossed
                // uncut terrain between rings at different Z heights
                // (F-5 in planning/adaptive_review_2026-04.md). The gate
                // matches the one in clear_z_level_slice.
                let should_link = cursor
                    .last_pos
                    .is_some_and(|lp| side_link_ok(ctx, material_stock, surface_hm, lp, *first));
                let entry_seg = if should_link {
                    Adaptive3dSegment::link(*first)
                } else {
                    Adaptive3dSegment::Rapid(*first)
                };
                let mut drape = ctx.stamp_drape_with_bore(&bore_region);
                if let Some(at) = drape.bore.as_mut() {
                    at.floor_lap = first_ring || !has_ring_inside;
                }
                push_segment_with_stamp(
                    segments,
                    material_stock,
                    ctx.lut,
                    ctx.tool_radius,
                    cursor,
                    entry_seg,
                    ctx.safe_z,
                    ctx.cut_tolerance,
                    ctx.min_cutting_radius,
                    &drape,
                );
                push_segment_with_stamp(
                    segments,
                    material_stock,
                    ctx.lut,
                    ctx.tool_radius,
                    cursor,
                    Adaptive3dSegment::cut(path_3d),
                    ctx.safe_z,
                    ctx.cut_tolerance,
                    ctx.min_cutting_radius,
                    &drape,
                );
            }
        }

        threshold += stepover_cells;
        first_ring = false;
    }

    // Cleanup: narrow sections of the material region (annular rings near steep
    // walls) may have EDT below the starting threshold, leaving them without a
    // contour pass. Identify remaining material cells and stamp a raster cleanup.
    let (cleanup_grid, cr, cc, co_x, co_y, c_cs) = build_material_bool_grid(
        material_stock,
        surface_hm,
        z_level,
        ctx.stock_to_leave,
        area_mask,
        ctx.rest_region_filter.as_ref(),
        (&ctx.one_pass, ctx.one_pass_tool(), ctx.centre_clip),
    );
    let cleanup_count = cleanup_grid.iter().filter(|&&b| b).count();
    if cleanup_count > 0 {
        // Raster through remaining material rows.  For each row with material
        // cells, build contiguous runs and emit one cut per run.
        //
        // F-029: clamp per-cell cut depth to `depth_per_pass` (plus tolerance)
        // above the cell's current stock top. Without this, cells where the
        // stock top is far above `z_level` (e.g. cells outside the mesh XY
        // footprint, which `SurfaceHeightmap` reports `surf_z = min_z` for
        // and never get covered by the contour iso-lines because their EDT
        // is dominated by the boundary) would receive a single cleanup cut
        // at `z_level` that the simulator faithfully replays as one swept
        // tube from the virgin stock top down to `z_level` — yielding
        // axial-engagement readings of ~50 mm on a 3 mm-commanded DPP and
        // tripping the deflection gate. Padded-grid (row, col) maps to
        // stock-grid (row-1, col-1); border cells (row=0/cr-1 or
        // col=0/cc-1) are always false in `cleanup_grid` so the inner
        // mapping is safe.
        let z_for_cell = |row: usize, col: usize| -> f64 {
            let wx = co_x + col as f64 * c_cs;
            let wy = co_y + row as f64 * c_cs;
            let surf_z = surface_hm.z_or_bbox_floor_at_world(wx, wy);
            // Lower bound (the "leave stock above the surface" rule).
            let lower = if surf_z == f64::NEG_INFINITY {
                z_level
            } else {
                super::intended_floor::level_floor_z(surf_z, ctx.stock_to_leave, z_level)
            };
            // Per-cell stock-top clamp. Padded coords (row, col) → stock
            // coords (row-1, col-1).
            if row == 0 || col == 0 {
                return lower;
            }
            let s_row = row - 1;
            let s_col = col - 1;
            let grid = &material_stock.z_grid;
            if s_row >= grid.rows || s_col >= grid.cols {
                return lower;
            }
            let stock_top = stock_top_z_at(material_stock, s_row, s_col);
            // Don't cut more than depth_per_pass + tolerance below the
            // current stock top in a single pass. Tolerance lets surface-
            // adjacent cells still bottom out at `lower` without leaving a
            // sliver.
            let dpp_clamp = stock_top - ctx.depth_per_pass - ctx.tolerance;
            lower.max(dpp_clamp)
        };
        let mut cleanup_pts: Vec<Vec<P3>> = Vec::new();
        for row in 0..cr {
            let mut run_start: Option<usize> = None;
            for col in 0..cc {
                #[expect(
                    clippy::indexing_slicing,
                    reason = "row*cc+col bounded by grid dimensions"
                )]
                let is_mat = cleanup_grid[row * cc + col];
                if is_mat {
                    if run_start.is_none() {
                        run_start = Some(col);
                    }
                } else if let Some(start) = run_start.take() {
                    let mut path = Vec::new();
                    let mut c = start;
                    while c < col {
                        let wx = co_x + c as f64 * c_cs;
                        let wy = co_y + row as f64 * c_cs;
                        let z = z_for_cell(row, c);
                        path.push(P3::new(wx, wy, z));
                        c += 1;
                    }
                    if path.len() >= 2 {
                        cleanup_pts.push(path);
                    }
                }
            }
            // Close any run that reached the end of the row
            if let Some(start) = run_start {
                let mut path = Vec::new();
                let mut c = start;
                while c < cc {
                    let wx = co_x + c as f64 * c_cs;
                    let wy = co_y + row as f64 * c_cs;
                    let z = z_for_cell(row, c);
                    path.push(P3::new(wx, wy, z));
                    c += 1;
                }
                if path.len() >= 2 {
                    cleanup_pts.push(path);
                }
            }
        }

        for run in &cleanup_pts {
            // Start the run at the end nearer to the tool, so the link gate
            // below sees the short hop from the run before.
            let mut path = run.clone();
            if let (Some(lp), Some(a), Some(b)) = (cursor.last_pos, path.first(), path.last()) {
                let d = |p: &P3| (p.x - lp.x).powi(2) + (p.y - lp.y).powi(2);
                if d(b) < d(a) {
                    path.reverse();
                }
            }
            if let Some(first) = path.first() {
                let should_link = cursor
                    .last_pos
                    .is_some_and(|lp| side_link_ok(ctx, material_stock, surface_hm, lp, *first));
                let entry_seg = if should_link {
                    Adaptive3dSegment::link(*first)
                } else {
                    Adaptive3dSegment::Rapid(*first)
                };
                push_segment_with_stamp(
                    segments,
                    material_stock,
                    ctx.lut,
                    ctx.tool_radius,
                    cursor,
                    entry_seg,
                    ctx.safe_z,
                    ctx.cut_tolerance,
                    ctx.min_cutting_radius,
                    &ctx.stamp_drape_with_bore(&bore_region),
                );
                if path.len() >= 2 {
                    push_segment_with_stamp(
                        segments,
                        material_stock,
                        ctx.lut,
                        ctx.tool_radius,
                        cursor,
                        Adaptive3dSegment::cut(path.clone()),
                        ctx.safe_z,
                        ctx.cut_tolerance,
                        ctx.min_cutting_radius,
                        &ctx.stamp_drape_with_bore(&bore_region),
                    );
                } else {
                    // Single-point run: emit as a tiny cut segment.
                    let end = P3::new(first.x + ctx.step_len, first.y, first.z);
                    push_segment_with_stamp(
                        segments,
                        material_stock,
                        ctx.lut,
                        ctx.tool_radius,
                        cursor,
                        Adaptive3dSegment::cut(vec![*first, end]),
                        ctx.safe_z,
                        ctx.cut_tolerance,
                        ctx.min_cutting_radius,
                        &ctx.stamp_drape_with_bore(&bore_region),
                    );
                }
            }
        }
    }

    Ok(())
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Run waterline boundary cleanup at a given Z level.
///
/// When `slope_map` is provided, only traces contours through steep regions
/// (slope angle > 30°). This avoids re-tracing shallow areas that the
/// adaptive spiral already cleared.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn waterline_cleanup(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    lut: &RadialProfileLUT,
    slope_map: &SlopeMap,
    material_stock: &mut TriDexelStock,
    z_level: f64,
    tool_radius: f64,
    entry_floor_radius: f64,
    cell_size: f64,
    safe_z: f64,
    tolerance: f64,
    min_cutting_radius: f64,
    stock_to_leave: f64,
    ctx: &ClearZLevelContext<'_>,
    keep: Option<CleanupKeep<'_>>,
    segments: &mut Vec<Adaptive3dSegment>,
    cursor: &mut PlannerCursor,
    debug_ctx: Option<&ToolpathDebugContext>,
    cancel: &dyn CancelCheck,
) -> Result<(), Cancelled> {
    // Same drape the emitter applies to these segments; see
    // `stamp_emitted_segment`.
    let drape = StampDrape {
        mesh,
        index,
        cutter,
        probe: ctx.probe,
        stock_to_leave,
        // The operation's entry style enters a waterline contour. A helix
        // sweeps the tool radius plus the helix radius from the entry XY,
        // so the planner reads the entry floor over that disc
        // (`path.rs::entry_floor_radius`, G-WLENTRYDISC). A waterline
        // contour gets no keep-down link.
        entry_floor_radius,
        fresh_top: ctx.fresh_top,
        stay_down_mm: 0.0,
        centre_clip: ctx.centre_clip,
        keep_down_route: super::KeepDownRoute::Off,
        stay_down_clearance_mm: 0.0,
        entry_lut: ctx.entry_lut,
        bore: None,
        ramp: ctx.entry_ramp,
        feed_rate: ctx.feed_rate,
        plunge_rate: ctx.plunge_rate,
    };
    #[cfg(not(target_arch = "wasm32"))]
    let t_waterline = Instant::now();
    let waterline_scope = debug_ctx.map(|ctx| {
        ctx.start_span(
            DebugSpanKind::WaterlineCleanup,
            format!("Waterline cleanup Z {:.3}", z_level),
        )
    });
    let sampling = tool_radius.max(cell_size * 4.0);
    let contours =
        waterline_contours_with_cancel(mesh, index, cutter, z_level, sampling, None, cancel)?;

    // Threshold for steep-only waterline: only trace contours where slope > 30°.
    // This eliminates redundant shallow-area waterline passes.
    let steep_threshold = 30.0_f64.to_radians();

    let mut traced = 0u32;
    for contour in &contours {
        check_cancel(cancel)?;
        if contour.len() < 3 {
            continue;
        }

        // Check if this contour is predominantly in a steep region.
        // Sample a few points and check the slope. If most are shallow, skip.
        let sample_step = 1.max(contour.len() / 10);
        let steep_samples = contour
            .iter()
            .step_by(sample_step)
            .filter(|p| {
                slope_map
                    .angle_at_world(p.x, p.y)
                    .is_some_and(|a| a >= steep_threshold)
            })
            .count();
        let total_samples = contour.len().div_ceil(sample_step);
        if total_samples > 0 && steep_samples * 3 < total_samples {
            // Less than 1/3 of samples are steep — skip this contour
            continue;
        }
        // Geodesic Adaptive (research C38 §16): a contour that lies in a piece the arm
        // left to the rest contour pass (at least half its samples inside
        // one at this level) is the rest pass's work too. Only the arm
        // leaves pieces, so a Contour Parallel run reads no piece here.
        let left = ctx.left_pieces.borrow();
        if !left.is_empty() {
            let inside = contour
                .iter()
                .step_by(sample_step)
                .filter(|p| {
                    left.iter().any(|(z, piece)| {
                        (z - z_level).abs() < 1e-9 && piece.contains_point(&P2::new(p.x, p.y))
                    })
                })
                .count();
            if inside * 2 >= total_samples {
                continue;
            }
        }

        let mut cleanup_path = vec![contour[0]];
        for i in 0..contour.len() {
            let a = contour[i];
            let b = contour[(i + 1) % contour.len()];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let len = (dx * dx + dy * dy).sqrt();
            let n_steps = (len / (cell_size * 1.5)).ceil() as usize;
            for j in 1..=n_steps {
                let t = j as f64 / n_steps.max(1) as f64;
                let x = a.x + t * dx;
                let y = a.y + t * dy;
                let z = a.z + t * (b.z - a.z);
                cleanup_path.push(P3::new(x, y, z));
            }
        }
        cleanup_path.push(contour[0]);
        // C4b (By Area with "Contour each level"): only the points `keep`
        // accepts, read once on the stock before this contour. No `keep`
        // (Global, the By Area bottom run): the whole closed contour, as
        // before.
        // P41: a point whose tool would take more than one Depth/Pass plus
        // the stay-down clearance from one stock cell is not cut
        // (`one_pass`). No such point and no `keep`: the whole closed
        // contour, as before. A point outside the boundary clip is not
        // read: the clip drops it, so the rule holds nothing off there.
        let flags: Vec<bool> = cleanup_path
            .iter()
            .map(|p| {
                keep.is_none_or(|keep| keep(material_stock, *p))
                    && !(ctx.centre_clip.is_none_or(|clip| clip.contains(p.x, p.y))
                        && ctx.one_pass.blocks(material_stock, ctx.one_pass_tool(), *p))
            })
            .collect();
        let runs = kept_runs(&cleanup_path, &flags);
        if runs.is_empty() {
            continue;
        }
        for run in runs {
            let Some(&first) = run.first() else { continue };
            push_segment_with_stamp(
                segments,
                material_stock,
                lut,
                tool_radius,
                cursor,
                Adaptive3dSegment::Rapid(first),
                safe_z,
                tolerance,
                min_cutting_radius,
                &drape,
            );
            push_segment_with_stamp(
                segments,
                material_stock,
                lut,
                tool_radius,
                cursor,
                Adaptive3dSegment::cut(run),
                safe_z,
                tolerance,
                min_cutting_radius,
                &drape,
            );
        }
        traced += 1;
    }
    if !contours.is_empty() {
        #[cfg(not(target_arch = "wasm32"))]
        let wl_ms = t_waterline.elapsed().as_millis() as u64;
        #[cfg(target_arch = "wasm32")]
        let wl_ms = 0u64;
        debug!(
            total = contours.len(),
            traced = traced,
            z = z_level,
            elapsed_ms = wl_ms,
            "Waterline cleanup (slope-filtered)"
        );
    }
    if let Some(scope) = waterline_scope.as_ref() {
        scope.set_z_level(z_level);
        scope.set_counter("contours", contours.len() as f64);
        scope.set_counter("traced", traced as f64);
    }

    Ok(())
}

// ── 2.5D slice adaptive (GeodesicAdaptive strategy) ────────────────────

/// Centroid (vertex average) of a polygon's exterior, as an (x, y)
/// anchor for region-ordering. Vertex-average, not the area-weighted
/// centroid — cheaper and adequate as a travel-ordering proxy.
/// C4b: which points of a wall-cleanup contour `waterline_cleanup` may cut,
/// read on the planner stock (`level_contour::keeps_to_region`).
pub(super) type CleanupKeep<'a> = &'a dyn Fn(&TriDexelStock, P3) -> bool;

/// C4b: the runs of the closed path `path` (first point repeated last)
/// whose `flags` are set, each of two points or more. All set: the path
/// itself. A run that reaches the end continues into the run at the start,
/// because the path is closed.
fn kept_runs(path: &[P3], flags: &[bool]) -> Vec<Vec<P3>> {
    if flags.iter().all(|&f| f) {
        return vec![path.to_vec()];
    }
    let mut runs: Vec<Vec<P3>> = Vec::new();
    let mut cur: Vec<P3> = Vec::new();
    for (p, &f) in path.iter().zip(flags) {
        if f {
            cur.push(*p);
        } else if !cur.is_empty() {
            runs.push(std::mem::take(&mut cur));
        }
    }
    // The closing point repeats the first: join the last run to the first.
    let closes = flags.first().copied().unwrap_or(false) && flags.last().copied().unwrap_or(false);
    if closes && !runs.is_empty() && !cur.is_empty() {
        let head = runs.remove(0);
        cur.extend(head.into_iter().skip(1));
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs.retain(|r| r.len() >= 2);
    runs
}

fn polygon_centroid_xy(poly: &crate::polygon::Polygon2) -> (f64, f64) {
    let n = poly.exterior.len().max(1) as f64;
    let (sx, sy) = poly
        .exterior
        .iter()
        .fold((0.0, 0.0), |(ax, ay), p| (ax + p.x, ay + p.y));
    (sx / n, sy / n)
}

/// Greedy nearest-neighbor tour over 2D `anchors`, starting from
/// `start`. Returns the visit order as indices into `anchors`. Used to
/// order disjoint machinable regions so the cutter hops to the nearest
/// one next instead of following marching-squares scan order.
///
/// Shares [`crate::geometry::nn_order::NearestPicker`] with the other four G5 sites
/// (PERF_REVIEW G5) — the same lexicographic `(d², index)` answer
/// the hand-rolled Θ(n²) scan gave, without the quadratic. A Z-level usually
/// produces a handful of regions, for which the picker scans linearly and
/// this is a consolidation rather than a speed-up; the guarantee is that no
/// level can produce enough regions to hang.
#[expect(clippy::indexing_slicing, reason = "anchors indexed by enumerate idx")]
fn nearest_neighbor_order(anchors: &[(f64, f64)], start: (f64, f64)) -> Vec<usize> {
    let mut picker = crate::geometry::nn_order::NearestPicker::new(
        crate::geometry::nn_order::Metric::EuclidSq,
        anchors.len(),
    );
    for (i, a) in anchors.iter().enumerate() {
        picker.push(i, a.0, a.1);
    }
    picker.build();
    let mut order: Vec<usize> = Vec::with_capacity(anchors.len());
    let mut cur = start;
    for _ in 0..anchors.len() {
        // The scan had no fallback: a step that found nothing emitted
        // nothing and left `cur` where it was, so the order came back short.
        // `f64::INFINITY` was its sentinel; both are reproduced.
        let i = match picker.nearest(cur.0, cur.1) {
            Some((i, d)) if d < f64::INFINITY => i,
            _ => continue,
        };
        picker.remove(i);
        order.push(i);
        cur = anchors[i];
    }
    order
}

/// Signed polygon area via the shoelace formula. Positive = CCW.
fn polygon_signed_area(points: &[P2]) -> f64 {
    let n = points.len();
    if n < 3 {
        return 0.0;
    }
    let mut acc = 0.0;
    for i in 0..n {
        #[expect(clippy::indexing_slicing, reason = "i < n, (i+1) % n < n")]
        let a = points[i];
        #[expect(clippy::indexing_slicing, reason = "i < n, (i+1) % n < n")]
        let b = points[(i + 1) % n];
        acc += a.x * b.y - b.x * a.y;
    }
    0.5 * acc
}

/// Geodesic Adaptive via 2.5D slices: at each Z-level, extract the 2D
/// material polygon via marching squares, then plan each piece with the
/// 2D geodesic plan (`plan_one_outline`). The F-038 forecast still runs
/// the 2D agent planner (`adaptive_segments_with_debug`). Lift the
/// resulting 2D path back to 3D (Z clamped to `z_level` or
/// surface+stock_to_leave) and stamp the dexel stock along it.
///
/// The trade-off
/// is that the tool stays at a fixed Z within each slab (no per-step
/// terrain follow) — acceptable for roughing; finish passes handle
/// the staircase.
/// Machine rapid rate (mm/min) assumed for the feed-vs-rapid crossover.
/// The planner has no machine context at this layer; 5000 mm/min matches
/// the Shapeoko-class grbl default the retired 70 mm constant was tuned
/// against. Worst case of a wrong guess is a suboptimal link/retract
/// choice, never an unsafe move.
const ASSUMED_RAPID_MM_MIN: f64 = 5000.0;

/// XY length above which demoting an in-slice air run to a
/// retract + rapid + re-plunge cycle is faster than feeding through it.
///
/// Solves `len/feed = len/rapid + overhead(retract_depth)` for `len`,
/// where the overhead is the retract cycle: climb `retract_depth` at
/// rapid, rapid back down to the cleared floor + buffer, final buffer at
/// plunge rate. Replaces the hardcoded `MIN_AIR_RUN_MM = 70.0` (tuned to
/// a 6 mm tool at 3150 mm/min feed — Stage 0, algorithm review
/// 2026-06-12 F3).
pub(super) fn air_run_crossover_mm(
    feed_mm_min: f64,
    plunge_mm_min: f64,
    retract_depth_mm: f64,
) -> f64 {
    let feed = feed_mm_min.max(1.0) / 60.0;
    let rapid = ASSUMED_RAPID_MM_MIN / 60.0;
    let plunge = plunge_mm_min.max(1.0) / 60.0;
    if feed >= rapid {
        // Feeding is at least as fast as rapiding: a demotion never pays.
        return f64::INFINITY;
    }
    let depth = retract_depth_mm.max(0.0);
    let overhead_s = depth / rapid
        + (depth - RAPID_DESCENT_BUFFER_MM).max(0.0) / rapid
        + RAPID_DESCENT_BUFFER_MM.min(depth) / plunge;
    overhead_s / (1.0 / feed - 1.0 / rapid)
}

/// The regions one Z level clears, in the order the cutter visits them, and
/// the plan metrics the detection stage already knows.
///
/// CUT-09: the product of stage 1 of `clear_z_level_slice`.
struct OrderedRegions {
    regions: Vec<crate::polygon::Polygon2>,
    metrics: ZLevelPlanMetrics,
}

/// Stage 1 — find the regions this Z level must clear and order them.
///
/// The material boolean grid at `z_level`, its marching-squares contours,
/// the containment grouping into outer regions with their holes, the
/// sub-tool area filter and the nearest-neighbour visit order. Reads the
/// stock; changes nothing.
///
/// `None` means there is nothing left to cut at this level.
fn detect_and_order_regions(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    area_mask: Option<&AreaMask>,
    last_pos: Option<P3>,
) -> Option<OrderedRegions> {
    // 1. Material boolean grid at this Z-level (includes 1-cell air padding).
    let (material_grid, rows, cols, origin_x, origin_y, cell_size) = build_material_bool_grid(
        material_stock,
        surface_hm,
        z_level,
        ctx.stock_to_leave,
        area_mask,
        ctx.rest_region_filter.as_ref(),
        (&ctx.one_pass, ctx.one_pass_tool(), ctx.centre_clip),
    );
    // Geodesic Adaptive (research C38 §11, G-CLIPAIR): regions stay inside the boundary,
    // and include the centres whose disc meets the reachable band.
    let material_grid = {
        let mut grid = material_grid;
        if let Some(clip) = ctx.region_clip.as_ref() {
            clip.restrict_regions(&mut grid, rows, cols);
        }
        grid
    };
    if !material_grid.iter().any(|&b| b) {
        return None;
    }

    // 2. Marching squares → polygon contours.
    let contours = crate::geometry::contour_extract::marching_squares_bool_grid(
        &material_grid,
        rows,
        cols,
        origin_x,
        origin_y,
        cell_size,
    );
    if contours.is_empty() {
        return None;
    }

    // 3. Group contours into disjoint regions with their contained holes.
    //
    //    Marching squares emits one contour per material/air boundary, both
    //    outer boundaries (CCW, positive signed area) and hole boundaries
    //    (CW, negative). For multi-region slices — e.g. terrain hills
    //    emerging as separate islands at shallow Z — there are multiple
    //    outer boundaries that must each be cleared independently.
    //
    //    The previous implementation flattened signed area to absolute
    //    value, treated the largest contour as the only outer, and pushed
    //    every other contour into that one polygon's `holes` list. Disjoint
    //    islands got misclassified as holes — the 2D adaptive then treated
    //    them as already-cleared interior pockets, walking around them and
    //    plunging into them at "safe" XYs. Visible symptom: drilled holes
    //    through fresh stock, low engagement, high air-cut on terrain-shaped
    //    geometry.
    //
    //    `polygon::detect_containment` does the right thing: builds each
    //    contour as a single-loop polygon, runs containment tests, and
    //    returns N outer regions each with their nested holes (CW-flipped)
    //    attached.
    let single_loops: Vec<crate::polygon::Polygon2> = contours
        .into_iter()
        .filter(|pts| polygon_signed_area(pts).abs() > cell_size * cell_size)
        .map(crate::polygon::Polygon2::new)
        .collect();
    if single_loops.is_empty() {
        return None;
    }
    let regions = crate::polygon::detect_containment(single_loops);
    let mut region_areas_mm2: Vec<f64> = regions.iter().map(|r| r.area().abs()).collect();
    region_areas_mm2.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    region_areas_mm2.truncate(10);

    // P44: no small-region bound. A region is a set of tool centres (the
    // grid reads the drop-cutter floor), so every region is a place where
    // the tool fits and stock stands. The bound that stood here,
    // `(2 D)^2 x min(DPP / R, 1)` with a floor of `D^2 / 4`, was an area in
    // the material frame with no derivation: it dropped a slot nine
    // millimetres wide under a six millimetre tool, at each level, with no
    // cut (Wanaka back, the antenna slot). The one rule that drops a region
    // is the F-038 forecast against the operator dial
    // `min_region_cut_length_mm` (`clear_one_region`).
    let region_count_before = regions.len();
    let mut regions = regions;

    // Nearest-neighbor region ordering. Marching squares yields regions
    // in scan order (row-major), so the cutter can rapid back and forth
    // across the stock as it hops between them. Greedily visiting the
    // nearest unvisited region from the cutter's current XY cuts that
    // inter-region rapid travel. Pure ordering — it doesn't change which
    // material each region clears, so coverage is unaffected; safe for
    // every strategy. Seeded from `last_pos` (the cutter's position
    // entering this Z-level) or the stock origin on the first pass.
    if regions.len() > 2 {
        let start = last_pos.map(|p| (p.x, p.y)).unwrap_or((0.0, 0.0));
        let anchors: Vec<(f64, f64)> = regions.iter().map(polygon_centroid_xy).collect();
        let order = nearest_neighbor_order(&anchors, start);
        #[expect(
            clippy::indexing_slicing,
            reason = "order entries are valid region indices"
        )]
        let reordered: Vec<_> = order.into_iter().map(|i| regions[i].clone()).collect();
        regions = reordered;
    }

    let level_metrics = ZLevelPlanMetrics {
        available: true,
        marching_squares_regions: region_count_before,
        region_areas_mm2,
        perimeter_sweep_length_mm: 0.0,
        agent_walk_cut_length_mm: 0.0,
        residual_cleanup_cell_count: 0,
        dropped_short_region_count: 0,
    };

    Some(OrderedRegions {
        regions,
        metrics: level_metrics,
    })
}

/// The accumulators a Z level appends to, plus the two counters and
/// the metrics record its stages share.
///
/// CUT-09: `clear_z_level_slice` used to carry these as four
/// separate `&mut` parameters, which is what made it need
/// `clippy::too_many_arguments`.
struct LevelEmission<'a> {
    sink: LevelSink<'a>,
    level_metrics: &'a mut ZLevelPlanMetrics,
    cut_count: &'a mut u32,
    dropped_short_regions: &'a mut usize,
}

/// The one door every segment of a Geodesic Adaptive level goes
/// through into the plan and the planner stock.
///
/// G-PHANTOMSTAMP: with the F-038 gate on (`min_region_cut_length_mm > 0`)
/// an entry is stamped on COMMIT, not on push. The sink pushes an entry
/// unplanned and holds it pending. The next cut or link commits it: the
/// sink plans it (`plan_entry`), stamps it and moves the cursor, then
/// stamps the cut. The next entry instead REPLACES it: the pending entry
/// leaves the plan, never stamped, and the cursor does not move. So the
/// planner stock holds exactly the segments the emitter will emit, in
/// order. (Before, every entry was stamped at push and the level-end
/// coalescing pass deleted some of them afterwards; their columns stayed in
/// the planner stock, and a later entry's rapid floor read that phantom
/// cut — a rapid into stock on Wanaka "3D Rough 6".) Nothing is stamped
/// between the push and the commit, so the commit reads the stock the push
/// would have read.
struct LevelSink<'a> {
    segments: &'a mut Vec<Adaptive3dSegment>,
    material_stock: &'a mut TriDexelStock,
    cursor: &'a mut PlannerCursor,
    /// Index in `segments` of the entry pushed but not yet committed.
    pending_entry: Option<usize>,
    /// Entries a later entry replaced before a cut or link committed them
    /// (the F-038 `coalesced_entries_f038` counter).
    replaced_entries: usize,
    /// The F-038 gate. Off, every segment is stamped at push, as before.
    defer_entries: bool,
    /// P22b: the tool-centre pieces (`adaptive::bore_region`) of the
    /// outlines planned so far at this level, the region a helix bore must
    /// stay inside. Empty unless the op has a bore rule.
    bore_region: Vec<crate::polygon::Polygon2>,
    /// G-CENTRECUT: the boxes of the cuts that no core-legal entry reaches
    /// ([`Self::reenter_cut`]), in tool-centre space. The region loop records
    /// them as left pieces (`LeftWhy::NoCoreEntry`).
    core_skipped: Vec<crate::polygon::Polygon2>,
}

impl LevelSink<'_> {
    fn emit(&mut self, ctx: &ClearZLevelContext<'_>, segment: Adaptive3dSegment) {
        let Some(clip) = ctx.centre_clip else {
            self.emit_clipped(ctx, segment);
            return;
        };
        // A link's clip reads the planner position, so the pending entry it
        // would commit is committed first, as `emit_clipped` would.
        if matches!(segment, Adaptive3dSegment::Link { .. }) {
            self.commit_pending(ctx);
        }
        for piece in clip_segment(clip, self.cursor, segment) {
            self.emit_clipped(ctx, piece);
        }
    }

    /// [`Self::emit`] for a segment that has passed the boundary clip.
    fn emit_clipped(&mut self, ctx: &ClearZLevelContext<'_>, segment: Adaptive3dSegment) {
        if let Adaptive3dSegment::Cut { path, load, .. } = &segment
            && path.len() >= 2
        {
            // The entry before the cut commits first: its refusal blocks
            // the cut.
            self.commit_pending(ctx);
            if self.cursor.core_blocked {
                self.reenter_cut(ctx, path, load.as_ref());
                return;
            }
        }
        self.push_unblocked(ctx, segment);
    }

    /// G-CENTRECUT (lead ruling 2026-12-19, "option 2, then option 1"): the
    /// entry before this cut has no core-legal descent. The entry moves
    /// along the cut to the first point that admits one ([`entry_refused`]),
    /// and the cut goes out from there. The points before it stay uncut:
    /// their box, grown by the tool radius, goes to `core_skipped`. With no
    /// such point the whole cut stays uncut and the planner stays blocked.
    /// The rest of the cut keeps its `load` read (row 27).
    fn reenter_cut(
        &mut self,
        ctx: &ClearZLevelContext<'_>,
        path: &[P3],
        load: Option<&PassLoadRead>,
    ) {
        let drape = ctx.stamp_drape_with_bore(&self.bore_region);
        let found = (0..path.len().saturating_sub(1)).find(|&i| {
            path.get(i)
                .is_some_and(|&p| !entry_refused(ctx, self.material_stock, self.cursor, &drape, p))
        });
        let skipped = path.get(..=found.unwrap_or(path.len())).unwrap_or(path);
        if found != Some(0)
            && let Some(piece) = skipped_box(skipped, ctx.tool_radius)
        {
            self.core_skipped.push(piece);
        }
        let Some(i) = found else {
            return;
        };
        let (Some(&entry), Some(rest)) = (path.get(i), path.get(i..)) else {
            return;
        };
        self.push_unblocked(ctx, Adaptive3dSegment::Rapid(entry));
        self.push_unblocked(
            ctx,
            Adaptive3dSegment::cut_with_load(rest.to_vec(), load.cloned()),
        );
    }

    /// Push one segment that has passed the boundary clip and the core
    /// block test of [`Self::emit_clipped`].
    fn push_unblocked(&mut self, ctx: &ClearZLevelContext<'_>, segment: Adaptive3dSegment) {
        if !self.defer_entries {
            push_segment_with_stamp_unclipped(
                self.segments,
                self.material_stock,
                ctx.lut,
                ctx.tool_radius,
                self.cursor,
                segment,
                ctx.safe_z,
                ctx.cut_tolerance,
                ctx.min_cutting_radius,
                &ctx.stamp_drape_with_bore(&self.bore_region),
            );
            return;
        }
        match segment {
            Adaptive3dSegment::Rapid(_) | Adaptive3dSegment::RapidWithFloor { .. } => {
                if let Some(i) = self.pending_entry.take() {
                    // Only markers stand after the pending entry, so the
                    // removal keeps every other segment in order.
                    self.segments.remove(i);
                    self.replaced_entries += 1;
                }
                self.pending_entry = Some(self.segments.len());
                self.segments.push(segment);
            }
            // The emitter emits no move for a marker or for a cut of fewer
            // than two points: they neither commit nor replace an entry.
            Adaptive3dSegment::Marker(_) => self.segments.push(segment),
            Adaptive3dSegment::Cut { ref path, .. } if path.len() < 2 => {
                self.segments.push(segment);
            }
            Adaptive3dSegment::Cut { .. } | Adaptive3dSegment::Link { .. } => {
                self.commit_pending(ctx);
                push_segment_with_stamp_unclipped(
                    self.segments,
                    self.material_stock,
                    ctx.lut,
                    ctx.tool_radius,
                    self.cursor,
                    segment,
                    ctx.safe_z,
                    ctx.cut_tolerance,
                    ctx.min_cutting_radius,
                    &ctx.stamp_drape_with_bore(&self.bore_region),
                );
            }
        }
    }

    /// Plan, stamp and keep the pending entry in its place. The level end
    /// calls this too: a trailing entry stays in the plan, as it did.
    fn commit_pending(&mut self, ctx: &ClearZLevelContext<'_>) {
        let Some(i) = self.pending_entry.take() else {
            return;
        };
        let Some(slot) = self.segments.get_mut(i) else {
            return;
        };
        let entry = match slot {
            Adaptive3dSegment::Rapid(entry) | Adaptive3dSegment::RapidWithFloor { entry, .. } => {
                *entry
            }
            Adaptive3dSegment::Cut { .. }
            | Adaptive3dSegment::Link { .. }
            | Adaptive3dSegment::Marker(_) => return,
        };
        // An entry the routed keep-down travel can replace goes out as the
        // route, in the entry's place (only markers stand after a pending
        // entry, so the order holds). `KeepDownRoute::Off`: never.
        let drape = ctx.stamp_drape_with_bore(&self.bore_region);
        if let Some(route) = routed_entry(
            self.material_stock,
            ctx.tool_radius,
            self.cursor,
            entry,
            &drape,
        ) {
            // The route stands for the entry: a free disc, so no core
            // refusal.
            self.cursor.core_blocked = false;
            let mut stamped = Vec::with_capacity(route.len());
            for piece in route {
                stamped.extend(stamp_and_advance(
                    self.material_stock,
                    ctx.lut,
                    ctx.tool_radius,
                    self.cursor,
                    piece,
                    ctx.safe_z,
                    ctx.cut_tolerance,
                    ctx.min_cutting_radius,
                    &drape,
                ));
            }
            self.segments.splice(i..=i, stamped);
            return;
        }
        match stamp_and_advance(
            self.material_stock,
            ctx.lut,
            ctx.tool_radius,
            self.cursor,
            Adaptive3dSegment::Rapid(entry),
            ctx.safe_z,
            ctx.cut_tolerance,
            ctx.min_cutting_radius,
            &drape,
        ) {
            Some(planned) => *slot = planned,
            // G-CENTRECUT: the entry leaves the plan; only markers stand
            // after it, so the removal keeps the order.
            None => {
                self.segments.remove(i);
            }
        }
    }
}

/// What every region of one Z level reads and none of them changes.
struct RegionClearPlan<'a> {
    surface_hm: &'a SurfaceHeightmap,
    z_level: f64,
    params_2d: &'a crate::adaptive::AdaptiveParams,
    level_ctx: &'a Option<ToolpathDebugContext>,
    region_total: usize,
}

/// The inward offset (mm) of the shipped region smoothing
/// ([`smoothed_region`]).
const SIMPLIFY_INSET: f64 = 0.3;
/// The Douglas-Peucker tolerance (mm) of the shipped region smoothing
/// ([`smoothed_region`]).
const SIMPLIFY_TOLERANCE: f64 = 0.3;

/// The region polygon smoothed for the 2D planner, or empty under the
/// Legacy cleanup (the planner then plans the region itself).
fn smoothed_region(
    region_polygon: &crate::polygon::Polygon2,
    params_2d: &crate::adaptive::AdaptiveParams,
) -> Vec<crate::polygon::Polygon2> {
    // Simplify the per-region polygon to smooth the marching-squares
    // staircase pattern before the 2D adaptive runs. Two-step:
    //   1. Inward offset by SIMPLIFY_INSET so the simplified result
    //      stays inside the original — guarantees we never remove
    //      more stock than the original polygon allows.
    //   2. Douglas-Peucker on each contour with SIMPLIFY_TOLERANCE,
    //      collapsing stair-step vertices into straight lines.
    // Stock left at the boundary is bounded by SIMPLIFY_INSET +
    // SIMPLIFY_TOLERANCE ≈ 0.6 mm — well within typical 0.5–1 mm
    // radial-stock-to-leave allowances for a roughing pass.
    if !matches!(
        params_2d.cleanup_strategy,
        crate::adaptive::CleanupStrategy::Legacy
    ) {
        let inset = crate::polygon::offset_polygon(region_polygon, SIMPLIFY_INSET);
        inset
            .into_iter()
            .map(|mut poly| {
                poly.exterior =
                    crate::adaptive::path::simplify_path(&poly.exterior, SIMPLIFY_TOLERANCE);
                poly.holes = poly
                    .holes
                    .into_iter()
                    .map(|h| crate::adaptive::path::simplify_path(&h, SIMPLIFY_TOLERANCE))
                    .filter(|h| h.len() >= 3)
                    .collect();
                // `exterior` replaced — see the mutation contract on
                // `Polygon2`.
                poly.invalidate_bbox();
                poly
            })
            .filter(|p| p.exterior.len() >= 3)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    }
}

/// The outlines the 2D planner plans for one region: each smoothed
/// polygon of the region, split into one outline per piece of its inset
/// by the tool radius (G-ADAPT3DPIECES, D2).
fn planner_outlines(
    region_polygon: &crate::polygon::Polygon2,
    params_2d: &crate::adaptive::AdaptiveParams,
) -> Vec<crate::polygon::Polygon2> {
    let smoothed_polygons = smoothed_region(region_polygon, params_2d);
    // G-ADAPT3DPIECES (D2): every smoothed polygon is planned, not only
    // the first, and each one whose inset by the tool radius splits is
    // planned piece by piece (`adaptive::inset_piece_outlines`, the one
    // split the 2D adapter also uses). One polygon of one piece gives the
    // polygon itself, so an unsplit region plans exactly as before.
    let polygons = if smoothed_polygons.is_empty() {
        vec![region_polygon.clone()]
    } else {
        smoothed_polygons
    };
    polygons
        .into_iter()
        .flat_map(|poly| {
            let pieces = crate::adaptive::inset_piece_outlines(&poly, params_2d.tool_radius);
            if pieces.is_empty() {
                vec![poly]
            } else {
                pieces
            }
        })
        .collect()
}

/// Geodesic Adaptive (research C38 §16): record a piece the arm leaves to
/// the job's rest contour pass (`why`: the F-038 forecast skipped it, or the field does
/// not apply), with one `info` line (its level, region and area), so that
/// the rest pass's coverage can be checked against it. The level's
/// waterline cleanup skips a contour inside it (`waterline_cleanup`).
fn leave_piece(
    ctx: &ClearZLevelContext<'_>,
    z_level: f64,
    region_idx: usize,
    piece: &crate::polygon::Polygon2,
    why: super::LeftWhy,
) {
    ctx.unplanned
        .borrow_mut()
        .push(super::left_stock::Unplanned {
            z_level,
            outline: piece.clone(),
            why,
        });
    let why = match why {
        super::LeftWhy::ShortForecast => "F-038 forecast",
        super::LeftWhy::NoField => "no field",
        super::LeftWhy::ShortGroup => "F-038 cut group",
        super::LeftWhy::NoLine => "no contour line",
        super::LeftWhy::NoCoreEntry => "no core entry",
    };
    tracing::info!(
        z = z_level,
        region = region_idx + 1,
        area_mm2 = %format!("{:.1}", piece.area().abs()),
        bbox = %super::left_stock::box_text(piece),
        why,
        "C38 piece left to the rest pass"
    );
    ctx.left_pieces.borrow_mut().push((z_level, piece.clone()));
}

/// P46 (P45 decision D-10): the inverse of [`leave_piece`]. Each left piece
/// for which `cut` is true (its level, its outline) leaves `left_pieces`,
/// and the record that `leave_piece` pushed with it leaves `unplanned`: the
/// piece is not left, it is not published as a rest region, and the finding
/// does not count it. Returns the number of pieces removed.
///
/// Only a record of a left piece goes (the same level, the same outline,
/// the reason of a `leave_piece` call). The box of a run under the dial, a
/// band of the strip pass and the box of a dropped cut group are records
/// with no left piece; they stay.
pub(super) fn unleave_pieces(
    ctx: &ClearZLevelContext<'_>,
    mut cut: impl FnMut(f64, &crate::polygon::Polygon2) -> bool,
) -> usize {
    let mut unplanned = ctx.unplanned.borrow_mut();
    let mut removed = 0usize;
    ctx.left_pieces.borrow_mut().retain(|(z_level, piece)| {
        if !cut(*z_level, piece) {
            return true;
        }
        if let Some(record) = unplanned.iter().position(|u| {
            matches!(
                u.why,
                super::LeftWhy::ShortForecast | super::LeftWhy::NoField
            ) && (u.z_level - z_level).abs() < 1e-9
                && u.outline.exterior == piece.exterior
                && u.outline.holes == piece.holes
        }) {
            unplanned.remove(record);
        }
        removed += 1;
        false
    });
    removed
}

/// The records that [`plan_one_outline`] writes, as they stand before the
/// plan, so that a plan that does not go out takes its records back.
struct OutlineRecords {
    unplanned: usize,
    left_pieces: usize,
    dropped_short_regions: usize,
    dropped_cut_groups: usize,
    #[cfg(feature = "test-support")]
    probe_pending: Option<usize>,
}

impl OutlineRecords {
    fn mark(ctx: &ClearZLevelContext<'_>, dropped_short_regions: usize) -> Self {
        Self {
            unplanned: ctx.unplanned.borrow().len(),
            left_pieces: ctx.left_pieces.borrow().len(),
            dropped_short_regions,
            dropped_cut_groups: ctx.dropped_cut_groups.get(),
            #[cfg(feature = "test-support")]
            probe_pending: ctx.level_probe.as_ref().map(|p| p.borrow().pending.len()),
        }
    }

    fn restore(self, ctx: &ClearZLevelContext<'_>, dropped_short_regions: &mut usize) {
        ctx.unplanned.borrow_mut().truncate(self.unplanned);
        ctx.left_pieces.borrow_mut().truncate(self.left_pieces);
        *dropped_short_regions = self.dropped_short_regions;
        ctx.dropped_cut_groups.set(self.dropped_cut_groups);
        #[cfg(feature = "test-support")]
        if let (Some(probe), Some(len)) = (ctx.level_probe.as_ref(), self.probe_pending) {
            probe.borrow_mut().pending.truncate(len);
        }
    }
}

/// G-CENTRECUT: the 2D point of the first entry of an outline plan when a
/// tool that does not cut at its centre has no core-legal descent there,
/// else `None`.
///
/// The read is the one the level sink makes when the entry commits
/// (`LevelSink::commit_pending`): the routed keep-down travel first, then
/// [`plan_entry`], on the stock as it stands before the plan. A
/// centre-cutting tool never refuses, so its plan stays bit for bit.
fn refused_first_entry(
    ctx: &ClearZLevelContext<'_>,
    sink: &LevelSink<'_>,
    segs: &[crate::adaptive::AdaptiveSegment],
    lift: &impl Fn(P2) -> P3,
) -> Option<P2> {
    let drape = ctx.stamp_drape_with_bore(&sink.bore_region);
    let seed = segs.iter().find_map(|seg| match seg {
        crate::adaptive::AdaptiveSegment::Rapid(p) => Some(*p),
        crate::adaptive::AdaptiveSegment::Cut(_)
        | crate::adaptive::AdaptiveSegment::Link(_)
        | crate::adaptive::AdaptiveSegment::Marker(_) => None,
    })?;
    entry_refused(ctx, sink.material_stock, sink.cursor, &drape, lift(seed)).then_some(seed)
}

/// G-CENTRECUT: does a tool that does not cut at its centre have no
/// core-legal descent at `entry`? The read is the one the level sink makes
/// when an entry commits (`LevelSink::commit_pending`): the routed
/// keep-down travel first, then [`plan_entry`]. A centre-cutting tool never
/// refuses.
fn entry_refused(
    ctx: &ClearZLevelContext<'_>,
    stock: &TriDexelStock,
    cursor: &PlannerCursor,
    drape: &StampDrape<'_>,
    entry: P3,
) -> bool {
    if crate::tool::body::core_of(drape.cutter).is_none()
        || routed_entry(stock, ctx.tool_radius, cursor, entry, drape).is_some()
    {
        return false;
    }
    plan_entry(
        stock,
        ctx.tool_radius,
        cursor.last_pos,
        entry,
        ctx.safe_z,
        ctx.cut_tolerance,
        drape,
    )
    .is_none()
}

/// G-CENTRECUT: the XY box of the tool centres of a cut that stays uncut,
/// grown by the tool radius, so that it holds the stock the cut would
/// remove. `None` for no point.
fn skipped_box(points: &[P3], tool_radius: f64) -> Option<crate::polygon::Polygon2> {
    let first = points.first()?;
    let (lo, hi) = points.iter().fold(
        ((first.x, first.y), (first.x, first.y)),
        |((x0, y0), (x1, y1)), p| ((x0.min(p.x), y0.min(p.y)), (x1.max(p.x), y1.max(p.y))),
    );
    Some(crate::polygon::Polygon2::rectangle(
        lo.0 - tool_radius,
        lo.1 - tool_radius,
        hi.0 + tool_radius,
        hi.1 + tool_radius,
    ))
}

/// G-CENTRECUT: the bowl that a refused entry at `seed` gives up: the disc
/// of the tool radius round it, the stock that the tool removes when its
/// centre stands at the entry. A polygon of `n` sides holds the chord
/// error `R (1 - cos(pi / n))` at or under `tolerance`. With no positive
/// tolerance the bowl is the square round the disc.
fn entry_bowl(seed: P2, tool_radius: f64, tolerance: f64) -> crate::polygon::Polygon2 {
    let half_angle = (1.0 - (tolerance / tool_radius).min(1.0)).acos();
    if half_angle.is_nan() || half_angle <= 0.0 {
        return crate::polygon::Polygon2::rectangle(
            seed.x - tool_radius,
            seed.y - tool_radius,
            seed.x + tool_radius,
            seed.y + tool_radius,
        );
    }
    // A ring has at least 3 sides.
    let sides = (std::f64::consts::PI / half_angle).ceil().max(3.0) as usize;
    let ring = (0..sides)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / sides as f64;
            P2::new(
                seed.x + tool_radius * a.cos(),
                seed.y + tool_radius * a.sin(),
            )
        })
        .collect();
    crate::polygon::Polygon2::new(ring)
}

/// G-CENTRECUT: the outlines to plan again after a refused first entry of
/// `outline` gives up `bowl`, or `None` when the bowl does not shrink the
/// outline.
///
/// The invariant that ends the new plans: the seed is a tool centre of the
/// 2D plan, so it lies in the inset of the outline by the tool radius, and
/// the bowl (a polygon inside the disc of the tool radius round the seed)
/// lies in the outline. Each new outline is a piece of the outline less the
/// bowl, so its area is at most the outline area less the bowl area. The
/// clip can move each edge of the bowl by up to the cut tolerance, so the
/// least shrink is the bowl area less its perimeter times the cut
/// tolerance. A chain of new plans from an outline of area `A` thus ends
/// after at most `A / shrink` plans, and the queue holds finite outlines.
/// The function checks the shrink on the outlines it returns; a failed
/// check (only float noise or a seed outside the inset) gives `None`, and
/// the caller leaves the outline.
fn requeue_without_bowl(
    outline: &crate::polygon::Polygon2,
    bowl: &crate::polygon::Polygon2,
    ctx: &ClearZLevelContext<'_>,
) -> Option<Vec<crate::polygon::Polygon2>> {
    let shrink = bowl.area().abs() - bowl.perimeter() * ctx.cut_tolerance.max(0.0);
    let limit = outline.area().abs() - shrink;
    let rest: Vec<crate::polygon::Polygon2> = outline
        .difference(bowl)
        .into_iter()
        .filter(|p| p.area().abs() > 0.0)
        .collect();
    let pieces = grown_planner_outlines(&rest, ctx.tool_radius);
    let shrinks = shrink > 0.0 && pieces.iter().all(|p| p.area().abs() <= limit);
    debug_assert!(
        shrinks,
        "G-CENTRECUT: a new outline is not smaller than its parent by the bowl \
         (shrink {shrink}, outline {}, pieces {:?})",
        outline.area(),
        pieces
            .iter()
            .map(crate::polygon::Polygon2::area)
            .collect::<Vec<_>>()
    );
    shrinks.then_some(pieces)
}

/// The 2D plan of one outline and the feed cap of each segment (`None`: no
/// cap), with the rule that capped it.
type OutlinePlan = (
    Vec<crate::adaptive::AdaptiveSegment>,
    Vec<Option<(f64, crate::adaptive::geodesic::SliceCapKind)>>,
);

/// Plan one outline: the geodesic plan (`adaptive::geodesic`), its residue
/// cleanup and the F-038 short-group filter, then the feed caps of its
/// turns and departures. A piece where the field does not apply is left to
/// the rest pass (`leave_piece`).
fn plan_one_outline(
    ctx: &ClearZLevelContext<'_>,
    params_2d: &crate::adaptive::AdaptiveParams,
    polygon_for_adaptive: &crate::polygon::Polygon2,
    region_polygon: &crate::polygon::Polygon2,
    (z_level, region_idx): (f64, usize),
    dropped_short_regions: &mut usize,
    cancel: &dyn CancelCheck,
) -> Result<OutlinePlan, Cancelled> {
    // The geodesic field plans the outline, with its planned clearing
    // turns. Research C38 §16 (lead ruling 2026-10-27): a piece where the
    // field does not apply (its seed of radius R does not fit) is edge
    // work. The arm plans nothing there and leaves the piece to the job's
    // rest pass; one `info` line per piece, so that the rest pass's coverage
    // can be checked against it.
    let Some(plan) =
        crate::adaptive::geodesic::slice_segments(polygon_for_adaptive, params_2d, cancel)?
    else {
        // P44b (lead ruling D-15): a left piece is in tool-centre space
        // (`rest_regions.rs`, D48), the frame of the forecast path. The
        // outline of the 2D planner is the region grown by about the tool
        // radius, so the piece that is left is the part of the region
        // inside that outline.
        for piece in region_polygon.intersection(polygon_for_adaptive) {
            leave_piece(ctx, z_level, region_idx, &piece, super::LeftWhy::NoField);
        }
        return Ok((Vec::new(), Vec::new()));
    };
    let (segs_2d_raw, turns) = (plan.segments, plan.turns);
    // The residue cleanup the 2D top-level entry point runs (boundary walks,
    // contour-parallel offsets, mop patches). Research C22: a plan with
    // clearing turns takes the cleanup whose replay admits them (the same
    // turn list and bound); with no turns the shipped cleanup runs.
    let segs_2d_raw = if turns.is_empty() {
        slice_cleanup(polygon_for_adaptive, params_2d, &segs_2d_raw)
    } else {
        crate::adaptive::geodesic::slice_cleanup(
            polygon_for_adaptive,
            params_2d,
            segs_2d_raw,
            &turns,
        )
    };
    // Research C12, C22: under the 2D pass load the replay admits a link
    // only within the load and stamps it on the planner grid, as a cut at
    // depth. The links stay `Link`s here; `clear_one_region` emits each one
    // as a 3D keep-down link at the level (`geodesic::HeldLinks`).

    // F-038: filter out tiny entry-plunge → cut groups before emission
    // (`filter_short_groups`).
    let segs_2d: Vec<crate::adaptive::AdaptiveSegment> = if ctx.min_region_cut_length_mm > 0.0 {
        let (kept_segs, dropped_first, group_total) =
            filter_short_groups(segs_2d_raw, ctx.min_region_cut_length_mm, params_2d);
        // P44b (lead ruling D-11): each dropped cut group is recorded with
        // the box of its cut (`LeftWhy::ShortGroup`), so the finding names
        // the place by this reason. The record is evidence only: it is not
        // a left piece (no rest region, no skip of the wall contour).
        let record_groups = |boxes: &[[P2; 2]]| {
            ctx.unplanned
                .borrow_mut()
                .extend(boxes.iter().map(|[lo, hi]| super::left_stock::Unplanned {
                    z_level,
                    outline: crate::polygon::Polygon2::new(vec![
                        *lo,
                        P2::new(hi.x, lo.y),
                        *hi,
                        P2::new(lo.x, hi.y),
                    ]),
                    why: super::LeftWhy::ShortGroup,
                }));
        };
        // Research C22a: the cleanup replayed its kept plan
        // (`replay_kept_segments`) BEFORE this filter, so a link or a cut
        // after a dropped group was admitted on that group's stamps. The
        // kept plan is replayed again, as the cleanup does after its own
        // filter, and filtered again, until no group drops: then the replay
        // has read the plan that goes out. Each round drops at least one
        // group, so the rounds are at most the groups there were.
        let mut kept = kept_segs;
        record_groups(&dropped_first);
        let mut dropped_round = dropped_first.len();
        let dropped_first = dropped_round;
        let mut dropped_more = 0usize;
        let mut rounds = 0usize;
        while dropped_round > 0 && rounds < group_total {
            let replayed = crate::adaptive::geodesic::slice_replay(
                polygon_for_adaptive,
                params_2d,
                kept,
                &turns,
            );
            let (next, dropped, _) =
                filter_short_groups(replayed, ctx.min_region_cut_length_mm, params_2d);
            kept = next;
            record_groups(&dropped);
            dropped_round = dropped.len();
            dropped_more += dropped.len();
            rounds += 1;
        }
        let dropped_groups = dropped_first + dropped_more;
        if dropped_groups > 0 {
            debug!(
                z = z_level,
                region = region_idx + 1,
                dropped_groups,
                group_total,
                threshold_mm = ctx.min_region_cut_length_mm,
                "F-038: dropped short cut groups inside 2D adaptive output"
            );
            *dropped_short_regions += dropped_groups;
            ctx.dropped_cut_groups
                .set(ctx.dropped_cut_groups.get() + dropped_groups);
        }
        kept
    } else {
        segs_2d_raw
    };
    // P22f-2a probe: the cells this plan holds cut (a probe run only).
    #[cfg(feature = "test-support")]
    if let Some(probe) = ctx.level_probe.as_ref() {
        probe
            .borrow_mut()
            .pending
            .extend(crate::adaptive::geodesic::replay_cut_cells(
                polygon_for_adaptive,
                params_2d,
                &segs_2d,
                &turns,
            ));
    }
    // Integration step 7.4, design part F: each planned turn and each
    // departure window of the plan that goes out is a cut of its own, with
    // the feed factor of its reading (`geodesic::feed_caps`).
    Ok(crate::adaptive::geodesic::feed_caps(
        polygon_for_adaptive,
        params_2d,
        segs_2d,
        &turns,
    ))
}

/// F-038: the groups of `segments` (a run from one `Rapid` to the next)
/// less each one that cuts under `min_cut_mm`; returns the kept segments,
/// the dropped groups and the groups there were.
///
/// The 2D adaptive emits its output as a sequence of segments shaped
/// like:
///
///   [Marker?, Rapid(entry), Cut(path), Cut(path), ..., Rapid(entry), ...]
///
/// Each `Rapid` is the start of a new "pass" — downstream this becomes
/// a retract + rapid-XY + peck-plunge + Cut sequence. On terrain-shaped
/// models the planner emits many of these passes, and a significant
/// fraction cut < 5 mm of material before the next retract. On the
/// Wanaka Back Rough .nc this manifests as 149 F750 entry plunges, 90
/// of which cut ≤ 10 mm. Each one spends 0.3–0.5 s on retract/plunge
/// overhead per 100 ms or less of real cutting.
///
/// Group segments by Rapid boundary; if a group's total Cut XY length
/// is below `min_region_cut_length_mm`, drop the whole group (the
/// entry Rapid + its Cuts). The cutter never visits that micro-area;
/// material is left for finishing passes (which is fine — these
/// micro-bridges are below roughing resolution).
///
/// Always keep the very first group (it provides the region's initial
/// tool position). Always keep the last group's residual Marker/Link
/// segments so the per-region debug spans stay coherent.
fn filter_short_groups(
    segs_2d_raw: Vec<crate::adaptive::AdaptiveSegment>,
    min_cut_mm: f64,
    params_2d: &crate::adaptive::AdaptiveParams,
) -> (Vec<crate::adaptive::AdaptiveSegment>, Vec<[P2; 2]>, usize) {
    let mut groups: Vec<Vec<crate::adaptive::AdaptiveSegment>> = Vec::new();
    let mut current: Vec<crate::adaptive::AdaptiveSegment> = Vec::new();
    for s in segs_2d_raw {
        if matches!(s, crate::adaptive::AdaptiveSegment::Rapid(_)) && !current.is_empty() {
            groups.push(std::mem::take(&mut current));
        }
        current.push(s);
    }
    if !current.is_empty() {
        groups.push(current);
    }
    let mut kept_segs: Vec<crate::adaptive::AdaptiveSegment> = Vec::new();
    // The XY box (low corner, high corner) of the cut of each dropped group.
    let mut dropped_groups: Vec<[P2; 2]> = Vec::new();
    let group_total = groups.len();
    for (gi, group) in groups.into_iter().enumerate() {
        let mut cut_len = 0.0_f64;
        for seg in &group {
            if let crate::adaptive::AdaptiveSegment::Cut(path_2d) = seg {
                cut_len += crate::geo::polyline_length_2d(path_2d);
            }
        }
        // Geodesic Adaptive (research C12/C22): the arm cuts each link (`HeldLinks`), so
        // a link's length counts as cut length.
        if params_2d.keep_down_links == crate::adaptive::KeepDownLinks::WithinPassLoad {
            cut_len += crate::adaptive::geodesic::link_length(&group);
        }
        // Always keep the first group — it sets up the region's
        // starting position. Drop interior + trailing groups
        // below threshold; the trailing group on terrain runs
        // is usually a sub-tool residual the finishing pass
        // will cover anyway.
        let drop = gi > 0
            && cut_len < min_cut_mm
            && group
                .iter()
                .any(|s| matches!(s, crate::adaptive::AdaptiveSegment::Rapid(_)));
        if drop {
            let (mut lo, mut hi) = (
                P2::new(f64::INFINITY, f64::INFINITY),
                P2::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
            );
            for seg in &group {
                if let crate::adaptive::AdaptiveSegment::Cut(path_2d) = seg {
                    for p in path_2d {
                        lo = P2::new(lo.x.min(p.x), lo.y.min(p.y));
                        hi = P2::new(hi.x.max(p.x), hi.y.max(p.y));
                    }
                }
            }
            dropped_groups.push([lo, hi]);
            continue;
        }
        kept_segs.extend(group);
    }
    (kept_segs, dropped_groups, group_total)
}

/// The shipped cleanup of one outline's 2D plan: the post-process the 2D
/// top-level entry point runs, by `cleanup_strategy`.
fn slice_cleanup(
    polygon_for_adaptive: &crate::polygon::Polygon2,
    params_2d: &crate::adaptive::AdaptiveParams,
    segs_2d_raw: &[crate::adaptive::AdaptiveSegment],
) -> Vec<crate::adaptive::AdaptiveSegment> {
    match params_2d.cleanup_strategy {
        crate::adaptive::CleanupStrategy::Legacy => segs_2d_raw.to_vec(),
        crate::adaptive::CleanupStrategy::ResidueMop
        | crate::adaptive::CleanupStrategy::ContourParallelNarrow => {
            crate::adaptive::path::apply_residue_mop_cleanup(
                polygon_for_adaptive,
                params_2d,
                segs_2d_raw,
            )
        }
        crate::adaptive::CleanupStrategy::ContourParallelHybrid => {
            crate::adaptive::path::apply_contour_parallel_residue_cleanup(
                polygon_for_adaptive,
                params_2d,
                segs_2d_raw,
            )
        }
    }
}

/// The margin (mm) beyond the tool radius by which the perimeter sweep of
/// `clear_one_region` sits inside its region, so that the boundary clip
/// cannot flip its points to rapids (O5b/O5c; see the sweep's comment).
/// Geodesic Adaptive's grown 2D outline keeps the same margin (C31).
const PERIMETER_INSET_MARGIN_MM: f64 = 0.25;

/// P22f-2a probe buffer: the cells the level's 2D plans hold cut (filled by
/// `plan_one_outline` on a probe run), and the finished level reads.
#[derive(Debug, Default)]
pub(super) struct LevelProbeBuffer {
    pub(super) pending: Vec<P2>,
    pub(super) done: Vec<super::LevelPlanProbe>,
}

/// Lift a 2D point of a level's plan to 3D: the level, raised over terrain
/// that stands above it (the ONE level floor, `intended_floor::level_floor_z`).
pub(super) fn lift_to_level(
    ctx: &ClearZLevelContext<'_>,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    p: P2,
) -> P3 {
    let surf_z = surface_hm.z_or_bbox_floor_at_world(p.x, p.y);
    let z = if surf_z == f64::NEG_INFINITY {
        z_level
    } else {
        super::intended_floor::level_floor_z(surf_z, ctx.stock_to_leave, z_level)
    };
    P3::new(p.x, p.y, z)
}

/// The 2D planner's outlines of a grown region (Geodesic Adaptive, research C31): each
/// grown polygon split into the pieces of its inset by the tool radius
/// (G-ADAPT3DPIECES, the one split `planner_outlines` uses), with no
/// smoothing.
fn grown_planner_outlines(
    grown: &[crate::polygon::Polygon2],
    tool_radius: f64,
) -> Vec<crate::polygon::Polygon2> {
    grown
        .iter()
        .flat_map(|poly| {
            let pieces = crate::adaptive::inset_piece_outlines(poly, tool_radius);
            if pieces.is_empty() {
                vec![poly.clone()]
            } else {
                pieces
            }
        })
        .collect()
}

/// Geodesic Adaptive (research C31): the region's smoothed outline grown by
/// `R - PERIMETER_INSET_MARGIN_MM`, as the 2D planner's material outline,
/// or `None` (the shipped path: the smoothed region and the perimeter
/// sweep).
///
/// The region is in tool-centre space at a wall (`build_material_bool_grid`
/// reads the drop-cutter floor), and the 2D planner insets its outline by
/// R. Given the smoothed region, its centres stay R plus the smoothing from
/// the region boundary, and the shipped slice cuts the band between with
/// the perimeter sweep, a full slot (C30: 1026 mm over the bound on Corne).
/// Given the smoothed region grown by `R - m`, the 2D tool-centre region is
/// the smoothed region inset by `m`, so the field and the 2D cleanup open
/// the band under the 2D pass load and no sweep is cut.
///
/// Why the smoothing comes first (D19, P3_C22 11.7): the region boundary
/// is the tool-centre limit only to the grid. Marching squares puts it at
/// the midpoint of an in and an out cell centre, so the true limit is
/// within half a planner cell of it; the lift reads the nearest heightmap
/// cell. Grown from the raw region, the closing also fills the staircase
/// notches, and centres at the 2D boundary read the out cells (the rim).
/// The smoothing (`SIMPLIFY_INSET`, then the RDP) moves the outline inside
/// and removes the staircase.
///
/// The region keeps the shipped path, with one `info` line that says why
/// and one [`super::RegionOpening`] record, when:
/// - the smoothing gives no outline, or the grow gives none;
/// - the inset outline splits into more polygons (the shortfall inset,
///   below, cut a neck);
/// - the measured margin, the least distance between the smoothed and the
///   raw boundaries plus `m`, is under one planner cell (`cell`: the reach
///   of an out cell's nearest read, half a cell, plus the boundary error,
///   up to half a cell) after the shortfall inset. The RDP can move the
///   smoothed outline back out by up to its tolerance, so the nominal inset
///   `SIMPLIFY_INSET + m` is not a bound. Where the measured margin is
///   short, the smoothed outline is first inset by the shortfall
///   (`cell - measured`), once, region-wide, and measured again. P22f-1:
///   no check of the nominal inset against the cell stays; it refused every
///   region of a tool with R over 3.3 mm, and the inset makes the measured
///   margin one cell by construction (C22 §11.9);
/// - the closing guard: growing by `R - m` and insetting by R closes any
///   gap narrower than about 2R. The 2D tool-centre region (the grown
///   outline inset by R) may exceed the smoothed region inset by `m` by at
///   most one planner cell times the smoothed boundary length.
///
/// - a clip leaves nothing: the grow stops at the stock box, where no
///   material stands beyond the edge (research C38 item B), and at the
///   reach of the boundary clip, so that nothing is planned where the clip
///   would drop it (C38 §13.7).
///
/// No new constant: R, `m`, the two smoothing values and the planner cell.
fn grown_outlines(
    ctx: &ClearZLevelContext<'_>,
    region_polygon: &crate::polygon::Polygon2,
    params_2d: &crate::adaptive::AdaptiveParams,
    stock: &TriDexelStock,
    (z_level, region_idx): (f64, usize),
) -> Option<Vec<crate::polygon::Polygon2>> {
    let cell = stock.z_grid.cell_size;
    let r = ctx.tool_radius;
    let m = PERIMETER_INSET_MARGIN_MM;
    let separation = |polys: &[crate::polygon::Polygon2]| {
        polys
            .iter()
            .map(|poly| boundary_separation(poly, region_polygon))
            .fold(f64::INFINITY, f64::min)
    };
    let smoothed = smoothed_region(region_polygon, params_2d);
    // The shortfall inset: where the RDP has brought the smoothed outline
    // back within `cell - m` of the raw boundary, inset it by the
    // shortfall, so that every point of it stands at least `cell - m`
    // inside the raw region.
    let measured_before = separation(smoothed.as_slice()) + m;
    // The offset flattens its arc joins on the input side of the true
    // offset, up to `FlattenPolicy::UNTOLERANCED_MM` (polygon.rs, P6.0): an
    // inset can stand that much less inside than asked. So the inset adds
    // that budget, else `measured_after` lands a few micrometres under the
    // cell (D19b).
    let shortfall_mm = if measured_before < cell {
        cell - measured_before + crate::polygon::FlattenPolicy::UNTOLERANCED_MM
    } else {
        0.0
    };
    let pieces_before = smoothed.len();
    let smoothed: Vec<crate::polygon::Polygon2> = if shortfall_mm > 0.0 {
        smoothed
            .iter()
            .flat_map(|poly| crate::polygon::offset_polygon(poly, shortfall_mm))
            .collect()
    } else {
        smoothed
    };
    let inset_split = smoothed.len() > pieces_before;
    let measured_after = separation(smoothed.as_slice()) + m;
    let grown: Vec<crate::polygon::Polygon2> = smoothed
        .iter()
        .flat_map(|poly| {
            crate::polygon::OffsetRingSet::from_polygon(poly)
                .offset(-(r - m))
                .to_polygons(crate::polygon::FlattenPolicy::untoleranced())
        })
        .collect();
    let centre_area: f64 = grown
        .iter()
        .flat_map(|g| crate::polygon::offset_polygon(g, r))
        .map(|p| p.area())
        .sum();
    let target_area: f64 = smoothed
        .iter()
        .flat_map(|poly| crate::polygon::offset_polygon(poly, m))
        .map(|p| p.area())
        .sum();
    let boundary_mm: f64 = smoothed
        .iter()
        .flat_map(polygon_rings)
        .map(ring_length)
        .sum();
    let allowed_mm2 = cell * boundary_mm;
    let excess_mm2 = centre_area - target_area;
    let decision = if smoothed.is_empty() || grown.is_empty() {
        super::OpeningDecision::NoOutline
    } else if inset_split {
        super::OpeningDecision::InsetSplit
    } else if measured_after < cell {
        super::OpeningDecision::MeasuredMarginShort
    } else if excess_mm2 > allowed_mm2 {
        super::OpeningDecision::ClosingGuard
    } else {
        super::OpeningDecision::Grown
    };
    // The two clips (C38 item B, §13.7); each states what it did.
    let area = |polys: &[crate::polygon::Polygon2]| polys.iter().map(|p| p.area()).sum::<f64>();
    let clip_with = |before: Vec<crate::polygon::Polygon2>,
                     clip: &dyn Fn(
        Vec<crate::polygon::Polygon2>,
    ) -> Option<Vec<crate::polygon::Polygon2>>|
     -> (Option<Vec<crate::polygon::Polygon2>>, super::OpeningClip) {
        let area_before = area(&before);
        match clip(before) {
            None => (None, super::OpeningClip::Empty),
            Some(after) => {
                let outcome =
                    if (area(&after) - area_before).abs() <= 1e-9 * area_before.abs().max(1.0) {
                        super::OpeningClip::Kept
                    } else {
                        super::OpeningClip::Clipped
                    };
                (Some(after), outcome)
            }
        }
    };
    let (mut kept, mut stock_box_clip, mut centre_reach_clip) =
        (None, super::OpeningClip::NotRun, super::OpeningClip::NotRun);
    if decision == super::OpeningDecision::Grown {
        let (boxed, outcome) =
            clip_with(grown, &|g| super::outer_band::clip_to_stock_box(g, stock));
        stock_box_clip = outcome;
        if let Some(boxed) = boxed {
            let (reached, outcome) = clip_with(boxed, &|g| {
                super::outer_band::clip_to_centre_reach(
                    g,
                    ctx.centre_clip,
                    ctx.tool_radius,
                    PERIMETER_INSET_MARGIN_MM,
                )
            });
            centre_reach_clip = outcome;
            kept = reached;
        }
    }
    let opening = super::RegionOpening {
        z_level,
        region: region_idx + 1,
        cell_mm: cell,
        measured_before_mm: measured_before,
        shortfall_inset_mm: shortfall_mm,
        measured_after_mm: measured_after,
        excess_mm2,
        allowed_mm2,
        decision,
        stock_box_clip,
        centre_reach_clip,
    };
    tracing::info!(
        z = z_level,
        region = region_idx + 1,
        cell_mm = cell,
        measured_before_mm = %format!("{measured_before:.3}"),
        shortfall_inset_mm = %format!("{shortfall_mm:.3}"),
        measured_after_mm = %format!("{measured_after:.3}"),
        region_area_mm2 = %format!("{:.1}", region_polygon.area()),
        centre_area_mm2 = %format!("{centre_area:.1}"),
        target_area_mm2 = %format!("{target_area:.1}"),
        excess_mm2 = %format!("{excess_mm2:.2}"),
        allowed_mm2 = %format!("{allowed_mm2:.2}"),
        decision = decision.text(),
        stock_box_clip = ?stock_box_clip,
        centre_reach_clip = ?centre_reach_clip,
        sweep = opening.cuts_sweep(),
        "C31 region opening"
    );
    ctx.region_openings.borrow_mut().push(opening);
    kept
}

/// The rings of a polygon: its exterior, then its holes.
pub(super) fn polygon_rings(poly: &crate::polygon::Polygon2) -> impl Iterator<Item = &[P2]> {
    std::iter::once(poly.exterior.as_slice()).chain(poly.holes.iter().map(Vec::as_slice))
}

/// The length (mm) of a closed ring.
fn ring_length(ring: &[P2]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| (b.x - a.x).hypot(b.y - a.y))
        .sum()
}

/// The least distance (mm) between the boundaries of `a` and `b` (every
/// ring of each, closed). Two boundaries that do not cross come nearest at
/// a vertex of one of them, so each vertex of each is read against every
/// segment of the other.
fn boundary_separation(a: &crate::polygon::Polygon2, b: &crate::polygon::Polygon2) -> f64 {
    let one_way = |from: &crate::polygon::Polygon2, to: &crate::polygon::Polygon2| {
        polygon_rings(from)
            .flatten()
            .map(|p| {
                polygon_rings(to)
                    .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
                    .map(|(s, e)| crate::geo::point_to_segment_distance(p, s, e))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(f64::INFINITY, f64::min)
    };
    one_way(a, b).min(one_way(b, a))
}

/// Stage 2 — clear ONE region: the cut-length forecast, the perimeter
/// sweep, the 2D adaptive walk and the residual cleanup, each lifted to 3D
/// and stamped into the planner's dexel state.
///
/// Each region's first 2D segment is a Rapid (the entry into that region),
/// which becomes a 3D Rapid: retract to safe_z, traverse XY, plunge. Between
/// disjoint regions that retract is correct; the 2D adaptive cannot link
/// across regions because each call sees only its own region's polygon.
#[expect(
    clippy::indexing_slicing,
    reason = "every `path_2d[i]` and `pts[i]` below indexes a vector this function just built, at an index its own `len()` guard admits."
)]
fn clear_one_region(
    ctx: &ClearZLevelContext<'_>,
    plan: &RegionClearPlan<'_>,
    emission: &mut LevelEmission<'_>,
    region_polygon: &crate::polygon::Polygon2,
    region_idx: usize,
    cancel: &dyn CancelCheck,
) -> Result<RegionPlan, Cancelled> {
    let sink = &mut emission.sink;
    let level_metrics = &mut *emission.level_metrics;
    let cut_count = &mut *emission.cut_count;
    let dropped_short_regions = &mut *emission.dropped_short_regions;
    let surface_hm = plan.surface_hm;
    let z_level = plan.z_level;
    let params_2d = plan.params_2d;
    let level_ctx = plan.level_ctx;
    let region_total = plan.region_total;

    // 5. Lift 2D points to 3D, respecting terrain peaks above z_level.
    let lift = |p: P2| lift_to_level(ctx, surface_hm, z_level, p);

    let region_scope = level_ctx.as_ref().map(|debug_ctx| {
        debug_ctx.start_span(
            DebugSpanKind::Agent2dRegion,
            format!(
                "region {}/{} @ Z {:.3}",
                region_idx + 1,
                region_total,
                z_level
            ),
        )
    });

    // F-038: forecast the region's total cutting length BEFORE emitting
    // any entry/perimeter/adaptive segments. If the forecast is below
    // `min_region_cut_length_mm`, skip the region entirely — the entry
    // plunge + tiny cut + retract would otherwise spend more cycle time
    // on travel than on material removal. This is the dominant cause of
    // the Wanaka Back Rough "perimeter micro-plunge" symptom (149 entry
    // plunges, 90 of which cut ≤ 10 mm before retract). Forecasting is
    // a dry-run: the 2D adaptive call below does NOT mutate the dexel
    // stock — it operates on its own internal material grid — so we can
    // call it twice (here, and again after the perimeter sweep is
    // emitted) at no risk of state divergence. We accept the doubled
    // 2D-adaptive cost as the price for the up-front decision.
    //
    // C38 §16: Geodesic Adaptive takes this forecast too. It clears the
    // body only, and the strips the forecast reads as 0 go to the job's
    // edge contour pass.
    //
    // P44: the forecast reads the region in its own frame. The region is
    // the set of tool centres, so the least cut of its plan is its contour
    // line (`level_contour::contour_line_inset`: one planner cell plus the
    // cut tolerance inside the raw outline), the line that the region
    // contour ships when the field has no room. The forecast before P44
    // moved the outline inside by the tool radius plus 0.25 mm: a second
    // inset by the tool radius, which read a slot region of any length as 0.
    if ctx.min_region_cut_length_mm > 0.0 {
        let cell = sink.material_stock.z_grid.cell_size;
        let line_rings =
            super::level_contour::contour_line_rings(region_polygon, cell, ctx.cut_tolerance);
        let mut forecast_mm: f64 = line_rings
            .iter()
            .map(|ring| crate::geo::polyline_length_2d(ring))
            .sum();
        // Row 34: a short line can remove much wood (a pocket a little wider
        // than the tool). On remaining stock the forecast is the worth of
        // the line, the same read as the run filter of the region contour.
        if ctx.one_pass.on && forecast_mm < ctx.min_region_cut_length_mm {
            let lines = super::level_contour::contour_line_points(
                &line_rings,
                cell,
                ctx.cut_tolerance,
                lift,
            );
            let worth_mm = super::level_contour::contour_cut_worth_mm(
                ctx,
                sink.material_stock,
                forecast_mm,
                &lines,
            );
            // Under the dial the forecast stays the line length: the dry
            // run below adds lengths, not wood.
            if worth_mm >= ctx.min_region_cut_length_mm {
                forecast_mm = worth_mm;
            }
        }
        // Quick exit: if even the perimeter alone clears the bar, skip
        // the (more expensive) 2D adaptive forecast.
        if forecast_mm < ctx.min_region_cut_length_mm {
            let segs_forecast = crate::adaptive::adaptive_segments_with_debug(
                region_polygon,
                params_2d,
                cancel,
                None,
                None,
            )?;
            for seg in &segs_forecast {
                if let crate::adaptive::AdaptiveSegment::Cut(path_2d) = seg {
                    forecast_mm += crate::geo::polyline_length_2d(path_2d);
                    if forecast_mm >= ctx.min_region_cut_length_mm {
                        break;
                    }
                }
            }
        }
        if forecast_mm < ctx.min_region_cut_length_mm {
            debug!(
                z = z_level,
                region = region_idx + 1,
                region_total,
                forecast_mm,
                threshold_mm = ctx.min_region_cut_length_mm,
                area_mm2 = region_polygon.area().abs(),
                "F-038: skipping micro-region (forecast cut length below threshold)"
            );
            // Research C38 §16: the arm leaves this region to the rest
            // contour pass, as a piece where the field does not apply.
            leave_piece(
                ctx,
                z_level,
                region_idx,
                region_polygon,
                super::LeftWhy::ShortForecast,
            );
            *dropped_short_regions += 1;
            if let Some(scope) = region_scope.as_ref() {
                scope.set_counter("skipped_f038", 1.0);
                scope.set_counter("forecast_cut_length_mm", forecast_mm);
            }
            return Ok(RegionPlan::DroppedByForecast);
        }
    }

    // Perimeter sweep: trace the polygon boundary inset by tool_radius.
    //
    // The 2D adaptive insets the polygon by `tool_radius` to compute
    // its machinable region, then walks an "agent search" path inside.
    // That walk doesn't reliably sweep the full machinable boundary —
    // its spiral starts at an entry and works inward, leaving cells
    // in the outermost band (within tool_radius of polygon boundary)
    // touched only sporadically. Successive z-levels miss the same
    // cells, leaving stock that gets cleared at the deepest pass with
    // a single sample's axial DOC equal to the full uncleared depth
    // (~18mm on a 25mm stock).
    //
    // Pre-emit a Cut segment that follows the inset boundary for each
    // outer loop (and each hole). Cutter walks this contour at z_level,
    // stamping cells within tool_radius of the contour — fully covering
    // the polygon's outer band before the 2D adaptive starts. Same
    // dexel update strategy as the 2D adaptive's Cut segments.
    // Inset by tool_radius + a small margin so the perimeter sweep
    // sits SAFELY INSIDE the effective_boundary (silhouette inset by
    // tool_radius for containment=Inside). Without the margin, the
    // perimeter sits ON the effective_boundary edge and the post-
    // generation `clip_toolpath_to_boundary` flips its `contains_point`
    // result on edge-case points, converting these cuts to rapids and
    // leaving the boundary band unstamped — which is exactly the
    // wanaka 18mm-DOC failure mode (O5b/O5c).
    //
    // Geodesic Adaptive (research C31): when the 2D planner gets the region grown by
    // `R - PERIMETER_INSET_MARGIN_MM` (`grown_outlines`), its own
    // plan opens this band under the 2D pass load, and no sweep is cut.
    // Row 27: the sweep that stays opens the band at the full tool width. The
    // stamp reads the load of each of its moves, and a move over the pass
    // ceiling gets a lower feed (`ClearZLevelContext::pass_load_read`).
    // The grow, then the stock-box clip (research C38 item B) and the
    // centre-reach clip (C38 §13.7), with the decision on record.
    let grown = grown_outlines(
        ctx,
        region_polygon,
        params_2d,
        &*sink.material_stock,
        (z_level, region_idx),
    );
    let inset_polygons = if grown.is_some() {
        Vec::new()
    } else {
        crate::polygon::offset_polygon(region_polygon, ctx.tool_radius + PERIMETER_INSET_MARGIN_MM)
    };
    for inset in &inset_polygons {
        if inset.exterior.len() >= 3 {
            // simplify_path_3d (RDP) early-returns on zero-length
            // baselines (first == last), which collapses any closed
            // loop to two coincident points → no-op feed. cavalier-
            // contours' parallel_offset output INCLUDES the closing
            // duplicate vertex, so we must drop it explicitly to
            // keep the path open for RDP. Without this drop, the
            // entire perimeter sweep silently became a no-op.
            let mut path_2d = inset.exterior.clone();
            if path_2d.len() >= 2
                && (path_2d[0].x - path_2d[path_2d.len() - 1].x).abs() < 1e-9
                && (path_2d[0].y - path_2d[path_2d.len() - 1].y).abs() < 1e-9
            {
                path_2d.pop();
            }
            let path_3d: Vec<P3> = path_2d.iter().map(|&p| lift(p)).collect();
            if let Some(first) = path_3d.first().copied() {
                // `LevelSink::emit` plans the entry (`plan_entry`) when a
                // cut commits it, BEFORE it stamps it, so the floor
                // reflects material state from committed segments only.
                let entry_seg = Adaptive3dSegment::Rapid(first);
                sink.emit(ctx, entry_seg);
            }
            if path_3d.len() >= 2 {
                level_metrics.perimeter_sweep_length_mm += crate::geo::polyline_length(&path_3d);
                let read = Some(ctx.pass_load_read());
                sink.emit(ctx, Adaptive3dSegment::cut_with_load(path_3d, read));
                *cut_count += 1;
            }
        }
        // Sweep each hole's boundary too — cutter must clear material
        // around each hole's perimeter, not just the outer.
        for hole in &inset.holes {
            if hole.len() < 3 {
                continue;
            }
            // Same closing-duplicate handling as the exterior sweep:
            // drop it if present to keep simplify_path_3d's RDP working.
            let mut path_2d = hole.clone();
            if path_2d.len() >= 2
                && (path_2d[0].x - path_2d[path_2d.len() - 1].x).abs() < 1e-9
                && (path_2d[0].y - path_2d[path_2d.len() - 1].y).abs() < 1e-9
            {
                path_2d.pop();
            }
            let path_3d: Vec<P3> = path_2d.iter().map(|&p| lift(p)).collect();
            if let Some(first) = path_3d.first().copied() {
                // `LevelSink::emit` plans the entry (`plan_entry`) on commit.
                let entry_seg = Adaptive3dSegment::Rapid(first);
                sink.emit(ctx, entry_seg);
            }
            if path_3d.len() >= 2 {
                level_metrics.perimeter_sweep_length_mm += crate::geo::polyline_length(&path_3d);
                let read = Some(ctx.pass_load_read());
                sink.emit(ctx, Adaptive3dSegment::cut_with_load(path_3d, read));
                *cut_count += 1;
            }
        }
    }

    // G-ADAPT3DPIECES (D2): the 2D plan of the region and its emission.
    // The outlines are the region's own (`planner_outlines`), or (research
    // arm C31) the grown region split into its pieces.
    let outlines = match grown {
        Some(grown) => grown_planner_outlines(&grown, ctx.tool_radius),
        None => planner_outlines(region_polygon, params_2d),
    };
    plan_and_emit_region(
        ctx,
        plan,
        emission,
        (region_polygon, &outlines),
        region_idx,
        cancel,
    )?;
    Ok(RegionPlan::Planned)
}

/// What `clear_one_region` did with a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RegionPlan {
    /// The region went to the plan (the plan can still ship no cut).
    Planned,
    /// The F-038 forecast is under `min_region_cut_length_mm`: no cut.
    DroppedByForecast,
}

/// The region body after the perimeter sweep: the geodesic plan of each of
/// the region's `outlines` (`plan_one_outline`), then its lift into 3D
/// through the level's sink, with the stamping and the held links.
#[expect(
    clippy::indexing_slicing,
    reason = "every `path_2d[i]` and `pts[i]` below indexes a vector this function just built, at an index its own `len()` guard admits."
)]
fn plan_and_emit_region(
    ctx: &ClearZLevelContext<'_>,
    plan: &RegionClearPlan<'_>,
    emission: &mut LevelEmission<'_>,
    (region_polygon, outlines): (&crate::polygon::Polygon2, &[crate::polygon::Polygon2]),
    region_idx: usize,
    cancel: &dyn CancelCheck,
) -> Result<(), Cancelled> {
    let sink = &mut emission.sink;
    let level_metrics = &mut *emission.level_metrics;
    let cut_count = &mut *emission.cut_count;
    let dropped_short_regions = &mut *emission.dropped_short_regions;
    let surface_hm = plan.surface_hm;
    let z_level = plan.z_level;
    let params_2d = plan.params_2d;
    let lift = |p: P2| lift_to_level(ctx, surface_hm, z_level, p);

    // G-ADAPT3DPIECES (D2): the planner plans one piece of the inset of
    // the polygon it gets, so the region is planned outline by outline.
    let mut segs_2d: Vec<crate::adaptive::AdaptiveSegment> = Vec::new();
    // Geodesic Adaptive: the feed factor of each 2D segment and the rule
    // that capped it (`None`: no cap).
    let mut caps_2d: Vec<Option<(f64, super::FeedCapSource)>> = Vec::new();
    // G-CENTRECUT (lead ruling 2026-12-19, "option 2, then option 1"): the
    // outlines wait in order. An outline whose first entry has no core-legal
    // descent gives up the bowl round that entry, and the rest of the
    // outline goes back to the front of the queue for a new plan
    // (`requeue_without_bowl`). Each new outline is smaller than its parent
    // by at least the bowl area less its tolerance band, so each chain of
    // new plans ends: the loop ends by construction, with no cap.
    let mut queue: std::collections::VecDeque<crate::polygon::Polygon2> =
        outlines.iter().cloned().collect();
    while let Some(outline) = queue.pop_front() {
        // P22b: the region the 2D plan's helix holes read
        // (`LinkLoad::entry_hole`); the 3D entries read the same.
        let bore_mark = sink.bore_region.len();
        if ctx.entry_bore.is_some() {
            sink.bore_region
                .extend(crate::adaptive::bore_region(&outline, ctx.tool_radius));
        }
        let mark = OutlineRecords::mark(ctx, *dropped_short_regions);
        let (segs, caps) = plan_one_outline(
            ctx,
            params_2d,
            &outline,
            region_polygon,
            (z_level, region_idx),
            dropped_short_regions,
            cancel,
        )?;
        if let Some(seed) = refused_first_entry(ctx, sink, &segs, &lift) {
            // The plan does not go out: its records go, and so does its
            // bore region.
            mark.restore(ctx, dropped_short_regions);
            sink.bore_region.truncate(bore_mark);
            let bowl = entry_bowl(seed, ctx.tool_radius, ctx.cut_tolerance);
            if let Some(rest) = requeue_without_bowl(&outline, &bowl, ctx) {
                for piece in region_polygon.intersection(&bowl) {
                    leave_piece(
                        ctx,
                        z_level,
                        region_idx,
                        &piece,
                        super::LeftWhy::NoCoreEntry,
                    );
                }
                for piece in rest.into_iter().rev() {
                    queue.push_front(piece);
                }
            } else {
                // The bowl does not shrink the outline: a new plan could
                // seed at the same point again, so the outline stays uncut.
                for piece in region_polygon.intersection(&outline) {
                    leave_piece(
                        ctx,
                        z_level,
                        region_idx,
                        &piece,
                        super::LeftWhy::NoCoreEntry,
                    );
                }
            }
            continue;
        }
        segs_2d.extend(segs);
        caps_2d.extend(
            caps.into_iter()
                .map(|c| c.map(|(f, kind)| (f, super::FeedCapSource::of_slice(kind)))),
        );
    }

    // Geodesic Adaptive (research C22, C26): each 2D keep-down link after a
    // known position is held at depth, as the 2D plan has it
    // (`geodesic::HeldLinks`).
    // C26b: it goes out as one 3D keep-down link (a feed tagged `Linking`,
    // stamped as every link is) only when every lifted point of it is at
    // the level. A link that crosses terrain above the level would climb
    // the wall in one draped move, so it is lifted as a cut held at depth
    // (C22): the large-Z split below retracts it at the wall.
    let mut held_links = (params_2d.keep_down_links
        == crate::adaptive::KeepDownLinks::WithinPassLoad)
        .then(|| crate::adaptive::geodesic::HeldLinks::new(params_2d));
    // Geodesic Adaptive (design part F): a capped 2D cut goes out between a
    // `FeedCapStart` and a `FeedCapEnd` marker, and the emitter writes the
    // cap on the moves of the 3D cuts between them (`segments_to_toolpath`).
    let mut cap_open = false;
    // P22f-2a: the steps that the 3D stock read of a step the shape rule does
    // not flag (capped, split), for the log line below.
    let mut stock_read = (0usize, 0usize);
    for (seg, capped) in segs_2d.into_iter().zip(caps_2d) {
        if std::mem::take(&mut cap_open) {
            sink.emit(
                ctx,
                Adaptive3dSegment::Marker(super::Adaptive3dRuntimeEvent::FeedCapEnd),
            );
        }
        // The factor of the open 2D cap (the D65 3D split reads it).
        let cap = capped.map(|(factor, _)| factor);
        if let Some((factor, source)) = capped {
            sink.emit(
                ctx,
                Adaptive3dSegment::Marker(super::Adaptive3dRuntimeEvent::FeedCapStart {
                    factor,
                    source,
                }),
            );
            cap_open = true;
        }
        let (seg, held) = match held_links.as_mut() {
            Some(links) => match links.next(seg) {
                (_, Some(path_2d)) => {
                    let lifted: Vec<P3> = path_2d.iter().map(|&p| lift(p)).collect();
                    if lifted.iter().all(|p| p.z <= z_level) {
                        if let Some(&end) = lifted.last() {
                            // C38 §14: the keep-down proof on the swept
                            // disc (`keep_down_excess`). A held link whose
                            // disc meets a column above its slab goes out
                            // as an entry instead.
                            let from = sink.cursor.tool_pos.or(lifted.first().copied());
                            let refused = from.is_some_and(|from| {
                                super::keep_down::keep_down_excess(
                                    sink.material_stock,
                                    from,
                                    end,
                                    ctx.tool_radius,
                                    z_level + ctx.depth_per_pass + ctx.stay_down_clearance_mm,
                                )
                                .is_some()
                            });
                            if refused {
                                sink.emit(ctx, Adaptive3dSegment::Rapid(end));
                            } else {
                                sink.emit(ctx, Adaptive3dSegment::link(end));
                            }
                        }
                        continue;
                    }
                    (crate::adaptive::AdaptiveSegment::Cut(path_2d), true)
                }
                (seg, None) => (seg, false),
            },
            None => (seg, false),
        };
        match seg {
            crate::adaptive::AdaptiveSegment::Cut(path_2d) => {
                if path_2d.is_empty() {
                    continue;
                }
                let path_3d: Vec<P3> = path_2d.iter().map(|&p| lift(p)).collect();
                level_metrics.agent_walk_cut_length_mm += crate::geo::polyline_length(&path_3d);
                // Per-point classification (BEFORE any stamping):
                // cutter is "engaged" if the current dexel ray top at
                // this XY is above the cutter Z. "Air" points get
                // demoted to rapids — and crucially we DON'T stamp
                // them, so the dexel state stays consistent with what
                // the actual machine would produce (rapids don't cut).
                // Without this, generation-time dexel diverges from
                // simulator-time dexel: the planner thinks it cleared
                // cells the actual G-code never cuts, leaving
                // visible streaks of uncut material in the sim.
                const AIR_THRESHOLD_MM: f64 = 0.2;
                // Geodesic Adaptive (research C12, C18): a point is engaged when stock
                // stands above it anywhere under the cutter disc. The
                // centre read calls a cut air where its centre runs over
                // cleared stock and its disc still cuts (the starter spiral
                // inside its plunge hole); the demoted run then leaves stock
                // that the next cut meets at 0.75 of D.
                let mut engaged: Vec<bool> = path_3d
                    .iter()
                    .map(|p| {
                        sink.material_stock
                            .max_top_z_in_disc(p.x, p.y, ctx.tool_radius)
                            .is_some_and(|z| z > p.z + AIR_THRESHOLD_MM)
                    })
                    .collect();
                // Geodesic Adaptive (research C22/C26b): a held link that crosses terrain
                // above the level is a feed through the band the 2D plan has
                // cut; it is never "air". The large-Z split still applies.
                if held {
                    engaged.fill(true);
                }
                // Re-promote short air runs back to engaged: rapid-mode
                // is only faster than feed-mode above a crossover
                // length, because each demotion carries a full
                // retract + rapid-reposition + re-plunge overhead.
                // Computed from the op's actual feed/plunge rates and
                // this level's retract depth (replaces a 70 mm
                // constant tuned to one 6 mm/3150/5000 combo).
                // Threshold is XY toolpath distance, so we walk
                // forward summing segment lengths until we exceed it
                // or change classification.
                let min_air_run_mm = air_run_crossover_mm(
                    ctx.feed_rate,
                    ctx.plunge_rate,
                    (ctx.safe_z - z_level).max(0.0),
                );
                if !engaged.is_empty() {
                    let mut i = 0;
                    while i < engaged.len() {
                        if engaged[i] {
                            i += 1;
                            continue;
                        }
                        // Find end of this air run.
                        let run_start = i;
                        let mut run_end = i;
                        let mut run_len_mm = 0.0_f64;
                        while run_end + 1 < engaged.len() && !engaged[run_end + 1] {
                            let dx = path_3d[run_end + 1].x - path_3d[run_end].x;
                            let dy = path_3d[run_end + 1].y - path_3d[run_end].y;
                            run_len_mm += (dx * dx + dy * dy).sqrt();
                            run_end += 1;
                        }
                        // Add the entry transition length too (from
                        // last engaged point to first air point) so a
                        // tiny air "wedge" between two engaged points
                        // also counts.
                        if run_start > 0 {
                            let dx = path_3d[run_start].x - path_3d[run_start - 1].x;
                            let dy = path_3d[run_start].y - path_3d[run_start - 1].y;
                            run_len_mm += (dx * dx + dy * dy).sqrt();
                        }
                        if run_len_mm < min_air_run_mm {
                            for is_engaged in engaged.iter_mut().take(run_end + 1).skip(run_start) {
                                *is_engaged = true;
                            }
                        }
                        i = run_end + 1;
                    }
                }
                // F-038: complementary pass — demote SHORT engaged runs
                // to air. The 2D adaptive's path crosses cleared territory
                // many times on terrain-shaped models (Wanaka rough: 149
                // entry plunges, 90 of which cut <= 10mm before retract).
                // Each tiny engaged run gets a full retract+plunge+cut+
                // retract cycle that's almost all overhead. Below this
                // threshold the cut is roughing-irrelevant — finishing
                // passes clean the residual.
                //
                // Asymmetric with min_air_run_mm on purpose: the air-run
                // smoother promotes air → engaged to avoid retract
                // overhead on short bridges; this engaged-run filter
                // demotes engaged → air to merge the bordering air runs
                // into one rapid. Two opposite-direction filters that
                // together select for "long engaged runs separated by
                // long air runs".
                // G-PHANTOMSTAMP: no cursor write here. The planner position
                // moves only when a segment is stamped; setting it to the
                // path end gave an air-first path's entry a keep-down proof
                // from a point the tool never reached.
                // Split the lifted path at:
                //   - large Z transitions (existing safety: peak→valley
                //     bridges that drag the cutter diagonally through
                //     uncut stock, see PLUNGE_SLOPE_LIMIT below);
                //   - engagement transitions (NEW: air→engaged or vice
                //     versa demarcates a real cut from a transit run).
                //
                // 1mm floor: at small depth_per_pass (e.g. 0.5mm) the
                // 1.1× factor gives a 0.55mm threshold, and any natural
                // terrain undulation > 0.55mm between consecutive
                // samples chops the path. The slice then plans many
                // short paths instead of one long sweep, and the
                // linker may not stitch them all up. The floor
                // preserves the safety logic without over-splitting.
                const PLUNGE_SLOPE_LIMIT: f64 = 0.3;
                const Z_DROP_FLOOR_MM: f64 = 1.0;
                let z_drop_threshold = (ctx.depth_per_pass * 1.1).max(Z_DROP_FLOOR_MM);
                // The pass ceiling of the stock read; it reads only `ctx`, so
                // once per cut.
                let ceiling = ctx.pass_ceiling();
                let mut sub_start = 0usize;
                let mut sub_engaged = engaged.first().copied().unwrap_or(true);
                for i in 1..path_3d.len() {
                    let prev = path_3d[i - 1];
                    let curr = path_3d[i];
                    let dz = curr.z - prev.z;
                    let dx = curr.x - prev.x;
                    let dy = curr.y - prev.y;
                    let xy_dist = (dx * dx + dy * dy).sqrt();
                    let abs_slope = if xy_dist > 1e-6 {
                        dz.abs() / xy_dist
                    } else if dz.abs() > 1e-6 {
                        f64::INFINITY
                    } else {
                        0.0
                    };
                    let shape_split = dz.abs() > z_drop_threshold || abs_slope > PLUNGE_SLOPE_LIMIT;
                    // P22f-2c probe: the stock read of a step on an armed
                    // target move (test-support only; inert unless armed).
                    #[cfg(feature = "test-support")]
                    if let Some(target) = step_probe::target_of(prev, curr) {
                        let mut worst = WorstSample::default();
                        let load = step_load_on_with(
                            sink.material_stock,
                            &|row, col| super::stock_top_z_at(sink.material_stock, row, col),
                            prev,
                            curr,
                            ctx.tool_radius,
                            ctx.stay_down_clearance_mm,
                            &StepLoadCutter {
                                lut: ctx.lut,
                                diameter: 2.0 * ctx.tool_radius,
                                depth_per_pass: ctx.depth_per_pass,
                            },
                            LoadReach::WholeWindow,
                            Some(&mut worst),
                        );
                        step_probe::record(step_probe::StepRead {
                            target,
                            prev,
                            curr,
                            shape_split,
                            axial_depth: step_axial_depth(
                                sink.material_stock,
                                prev,
                                curr,
                                ctx.tool_radius,
                            ),
                            load,
                            ceiling,
                            clearance: ctx.stay_down_clearance_mm,
                            cell_mm: sink.material_stock.z_grid.cell_size,
                            depth_per_pass: ctx.depth_per_pass,
                            worst_strips: worst.strips,
                            worst_cells: worst.cells,
                        });
                    }
                    let engagement_change = engaged[i] != sub_engaged;
                    let in_engaged_run = !engagement_change && sub_engaged;
                    // StepSplit::StockDepth: the one rule `step_verdict`
                    // decides the step from its read on the 3D planner stock.
                    // The 2D plan holds its own swept cells cut, but the lift
                    // drapes and splits some of them, so a flat step can meet
                    // stock that the 2D grid holds cut (C22 §11.10 H1). The
                    // load is read only where a rule needs it.
                    let verdict = match ctx.step_split {
                        super::StepSplit::PathShape if shape_split => StepVerdict::Split,
                        super::StepSplit::PathShape => StepVerdict::Cut,
                        super::StepSplit::StockDepth => {
                            let deep = shape_split
                                && step_axial_depth(
                                    sink.material_stock,
                                    prev,
                                    curr,
                                    ctx.tool_radius,
                                ) > ctx.depth_per_pass + ctx.stay_down_clearance_mm;
                            let load = if shape_split || (in_engaged_run && xy_dist > 1e-6) {
                                step_load(
                                    sink.material_stock,
                                    prev,
                                    curr,
                                    ctx.tool_radius,
                                    ctx.stay_down_clearance_mm,
                                    &StepLoadCutter {
                                        lut: ctx.lut,
                                        diameter: 2.0 * ctx.tool_radius,
                                        depth_per_pass: ctx.depth_per_pass,
                                    },
                                )
                            } else {
                                0.0
                            };
                            step_verdict(&StepRead {
                                shape_split,
                                deep,
                                load,
                                ceiling,
                                in_engaged_run,
                                factor: capped_step_factor(ceiling, load, cap),
                                outer: cap,
                            })
                        }
                    };
                    let large_z = verdict == StepVerdict::Split;
                    if large_z && !shape_split {
                        stock_read.1 += 1;
                    }
                    if let StepVerdict::Capped {
                        factor,
                        source: step_source,
                    } = verdict
                    {
                        if step_source == super::FeedCapSource::StockRead3d {
                            stock_read.0 += 1;
                        }
                        // The run so far, then the step on its own between
                        // cap markers, then the open 2D cap again.
                        if i - sub_start >= 2 {
                            sink.emit(ctx, Adaptive3dSegment::cut(path_3d[sub_start..i].to_vec()));
                            *cut_count += 1;
                        }
                        if cap.is_some() {
                            sink.emit(
                                ctx,
                                Adaptive3dSegment::Marker(
                                    super::Adaptive3dRuntimeEvent::FeedCapEnd,
                                ),
                            );
                        }
                        sink.emit(
                            ctx,
                            Adaptive3dSegment::Marker(
                                super::Adaptive3dRuntimeEvent::FeedCapStart {
                                    factor,
                                    source: step_source,
                                },
                            ),
                        );
                        sink.emit(ctx, Adaptive3dSegment::cut(vec![prev, curr]));
                        *cut_count += 1;
                        sink.emit(
                            ctx,
                            Adaptive3dSegment::Marker(super::Adaptive3dRuntimeEvent::FeedCapEnd),
                        );
                        if let Some((outer, source)) = capped {
                            sink.emit(
                                ctx,
                                Adaptive3dSegment::Marker(
                                    super::Adaptive3dRuntimeEvent::FeedCapStart {
                                        factor: outer,
                                        source,
                                    },
                                ),
                            );
                        }
                        sub_start = i;
                        continue;
                    }
                    if large_z || engagement_change {
                        // Flush the current run.
                        let run_len = i - sub_start;
                        if run_len >= 1 {
                            if sub_engaged {
                                if run_len >= 2 {
                                    sink.emit(
                                        ctx,
                                        Adaptive3dSegment::cut(path_3d[sub_start..i].to_vec()),
                                    );
                                    *cut_count += 1;
                                }
                            } else {
                                // Air run → single RapidWithFloor to
                                // the end of the run (the cutter just
                                // traverses cleared territory). No
                                // stamping (rapids don't cut).
                                let end_pt = path_3d[i.saturating_sub(1)];
                                // `LevelSink::emit` plans the entry (`plan_entry`) on commit.
                                let entry_seg = Adaptive3dSegment::Rapid(end_pt);
                                sink.emit(ctx, entry_seg);
                            }
                        }
                        // After a large_z split, also rapid-position
                        // to the new point so the cutter retracts
                        // before continuing.
                        if large_z {
                            let p3 = path_3d[i];
                            // `LevelSink::emit` plans the entry (`plan_entry`) on commit.
                            let entry_seg = Adaptive3dSegment::Rapid(p3);
                            sink.emit(ctx, entry_seg);
                        }
                        sub_start = i;
                        sub_engaged = engaged[i];
                    }
                }
                // Flush final run.
                let run_len = path_3d.len() - sub_start;
                if run_len >= 1 {
                    if sub_engaged {
                        if run_len >= 2 {
                            sink.emit(ctx, Adaptive3dSegment::cut(path_3d[sub_start..].to_vec()));
                            *cut_count += 1;
                        }
                    } else if let Some(end_pt) = path_3d.last().copied() {
                        // `LevelSink::emit` plans the entry (`plan_entry`) on commit.
                        let entry_seg = Adaptive3dSegment::Rapid(end_pt);
                        sink.emit(ctx, entry_seg);
                    }
                }
            }
            crate::adaptive::AdaptiveSegment::Rapid(p) => {
                let p3 = lift(p);
                // Sample current stock_top at the entry XY. When the
                // previous Z-level cleared above this XY, the dexel
                // column has a low top and the peck-plunge from
                // safe_z down would burn time feeding through air.
                // Pass the sampled top to the path emitter so it
                // can rapid through the air gap before pecking.
                // `LevelSink::emit` plans the entry (`plan_entry`) on commit.
                let entry_seg = Adaptive3dSegment::Rapid(p3);
                sink.emit(ctx, entry_seg);
            }
            crate::adaptive::AdaptiveSegment::Link(p) => {
                // 2D Link = feed at cut depth assuming the path is
                // clear in the 2D material grid. In 3D, the linear path
                // between two link endpoints can collide with terrain
                // peaks that rise between them, even though both
                // endpoints are at safe Z. Treat as Rapid (retract to
                // safe_z) to guarantee no material collision. Same
                // rapid-floor optimisation as the Rapid case.
                let p3 = lift(p);
                // `LevelSink::emit` plans the entry (`plan_entry`) on commit.
                let entry_seg = Adaptive3dSegment::Rapid(p3);
                sink.emit(ctx, entry_seg);
            }
            crate::adaptive::AdaptiveSegment::Marker(_) => {
                // 2D runtime events don't translate cleanly to 3D; swallow.
                // The debug trace captured them already under agent2d_region.
            }
        }
    }
    if cap_open {
        sink.emit(
            ctx,
            Adaptive3dSegment::Marker(super::Adaptive3dRuntimeEvent::FeedCapEnd),
        );
    }
    if stock_read != (0, 0) {
        tracing::info!(
            z = z_level,
            region = region_idx + 1,
            capped = stock_read.0,
            split = stock_read.1,
            "P22f-2a stock read of the steps the shape rule does not flag"
        );
    }

    Ok(())
}

/// Stage 3 — report the entries the level replaced, and check that no
/// back-to-back entry is left.
///
/// F-038: the region loop above yields one entry per 2D-adaptive entry plus
/// one for each engagement transition the lifter detects, and some of them
/// are followed by another entry with no cut between (the engagement
/// subdivider demoted the whole following cut to air, a wall climb split
/// every step, or the entry landed on cleared stock). Each would cost a
/// full retract + rapid + peck-plunge that cuts nothing.
///
/// G-PHANTOMSTAMP: `LevelSink` now drops such an entry before it is
/// stamped (`replaced_entries`), so nothing is left to coalesce here. This
/// used to delete them from the finished level, after the planner had
/// stamped them. The check stays as a `debug_assert`.
fn coalesce_level_entries(
    segments: &[Adaptive3dSegment],
    level_marker_index: Option<usize>,
    min_region_cut_length_mm: f64,
    z_level: f64,
    replaced_entries: usize,
) -> usize {
    if min_region_cut_length_mm <= 0.0 {
        return 0;
    }
    debug_assert_eq!(
        redundant_entry_count(segments, level_marker_index),
        0,
        "G-PHANTOMSTAMP: a level left an entry followed by another entry"
    );
    if replaced_entries > 0 {
        debug!(
            z = z_level,
            coalesced_entries = replaced_entries,
            "F-038: coalesced redundant back-to-back entries"
        );
    }
    replaced_entries
}

#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn clear_z_level_slice(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &mut TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    segments: &mut Vec<Adaptive3dSegment>,
    cursor: &mut PlannerCursor,
    area_mask: Option<&AreaMask>,
    level_marker: Option<Adaptive3dRuntimeEvent>,
    next_level_z: Option<f64>,
    cancel: &dyn CancelCheck,
) -> Result<(), Cancelled> {
    let (remaining_cells, remaining_fraction) = level_gate(
        material_stock,
        surface_hm,
        z_level,
        ctx.stock_to_leave,
        area_mask,
    );
    if remaining_cells < MIN_CELLS_TO_CLEAR {
        return Ok(());
    }

    let level_scope = ctx.debug.as_ref().map(|debug_ctx| {
        let label = if let Some(m) = area_mask {
            format!(
                "Z {:.3} job {} ({} cells)",
                z_level,
                m.job + 1,
                m.owned_count
            )
        } else {
            format!("Z {:.3}", z_level)
        };
        debug_ctx.start_span(DebugSpanKind::ZLevel, label)
    });
    if let Some(scope) = level_scope.as_ref() {
        scope.set_z_level(z_level);
        scope.set_counter("remaining_before", remaining_fraction);
    }
    let level_ctx = level_scope.as_ref().map(|scope| scope.context());

    let Some(OrderedRegions {
        regions,
        metrics: mut level_metrics,
    }) = detect_and_order_regions(
        ctx,
        material_stock,
        surface_hm,
        z_level,
        area_mask,
        cursor.last_pos,
    )
    else {
        return Ok(());
    };
    let regions = leave_no_core_entry_parts(ctx, z_level, regions);
    if regions.is_empty() {
        return Ok(());
    }

    let level_marker_index = level_marker.map(|event| {
        segments.push(Adaptive3dSegment::Marker(event));
        segments.len().saturating_sub(1)
    });

    // 4. Build 2D adaptive params from 3D context.
    let params_2d = crate::adaptive::AdaptiveParams {
        tool_radius: ctx.tool_radius,
        stepover: ctx.stepover,
        // cut_depth / feed_rate / plunge_rate / safe_z are unused by
        // `adaptive_segments_with_debug`; only the final `segments_to_toolpath`
        // consumes them. We're using segments directly here.
        cut_depth: 0.0,
        feed_rate: 0.0,
        plunge_rate: 0.0,
        safe_z: 0.0,
        tolerance: ctx.tolerance,
        slot_clearing: false,
        min_cutting_radius: 0.0,
        standing_material: None,
        cleanup_strategy: crate::adaptive::CleanupStrategy::ContourParallelHybrid,
        engagement_measure: ctx.engagement_measure,
        // The 2D agent planner: the F-038 forecast plans with it, and the
        // geodesic door sets the same value (`adaptive/geodesic/mod.rs`).
        // ContourSpiral (3D) used the spiral here until removal step R4.
        path_strategy: crate::adaptive::PathStrategy2d::Agent,
        // Not read by the agent planner; the guard keeps the value valid.
        trochoid_cap_mult: effective_trochoid_cap_mult(ctx.trochoid_cap_mult),
        // Research C12: the arm plans under the 2D pass load and emits its
        // links as cuts (`plan_one_outline`).
        keep_down_links: crate::adaptive::KeepDownLinks::WithinPassLoad,
        // P22b (ruling Q1, option (a)): a helix op plans its bores (the
        // planner hole `R + fit`, no plunge exemption); every other op plans
        // a straight plunge, as before.
        entry_helix_radius: ctx.entry_bore.map_or(0.0, |rule| rule.helix_radius),
        entry_helix_core_floor: ctx.entry_bore.map_or(0.0, |rule| rule.core_floor_mm),
    };

    if let Some(scope) = level_scope.as_ref() {
        scope.set_counter("region_count", regions.len() as f64);
    }

    // 6. Run 2D adaptive on each region independently, lift segments,
    //    stamp dexel stock. Each region's first segment from the 2D adaptive
    //    is a Rapid (= entry into that region), which becomes a 3D Rapid
    //    (retract to safe_z, traverse XY, plunge). Between disjoint regions
    //    that retract is correct; the 2D adaptive can't link across regions
    //    because each call sees only its own region's polygon.
    let mut cut_count = 0u32;
    let mut dropped_short_regions = 0usize;
    let region_total = regions.len();
    // P42: the regions whose plan cut a segment; the wall pass runs on them.
    let mut planned_regions: Vec<&crate::polygon::Polygon2> = Vec::new();
    // P44: the regions that passed the forecast and whose plan shipped no
    // cut; the region contour runs on them.
    let mut uncut_regions: Vec<&crate::polygon::Polygon2> = Vec::new();
    // P44b (lead ruling D-15 c): the records that each such region made
    // (the ranges in `ctx.left_pieces` and `ctx.unplanned`). A region that
    // the region contour then cuts is not left.
    let mut uncut_records: Vec<[std::ops::Range<usize>; 2]> = Vec::new();
    let mut emission = LevelEmission {
        sink: LevelSink {
            segments,
            material_stock,
            cursor,
            pending_entry: None,
            replaced_entries: 0,
            defer_entries: ctx.min_region_cut_length_mm > 0.0,
            bore_region: Vec::new(),
            core_skipped: Vec::new(),
        },
        level_metrics: &mut level_metrics,
        cut_count: &mut cut_count,
        dropped_short_regions: &mut dropped_short_regions,
    };
    let plan = RegionClearPlan {
        surface_hm,
        z_level,
        params_2d: &params_2d,
        level_ctx: &level_ctx,
        region_total,
    };
    for (region_idx, region_polygon) in regions.iter().enumerate() {
        let cuts_before = *emission.cut_count;
        let records_before = [ctx.left_pieces.borrow().len(), ctx.unplanned.borrow().len()];
        // G-CENTRECUT: a refused entry leaves the rest of this region.
        emission.sink.cursor.core_blocked = false;
        let outcome = clear_one_region(
            ctx,
            &plan,
            &mut emission,
            region_polygon,
            region_idx,
            cancel,
        );
        // G-CENTRECUT: the cut that no core-legal entry reaches stays
        // uncut, and each lower level leaves the part under it
        // (`leave_no_core_entry_parts`).
        for piece in std::mem::take(&mut emission.sink.core_skipped) {
            leave_piece(
                ctx,
                z_level,
                region_idx,
                &piece,
                super::LeftWhy::NoCoreEntry,
            );
        }
        let outcome = outcome?;
        if *emission.cut_count > cuts_before {
            planned_regions.push(region_polygon);
        } else if outcome == RegionPlan::Planned {
            uncut_regions.push(region_polygon);
            uncut_records.push([
                records_before[0]..ctx.left_pieces.borrow().len(),
                records_before[1]..ctx.unplanned.borrow().len(),
            ]);
        }
    }

    // The level end commits a trailing entry, as the coalescing pass kept it.
    emission.sink.commit_pending(ctx);
    // P22f-2a probe: the cells the level's 2D plans hold cut, against the
    // planner stock after the level.
    if let Some(probe) = ctx.level_probe.as_ref() {
        let mut probe = probe.borrow_mut();
        let stock = &*emission.sink.material_stock;
        let stock_cell = stock.z_grid.cell_size;
        // Half a stock-cell diagonal: a disc that holds at least one column
        // centre wherever it stands.
        let read_radius = stock_cell * std::f64::consts::FRAC_1_SQRT_2;
        let points = std::mem::take(&mut probe.pending)
            .into_iter()
            .map(|p| super::PlanCutPoint {
                x: p.x,
                y: p.y,
                floor_z: lift_to_level(ctx, surface_hm, z_level, p).z,
                top_after: stock.max_top_z_in_disc(p.x, p.y, read_radius),
            })
            .collect();
        probe.done.push(super::LevelPlanProbe {
            z_level,
            stock_cell_mm: stock_cell,
            points,
        });
    }
    let replaced_entries = emission.sink.replaced_entries;
    let coalesced_entries = coalesce_level_entries(
        segments,
        level_marker_index,
        ctx.min_region_cut_length_mm,
        z_level,
        replaced_entries,
    );
    level_metrics.dropped_short_region_count = dropped_short_regions + coalesced_entries;
    // P44: the region contour of the level (`region_contour_pass`): a
    // region that the 2D plan cannot take (the field has no room in a slot
    // region) is cut along its contour line, one Depth/Pass at most.
    let (contour, contour_cut) = super::level_contour::region_contour_pass(
        ctx,
        material_stock,
        surface_hm,
        super::level_contour::WallLevel {
            z_level,
            next_level_z,
        },
        &uncut_regions,
        segments,
        cursor,
    );
    // The ranges are in ascending order and the contour only appends to
    // `ctx.unplanned`, so a removal from the last range first keeps the
    // other ranges true.
    for ([left, unplanned], _) in uncut_records
        .into_iter()
        .zip(contour_cut)
        .rev()
        .filter(|(_, cut)| *cut)
    {
        ctx.left_pieces.borrow_mut().drain(left);
        ctx.unplanned.borrow_mut().drain(unplanned);
    }
    // P42: the wall pass of the level, after its plan (`region_wall_pass`):
    // the strip that the margin of the plan leaves at each wall of a
    // planned region goes down one pass at this level. P43: a fresh rough
    // runs it nearer to the wall than the limit of each plan, on a region
    // that keeps the perimeter sweep too.
    let wall = super::level_contour::region_wall_pass(
        ctx,
        material_stock,
        surface_hm,
        super::level_contour::WallLevel {
            z_level,
            next_level_z,
        },
        &planned_regions,
        segments,
        cursor,
    );
    if let Some(scope) = level_scope.as_ref() {
        scope.set_counter("wall_pass_runs", wall.runs as f64);
        scope.set_counter("region_contour_runs", contour.runs as f64);
        scope.set_counter("cut_segments", cut_count as f64);
        scope.set_counter(
            "perimeter_sweep_length_mm",
            level_metrics.perimeter_sweep_length_mm,
        );
        scope.set_counter(
            "agent_walk_cut_length_mm",
            level_metrics.agent_walk_cut_length_mm,
        );
        scope.set_counter("dropped_short_regions_f038", dropped_short_regions as f64);
        scope.set_counter("coalesced_entries_f038", coalesced_entries as f64);
    }
    update_level_marker_metrics(segments, level_marker_index, level_metrics);

    Ok(())
}

/// F-038 check. Count the `Rapid`/`RapidWithFloor` segments in
/// `segments[start..]` whose only successors before the next entry are
/// `Marker` events, i.e. each `[Rapid, (Marker)*, Rapid]` pair. The
/// emitter would spend a retract + plunge on the first rapid only to
/// retract again for the second. Since G-PHANTOMSTAMP `LevelSink` never
/// leaves one, so this returns 0 on every level the sink planned.
fn redundant_entry_count(
    segments: &[Adaptive3dSegment],
    level_marker_index: Option<usize>,
) -> usize {
    let start = level_marker_index.map_or(0, |i| i + 1);
    let is_entry = |s: &Adaptive3dSegment| {
        matches!(
            s,
            Adaptive3dSegment::Rapid(_) | Adaptive3dSegment::RapidWithFloor { .. }
        )
    };
    let mut count = 0usize;
    let mut previous_was_entry = false;
    for seg in segments.iter().skip(start) {
        if matches!(seg, Adaptive3dSegment::Marker(_)) {
            continue;
        }
        let entry = is_entry(seg);
        if entry && previous_was_entry {
            count += 1;
        }
        previous_was_entry = entry;
    }
    count
}

fn update_level_marker_metrics(
    segments: &mut [Adaptive3dSegment],
    marker_index: Option<usize>,
    metrics: ZLevelPlanMetrics,
) {
    let Some(index) = marker_index else {
        return;
    };
    if let Some(Adaptive3dSegment::Marker(event)) = segments.get_mut(index) {
        event.set_z_level_metrics(metrics);
    }
}

/// G-BOARDRAPID (SAFETY): the planner's rapid floor of an entry that ends
/// below the stock bottom.
#[cfg(test)]
mod board_rapid_tests {
    #![expect(
        clippy::panic,
        reason = "test code: a panic is how a test reports a failure"
    )]

    use super::{StampDrape, plan_entry};
    use crate::adaptive3d::KeepDownRoute;
    use crate::adaptive3d::path::Adaptive3dSegment;
    use crate::dexel_stock::{StockCutDirection, TriDexelStock};
    use crate::geo::P3;
    use crate::mesh::{SpatialIndex, make_test_flat};
    use crate::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
    use crate::tool::FlatEndmill;

    const BOTTOM: f64 = 0.0;
    const TOP: f64 = 10.0;
    /// The floor of the slot that is already cut, in the board.
    const CUT_Z: f64 = -3.0;

    /// The rapid floor of an entry to Z-6 at `(x, 20)` on `stock`, after a
    /// 6 mm tool cut the slot y 16..24 along the full grid to [`CUT_Z`].
    fn rapid_floor(mut stock: TriDexelStock, x: f64) -> f64 {
        let cutter = FlatEndmill::new(6.0, 25.0);
        let lut = RadialProfileLUT::from_cutter(&cutter, LUT_SAMPLES);
        for y in [19.0, 20.0, 21.0] {
            stock.stamp_linear_segment(
                &lut,
                3.0,
                P3::new(-5.0, y, CUT_Z),
                P3::new(45.0, y, CUT_Z),
                StockCutDirection::FromTop,
            );
        }
        let mesh = make_test_flat(100.0);
        let index = SpatialIndex::build(&mesh, 10.0);
        let drape = StampDrape {
            mesh: &mesh,
            index: &index,
            cutter: &cutter,
            probe: None,
            stock_to_leave: 0.0,
            entry_floor_radius: 3.0,
            fresh_top: None,
            stay_down_mm: 0.0,
            centre_clip: None,
            keep_down_route: KeepDownRoute::Off,
            stay_down_clearance_mm: 0.0,
            entry_lut: &lut,
            bore: None,
            ramp: None,
            feed_rate: 0.0,
            plunge_rate: 0.0,
        };
        let entry = P3::new(x, 20.0, -6.0);
        let Some(Adaptive3dSegment::RapidWithFloor { rapid_floor, .. }) =
            plan_entry(&stock, 3.0, None, entry, TOP + 5.0, 0.1, &drape)
        else {
            panic!("the entry has a rapid floor");
        };
        rapid_floor.z
    }

    #[test]
    fn an_entry_goes_down_by_rapid_in_the_own_cut_only_g_boardrapid() {
        let grid = |z_min| TriDexelStock::from_stock(0.0, 0.0, 40.0, 40.0, z_min, TOP, 0.5);
        // A fresh planner grid goes below the block: the own cut.
        let fresh = || grid(-8.0).with_block_bottom(BOTTOM);
        assert!((rapid_floor(fresh(), 20.0) - CUT_Z).abs() < 1e-6);
        // The disc goes past the grid: unknown space.
        assert!(rapid_floor(fresh(), 1.0) >= BOTTOM);
        // A prior stock ends at the block: the slot is an opening of an
        // earlier op, and its stored top is below the bottom.
        assert!(rapid_floor(grid(BOTTOM), 20.0) >= BOTTOM);
    }
}

/// G-ENTRYEND: the planner stands where the emitter stands after an entry,
/// and its stock stays the stock of the emitted moves over the next link.
#[cfg(test)]
mod entry_end_tests {
    #![expect(
        clippy::panic,
        reason = "test code: a panic is how a test reports a failure"
    )]

    use super::{BoreAt, EntryBoreRule, PlannerCursor, StampDrape, stamp_and_advance};
    use crate::adaptive3d::entry_ramp::{EntryRamp, RampRule};
    use crate::adaptive3d::path::tests::minimal_params;
    use crate::adaptive3d::path::{Adaptive3dSegment, EntryBore, PlannerLuts};
    use crate::adaptive3d::{ClearingStrategy3d, EntryStyle3d, KeepDownRoute};
    use crate::dexel_stock::{StockCutDirection, TriDexelStock};
    use crate::geo::P3;
    use crate::mesh::{SpatialIndex, TriangleMesh};
    use crate::tool::{MillingCutter, ToolDefinition};
    use crate::toolpath::{MoveType, Toolpath};

    const TOP: f64 = 20.0;
    /// The level of the entry and of the link.
    const LEVEL: f64 = 5.0;
    /// The top of the shelf beside the entry.
    const SHELF: f64 = 8.0;
    /// The dexel cell of both stocks.
    const CELL: f64 = 0.5;

    /// An 18 mm end mill with a centre core of 8 mm and blades that reach
    /// 1 mm past it.
    fn core_tool() -> ToolDefinition {
        use crate::compute::tool_config::{
            CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
        };
        let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
        tool.diameter = 18.0;
        tool.set_cutting_length(ToolFact::Stated(30.0));
        tool.set_stickout(ToolFact::Stated(45.0));
        tool.set_shank_diameter(ToolFact::Stated(12.0));
        tool.set_flute_count(ToolFact::Stated(2));
        tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
            NonCentreCuttingGeometry {
                centre_core_diameter_mm: 8.0,
                blade_protrusion_mm: 1.0,
            },
        )));
        crate::compute::cutter::build_cutter(&tool)
            .unwrap_or_else(|e| panic!("a valid tool: {e:?}"))
    }

    /// A floor at Z 0 and a flat shelf at [`SHELF`] with a corner that
    /// points at the +X line through the origin. The tool at the origin
    /// clears the corner by 0.0015 mm. The tool 0.25 mm along +X touches
    /// it, and the tool 0.5 mm along +X clears it again: a clip that reads
    /// the floor each 0.5 mm does not see it, and the chord lift does.
    fn shelf_beside_the_entry() -> TriangleMesh {
        TriangleMesh::from_raw(
            vec![
                P3::new(-60.0, -60.0, 0.0),
                P3::new(60.0, -60.0, 0.0),
                P3::new(60.0, 60.0, 0.0),
                P3::new(-60.0, 60.0, 0.0),
                P3::new(0.25, 8.998, SHELF),
                P3::new(1.25, 20.0, SHELF),
                P3::new(-0.75, 20.0, SHELF),
            ],
            vec![[0, 1, 2], [0, 2, 3], [4, 5, 6]],
        )
    }

    fn block() -> TriDexelStock {
        TriDexelStock::from_stock(-40.0, -40.0, 40.0, 40.0, -1.0, TOP, CELL)
    }

    /// Plan an entry at the origin and a link from it to X -25, at
    /// [`LEVEL`]. Emit both. The planner position after the entry must be
    /// the last emitted move of it, and the planner stock must not be below
    /// the stock that the emitted feeds cut.
    fn check(entry_style: EntryStyle3d, bore: Option<EntryBoreRule>, ramp: Option<RampRule>) {
        let tool = core_tool();
        let radius = tool.radius();
        let luts = PlannerLuts::of(&tool);
        let mesh = shelf_beside_the_entry();
        let index = SpatialIndex::build(&mesh, 10.0);
        let mut params = minimal_params();
        params.safe_z = TOP + 10.0;
        params.depth.stock_top_z = TOP;
        params.depth.stock_to_leave = 0.0;
        params.geometry.tool_radius = radius;
        params.geometry.envelope_radius = radius;
        params.geometry.gouge_probe = Some(std::sync::Arc::new(core_tool()));
        params.entry_style = entry_style;
        params.clearing_strategy = ClearingStrategy3d::GeodesicAdaptive;
        let region = [crate::polygon::Polygon2::rectangle(
            -30.0, -30.0, 30.0, 30.0,
        )];
        let drape = StampDrape {
            mesh: &mesh,
            index: &index,
            cutter: &tool,
            probe: params.geometry.gouge_probe.as_deref(),
            stock_to_leave: params.depth.stock_to_leave,
            entry_floor_radius: radius,
            fresh_top: None,
            stay_down_mm: 0.0,
            centre_clip: None,
            keep_down_route: KeepDownRoute::Off,
            stay_down_clearance_mm: 0.0,
            entry_lut: luts.entry(),
            bore: bore.as_ref().map(|rule| BoreAt {
                rule,
                region: &region,
                floor_lap: true,
            }),
            ramp,
            feed_rate: params.feed_rate,
            plunge_rate: params.plunge_rate,
        };
        let mut stock = block();
        let mut cursor = PlannerCursor::default();
        let mut push = |stock: &mut TriDexelStock, segment| {
            let segment = stamp_and_advance(
                stock,
                &luts.cut,
                radius,
                &mut cursor,
                segment,
                params.safe_z,
                params.emission_chord_tolerance(),
                params.geometry.min_cutting_radius,
                &drape,
            )
            .unwrap_or_else(|| panic!("the planner admits the segment"));
            let at = cursor.tool_pos;
            (
                segment,
                at.unwrap_or_else(|| panic!("the tool has a position")),
            )
        };
        let (entry, after_entry) = push(
            &mut stock,
            Adaptive3dSegment::Rapid(P3::new(0.0, 0.0, LEVEL)),
        );
        let Adaptive3dSegment::RapidWithFloor { bore, ramp, .. } = &entry else {
            panic!("the entry has a rapid floor");
        };
        // The entry is the one that the case names.
        assert!(
            if drape.bore.is_some() {
                matches!(bore, EntryBore::Helix { .. })
            } else {
                matches!(ramp, EntryRamp::Legs { .. })
            },
            "the planner chose {bore:?} and {ramp:?}"
        );
        let emit = |segments: &[Adaptive3dSegment]| -> Toolpath {
            crate::adaptive3d::path::segments_to_toolpath(segments, &params, &mesh, &index, &tool).0
        };
        // The last move of a program is its retract.
        let end_of = |tp: &Toolpath| {
            tp.moves
                .iter()
                .rev()
                .nth(1)
                .map(|m| m.target)
                .unwrap_or_else(|| panic!("the entry has moves"))
        };
        let emitted = end_of(&emit(std::slice::from_ref(&entry)));
        assert!(
            emitted.z > LEVEL + 1.0,
            "fixture: the core rule must hold the last move of the entry above \
             Z {LEVEL}, it ends at Z {:.3}",
            emitted.z
        );
        let (link, after_link) = push(
            &mut stock,
            Adaptive3dSegment::link(P3::new(-25.0, 0.0, LEVEL)),
        );
        let program = emit(&[entry, link]);

        // The stock that the emitted feeds cut.
        let mut cut = block();
        let mut at: Option<P3> = None;
        for m in &program.moves {
            if let (MoveType::Linear { .. }, Some(from)) = (&m.move_type, at) {
                cut.stamp_linear_segment(
                    &luts.cut,
                    radius,
                    from,
                    m.target,
                    StockCutDirection::FromTop,
                );
            }
            at = Some(m.target);
        }
        let mut deepest = 0.0_f64;
        let mut below = 0_usize;
        for i in -68..=68 {
            for j in -36..=36 {
                let (x, y) = (f64::from(i) * CELL, f64::from(j) * CELL);
                let read = |s: &TriDexelStock| {
                    s.max_top_z_in_disc(x, y, CELL)
                        .unwrap_or_else(|| panic!("({x}, {y}) is on the stock"))
                };
                let under = read(&cut) - read(&stock);
                deepest = deepest.max(under);
                below += usize::from(under > 1e-6);
            }
        }
        let gap = |a: P3, b: P3| (a - b).norm();
        assert!(
            gap(after_entry, emitted) < 1e-9
                && gap(after_link, end_of(&program)) < 1e-9
                && below == 0,
            "after the entry the planner stands at {after_entry:?} and the tool at \
             {emitted:?}; after the link {after_link:?} and {:?}; the planner stock is \
             below the emitted cut at {below} reads, by {deepest:.3} mm at most",
            end_of(&program)
        );
    }

    #[test]
    fn a_held_helix_end_is_the_planner_position() {
        let (radius, pitch) = (5.0, 1.0);
        check(
            EntryStyle3d::Helix {
                radius,
                pitch,
                fallback_ramp_angle_deg: 3.0,
            },
            Some(EntryBoreRule {
                helix_radius: radius,
                pitch,
                core_floor_mm: 4.0,
                entry_clearance_mm: 0.5,
                fallback_ramp_angle_deg: 3.0,
            }),
            None,
        );
    }

    #[test]
    fn a_held_ramp_end_is_the_planner_position() {
        let angle_deg = 10.0;
        check(
            EntryStyle3d::Ramp {
                max_angle_deg: angle_deg,
            },
            None,
            Some(RampRule {
                angle_deg,
                entry_clearance_mm: 0.5,
            }),
        );
    }
}

/// G-DROPFEED: the planner stamp marks the moves of a cut that go down into
/// wood, and the emitter slows the same moves.
#[cfg(test)]
mod descent_mark_tests {
    #![expect(
        clippy::panic,
        reason = "test code: a panic is how a test reports a failure"
    )]

    use super::{PlannerCursor, StampDrape, stamp_and_advance};
    use crate::adaptive3d::entry_ramp::RampRule;
    use crate::adaptive3d::path::tests::minimal_params;
    use crate::adaptive3d::path::{Adaptive3dSegment, PassLoadRead, PlannerLuts};
    use crate::adaptive3d::{
        Adaptive3dParams, Adaptive3dRuntimeAnnotation, Adaptive3dRuntimeEvent, FeedCapSource,
        KeepDownRoute,
    };
    use crate::dexel_stock::TriDexelStock;
    use crate::feeds::entry_rule::descent_feed;
    use crate::geo::P3;
    use crate::mesh::{SpatialIndex, TriangleMesh};
    use crate::tool::{FlatEndmill, MillingCutter};
    use crate::toolpath::{Move, MoveIntent, MoveType};

    const R: f64 = 3.0;
    /// The top of the ridge.
    const RIDGE: f64 = 6.0;
    /// The ends of the cut line, on the floor.
    const END: f64 = 20.0;
    /// Where the patch is on the cut line.
    const PATCH_X: f64 = 15.71;
    /// The top of the patch.
    const PATCH_Z: f64 = 1.0;

    /// [`ridge_and_patch_of`] at the heights of the constants.
    fn ridge_and_patch() -> TriangleMesh {
        ridge_and_patch_of(RIDGE, PATCH_Z)
    }

    /// A floor at Z 0, a ridge along Y at X 0 (sides of 31 degrees at
    /// [`RIDGE`]), and a patch of 0.2 mm beside the line. The drape samples the line each 2.86
    /// mm. The patch touches the tool only between two samples, so the drape
    /// adds the points of the ridge and the chord lift adds those of the
    /// patch.
    fn ridge_and_patch_of(ridge: f64, patch: f64) -> TriangleMesh {
        let (a, y) = (10.0, 40.0);
        TriangleMesh::from_raw(
            vec![
                P3::new(-60.0, -60.0, 0.0),
                P3::new(60.0, -60.0, 0.0),
                P3::new(60.0, 60.0, 0.0),
                P3::new(-60.0, 60.0, 0.0),
                P3::new(-a, -y, 0.0),
                P3::new(0.0, -y, ridge),
                P3::new(0.0, y, ridge),
                P3::new(-a, y, 0.0),
                P3::new(a, -y, 0.0),
                P3::new(a, y, 0.0),
                P3::new(PATCH_X - 0.1, 2.8, patch),
                P3::new(PATCH_X + 0.1, 2.8, patch),
                P3::new(PATCH_X, 3.0, patch),
            ],
            vec![
                [0, 1, 2],
                [0, 2, 3],
                [4, 5, 6],
                [4, 6, 7],
                [5, 8, 9],
                [5, 9, 6],
                [10, 11, 12],
            ],
        )
    }

    fn params() -> Adaptive3dParams {
        let mut params = minimal_params();
        // Fast enough that each side of the ridge and of the patch goes down
        // over the plunge rate.
        params.feed_rate = 2400.0;
        params.safe_z = 20.0;
        params.depth.stock_top_z = 10.0;
        params.depth.stock_to_leave = 0.0;
        params.geometry.tool_radius = R;
        params.geometry.envelope_radius = R;
        params.geometry.tolerance = 0.02;
        params.geometry.gouge_probe = Some(std::sync::Arc::new(FlatEndmill::new(2.0 * R, 25.0)));
        params
    }

    /// Plan the cut from (-END, 0, 0) to (END, 0, 0) on `stock`. The answer is
    /// the segment that the planner ships, with its marks.
    fn plan(
        params: &Adaptive3dParams,
        mesh: &TriangleMesh,
        stock: &mut TriDexelStock,
    ) -> Adaptive3dSegment {
        let line = vec![P3::new(-END, 0.0, 0.0), P3::new(END, 0.0, 0.0)];
        let mut cursor = PlannerCursor::default();
        plan_next(
            params,
            mesh,
            stock,
            &mut cursor,
            Adaptive3dSegment::cut(line),
        )
    }

    /// Plan `segment` from where `cursor` stands.
    fn plan_next(
        params: &Adaptive3dParams,
        mesh: &TriangleMesh,
        stock: &mut TriDexelStock,
        cursor: &mut PlannerCursor,
        segment: Adaptive3dSegment,
    ) -> Adaptive3dSegment {
        let tool = FlatEndmill::new(2.0 * R, 25.0);
        let index = SpatialIndex::build(mesh, 10.0);
        let luts = PlannerLuts::of(&tool);
        let drape = StampDrape {
            mesh,
            index: &index,
            cutter: &tool,
            probe: params.geometry.gouge_probe.as_deref(),
            stock_to_leave: params.depth.stock_to_leave,
            entry_floor_radius: tool.radius(),
            fresh_top: None,
            stay_down_mm: 0.0,
            centre_clip: None,
            keep_down_route: KeepDownRoute::Off,
            stay_down_clearance_mm: 0.0,
            entry_lut: luts.entry(),
            bore: None,
            ramp: None::<RampRule>,
            feed_rate: params.feed_rate,
            plunge_rate: params.plunge_rate,
        };
        stamp_and_advance(
            stock,
            &luts.cut,
            R,
            cursor,
            segment,
            params.safe_z,
            params.emission_chord_tolerance(),
            params.geometry.min_cutting_radius,
            &drape,
        )
        .unwrap_or_else(|| panic!("the planner admits the segment"))
    }

    /// A fed move: its index in the program, its start, the move, its feed.
    type CutMove = (usize, P3, Move, f64);

    /// Emit `segments`: the cut moves and the annotations.
    fn emit(
        params: &Adaptive3dParams,
        mesh: &TriangleMesh,
        segments: &[Adaptive3dSegment],
    ) -> (Vec<CutMove>, Vec<Adaptive3dRuntimeAnnotation>) {
        emit_with_intent(params, mesh, segments, MoveIntent::ClearingCut)
    }

    /// Emit `segments`: the moves of `intent` and the annotations.
    fn emit_with_intent(
        params: &Adaptive3dParams,
        mesh: &TriangleMesh,
        segments: &[Adaptive3dSegment],
        intent: MoveIntent,
    ) -> (Vec<CutMove>, Vec<Adaptive3dRuntimeAnnotation>) {
        let index = SpatialIndex::build(mesh, 10.0);
        let tool = FlatEndmill::new(2.0 * R, 25.0);
        let (tp, annotations) =
            crate::adaptive3d::path::segments_to_toolpath(segments, params, mesh, &index, &tool);
        let mut from = P3::new(-END, 0.0, 0.0);
        let mut cuts = Vec::new();
        for (i, m) in tp.moves.iter().enumerate() {
            if m.intent == intent {
                let MoveType::Linear { feed_rate } = m.move_type else {
                    panic!("a fed move is linear")
                };
                cuts.push((i, from, m.clone(), feed_rate));
            }
            from = m.target;
        }
        (cuts, annotations)
    }

    fn marks(segment: &Adaptive3dSegment) -> &[bool] {
        let (Adaptive3dSegment::Cut { descents, .. } | Adaptive3dSegment::Link { descents, .. }) =
            segment
        else {
            panic!("a cut or a link")
        };
        descents
    }

    /// The cap item that is open at the move `i`.
    fn item_at(annotations: &[Adaptive3dRuntimeAnnotation], i: usize) -> Option<FeedCapSource> {
        // The last item that opens or closes at or before the move.
        annotations
            .iter()
            .filter(|a| a.move_index <= i)
            .filter_map(|a| match &a.event {
                Adaptive3dRuntimeEvent::FeedCapStart { source, .. } => Some(Some(*source)),
                Adaptive3dRuntimeEvent::FeedCapEnd => Some(None),
                Adaptive3dRuntimeEvent::RegionStart { .. }
                | Adaptive3dRuntimeEvent::RegionZLevel { .. }
                | Adaptive3dRuntimeEvent::GlobalZLevel { .. }
                | Adaptive3dRuntimeEvent::WaterlineCleanup
                | Adaptive3dRuntimeEvent::PassEntry { .. }
                | Adaptive3dRuntimeEvent::PassPreflightSkip { .. }
                | Adaptive3dRuntimeEvent::PassSummary { .. } => None,
            })
            .next_back()
            .flatten()
    }

    /// The feed that holds a descent, when the op feed is faster.
    fn held(params: &Adaptive3dParams, from: P3, to: P3) -> Option<f64> {
        descent_feed(from, to, params.plunge_rate).filter(|held| *held < params.feed_rate)
    }

    fn cap(factor: f64) -> Adaptive3dSegment {
        Adaptive3dSegment::Marker(Adaptive3dRuntimeEvent::FeedCapStart {
            factor,
            source: FeedCapSource::StockRead3d,
        })
    }

    /// One mark for each emitted move, in order, with the points that the
    /// drape and the chord lift add. A marked move holds the plunge rate and
    /// the open cap. Each other move keeps its feed. One item of the trace
    /// covers each capped move, and no item covers another move.
    #[test]
    fn the_marked_moves_are_the_slowed_moves() {
        let mesh = ridge_and_patch();
        let params = params();
        let mut stock = TriDexelStock::from_stock(-30.0, -30.0, 30.0, 30.0, -1.0, 10.0, 0.5);
        let cut = plan(&params, &mesh, &mut stock);
        // No cap, a cap over the held feed and a cap under it.
        for outer in [None, Some(0.9), Some(0.1)] {
            let mut program = vec![cut.clone()];
            if let Some(factor) = outer {
                program.insert(0, cap(factor));
                program.push(Adaptive3dSegment::Marker(
                    Adaptive3dRuntimeEvent::FeedCapEnd,
                ));
            }
            let (cuts, annotations) = emit(&params, &mesh, &program);
            let marks = marks(&cut);
            assert_eq!(marks.len(), cuts.len(), "one mark for each emitted move");
            let open = outer.map(|factor| factor * params.feed_rate);
            let feed = open.unwrap_or(params.feed_rate);
            for (mark, (i, from, m, f)) in marks.iter().zip(&cuts) {
                let fast = held(&params, *from, m.target);
                assert_eq!(*mark, fast.is_some(), "each fast descent is in wood here");
                let slow = fast.filter(|held| *held < feed);
                assert!((f - slow.unwrap_or(feed)).abs() < 1e-9, "move {i}: F {f}");
                assert_eq!(m.feed_cap, slow.or(open), "move {i}");
                let item = item_at(&annotations, *i);
                let named = if slow.is_some() {
                    Some(FeedCapSource::DescentRate3d)
                } else {
                    outer.map(|_| FeedCapSource::StockRead3d)
                };
                assert_eq!(item, named, "move {i}");
            }
            // Non-vacuity: marks on the ridge side and on the patch side.
            let marked = |lo: f64, hi: f64| {
                marks
                    .iter()
                    .zip(&cuts)
                    .any(|(mark, (_, from, _, _))| *mark && from.x > lo && from.x < hi)
            };
            assert!(marked(0.0, 10.0), "the drape gives a marked move");
            assert!(
                marked(PATCH_X - R, PATCH_X + R),
                "the lift gives a marked move"
            );
        }
    }

    /// Row 53: a keep-down link has one mark for each emitted move too. A link
    /// that goes down into wood holds the plunge rate, and keeps its intent. An
    /// open cap is the load of a cut, so each other link move goes at the op
    /// feed.
    #[test]
    fn a_link_that_goes_down_into_wood_is_slowed() {
        let mesh = ridge_and_patch();
        let params = params();
        let mut stock = TriDexelStock::from_stock(-30.0, -30.0, 30.0, 30.0, -1.0, 10.0, 0.5);
        let mut cursor = PlannerCursor::default();
        let start = P3::new(-END, 0.0, 0.0);
        let lead = Adaptive3dSegment::cut(vec![P3::new(-END - 2.0, 0.0, 0.0), start]);
        let lead = plan_next(&params, &mesh, &mut stock, &mut cursor, lead);
        let link = Adaptive3dSegment::link(P3::new(END, 0.0, 0.0));
        let link = plan_next(&params, &mesh, &mut stock, &mut cursor, link);
        let marks = marks(&link).to_vec();
        let end = Adaptive3dSegment::Marker(Adaptive3dRuntimeEvent::FeedCapEnd);
        let program = [lead, cap(0.1), link, end];
        let (moves, annotations) = emit_with_intent(&params, &mesh, &program, MoveIntent::Linking);
        assert_eq!(marks.len(), moves.len(), "one mark for each emitted move");
        for (mark, (i, from, m, f)) in marks.iter().zip(&moves) {
            let slow = held(&params, *from, m.target);
            assert_eq!(*mark, slow.is_some(), "each fast descent is in wood here");
            assert!((f - slow.unwrap_or(params.feed_rate)).abs() < 1e-9, "F {f}");
            assert_eq!(m.feed_cap, slow, "move {i}");
            if slow.is_some() {
                let item = item_at(&annotations, *i);
                assert_eq!(item, Some(FeedCapSource::DescentRate3d), "move {i}");
            }
        }
        assert!(marks.contains(&true) && marks.contains(&false));
    }

    /// A descent over a small post of wood gets a mark. A descent past the
    /// post gets none, and no descent gets one after a level cut took the post.
    #[test]
    fn a_mark_needs_wood_that_still_stands() {
        let mesh = ridge_and_patch();
        let params = params();
        // The post is under the ridge side that goes down. One disc covers it.
        let mut stock = TriDexelStock::from_stock(5.0, -1.0, 7.0, 1.0, -1.0, 10.0, 0.5);
        let first = plan(&params, &mesh, &mut stock);
        let (cuts, _) = emit(&params, &mesh, std::slice::from_ref(&first));
        let marked: Vec<P3> = marks(&first)
            .iter()
            .zip(&cuts)
            .filter(|(mark, _)| **mark)
            .map(|(_, (_, from, _, _))| *from)
            .collect();
        assert!(
            !marked.is_empty() && marked.iter().all(|p| p.x < 7.0 + R),
            "marks at {marked:?}"
        );
        assert!(
            cuts.iter()
                .any(|(_, from, m, _)| from.x > 7.0 + R && held(&params, *from, m.target).is_some()),
            "non-vacuity: a fast descent past the post"
        );
        let luts = PlannerLuts::of(&FlatEndmill::new(2.0 * R, 25.0));
        stock.stamp_linear_segment(
            &luts.cut,
            R,
            P3::new(0.0, 0.0, -0.5),
            P3::new(12.0, 0.0, -0.5),
            crate::dexel_stock::StockCutDirection::FromTop,
        );
        let second = plan(&params, &mesh, &mut stock);
        assert!(!marks(&second).contains(&true), "the post is gone");
    }

    /// The planner reads the wood of a move before the stamp of that move. A
    /// descent of 0.4 mm is less than the allowance of the read
    /// ([`super::LINK_DESCENT_NOISE_MM`]), so its own stamp takes the post
    /// out of a later read.
    #[test]
    fn a_descent_reads_the_wood_before_its_own_stamp() {
        let drop = 0.8 * super::LINK_DESCENT_NOISE_MM;
        let mesh = ridge_and_patch_of(0.0, drop);
        let mut params = params();
        // The drop is shallow, so a low plunge rate makes it a fast descent.
        params.plunge_rate = 100.0;
        // Only the descent reaches the post: the level move on the patch ends
        // before it, and the disc at the end of the descent covers it.
        let mut stock = TriDexelStock::from_stock(20.5, -1.0, 21.5, 1.0, -1.0, 10.0, 0.5);
        let cut = plan(&params, &mesh, &mut stock);
        let (cuts, _) = emit(&params, &mesh, std::slice::from_ref(&cut));
        let fast: Vec<bool> = cuts
            .iter()
            .map(|(_, from, m, _)| held(&params, *from, m.target).is_some())
            .collect();
        assert!(fast.contains(&true), "non-vacuity: a fast descent");
        assert_eq!(marks(&cut), fast);
    }

    /// The emitter does not trust marks of another count: each fast descent
    /// of the cut holds the plunge rate.
    #[test]
    fn a_wrong_mark_count_slows_each_descent() {
        let mesh = ridge_and_patch();
        let params = params();
        // No wood, so the planner marks nothing.
        let mut air = TriDexelStock::from_stock(-30.0, -30.0, 30.0, 30.0, -2.0, -1.0, 0.5);
        let mut cut = plan(&params, &mesh, &mut air);
        assert!(!marks(&cut).contains(&true), "no wood, no mark");
        let slowed = |cut: &Adaptive3dSegment| {
            let (cuts, _) = emit(&params, &mesh, std::slice::from_ref(cut));
            let fast = cuts
                .iter()
                .filter(|(_, from, m, _)| held(&params, *from, m.target).is_some())
                .count();
            let slow = cuts.iter().filter(|(_, _, m, _)| m.feed_cap.is_some());
            (fast, slow.count())
        };
        let (fast, slow) = slowed(&cut);
        assert!(fast > 1 && slow == 0, "{fast} fast, {slow} slowed");
        if let Adaptive3dSegment::Cut { descents, .. } = &mut cut {
            descents.pop();
        }
        assert_eq!(slowed(&cut), (fast, fast));
    }

    /// Row 27: a cut that asks for its load gets one factor for each emitted
    /// move, from the stock before its own stamp. Each move holds the lower of
    /// the load feed and the descent feed, and the trace names the one that
    /// holds. With factors of another count, no move is faster than the
    /// lowest factor permits.
    #[test]
    fn a_cut_with_a_load_read_holds_the_lower_feed_row27() {
        let mesh = ridge_and_patch();
        let params = params();
        let mut stock = TriDexelStock::from_stock(-30.0, -30.0, 30.0, 30.0, -1.0, 10.0, 0.5);
        let line = vec![P3::new(-END, 0.0, 0.0), P3::new(END, 0.0, 0.0)];
        let ask = PassLoadRead {
            // The wood is 10 mm deep on the floor, a load of 2.5 here. Its load
            // feed is faster than the held feed of the ridge side.
            ceiling: 2.0,
            depth_per_pass: 10.0 - RIDGE,
            factors: Vec::new(),
        };
        let asked = Adaptive3dSegment::cut_with_load(line, Some(ask));
        let mut cursor = PlannerCursor::default();
        let mut cut = plan_next(&params, &mesh, &mut stock, &mut cursor, asked);
        let factors = |cut: &Adaptive3dSegment| {
            let Adaptive3dSegment::Cut {
                load: Some(read), ..
            } = cut
            else {
                panic!("the cut keeps its read")
            };
            read.factors.clone()
        };
        let read = factors(&cut);
        let (cuts, annotations) = emit(&params, &mesh, std::slice::from_ref(&cut));
        assert_eq!(read.len(), cuts.len(), "one factor for each emitted move");
        let mut sources = Vec::new();
        for ((factor, mark), (i, from, m, f)) in read.iter().zip(marks(&cut)).zip(&cuts) {
            let load_feed = factor * params.feed_rate;
            let descent = held(&params, *from, m.target).filter(|_| *mark);
            let feed = load_feed.min(descent.unwrap_or(f64::INFINITY));
            assert!((f - feed).abs() < 1e-9, "move {i}: F {f} against {feed}");
            let source = if feed < load_feed {
                Some(FeedCapSource::DescentRate3d)
            } else {
                (*factor < 1.0).then_some(FeedCapSource::StockRead3d)
            };
            assert_eq!(m.feed_cap, source.map(|_| feed), "move {i}");
            assert_eq!(item_at(&annotations, *i), source, "move {i}");
            sources.push(source);
        }
        assert!(
            sources.contains(&Some(FeedCapSource::DescentRate3d))
                && sources.contains(&Some(FeedCapSource::StockRead3d)),
            "non-vacuity: each cause holds a move"
        );
        if let Adaptive3dSegment::Cut {
            load: Some(read), ..
        } = &mut cut
        {
            read.factors.pop();
        }
        let lowest = factors(&cut).into_iter().fold(1.0, f64::min);
        let (cuts, _) = emit(&params, &mesh, std::slice::from_ref(&cut));
        for (i, _, _, f) in &cuts {
            assert!(*f <= lowest * params.feed_rate + 1e-9, "move {i}: F {f}");
        }
    }
}

/// Row 27: the load read of the moves that ship ([`shipped_loads`]).
#[cfg(test)]
mod shipped_load_row27_tests {
    use super::{LOAD_WINDOW_CELLS, shipped_loads};
    use crate::dexel_stock::TriDexelStock;
    use crate::geo::P3;
    use crate::stock::radial_profile::RadialProfileLUT;
    use crate::tool::{BallEndmill, FlatEndmill, MillingCutter};

    const R: f64 = 3.0;
    const D: f64 = 2.0 * R;
    const DEPTH: f64 = 2.0;
    const TOP: f64 = 10.0;

    /// The point `along` a line at `deg` and `side` from it. The offset puts
    /// the line between the cell centres.
    fn at(deg: f64, along: f64, side: f64, z: f64) -> P3 {
        let (s, c) = deg.to_radians().sin_cos();
        P3::new(along * c - side * s + 0.13, along * s + side * c + 0.07, z)
    }

    /// The chip-area load of a cut that is `DEPTH` deep, from the profile of
    /// the tool. `pass`: an earlier cut lies this far (mm) to one side. `None`:
    /// a slot.
    fn true_load(tool: &dyn MillingCutter, pass: Option<f64>) -> f64 {
        // The height of the cut surface at `y` from the centre of a cut.
        let surface = |y: f64| tool.height_at_radius(y.abs()).unwrap_or(DEPTH).min(DEPTH);
        let n = 20_000;
        let dy = D / f64::from(n);
        (0..n)
            .map(|k| (f64::from(k) + 0.5) * dy - R)
            .map(|y| (pass.map_or(DEPTH, |side| surface(y - side)) - surface(y)).max(0.0) * dy)
            .sum::<f64>()
            / (D * DEPTH)
    }

    /// The tolerance of a read of the load `truth`, as (under, over).
    ///
    /// Over: in one window each strip holds a whole number of cells. The
    /// variance of a length that is rounded to whole cells is at most 1/4
    /// cell. The strips have independent phases, and each counts with its part
    /// of the full depth, so their variances add to at most those of
    /// `truth * D / cell` strips of full depth. The tolerance is three standard
    /// deviations. Under: also one strip, which the trapezoid of
    /// `chip_load_fraction` leaves out (half a strip at each edge).
    fn tolerance(cell: f64, truth: f64) -> (f64, f64) {
        let over = 3.0 * 0.5 * (truth * D / cell).sqrt() / LOAD_WINDOW_CELLS * cell / D;
        (over + cell / D, over)
    }

    /// A slot and a pass of 1.2 mm read their true load at each heading, for a
    /// flat and a ball tool, for moves shorter and longer than a window.
    #[test]
    fn a_cut_reads_its_true_load_at_each_heading() {
        let flat = FlatEndmill::new(D, 25.0);
        let ball = BallEndmill::new(D, 25.0);
        let tools: [(&str, &dyn MillingCutter); 2] = [("flat", &flat), ("ball", &ball)];
        for (name, tool) in tools {
            let lut = RadialProfileLUT::from_cutter(tool, 256);
            for (cell, pass) in [
                (0.5, None),
                (0.5, Some(1.2)),
                (0.25, None),
                (0.25, Some(1.2)),
            ] {
                let truth = true_load(tool, pass);
                let (under, over) = tolerance(cell, truth);
                let (mut low, mut high) = (f64::INFINITY, 0.0_f64);
                for deg in (0..46).map(|k| 2.0 * f64::from(k)) {
                    for length in [0.3, 0.8, 5.0] {
                        let mut stock =
                            TriDexelStock::from_stock(-20.0, -20.0, 20.0, 20.0, 0.0, TOP, cell);
                        let z = TOP - DEPTH;
                        // The wood before the first move is open.
                        super::stamp_along_path(
                            &mut stock,
                            &lut,
                            R,
                            &[at(deg, -12.0, 0.0, z), at(deg, 0.0, 0.0, z)],
                        );
                        if let Some(side) = pass {
                            super::stamp_along_path(
                                &mut stock,
                                &lut,
                                R,
                                &[at(deg, -12.0, side, z), at(deg, 16.0, side, z)],
                            );
                        }
                        let moves = (10.0 / length) as usize;
                        let fed: Vec<P3> = (0..=moves)
                            .map(|k| at(deg, k as f64 * length, 0.0, z))
                            .collect();
                        let loads = shipped_loads(&stock, &lut, R, DEPTH, &fed);
                        assert_eq!(loads.len(), moves, "one load for each move");
                        for load in loads {
                            low = low.min(load);
                            high = high.max(load);
                        }
                    }
                }
                assert!(
                    low >= truth - under && high <= truth + over,
                    "{name}, cell {cell}, pass {pass:?}: the load is {truth:.3}, the reads go from \
                     {low:.3} to {high:.3}; the limits are {:.3} and {:.3}",
                    truth - under,
                    truth + over
                );
            }
        }
    }

    /// A short descent into deep wood does not slow the long move after it.
    /// The long move goes through air, and the descent reads its wood.
    #[test]
    fn a_short_descent_does_not_give_its_load_to_the_next_move() {
        let flat = FlatEndmill::new(D, 25.0);
        let lut = RadialProfileLUT::from_cutter(&flat, 256);
        let cell = 0.5;
        // Wood under the descent only.
        let stock = TriDexelStock::from_stock(-R, -R, R, R, 0.0, TOP, cell);
        let fed = [
            P3::new(0.0, 0.0, TOP),
            P3::new(0.4, 0.0, TOP - DEPTH),
            P3::new(20.0, 0.0, TOP - DEPTH),
        ];
        let loads = shipped_loads(&stock, &lut, R, DEPTH, &fed);
        let [descent, level] = loads.as_slice() else {
            unreachable!("two moves give two loads")
        };
        assert!(*descent > 1.0, "the descent reads its wood: {descent}");
        // The level move takes only the rim that the descent leaves in front.
        assert!(level < descent, "{level} against {descent}");
        // Each move has a read, also a cut shorter than one window.
        let short = shipped_loads(&stock, &lut, R, DEPTH, &fed[..2]);
        assert!(short.len() == 1 && short.iter().all(|load| *load > 0.0));
    }
}

/// Row 56: the load read of one planner step ([`step_load`]).
#[cfg(test)]
mod step_load_row56_tests {
    use super::{LoadReach, StepLoadCutter, stamp_along_path, step_load, step_load_on};
    use crate::dexel_stock::TriDexelStock;
    use crate::geo::P3;
    use crate::stock::radial_profile::RadialProfileLUT;
    use crate::tool::FlatEndmill;

    /// The wood behind the first point of a step is stamped, as after each
    /// flush of a run. The step reads a slot as a slot, and a pass of 0.2 D not
    /// over its width, at each heading and for steps shorter and longer than
    /// the window.
    ///
    /// Under: the trapezoid of `chip_load_fraction` leaves out one strip (half
    /// a strip at each edge), and a strip can hold no cell centre. A strip is
    /// empty or not, so its variance is at most 1/4; the bound takes three
    /// standard deviations of the `truth * D / cell` strips. Over: the edge of
    /// the pass cuts one more strip.
    #[test]
    fn a_step_load_reads_a_full_slot_at_each_heading_row56() {
        for d in [2.0, 6.0, 18.0] {
            let (radius, depth) = (d / 2.0, d / 2.0);
            let lut = RadialProfileLUT::from_cutter(&FlatEndmill::new(d, 40.0), 256);
            let cutter = StepLoadCutter {
                lut: &lut,
                diameter: d,
                depth_per_pass: depth,
            };
            for cell in [0.25, 0.5, 1.0] {
                for pass in [None, Some(0.2 * d)] {
                    let truth = pass.map_or(1.0, |side| side / d);
                    let (mut low, mut high) = (f64::INFINITY, 0.0_f64);
                    for deg in (0..19).map(|k| 5.0 * f64::from(k)) {
                        let (s, c) = deg.to_radians().sin_cos();
                        let at = |along: f64, side: f64| {
                            P3::new(
                                along * c - side * s + 0.13 * cell,
                                along * s + side * c + 0.07 * cell,
                                0.0,
                            )
                        };
                        let edge = d + 14.0;
                        let mut stock =
                            TriDexelStock::from_stock(-edge, -edge, edge, edge, -5.0, depth, cell);
                        stamp_along_path(&mut stock, &lut, radius, &[at(-d, 0.0), at(0.0, 0.0)]);
                        if let Some(side) = pass {
                            let beside = [at(-d, side), at(d + 12.0, side)];
                            stamp_along_path(&mut stock, &lut, radius, &beside);
                        }
                        for cells in [0.24, 0.5, 1.0, 1.6, 2.0, 4.0, 10.0] {
                            let to = at(cells * cell, 0.0);
                            let load = step_load(&stock, at(0.0, 0.0), to, radius, 0.0, &cutter);
                            low = low.min(load);
                            high = high.max(load);
                        }
                    }
                    let strip = cell / d;
                    let under = strip + 3.0 * 0.5 * (truth / strip).sqrt() * strip;
                    assert!(
                        low >= truth - under && high <= (truth + strip).min(1.0) + 1e-9,
                        "tool {d}, cell {cell}, pass {pass:?}: the load is {truth}, the reads go \
                         from {low:.3} to {high:.3}"
                    );
                }
            }
        }
    }

    /// The two reaches differ past the end of a short move only: wood one cell
    /// in front of the tool counts for [`LoadReach::WholeWindow`] and not for
    /// [`LoadReach::Move`].
    #[test]
    fn a_short_move_reads_past_its_end_only_for_a_whole_window() {
        let (cell, d) = (0.5, 6.0);
        let lut = RadialProfileLUT::from_cutter(&FlatEndmill::new(d, 40.0), 256);
        let cutter = StepLoadCutter {
            lut: &lut,
            diameter: d,
            depth_per_pass: 2.0,
        };
        let stock = TriDexelStock::from_stock(0.0, 0.0, 30.0, 30.0, -5.0, 2.0, cell);
        // The first wood is the column at X 15.5. The front of the tool ends
        // the move at X 15.2, and a whole window at X 15.7.
        let read = |from: f64, to: f64, reach| {
            let wood = |row, col| {
                let x = stock.z_grid.origin_u + col as f64 * cell;
                if x > 15.0 {
                    super::super::stock_top_z_at(&stock, row, col)
                } else {
                    0.0
                }
            };
            let (p, q) = (P3::new(from, 15.0, 0.0), P3::new(to, 15.0, 0.0));
            step_load_on(&stock, &wood, p, q, d / 2.0, 0.0, &cutter, reach)
        };
        let (from, end) = (12.2 - cell, 12.2);
        assert_eq!(read(from, end, LoadReach::Move), 0.0);
        assert!(read(from, end, LoadReach::WholeWindow) > 0.0);
        // From one window on, the two reads are one.
        let long = from + 6.0 * cell;
        assert_eq!(
            read(from, long, LoadReach::Move),
            read(from, long, LoadReach::WholeWindow)
        );
    }
}

#[cfg(test)]
mod region_order_tests {
    use super::{air_run_crossover_mm, nearest_neighbor_order};

    #[test]
    fn crossover_reproduces_the_retired_70mm_anchor() {
        // The old constant assumed ~0.5 s of retract overhead at
        // 3150 mm/min feed / 5000 mm/min rapid → ~71 mm crossover.
        // overhead(d) = 2d/rapid − buf/rapid + buf/plunge = 0.5 s at
        // d ≈ 18.7 mm (plunge 500).
        let got = air_run_crossover_mm(3150.0, 500.0, 18.7);
        assert!(
            (got - 71.0).abs() < 3.0,
            "expected ≈71 mm at the old constant's operating point, got {got:.1}"
        );
    }

    #[test]
    fn crossover_scales_with_retract_depth_and_feed() {
        // Deeper retract ⇒ more overhead ⇒ longer crossover.
        let shallow = air_run_crossover_mm(3150.0, 500.0, 5.0);
        let deep = air_run_crossover_mm(3150.0, 500.0, 30.0);
        assert!(shallow < deep, "shallow {shallow:.1} !< deep {deep:.1}");

        // Faster feed narrows the feed-vs-rapid gap ⇒ longer crossover.
        let slow_feed = air_run_crossover_mm(1000.0, 500.0, 10.0);
        let fast_feed = air_run_crossover_mm(4500.0, 500.0, 10.0);
        assert!(
            slow_feed < fast_feed,
            "slow {slow_feed:.1} !< fast {fast_feed:.1}"
        );
    }

    #[test]
    fn crossover_is_infinite_when_feed_beats_rapid() {
        // Feed ≥ assumed rapid: demoting to a rapid never pays.
        assert!(air_run_crossover_mm(5000.0, 500.0, 10.0).is_infinite());
        assert!(air_run_crossover_mm(8000.0, 500.0, 10.0).is_infinite());
    }

    #[test]
    fn nn_visits_nearest_first_from_start() {
        // Four anchors in a row at x = 0,1,2,3 (y=0). Starting at x=10
        // (right side), the nearest-first tour must be 3,2,1,0.
        let anchors = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)];
        let order = nearest_neighbor_order(&anchors, (10.0, 0.0));
        assert_eq!(order, vec![3, 2, 1, 0]);
    }

    #[test]
    fn nn_starts_at_closest_to_seed_then_chains() {
        // Seed near the origin; two clusters. Expect origin cluster
        // first, then hop to the far cluster and stay local.
        let anchors = [
            (0.0, 0.0),  // 0
            (50.0, 0.0), // 1 far
            (1.0, 0.0),  // 2 near 0
            (51.0, 0.0), // 3 near 1
        ];
        let order = nearest_neighbor_order(&anchors, (0.2, 0.0));
        // 0 (closest to seed) → 2 (1mm away) → 1 (49mm) → 3 (1mm)
        assert_eq!(order, vec![0, 2, 1, 3]);
    }

    #[test]
    fn nn_handles_empty_and_single() {
        assert!(nearest_neighbor_order(&[], (0.0, 0.0)).is_empty());
        assert_eq!(nearest_neighbor_order(&[(5.0, 5.0)], (0.0, 0.0)), vec![0]);
    }

    #[test]
    fn nn_is_a_permutation() {
        // Every index appears exactly once, regardless of layout.
        let anchors = [(3.0, 7.0), (-2.0, 1.0), (8.0, -4.0), (0.0, 0.0), (5.0, 5.0)];
        let mut order = nearest_neighbor_order(&anchors, (1.0, 1.0));
        assert_eq!(order.len(), anchors.len());
        order.sort_unstable();
        assert_eq!(order, vec![0, 1, 2, 3, 4]);
    }
}

/// Cut safety row 43: a ring is the innermost of its own piece, whatever ring
/// the other pieces of the level still have.
#[cfg(test)]
mod ring_inside_tests {
    use super::cells_with_a_ring_inside;

    #[test]
    fn only_the_piece_with_a_deeper_cell_has_a_ring_inside() {
        // Two pieces of different size. Only the large one has deeper cells.
        let rows = [
            "............",
            ".##..######.",
            ".##..######.",
            ".....##oo##.",
            ".....######.",
            "............",
        ];
        let cells = |set: &[char]| -> Vec<bool> {
            rows.iter()
                .flat_map(|row| row.chars().map(|c| set.contains(&c)))
                .collect()
        };
        let reached = cells_with_a_ring_inside(&cells(&['#', 'o']), &cells(&['o']), 12);
        let large: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.chars().enumerate().map(|(x, c)| x >= 5 && c != '.'))
            .collect();
        assert_eq!(reached, large);
    }

    #[test]
    fn no_piece_has_a_ring_inside_when_no_cell_is_deeper() {
        let mask = [false, false, false, false, true, false, false, false, false];
        assert_eq!(cells_with_a_ring_inside(&mask, &[false; 9], 3), [false; 9]);
    }
}
