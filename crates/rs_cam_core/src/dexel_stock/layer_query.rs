//! G-MAXDEPTH: the read-only layer query ([`TriDexelStock::standing_layer_mm`]).
//!
//! The query reads the stock with the cell rule of the point stamp
//! (`stamping::stamp_point_on_grid`). It changes nothing. The
//! depth-step kernel (`finish::depth_steps`) reads it at each point of a
//! finish path on the stock before the op.

use super::TriDexelStock;
use super::stamping::{
    BladeRing, CellBox, PERP_COVERAGE_GATE, SUBSAMPLE_HALF_EXTENT, clamped_cell_bbox,
    lut_h_with_edge_fallback, point_coverage, walk_cell_box,
};
use crate::geo::P3;
use crate::stock::dexel::ray_material_length_above;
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

impl TriDexelStock {
    /// G-MAXDEPTH: the thickest layer of standing material over the cutter
    /// surface when the tool tip is at `tip`, in mm. `0.0` when no material
    /// stands over the cutter surface. It reads the Z grid only (a cut from
    /// the top), and it changes nothing.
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
    /// The material on the ray above the cutter surface at the cell centre,
    /// `ray_material_length_above(ray, (tip.z + h) as f32)` with
    /// `h = lut_h_with_edge_fallback(lut, d^2)`. It is the `pre_fresh` of
    /// the metric stamp kernel (`stamping::stamp_segment_with_metrics`):
    /// the same coverage, the same height, the same `f32` surface. So the
    /// query and the simulation agree on each counted cell with no error.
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
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        let r_sq = lut.radius_sq();
        // The scan box of `stamp_point_on_grid`, so that the cell set is the
        // set of the point stamp.
        let scan_radius = r_sq.sqrt() + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
        let col_min = ((tip.x - scan_radius - grid.origin_u) / cs).floor() as isize;
        let col_max = ((tip.x + scan_radius - grid.origin_u) / cs).ceil() as isize;
        let row_min = ((tip.y - scan_radius - grid.origin_v) / cs).floor() as isize;
        let row_max = ((tip.y + scan_radius - grid.origin_v) / cs).ceil() as isize;
        let Some((col_lo, col_hi, row_lo, row_hi)) =
            clamped_cell_bbox(col_min, col_max, row_min, row_max, grid.cols, grid.rows)
        else {
            return 0.0;
        };
        let cells = CellBox {
            origin_u: grid.origin_u,
            origin_v: grid.origin_v,
            cell_size: cs,
            col_lo,
            col_hi,
            row_lo,
            row_hi,
        };
        let ring = BladeRing::of(lut);
        let mut layer = 0.0_f64;
        walk_cell_box(&cells, |row, col, cell_u, cell_v| {
            let (coverage, dist_sq) =
                point_coverage(cell_u - tip.x, cell_v - tip.y, r_sq, cs, ring);
            if coverage < PERP_COVERAGE_GATE {
                return;
            }
            let Some(h) = lut_h_with_edge_fallback(lut, dist_sq) else {
                return;
            };
            let Some(ray) = grid.rays.get(row * grid.cols + col) else {
                return;
            };
            let surface = (tip.z + h) as f32;
            let above = f64::from(ray_material_length_above(ray, surface));
            if above > layer {
                layer = above;
            }
        });
        layer
    }
}
