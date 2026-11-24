//! The regions a 3D Rough leaves to a rest pass (integration step 7.5,
//! design §3.1 part H; research D44, D48). Geometry only: a strategy that
//! records the pieces it leaves (`ClearZLevelContext::left_pieces`, today
//! Geodesic Adaptive) hands them here, and the result is the op's
//! `Produced::rest_regions`.

use crate::geo::{P2, point_to_segment_distance};
use crate::geometry::grid2::{Grid2, row_major_index, row_major_rc};
use crate::geometry::region_mask::region_polygons_from_mask_uncapped;
use crate::polygon::Polygon2;
#[cfg(test)]
use crate::polygon::offset_polygon;
use crate::util::steps::steps;

/// D50: the top Z of the slab a level cuts: the next level above `z` in
/// `levels`, or `level_top` (the level anchor) for the first level. A
/// level cuts the stock from its own Z up to the level above it, so a
/// piece left at `z` leaves the stock up to this top.
pub(super) fn slab_top_z(z: f64, level_top: f64, levels: &[f64]) -> f64 {
    levels
        .iter()
        .copied()
        .filter(|&level| level > z)
        .fold(level_top, f64::min)
}

/// D44: the XY regions a run left to the rest pass: the union over the
/// levels of the pieces it left, grown by `grow` (one planner cell: a
/// piece is a raster outline of the planner's region cells and can lie up
/// to one cell inside the true region). `None` when the run left no piece.
///
/// D48 (G-RESTFRAME): the result is in tool-centre space, inside
/// `centre_boundary` (the run's own containment polygons,
/// `Adaptive3dGeometry::centre_boundary`; empty: no boundary). A piece is
/// a region outline that the 2D planner insets by the tool radius again,
/// and at a boundary the outer-band clip keeps the cells a disc reaches
/// (`outer_band::boundary_reach`), so the piece reaches the boundary line
/// itself. The union is clipped to `centre_boundary`, so a consumer that
/// keeps its tool centre inside a region (`Center`, offset 0) keeps a tool
/// no larger than this run's inside the run's machining boundary.
///
/// D50: each piece carries the top Z of the slab it leaves
/// ([`slab_top_z`]). The second value is the highest top of a piece that
/// lies in the clipped regions: no stock that the run left in them is
/// above it.
///
/// Memory 2026-11-23 (option 1): the union, the grow and the clip are
/// done on a grid of cell `grow`, not with polygon booleans. One
/// degenerate set of wanaka pieces sent the boolean engine into a contour
/// walk with no end (`planning/memory_2026-11-23/REPORT.md`). The grid
/// steps are:
/// 1. Keep each cell whose centre a piece holds, or whose centre is
///    nearer than `grow` to a piece edge: the old grown union, read at
///    the cell centres.
/// 2. Keep a cell only where its centre is inside a boundary polygon by
///    [`CONTOUR_REACH_CELLS`] cells or more.
/// 3. Extract the outlines with one marching-squares pass, with no cap on
///    the region count.
///
/// A piece point is at most `cell / sqrt(2)` from the nearest centre of
/// its grid square, and that centre is kept; one more centre of the
/// square beside it is nearer than one cell too, so the contour holds the
/// point. A sliver that holds no cell centre stays for the same reason.
/// Inside, a region edge stands within about half a cell of the edge of
/// the old polygon result. At a boundary the edge stands inside the
/// boundary by 0.29 to 1.29 cells (step 2 and the half cell of the
/// contour), never outside it. The run's own motion does not read this
/// result.
pub(super) fn left_regions(
    pieces: &[(f64, Polygon2)],
    grow: f64,
    centre_boundary: &[Polygon2],
) -> Option<(Vec<Polygon2>, f64)> {
    // The grid cell is the grow: one planner cell (the caller's value).
    // A grid needs a positive finite cell; the caller never passes another.
    if pieces.is_empty() || !grow.is_finite() || grow <= 0.0 {
        return None;
    }
    let cell = grow;
    let lattice = Lattice::over(pieces.iter().map(|(_, p)| p), cell, grow)?;
    let reach = CONTOUR_REACH_CELLS * cell;
    let inside = |i: usize| {
        centre_boundary.is_empty() || {
            let centre = lattice.centre_of(i);
            centre_boundary
                .iter()
                .any(|b| b.contains_point(&centre) && b.distance_to_boundary(&centre) >= reach)
        }
    };
    let mut seen = Grid2::new_fill(lattice.nx, lattice.ny, false);
    let mut keep = Grid2::new_fill(lattice.nx, lattice.ny, false);
    for (_, piece) in pieces {
        lattice.piece_cells(piece, grow, |i| {
            if !seen.at_index_or(i, true) {
                let _ = seen.set_index(i, true);
                let _ = keep.set_index(i, inside(i));
            }
        });
    }
    let out = region_polygons_from_mask_uncapped(
        &keep,
        lattice.origin_x,
        lattice.origin_y,
        cell,
        0.0,
        None,
        // Keep each loop with area: a region of one kept cell, and a hole
        // of one cell that a small keep-out of the boundary leaves.
        f64::MIN_POSITIVE,
    );
    if out.is_empty() {
        return None;
    }
    // D50: a piece is in the regions when a cell that it reaches (a centre
    // in it, or a centre nearer than one cell to its edge) is kept.
    let top = pieces
        .iter()
        .filter(|(_, piece)| {
            let mut holds = false;
            lattice.piece_cells(piece, grow, |i| holds |= keep.at_index_or(i, false));
            holds
        })
        .map(|(top, _)| *top)
        .fold(f64::NEG_INFINITY, f64::max);
    top.is_finite().then_some((out, top))
}

/// The reach of a marching-squares region past its kept cell centres, in
/// cells: each point of the region lies within this distance of a kept
/// centre. In one square of four centres the region is the square less a
/// triangle (legs one half) at each centre that is not kept. The farthest
/// point from the nearest kept centre is on the cut of a square with three
/// kept centres, at the quarter point of the cut: (3/4, 1/4) from the two
/// nearest kept centres, so the reach is sqrt(9/16 + 1/16) = sqrt(10)/4.
/// A centre at this distance or more inside a boundary polygon keeps the
/// disc of this radius, and so its part of the region, inside the polygon.
const CONTOUR_REACH_CELLS: f64 = 0.790_569_415_042_094_8;

/// The grid of [`left_regions`]: cell centres at whole multiples of `cell`
/// (so two runs on the same pieces give the same grid), over the pieces'
/// box padded by the grow plus two cells of air, so that each contour
/// closes inside the grid.
struct Lattice {
    origin_x: f64,
    origin_y: f64,
    cell: f64,
    nx: usize,
    ny: usize,
}

impl Lattice {
    fn over<'a>(
        polygons: impl Iterator<Item = &'a Polygon2>,
        cell: f64,
        grow: f64,
    ) -> Option<Self> {
        let mut bbox = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in polygons.flat_map(|p| p.exterior.iter()) {
            bbox = [
                bbox[0].min(p.x),
                bbox[1].min(p.y),
                bbox[2].max(p.x),
                bbox[3].max(p.y),
            ];
        }
        if !bbox.iter().all(|v| v.is_finite()) {
            return None;
        }
        let pad = (grow / cell).ceil() + 2.0;
        let c0 = (bbox[0] / cell).floor() - pad;
        let r0 = (bbox[1] / cell).floor() - pad;
        let c1 = (bbox[2] / cell).ceil() + pad;
        let r1 = (bbox[3] / cell).ceil() + pad;
        // F195: a checked count of the columns and rows; `None` when the
        // box does not give a grid that a `usize` can count.
        let nx = steps(c1 - c0, 1.0)?.checked_add(1)?;
        let ny = steps(r1 - r0, 1.0)?.checked_add(1)?;
        nx.checked_mul(ny)?;
        Some(Self {
            origin_x: c0 * cell,
            origin_y: r0 * cell,
            cell,
            nx,
            ny,
        })
    }

    fn centre_of(&self, i: usize) -> P2 {
        let (r, c) = row_major_rc(i, self.nx);
        P2::new(
            self.origin_x + c as f64 * self.cell,
            self.origin_y + r as f64 * self.cell,
        )
    }

    /// The cell that holds `p` in grid units (column, row), as floats.
    fn units(&self, p: &P2) -> (f64, f64) {
        (
            (p.x - self.origin_x) / self.cell + 0.5,
            (p.y - self.origin_y) / self.cell + 0.5,
        )
    }

    fn index(&self, col: isize, row: isize) -> Option<usize> {
        if col < 0 || row < 0 || col as usize >= self.nx || row as usize >= self.ny {
            return None;
        }
        Some(row_major_index(row as usize, col as usize, self.nx))
    }

    /// Call `f` with the index of each cell whose centre `piece` holds, and
    /// of each cell whose centre is nearer than `near` to an edge of
    /// `piece` (exterior or hole). A cell can come more than once.
    fn piece_cells(&self, piece: &Polygon2, near: f64, mut f: impl FnMut(usize)) {
        let [x0, y0, x1, y1] = piece.bbox();
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return;
        }
        let (c0, r0) = self.units(&P2::new(x0, y0));
        let (c1, r1) = self.units(&P2::new(x1, y1));
        for row in (r0.floor() as isize)..=(r1.floor() as isize) {
            for col in (c0.floor() as isize)..=(c1.floor() as isize) {
                if let Some(i) = self.index(col, row)
                    && piece.contains_point(&self.centre_of(i))
                {
                    f(i);
                }
            }
        }
        // A centre nearer than `near` to the edge is at most this many
        // cells (by column or row) from a cell that the edge crosses.
        let span = (near / self.cell).ceil() as isize;
        for ring in std::iter::once(&piece.exterior).chain(piece.holes.iter()) {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                self.segment_cells(a, b, &mut |col, row| {
                    for dr in -span..=span {
                        for dc in -span..=span {
                            if let Some(i) = self.index(col + dc, row + dr)
                                && point_to_segment_distance(&self.centre_of(i), a, b) < near
                            {
                                f(i);
                            }
                        }
                    }
                });
            }
        }
    }

    /// Call `f` with the column and row of each cell that the segment
    /// `a`-`b` crosses (the grid walk of Amanatides and Woo, 1987). The walk
    /// takes one step per cell border, so it stops after the column and row
    /// distance of its two end cells.
    fn segment_cells(&self, a: &P2, b: &P2, f: &mut impl FnMut(isize, isize)) {
        let (u0, v0) = self.units(a);
        let (u1, v1) = self.units(b);
        if ![u0, v0, u1, v1].iter().all(|v| v.is_finite()) {
            return;
        }
        let (mut col, mut row) = (u0.floor() as isize, v0.floor() as isize);
        let (col1, row1) = (u1.floor() as isize, v1.floor() as isize);
        let (du, dv) = (u1 - u0, v1 - v0);
        let step_col: isize = if du > 0.0 { 1 } else { -1 };
        let step_row: isize = if dv > 0.0 { 1 } else { -1 };
        let next = |p: f64, i: isize, d: f64| {
            if d > 0.0 {
                ((i + 1) as f64 - p) / d
            } else if d < 0.0 {
                (p - i as f64) / -d
            } else {
                f64::INFINITY
            }
        };
        let mut t_col = next(u0, col, du);
        let mut t_row = next(v0, row, dv);
        let dt_col = if du == 0.0 {
            f64::INFINITY
        } else {
            1.0 / du.abs()
        };
        let dt_row = if dv == 0.0 {
            f64::INFINITY
        } else {
            1.0 / dv.abs()
        };
        let steps = (col1 - col).unsigned_abs() + (row1 - row).unsigned_abs();
        for _ in 0..=steps {
            f(col, row);
            if col == col1 && row == row1 {
                break;
            }
            if t_col < t_row {
                t_col += dt_col;
                col += step_col;
            } else {
                t_row += dt_row;
                row += step_row;
            }
        }
    }
}

/// The polygon form of [`left_regions`] before the grid (D44, D48, D50),
/// kept as the reference of the test that the grid form stays within one
/// cell of it. Never call it on the degenerate piece set outside a cap on
/// memory.
#[cfg(test)]
fn left_regions_polygon_reference(
    pieces: &[(f64, Polygon2)],
    grow: f64,
    centre_boundary: &[Polygon2],
) -> Option<(Vec<Polygon2>, f64)> {
    let all: Vec<Polygon2> = pieces.iter().map(|(_, p)| p.clone()).collect();
    let union = Polygon2::union_all(&all);
    let grown: Vec<Polygon2> = union
        .iter()
        .flat_map(|p| offset_polygon(p, -grow.max(0.0)))
        .collect();
    let out = if grown.is_empty() {
        union
    } else {
        Polygon2::union_all(&grown)
    };
    let out = if centre_boundary.is_empty() {
        out
    } else {
        let boundary = Polygon2::union_all(centre_boundary);
        let clipped: Vec<Polygon2> = out
            .iter()
            .flat_map(|region| boundary.iter().flat_map(|b| region.intersection(b)))
            .collect();
        Polygon2::union_all(&clipped)
    };
    if out.is_empty() {
        return None;
    }
    let top = pieces
        .iter()
        .filter(|(_, piece)| {
            out.iter()
                .any(|region| !region.intersection(piece).is_empty())
        })
        .map(|(top, _)| *top)
        .fold(f64::NEG_INFINITY, f64::max);
    top.is_finite().then_some((out, top))
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    const CELL: f64 = 0.5;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon2 {
        Polygon2::rectangle(x0, y0, x1, y1)
    }

    fn holds(regions: &[Polygon2], p: P2) -> bool {
        regions.iter().any(|r| r.contains_point(&p))
    }

    /// The largest distance from a vertex of `a` to the outlines of `b`.
    fn reach(a: &[Polygon2], b: &[Polygon2]) -> f64 {
        a.iter()
            .flat_map(|p| p.exterior.iter().chain(p.holes.iter().flatten()))
            .map(|v| {
                b.iter()
                    .map(|q| q.distance_to_boundary(v))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn the_contour_reach_is_sqrt_10_over_4_memory_2026_11_23() {
        assert!((CONTOUR_REACH_CELLS - 10.0_f64.sqrt() / 4.0).abs() < 1e-15);
    }

    /// The degenerate piece set: two pieces with a shared collinear edge, a
    /// piece that touches them at one corner, a sliver narrower than one
    /// tenth of a cell that holds no cell centre, a ring with repeated and
    /// collinear points, a spike of zero area, and one piece twice. The
    /// grid form returns in a bounded number of steps by construction; the
    /// test holds the size of the result to the grid, keeps the sliver,
    /// and keeps every region inside the boundary.
    #[test]
    fn a_degenerate_piece_set_gives_bounded_regions_memory_2026_11_23() {
        let sliver = Polygon2::new(vec![
            P2::new(20.03, -5.0),
            P2::new(20.07, -5.0),
            P2::new(20.07, 5.0),
            P2::new(20.03, 5.0),
        ]);
        let collinear = Polygon2::new(vec![
            P2::new(-10.0, -10.0),
            P2::new(-8.0, -10.0),
            P2::new(-8.0, -10.0),
            P2::new(-6.0, -10.0),
            P2::new(-4.0, -10.0),
            P2::new(-4.0, -6.0),
            P2::new(-10.0, -6.0),
            P2::new(-10.0, -8.0),
        ]);
        let spike = Polygon2::new(vec![
            P2::new(0.0, 12.0),
            P2::new(6.0, 12.0),
            P2::new(0.0, 12.0),
        ]);
        let pieces = vec![
            (5.0, rect(0.0, 0.0, 5.0, 5.0)),
            (6.0, rect(5.0, 0.0, 10.0, 5.0)),
            (4.0, rect(10.0, 5.0, 12.0, 7.0)),
            (4.0, rect(10.0, 5.0, 12.0, 7.0)),
            (7.0, sliver),
            (3.0, collinear),
            (2.0, spike),
        ];
        let boundary = vec![rect(-30.0, -30.0, 30.0, 30.0)];
        let (regions, top) =
            left_regions(&pieces, CELL, &boundary).expect("the pieces leave regions");
        // The box of the pieces is 30 x 22 mm; the grid adds a pad of
        // three cells on each side.
        let cells = (30.0 / CELL + 8.0) * (22.0 / CELL + 8.0);
        let vertices: usize = regions
            .iter()
            .map(|r| r.exterior.len() + r.holes.iter().map(Vec::len).sum::<usize>())
            .sum();
        assert!(
            (vertices as f64) <= 4.0 * cells,
            "{vertices} vertices on a grid of {cells} cells"
        );
        assert!(holds(&regions, P2::new(20.05, 0.0)), "the sliver is lost");
        assert!(holds(&regions, P2::new(3.0, 12.0)), "the spike is lost");
        assert!(
            holds(&regions, P2::new(11.0, 6.0)),
            "the touching piece is lost"
        );
        assert!((top - 7.0).abs() < 1e-12, "top {top}");
        for v in regions.iter().flat_map(|r| r.exterior.iter()) {
            assert!(
                boundary[0].contains_point(v),
                "{v:?} is outside the boundary"
            );
        }
    }

    /// A normal case: overlapping pieces, an L, a piece with a hole, a
    /// diamond, and a piece that the boundary cuts. `shift` moves the
    /// pieces and the boundary off the grid lattice.
    fn normal_case(shift: f64) -> (Vec<(f64, Polygon2)>, Vec<Polygon2>) {
        let mv = |p: Polygon2| {
            let ring = |r: &[P2]| -> Vec<P2> {
                r.iter()
                    .map(|v| P2::new(v.x + shift, v.y + 0.6 * shift))
                    .collect()
            };
            let mut out = Polygon2::new(ring(&p.exterior));
            out.holes = p.holes.iter().map(|h| ring(h)).collect();
            out
        };
        let mut ring = rect(-20.0, -20.0, -8.0, -8.0);
        ring.holes.push(
            rect(-16.0, -16.0, -12.0, -12.0)
                .exterior
                .into_iter()
                .rev()
                .collect(),
        );
        let ell = Polygon2::new(vec![
            P2::new(10.0, -20.0),
            P2::new(20.0, -20.0),
            P2::new(20.0, -15.0),
            P2::new(15.0, -15.0),
            P2::new(15.0, -5.0),
            P2::new(10.0, -5.0),
        ]);
        let diamond = Polygon2::new(vec![
            P2::new(0.0, 10.0),
            P2::new(6.0, 16.0),
            P2::new(0.0, 22.0),
            P2::new(-6.0, 16.0),
        ]);
        let pieces = vec![
            (5.0, mv(rect(0.0, 0.0, 8.0, 6.0))),
            (6.0, mv(rect(4.0, 3.0, 12.0, 9.0))),
            (4.0, mv(ring)),
            (3.0, mv(ell)),
            (2.0, mv(diamond)),
            (9.0, mv(rect(25.0, 0.0, 40.0, 4.0))),
        ];
        (pieces, vec![mv(rect(-30.0, -30.0, 30.0, 30.0))])
    }

    /// The grid form against the polygon form, on the lattice and off it.
    /// A grid vertex stands within one cell of the polygon outline. A
    /// polygon vertex stands within one cell of the grid outline inside,
    /// and within `CONTOUR_REACH_CELLS + 1/2` cells (1.29) at the
    /// boundary, where the grid region stands back from the line. The top
    /// is the same, and no grid vertex is past the boundary.
    #[test]
    fn the_grid_regions_match_the_polygon_regions_within_a_cell_memory_2026_11_23() {
        for shift in [0.0, 0.173] {
            let (pieces, boundary) = normal_case(shift);
            let (grid, grid_top) = left_regions(&pieces, CELL, &boundary).expect("grid regions");
            let (poly, poly_top) =
                left_regions_polygon_reference(&pieces, CELL, &boundary).expect("polygon regions");
            assert_eq!(grid.len(), poly.len(), "shift {shift}: {grid:?}\n{poly:?}");
            assert!((grid_top - poly_top).abs() < 1e-12);
            let out = reach(&grid, &poly);
            let back = reach(&poly, &grid);
            assert!(
                out <= CELL + 1e-9,
                "shift {shift}: a grid vertex {out} mm from the polygon form"
            );
            assert!(
                back <= (CONTOUR_REACH_CELLS + 0.5) * CELL + 1e-9,
                "shift {shift}: a polygon vertex {back} mm from the grid form"
            );
            let hole = P2::new(-14.0 + shift, -14.0 + 0.6 * shift);
            assert_eq!(holds(&grid, hole), holds(&poly, hole), "shift {shift}");
            for v in grid.iter().flat_map(|r| r.exterior.iter()) {
                assert!(
                    boundary[0].contains_point(v),
                    "shift {shift}: {v:?} is outside the boundary"
                );
            }
        }
    }

    /// A keep-out of the boundary smaller than one cell, inside a piece:
    /// the grid drops the cell centres near it, and the hole of one cell
    /// that this leaves stays a hole (the extraction keeps a loop of half
    /// a cell² of area). No region holds the keep-out.
    #[test]
    fn a_keep_out_smaller_than_a_cell_stays_out_of_the_regions_memory_2026_11_23() {
        let pieces = vec![(5.0, rect(-10.0, -10.0, 10.0, 10.0))];
        let mut boundary = rect(-30.0, -30.0, 30.0, 30.0);
        let keep_out = rect(0.12, 0.13, 0.22, 0.23);
        boundary
            .holes
            .push(keep_out.exterior.iter().rev().copied().collect());
        let (regions, _) =
            left_regions(&pieces, CELL, &[boundary]).expect("the piece leaves a region");
        for p in &keep_out.exterior {
            assert!(!holds(&regions, *p), "a region holds the keep-out at {p:?}");
        }
        assert!(holds(&regions, P2::new(5.0, 5.0)));
    }
}
