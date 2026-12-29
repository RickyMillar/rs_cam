//! P44: the ONE read of the stock that stands where the tool fits.
//!
//! A cell of the level grid is a tool-centre position. The level grid
//! (`clearing.rs::build_material_bool_grid`) reads the stock only at the
//! centre cell. So stock in a strip beside a wall makes no region: the tool
//! centre cannot stand over it, and a centre up to one tool radius away
//! holds no stock at its own cell. [`standing_cells`] reads both:
//!
//! - a material cell of the level (`cell_has_material`), and
//! - with `strips`, a strip cell: the cell holds no material, and the tool
//!   disc at the cell covers in full a cell whose stock stands more than
//!   one planner cell above the cutter. This is the strip read of the wall
//!   pass (`level_contour::wall_read`, pass 2). The part under the disc is
//!   at or under the floor of the centre (the floor is the drop-cutter
//!   height), so that stock is wood. A coarse planner cell cannot read a
//!   strip, so the caller sets `strips` only on remaining stock.
//!
//! The strip read takes the wood of a cell at its centre
//! ([`centre_top_at`]). A material cell keeps the read of `cell_has_material`.
//!
//! Two callers: the strip pass of an op on remaining stock
//! (`level_contour::strip_pass`, P45), which cuts the strip cells, and the
//! read of the places that stand at the end of the plan (`left_stock`).

use crate::dexel_stock::TriDexelStock;
use crate::stock::dexel::SubSampleTop;
use crate::surface::slope::SurfaceHeightmap;

use super::clearing::{ClearZLevelContext, cell_has_material};
use super::intended_floor::level_floor_z;
use super::stock_top_z_at;

/// The wood at the centre of a cell, from the record of the running plan (row
/// 44): the highest of the four sub-samples round the centre. This is the ONE
/// owner of that read. Its readers are the strip read of [`standing_cells`],
/// `level_contour::wall_read` and `level_contour::StripTops::new`.
///
/// The floor of a cell and the centre rule of `StripTops` are at the cell
/// centre, so the wood is read there too. A sliver at the edge of a cell that
/// does not reach the centre is thinner than half a planner cell. The ray top
/// (a mean) and the conservative top (a bound) both read it as wood of the
/// cell, and a contour then goes to it.
///
/// `None`: the ray is empty, or one of the four is
/// [`SubSampleTop::Unknown`]. That is not a known height, so the caller
/// takes its own bound.
///
/// NEVER use this read to keep a rapid or an entry out of wood: it does not
/// see the sliver. Such a read takes the conservative top.
pub(super) fn known_centre_top(stock: &TriDexelStock, row: usize, col: usize) -> Option<f32> {
    let grid = &stock.z_grid;
    grid.top_z_at(row, col)?;
    // Index `4 v + u`: the two middle columns of the two middle rows.
    let [_, _, _, _, _, a, b, _, _, c, d, ..] = grid.sub_sample_tops(row, col);
    [a, b, c, d]
        .into_iter()
        .map(|top| match top {
            SubSampleTop::Cut(z) => Some(z),
            SubSampleTop::Uncut => Some(grid.conservative_top_at(row, col)),
            SubSampleTop::Unknown => None,
        })
        .try_fold(f32::NEG_INFINITY, |high, top| Some(high.max(top?)))
}

/// [`known_centre_top`], else the ray top.
pub(super) fn centre_top_at(stock: &TriDexelStock, row: usize, col: usize) -> f64 {
    known_centre_top(stock, row, col).map_or_else(|| stock_top_z_at(stock, row, col), f64::from)
}

/// The cells of [`standing_cells`], as a padded grid (one cell of `false`
/// border, the layout of `build_material_bool_grid`).
pub(super) struct Standing {
    pub padded: Vec<bool>,
    pub padded_rows: usize,
    pub padded_cols: usize,
    /// The stock above the cutter at each standing cell (mm; not padded):
    /// the stock at a material cell above its floor, or the tallest stock
    /// that the disc of a strip cell covers in full above its floor. 0
    /// elsewhere.
    pub height: Vec<f32>,
    /// The number of standing cells.
    pub count: usize,
}

impl Standing {
    pub(super) fn at(&self, row: usize, col: usize) -> bool {
        self.padded
            .get((row + 1) * self.padded_cols + (col + 1))
            .copied()
            .unwrap_or(false)
    }

    /// Whether the read of [`standing_cells`] found stock at the cell. A
    /// caller can grow or shrink `padded`; this stays the read.
    pub(super) fn stands(&self, row: usize, col: usize) -> bool {
        // `height` has the layout of the grid, with no border.
        let cols = self.padded_cols.saturating_sub(2);
        col < cols && self.height.get(row * cols + col).is_some_and(|&h| h > 0.0)
    }
}

/// The highest value of `values` in the window of `half` cells each side,
/// along one row of length `n` and stride `stride` from `start` (a sliding
/// maximum; the cost is linear in `n`).
#[expect(
    clippy::indexing_slicing,
    reason = "each index is start + i * stride with i < n, inside the slice by the caller's layout"
)]
fn sliding_max(
    values: &[f32],
    out: &mut [f32],
    start: usize,
    stride: usize,
    n: usize,
    half: usize,
) {
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    let at = |i: usize| values[start + i * stride];
    let mut next = 0usize;
    for i in 0..n {
        let hi = (i + half).min(n - 1);
        while next <= hi {
            while queue.back().is_some_and(|&b| at(b) <= at(next)) {
                queue.pop_back();
            }
            queue.push_back(next);
            next += 1;
        }
        while queue.front().is_some_and(|&f| f + half < i) {
            queue.pop_front();
        }
        out[start + i * stride] = queue.front().map_or(f32::NEG_INFINITY, |&f| at(f));
    }
}

/// The cells where the tool fits and stock stands at `z_level`, inside the
/// boundary of the op. See the module text.
#[expect(
    clippy::indexing_slicing,
    reason = "each index is row * cols + col with row < rows and col < cols"
)]
pub(super) fn standing_cells(
    ctx: &ClearZLevelContext<'_>,
    stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    strips: bool,
) -> Standing {
    let grid = &stock.z_grid;
    let (rows, cols, cs) = (grid.rows, grid.cols, grid.cell_size);
    let (padded_rows, padded_cols) = (rows + 2, cols + 2);
    let mut padded = vec![false; padded_rows * padded_cols];
    let mut height = vec![0.0f32; rows * cols];
    if rows == 0 || cols == 0 || cs <= 0.0 {
        return Standing {
            padded,
            padded_rows,
            padded_cols,
            height,
            count: 0,
        };
    }
    for row in 0..rows {
        for col in 0..cols {
            if cell_has_material(stock, surface_hm, row, col, z_level, ctx.stock_to_leave) {
                padded[(row + 1) * padded_cols + (col + 1)] = true;
                let floor = level_floor_z(
                    surface_hm.z_or_bbox_floor_at(row, col),
                    ctx.stock_to_leave,
                    z_level,
                );
                #[expect(clippy::cast_possible_truncation, reason = "a stock height in mm")]
                {
                    height[row * cols + col] = (stock_top_z_at(stock, row, col) - floor) as f32;
                }
            }
        }
    }
    if strips {
        let r = ctx.tool_radius;
        let r_sq = r * r;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a radius over a cell size, positive and small"
        )]
        let half = (r / cs).floor().max(0.0) as usize;
        // An upper bound of the stock in the disc: the highest top in the
        // square of the disc (two sliding maxima). Only a cell that passes
        // this bound takes the exact read below.
        let tops: Vec<f32> = (0..rows * cols)
            .map(|i| {
                #[expect(clippy::cast_possible_truncation, reason = "a stock height in mm")]
                {
                    centre_top_at(stock, i / cols, i % cols) as f32
                }
            })
            .collect();
        let mut by_row = vec![f32::NEG_INFINITY; rows * cols];
        for row in 0..rows {
            sliding_max(&tops, &mut by_row, row * cols, 1, cols, half);
        }
        let mut bound = vec![f32::NEG_INFINITY; rows * cols];
        for col in 0..cols {
            sliding_max(&by_row, &mut bound, col, cols, rows, half);
        }
        #[expect(
            clippy::cast_possible_wrap,
            reason = "a cell count under the grid size"
        )]
        let reach = half as isize;
        // The offsets of the cells that the disc covers in full, and the
        // profile height of the cutter over each (the coverage of the
        // stamp, read once).
        let side = 2 * half + 1;
        let mut full: Vec<Option<f64>> = vec![None; side * side];
        for (i, slot) in full.iter_mut().enumerate() {
            let dv = ((i / side) as f64 - half as f64) * cs;
            let du = ((i % side) as f64 - half as f64) * cs;
            if TriDexelStock::disc_cell_coverage(du, dv, r_sq, cs) >= 1.0 {
                *slot = Some(
                    ctx.lut
                        .height_at_dist_sq((du * du + dv * dv).min(ctx.lut.radius_sq()))
                        .unwrap_or(0.0),
                );
            }
        }
        for row in 0..rows {
            for col in 0..cols {
                if padded[(row + 1) * padded_cols + (col + 1)] {
                    continue;
                }
                let floor = level_floor_z(
                    surface_hm.z_or_bbox_floor_at(row, col),
                    ctx.stock_to_leave,
                    z_level,
                );
                if f64::from(bound[row * cols + col]) <= floor + cs {
                    continue;
                }
                // The exact read: a cell that the disc covers in full, with
                // stock more than one planner cell above the cutter surface
                // over it.
                let mut tallest = f64::NEG_INFINITY;
                for dr in -reach..=reach {
                    let Some(r2) = row.checked_add_signed(dr).filter(|&v| v < rows) else {
                        continue;
                    };
                    for dc in -reach..=reach {
                        let Some(c2) = col.checked_add_signed(dc).filter(|&v| v < cols) else {
                            continue;
                        };
                        let top = f64::from(tops[r2 * cols + c2]);
                        if top <= floor + cs {
                            continue;
                        }
                        let k = (dr + reach).unsigned_abs() * side + (dc + reach).unsigned_abs();
                        if let Some(profile) = full[k] {
                            tallest = tallest.max(top - profile);
                        }
                    }
                }
                if tallest > floor + cs {
                    padded[(row + 1) * padded_cols + (col + 1)] = true;
                    #[expect(clippy::cast_possible_truncation, reason = "a stock height in mm")]
                    {
                        height[row * cols + col] = (tallest - floor) as f32;
                    }
                }
            }
        }
    }
    // The boundary of the op: the region clip of the level grid, and the
    // containment of the tool centre.
    if let Some(clip) = ctx.region_clip.as_ref() {
        clip.restrict_regions(&mut padded, padded_rows, padded_cols);
    }
    for row in 0..rows {
        for col in 0..cols {
            let i = (row + 1) * padded_cols + (col + 1);
            if !padded[i] {
                height[row * cols + col] = 0.0;
                continue;
            }
            let (x, y) = grid.cell_to_world(row, col);
            if ctx.centre_clip.is_some_and(|clip| !clip.contains(x, y)) {
                padded[i] = false;
                height[row * cols + col] = 0.0;
            }
        }
    }
    let count = padded.iter().filter(|&&c| c).count();
    Standing {
        padded,
        padded_rows,
        padded_cols,
        height,
        count,
    }
}

#[cfg(test)]
mod tests {
    use super::sliding_max;

    /// The sliding maximum is the maximum of each window, at the ends too.
    #[test]
    fn the_sliding_maximum_reads_each_window_p44() {
        let values = [1.0_f32, 5.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0];
        let mut out = [0.0_f32; 8];
        sliding_max(&values, &mut out, 0, 1, 8, 2);
        assert_eq!(out, [5.0, 5.0, 5.0, 5.0, 3.0, 3.0, 3.0, 3.0]);
        // A column of a 2-column layout (stride 2).
        let mut col = [0.0_f32; 8];
        sliding_max(&values, &mut col, 1, 2, 4, 1);
        assert_eq!([col[1], col[3], col[5], col[7]], [5.0, 5.0, 0.0, 0.0]);
    }

    /// Row 44: a sliver at the edge of a cell is not wood of the cell for the
    /// contour reads; wood at the cell centre is.
    ///
    /// The fixture: a block of 20 x 20 x 9 mm on 0.2 mm cells, cut to Z 0 by
    /// a 6 mm flat tool, but for a strip along Y inside the column of cells at
    /// X 10. The tool centre stands on the wall there (Z 9), so the column is
    /// not a material cell and only the strip read can find it. The strip is
    /// 0.05 mm wide at the cell edge (one of the four columns of sub-samples)
    /// or 0.1 mm wide round the centre (the two middle columns). The ray top
    /// of both stands more than one cell (0.2 mm) above the floor: the read of
    /// a mean takes both.
    #[test]
    fn a_sliver_at_the_cell_edge_is_no_strip_row44() {
        use super::super::level_contour::{StripTops, WallRule, wall_read};
        use super::super::stock_top_z_at;
        use super::{centre_top_at, standing_cells};
        use crate::dexel_stock::TriDexelStock;
        use crate::geo::{P2, P3};
        use crate::surface::slope::SurfaceHeightmap;

        const CELL: f64 = 0.2;
        const TOP: f64 = 9.0;
        let fixture = super::super::tests::ContextFixture::new();
        let ctx = fixture.ctx();
        let r = ctx.tool_radius;
        // The wood that stays runs from X `lo` to X `hi`.
        let read = |lo: f64, hi: f64| {
            let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, -5.0, TOP, CELL);
            stock.begin_planned_cut();
            for x in [
                lo - r,
                lo - 2.0 * r,
                lo - 3.0 * r,
                hi + r,
                hi + 2.0 * r,
                hi + 3.0 * r,
            ] {
                stock.stamp_planned_segment(
                    ctx.lut,
                    r,
                    P3::new(x, -2.0 * r, 0.0),
                    P3::new(x, 20.0 + 2.0 * r, 0.0),
                );
            }
            let (rows, cols) = (stock.z_grid.rows, stock.z_grid.cols);
            let (row, col) = (rows / 2, 50);
            let (x, y) = stock.z_grid.cell_to_world(row, col);
            assert!((x - 10.0).abs() < 1e-9, "the fixture: the column is at {x}");
            let surface = SurfaceHeightmap::from_parts(
                (0..rows * cols)
                    .map(|i| if i % cols == col { TOP } else { 0.0 })
                    .collect(),
                vec![true; rows * cols],
                rows,
                cols,
                stock.z_grid.origin_u,
                stock.z_grid.origin_v,
                CELL,
            );
            assert!(
                stock_top_z_at(&stock, row, col) > 2.0 * CELL,
                "the fixture: the mean of the cell stands"
            );
            let centre = P2::new(x - r / 2.0, y);
            let wall = wall_read(
                &ctx,
                &stock,
                &surface,
                (0.0, WallRule::RemainingStock),
                centre,
                0.0,
                None,
            );
            (
                standing_cells(&ctx, &stock, &surface, 0.0, true).count,
                centre_top_at(&stock, row, col),
                wall.z,
                StripTops::new(&stock, 0).at(row, col),
            )
        };
        let (strips, top, wall_z, strip_top) = read(9.9, 9.95);
        assert_eq!(strips, 0, "a sliver at the cell edge gives no strip cell");
        assert!(top.abs() < 1e-6, "the centre is cut: {top}");
        assert!(
            wall_z.abs() < 1e-6,
            "the sliver does not raise the cut: {wall_z}"
        );
        assert!(strip_top.abs() < 1e-6, "the strip state: {strip_top}");

        let (strips, top, wall_z, strip_top) = read(9.95, 10.05);
        assert!(strips > 0, "wood at the cell centre gives strip cells");
        assert!((top - TOP).abs() < 1e-6, "the centre stands: {top}");
        assert!(
            (wall_z - (TOP - ctx.depth_per_pass)).abs() < 1e-6,
            "the cut goes one Depth/Pass under the wood at the centre: {wall_z}"
        );
        assert!(
            (strip_top - TOP).abs() < 1e-6,
            "the strip state: {strip_top}"
        );
    }
}
