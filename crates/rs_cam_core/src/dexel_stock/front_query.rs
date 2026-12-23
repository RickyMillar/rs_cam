//! G-FEEDPATH: the read-only front query ([`TriDexelStock::front_width_mm`]).
//!
//! The query tells how far the wood on the FRONT half of the tool reaches
//! toward the tool centre line while the tool moves along a straight piece.
//! The feed optimisation (`dressup::feedopt`) reads it on the stock before
//! the move. It changes nothing.

use super::TriDexelStock;
use super::stamping::{SUBSAMPLE_HALF_EXTENT, clamped_cell_bbox};
use crate::geo::P3;
use crate::stock::radial_profile::RadialProfileLUT;

/// A top must stand this far (mm) over the cutter surface to count as wood.
/// The tops are `f32`; the tolerance is over their rounding and over the
/// rounding of a printed coordinate (3 decimals), so a floor that the same
/// depth level cut is not wood.
pub(crate) const CONTACT_TOLERANCE_MM: f64 = 0.01;

/// The half side of the square that a wood cell stands for, for a cell of
/// `cell_size` mm: `5/8` of a cell.
///
/// Derivation. The bound of the tops (`DexelGrid::conservative_top`) falls
/// only where one stamp covers all 16 sub-samples of the cell. The outer
/// sub-samples lie at `3/8` cell from the centre
/// (`stamping::SUBSAMPLE_HALF_EXTENT`), and the edge of the cell lies at
/// `1/2` cell. So a cell that reads as cut can hold wood in the outer `1/8`
/// cell. Its neighbour across that edge then stands: the edge of the cut
/// passes between the outer sub-samples of the two cells. The square of the
/// neighbour, grown by that `1/8` cell, holds the wood. The limit of the
/// grid: a rib between two cuts that is thinner than `1/4` cell can lie
/// between those sub-samples, and then no cell shows it.
fn wood_half_side(cell_size: f64) -> f64 {
    cell_size * (0.5 + (0.5 - SUBSAMPLE_HALF_EXTENT))
}

/// The open interval of `x` with `lo < a x + b < hi`, cut to `range`.
fn solve(a: f64, b: f64, (lo, hi): (f64, f64), range: (f64, f64)) -> Option<(f64, f64)> {
    if a.abs() < 1e-12 {
        return (lo < b && b < hi).then_some(range);
    }
    let (x0, x1) = ((lo - b) / a, (hi - b) / a);
    let (x0, x1) = (x0.min(x1).max(range.0), x0.max(x1).min(range.1));
    (x0 <= x1).then_some((x0, x1))
}

impl TriDexelStock {
    /// The radial width (mm) of the cut that the foremost wood gives while
    /// the tool moves on the straight line `from`..`to`: `R - y`, with `y`
    /// the least distance from the path line to wood that the front half of
    /// the tool meets. `None`: the front half meets no wood.
    ///
    /// The value is the width of the straight side cut whose foremost wood
    /// lies at the same place on the rim, so a chip law of the radial width
    /// (`feeds::geometry::RadialThinning`) reads it directly. It is not the
    /// width of the wood: a thin rib in front of the tool centre gives `R`.
    ///
    /// # What counts
    ///
    /// The front half at the position `t` of the line is the half disc of
    /// radius `R` ahead of the tool centre. A point of wood at the lateral
    /// distance `y` and the place `s` along the line is met when
    /// `0 < s < length + sqrt(R^2 - y^2)`: the answer is the maximum over
    /// EVERY position of the piece, not over samples of it. Wood behind the
    /// centre at the start is not met.
    ///
    /// A cell is wood when the upper bound of its top stands over the lowest
    /// cutter surface that passes it, by more than [`CONTACT_TOLERANCE_MM`].
    /// It then counts with its full square ([`wood_half_side`]). Both rules
    /// err to more wood, never to less. The error of the width at a cut wall
    /// that runs along the path is at most `sqrt(2)` cells: a cell stands when its centre is more than
    /// `R - (3/8) k cell` from the line, its square reaches `(5/8) k cell`
    /// toward the line, and `k` is `1` on an axis and at most `sqrt(2)` on a
    /// diagonal.
    ///
    /// A piece with no planar length has no front half. A descent onto wood
    /// anywhere under the tool gives `R` (no lift); a rise meets nothing.
    ///
    /// `margin` (mm) grows the wood on every side: the caller states how far
    /// the true path can lie from this straight piece (a chord of an arc).
    ///
    /// `widest` is the answer of the pieces before this one. The result is
    /// at least `widest`, and cells that cannot raise it are not read.
    #[must_use]
    pub fn front_width_mm(
        &self,
        lut: &RadialProfileLUT,
        from: P3,
        to: P3,
        margin: f64,
        widest: Option<f64>,
    ) -> Option<f64> {
        let radius = lut.radius_sq().sqrt();
        let (dx, dy, dz) = (to.x - from.x, to.y - from.y, to.z - from.z);
        let run = dx.hypot(dy);
        // The degenerate test of `stamping::stamp_segment_on_grid`.
        if run * run < 1e-20 {
            let strikes = dz < 0.0 && self.stands_under(lut, radius, to);
            return if strikes { Some(radius) } else { widest };
        }
        let (ux, uy) = (dx / run, dy / run);
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        // The half extent of the wood square along the line and across it.
        let half = wood_half_side(cs) * (ux.abs() + uy.abs()) + margin;
        // The least lateral distance so far.
        let mut nearest = radius - widest.unwrap_or(0.0);
        // No cutter surface of the piece lies under this height.
        let floor = from.z.min(to.z) + CONTACT_TOLERANCE_MM;
        let reach = radius + half;
        let Some((col_lo, col_hi, row_lo, row_hi)) = clamped_cell_bbox(
            ((from.x.min(to.x) - reach - grid.origin_u) / cs).floor() as isize,
            ((from.x.max(to.x) + reach - grid.origin_u) / cs).ceil() as isize,
            ((from.y.min(to.y) - reach - grid.origin_v) / cs).floor() as isize,
            ((from.y.max(to.y) + reach - grid.origin_v) / cs).ceil() as isize,
            grid.cols,
            grid.rows,
        ) else {
            return widest;
        };
        for row in row_lo..=row_hi {
            if nearest <= 0.0 {
                break;
            }
            let v = grid.origin_v + row as f64 * cs - from.y;
            let u_of = |col: usize| grid.origin_u + col as f64 * cs - from.x;
            // The columns of this row whose square can touch the swept front
            // half, within `nearest` of the line.
            let side = nearest + half;
            let Some((u0, u1)) = solve(
                ux,
                uy * v,
                (-half, run + reach),
                (u_of(col_lo), u_of(col_hi)),
            )
            .and_then(|range| solve(-uy, ux * v, (-side, side), range)) else {
                continue;
            };
            let first = ((u0 - u_of(0)) / cs).floor().max(col_lo as f64) as usize;
            let last = (((u1 - u_of(0)) / cs).ceil().max(0.0) as usize).min(col_hi);
            for col in first..=last {
                let top = f64::from(grid.conservative_top_at(row, col));
                if top <= floor {
                    continue;
                }
                let u = u_of(col);
                let along = ux * u + uy * v;
                let y = ((ux * v - uy * u).abs() - half).max(0.0);
                if y >= nearest || along + half <= 0.0 {
                    continue;
                }
                let y_sq = y * y;
                let ahead = (lut.radius_sq() - y_sq).max(0.0).sqrt();
                if along - half >= run + ahead {
                    continue;
                }
                // The tool centre passes from `near` to `far` while the front
                // half touches the square. The tip is lowest at one of them.
                let near = (along - half - ahead).clamp(0.0, run);
                let far = (along + half).clamp(0.0, run);
                let tip = from.z + dz * (if dz < 0.0 { far } else { near }) / run;
                let Some(h) = lut.height_at_dist_sq(y_sq) else {
                    continue;
                };
                if top > tip + h + CONTACT_TOLERANCE_MM {
                    nearest = y;
                }
            }
        }
        (nearest < radius).then_some(radius - nearest)
    }

    /// Does wood stand over the cutter surface anywhere under a tool with
    /// its tip at `tip`? The cell rule of [`Self::front_width_mm`].
    fn stands_under(&self, lut: &RadialProfileLUT, radius: f64, tip: P3) -> bool {
        let grid = &self.z_grid;
        let cs = grid.cell_size;
        let half = wood_half_side(cs);
        let reach = radius + half;
        let Some((col_lo, col_hi, row_lo, row_hi)) = clamped_cell_bbox(
            ((tip.x - reach - grid.origin_u) / cs).floor() as isize,
            ((tip.x + reach - grid.origin_u) / cs).ceil() as isize,
            ((tip.y - reach - grid.origin_v) / cs).floor() as isize,
            ((tip.y + reach - grid.origin_v) / cs).ceil() as isize,
            grid.cols,
            grid.rows,
        ) else {
            return false;
        };
        (row_lo..=row_hi).any(|row| {
            let v = ((grid.origin_v + row as f64 * cs - tip.y).abs() - half).max(0.0);
            (col_lo..=col_hi).any(|col| {
                let u = ((grid.origin_u + col as f64 * cs - tip.x).abs() - half).max(0.0);
                let d_sq = u * u + v * v;
                d_sq < lut.radius_sq()
                    && lut.height_at_dist_sq(d_sq).is_some_and(|h| {
                        let top = f64::from(grid.conservative_top_at(row, col));
                        top > tip.z + h + CONTACT_TOLERANCE_MM
                    })
            })
        })
    }
}
