//! G-MAXDEPTH: the read-only layer query ([`TriDexelStock::standing_layer_mm`]).
//!
//! The query reads the stock with the cell rule of the point stamp
//! (`stamping::stamp_point_on_grid`). It changes nothing. The
//! depth-step kernel (`finish::depth_steps`) reads it at each point of a
//! finish path on the stock before the op, through [`LayerProbe`]: the same
//! answer, bit for bit, with a scan that skips the cells that cannot count.

use super::TriDexelStock;
use super::stamping::{
    BladeRing, CellBox, PERP_COVERAGE_GATE, SUBSAMPLE_HALF_EXTENT, clamped_cell_bbox,
    lut_h_with_edge_fallback, point_coverage, walk_cell_box,
};
use super::tile_mip::TileMaxTop;
use crate::geo::P3;
use crate::stock::dexel::{cover_fraction, ray_top};
use crate::stock::radial_profile::RadialProfileLUT;

/// The radial width (mm) of the outer ring of the footprint that
/// [`TriDexelStock::standing_layer_mm`] does not read, for a cell of
/// `cell_size` mm: `(7 sqrt 2 / 8) cell_size`, about `1.24` cells.
///
/// Derivation. The cells are squares centred on the grid nodes. A point at
/// radius `rho` from the tool axis lies in a cell whose centre is at most
/// half a diagonal, `cell / sqrt 2`, farther out. The query reads a cell
/// when its 16 coverage sub-samples are inside the radius `R`; the farthest
/// sub-sample is at most `(3 / 8) sqrt 2 cell` past the centre
/// (`stamping::SUBSAMPLE_HALF_EXTENT`). So every point with
/// `rho <= R - (1 / sqrt 2 + 3 sqrt 2 / 8) cell = R - (7 sqrt 2 / 8) cell`
/// lies in a cell that the query reads.
#[must_use]
pub fn unread_rim_mm(cell_size: f64) -> f64 {
    cell_size * (std::f64::consts::FRAC_1_SQRT_2 + SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2)
}

/// The margin of the prune, mm: a cell is skipped only when its cutter
/// surface is at least this far over the bound of the tops.
///
/// Derivation. Inside one bin of the cut table the interpolated height
/// `h0 + frac (h1 - h0)` rises with the distance, because every rounding
/// step is monotone. Across a bin edge it can step down by at most one
/// rounding of a height (`f64::EPSILON x h`), because the stored samples do
/// not decrease (`RadialProfileLUT::profile_is_nonneg_total`). The sum
/// `tip.z + h` adds one more rounding of the same size. For coordinates and
/// heights under 1000 mm that is under `1000 x 2 x 2.3e-16 = 4.6e-13` mm,
/// far under this margin.
const PRUNE_MARGIN_MM: f64 = 1e-9;

/// The scan box of the point stamp about `tip` for a reach of `reach` mm:
/// the cells whose centre can be within `reach` of the tip, clamped to the
/// grid. `None` when the box misses the grid.
fn scan_box(stock: &TriDexelStock, tip: P3, reach: f64) -> Option<CellBox> {
    let grid = &stock.z_grid;
    let cs = grid.cell_size;
    // The margin of `stamp_point_on_grid`: the sub-sample diagonal.
    let scan_radius = reach + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
    let col_min = ((tip.x - scan_radius - grid.origin_u) / cs).floor() as isize;
    let col_max = ((tip.x + scan_radius - grid.origin_u) / cs).ceil() as isize;
    let row_min = ((tip.y - scan_radius - grid.origin_v) / cs).floor() as isize;
    let row_max = ((tip.y + scan_radius - grid.origin_v) / cs).ceil() as isize;
    let (col_lo, col_hi, row_lo, row_hi) =
        clamped_cell_bbox(col_min, col_max, row_min, row_max, grid.cols, grid.rows)?;
    Some(CellBox {
        origin_u: grid.origin_u,
        origin_v: grid.origin_v,
        cell_size: cs,
        col_lo,
        col_hi,
        row_lo,
        row_hi,
    })
}

/// The ONE cell loop of the query: the largest height of a ray top over
/// the cutter surface, over the counted cells of `cells` (see
/// [`TriDexelStock::standing_layer_mm`]).
fn layer_over(stock: &TriDexelStock, tip: P3, lut: &RadialProfileLUT, cells: &CellBox) -> f64 {
    let grid = &stock.z_grid;
    let cs = grid.cell_size;
    let r_sq = lut.radius_sq();
    let ring = BladeRing::of(lut);
    let mut layer = 0.0_f64;
    walk_cell_box(cells, |row, col, cell_u, cell_v| {
        let (mask, dist_sq) = point_coverage(cell_u - tip.x, cell_v - tip.y, r_sq, cs, ring);
        if cover_fraction(mask) < PERP_COVERAGE_GATE {
            return;
        }
        let Some(h) = lut_h_with_edge_fallback(lut, dist_sq) else {
            return;
        };
        let Some(ray) = grid.rays.get(row * grid.cols + col) else {
            return;
        };
        let surface = (tip.z + h) as f32;
        // The height of the ray top over the surface, in `f32` as the
        // stamp kernel computes `pre_fresh` on a solid column.
        let above = ray_top(ray).map_or(0.0, |top| f64::from((top - surface).max(0.0)));
        if above > layer {
            layer = above;
        }
    });
    layer
}

fn cell_count(cells: &CellBox) -> usize {
    (cells.row_hi + 1 - cells.row_lo).saturating_mul(cells.col_hi + 1 - cells.col_lo)
}

impl TriDexelStock {
    /// G-MAXDEPTH: the thickest layer of standing material over the cutter
    /// surface when the tool tip is at `tip`, in mm. `0.0` when no material
    /// stands over the cutter surface. It reads the Z grid only (a cut from
    /// the top), and it changes nothing. This form scans the whole
    /// footprint; [`LayerProbe::layer_mm`] gives the same bits faster.
    ///
    /// `lut` is the cut table of the tool (`tool::body::cut_table` at
    /// `stock::radial_profile::LUT_SAMPLES`), the table that the simulation
    /// stamps with. The radius of the footprint is the radius of the table.
    ///
    /// # Which cells count
    ///
    /// A cell counts when the point stamp at `tip` covers it to
    /// [`PERP_COVERAGE_GATE`]: all 16 sub-samples of the coverage fan are
    /// inside the cutter (for a tool that does not cut at its centre, inside
    /// its blade ring, `stamping::point_coverage`). The stamp clears such a
    /// cell down to the cutter surface. It is the cell that
    /// `stamping::EngagedSpan::material_of` reads at its full `pre_fresh`.
    /// A cell that the stamp covers in part does not count. The stamp blends
    /// such a cell, and at the edge of an earlier pass the blend leaves a
    /// residue. An untouched finished wall beside the cutter stands in this
    /// ring too. So the query reads `0.0` beside such a wall, not the wall
    /// height.
    ///
    /// # The reading of one cell
    ///
    /// The height of the ray top over the cutter surface at the cell
    /// centre, `ray_top - (tip.z + h) as f32` in `f32`, and 0 when the top
    /// is not over the surface; `h = lut_h_with_edge_fallback(lut, d^2)`.
    /// Where the ray is solid from the surface up, this is the `pre_fresh`
    /// of the metric stamp kernel (`stamping::stamp_segment_with_metrics`),
    /// bit for bit: the same coverage, the same height, the same `f32`
    /// surface. Where the ray has a gap, or the surface is under the ray
    /// bottom, the reading is the larger one (`pre_fresh` is the material
    /// length). The depth steps need the top: their count lifts the
    /// surface by `d` per level, and only the height of the top over the
    /// surface falls by `d` per level. A finish under the stock bottom
    /// showed it (B2a: a material length of 12 mm under a top 20 mm high).
    ///
    /// # Error bound
    ///
    /// - The footprint: the counted cells hold every point of the disc of
    ///   radius `R - unread_rim_mm(cell)` (see [`unread_rim_mm`]). Material
    ///   that stands only in the outer ring of width `unread_rim_mm(cell)`
    ///   (about 1.24 cells) is not read.
    /// - The height: one `f32` rounding of the surface and one of the
    ///   stored top, so at most one `f32` step at the magnitude of the Z
    ///   coordinates (`f32::EPSILON x |z|`).
    ///
    /// A pure vertical plunge of the simulation from clear above down to
    /// `tip` first removes material at `tip.z + standing_layer_mm` when the
    /// first contact is in a counted cell. The sentry
    /// `--test a_finish_through_thick_stock_takes_depth_steps_g_maxdepth`
    /// (S-QUERY) holds this within one plunge sub-segment.
    #[must_use]
    pub fn standing_layer_mm(&self, tip: P3, lut: &RadialProfileLUT) -> f64 {
        scan_box(self, tip, lut.radius_sq().sqrt())
            .map_or(0.0, |cells| layer_over(self, tip, lut, &cells))
    }
}

/// G-MAXDEPTH: [`TriDexelStock::standing_layer_mm`] for many points on one
/// stock, with a pruned scan. The answer is the same bits.
///
/// # The prune
///
/// A cell can count only when material stands over its cutter surface:
/// `ray_top > (tip.z + h(d)) as f32`. Every ray top is at most its
/// `DexelGrid::conservative_top` (the bound that the stamp kernels keep, and
/// that a stock change raises), and the tile mip (`tile_mip.rs`) bounds
/// `conservative_top` over each 16 x 16 tile. A mip built from this stock
/// stays an upper bound while the probe lives, because the probe borrows
/// the stock. So with `T` the mip bound over the scan box, a cell with
/// `tip.z + h(d) >= T` cannot count (the `f32` rounding is monotone and `T`
/// is an `f32`).
///
/// When the profile is non-negative, total and non-decreasing
/// (`RadialProfileLUT::profile_is_nonneg_total`), `h` rises with the
/// distance, up to one rounding at a bin edge ([`PRUNE_MARGIN_MM`]). A
/// bisection then finds the squared distance `hi` from which every cell is
/// blocked, with the margin, and the scan box shrinks to the reach
/// `sqrt(hi)`. A blade-ring table reads `h` at a distance at least the
/// centre distance, so the same bound holds. When the tip is blocked at the
/// axis, nothing can count and the reading is `0.0` with no cell read.
///
/// A profile that is not monotone (a tool wider below than above) has no
/// such reach: the probe then scans the whole footprint, as the unpruned
/// query does.
pub struct LayerProbe<'a> {
    stock: &'a TriDexelStock,
    lut: &'a RadialProfileLUT,
    /// `None` when the profile is not monotone: no prune.
    mip: Option<TileMaxTop>,
}

impl<'a> LayerProbe<'a> {
    /// A probe over `stock` with the cut table `lut`. It builds the tile mip
    /// once (one pass over the grid).
    #[must_use]
    pub fn new(stock: &'a TriDexelStock, lut: &'a RadialProfileLUT) -> Self {
        let mip = lut
            .profile_is_nonneg_total()
            .then(|| TileMaxTop::build(&stock.z_grid));
        Self { stock, lut, mip }
    }

    /// The pruned scan box at `tip`, or `None` when no cell can count.
    fn pruned_box(&self, tip: P3) -> Option<CellBox> {
        let r_sq = self.lut.radius_sq();
        let full = scan_box(self.stock, tip, r_sq.sqrt())?;
        let Some(mip) = self.mip.as_ref() else {
            return Some(full);
        };
        let bound = mip.max_over(full.row_lo, full.row_hi, full.col_lo, full.col_hi);
        let bound = f64::from(bound) + PRUNE_MARGIN_MM;
        let blocked = |dist_sq: f64| {
            lut_h_with_edge_fallback(self.lut, dist_sq).is_some_and(|h| tip.z + h >= bound)
        };
        if !bound.is_finite() || blocked(0.0) {
            return None;
        }
        if !blocked(r_sq) {
            return Some(full);
        }
        // `lo` is not blocked, `hi` is blocked; every distance from `hi`
        // outward is blocked (see the type docs).
        let (mut lo, mut hi) = (0.0_f64, r_sq);
        for _ in 0..48 {
            let mid = 0.5 * (lo + hi);
            if blocked(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        scan_box(self.stock, tip, hi.sqrt())
    }

    /// [`TriDexelStock::standing_layer_mm`] at `tip`: the same bits.
    #[must_use]
    pub fn layer_mm(&self, tip: P3) -> f64 {
        self.pruned_box(tip)
            .map_or(0.0, |cells| layer_over(self.stock, tip, self.lut, &cells))
    }

    /// Instrument: the cells that [`Self::layer_mm`] walks at `tip`, and the
    /// cells that the unpruned query walks.
    #[must_use]
    pub fn scan_cells(&self, tip: P3) -> (usize, usize) {
        let pruned = self.pruned_box(tip).as_ref().map_or(0, cell_count);
        let full = scan_box(self.stock, tip, self.lut.radius_sq().sqrt())
            .as_ref()
            .map_or(0, cell_count);
        (pruned, full)
    }
}
