//! Marching squares contour extraction for waterline operations.
//!
//! Converts overlapping X-fiber and Y-fiber blocked intervals into a boolean
//! grid, then uses marching squares to extract topologically correct closed
//! contour loops. Contour points are placed at exact interval boundary positions,
//! not approximated to grid cell centers.
//!
//! This replaces the nearest-neighbor chaining approach which produces
//! crossed contours and wrong loop topology on complex surfaces.
//!
//! Advantages over nearest-neighbor:
//! - Topologically correct (no crossed contours)
//! - Correct loop count (nested contours, multiple disconnected loops)
//! - Deterministic (no proximity heuristic)
//! - O(N) contour extraction (vs O(N²) nearest-neighbor)
//!
//! Cell classification, saddle resolution, and segment chaining are shared
//! with `boundary::model_silhouette` via the `marching_squares` module —
//! see that module's doc for the corner/edge convention and the saddle
//! tie-break used by both marching-squares variants in this file.

use crate::geo::{P2, P3};
use crate::geometry::fiber::Fiber;
use crate::geometry::marching_squares::{self, ORIENTED_CASES, cell_case, cell_segments};

/// Build a boolean grid from fiber intervals and extract contour loops
/// using marching squares.
///
/// Each cell (row, col) in the grid is "inside" if:
/// - The X-fiber at row `row` is blocked at the X-coordinate of Y-fiber `col`, AND
/// - The Y-fiber at column `col` is blocked at the Y-coordinate of X-fiber `row`.
///
/// Returns closed contour loops as sequences of 3D points.
///
/// The direction convention (WATERLINE_DIRECTION_DESIGN 2.1): every ring
/// runs with the material (the blocked nodes) on its right. Thus a boss
/// ring is clockwise and a hole ring counter-clockwise. A ring starts at
/// `p1` of its first segment in row-major cell order ([`chain_oriented`]).
pub fn weave_contours(x_fibers: &[Fiber], y_fibers: &[Fiber], z: f64) -> Vec<Vec<P3>> {
    if x_fibers.is_empty() || y_fibers.is_empty() {
        return Vec::new();
    }

    // Quick check: any intervals at all?
    let x_has = x_fibers.iter().any(|f| !f.intervals().is_empty());
    let y_has = y_fibers.iter().any(|f| !f.intervals().is_empty());
    if !x_has || !y_has {
        return Vec::new();
    }

    let n_rows = x_fibers.len();
    let n_cols = y_fibers.len();

    // Build the boolean grid
    // grid[row][col] = true means "inside" (cutter blocked here)
    let grid = build_boolean_grid(x_fibers, y_fibers);

    // Run marching squares to extract contour segments (2D — Z is constant
    // for a single weave_contours call, so it's carried separately rather
    // than through the shared chainer).
    let segments = fiber_marching_squares(&grid, n_rows, n_cols, x_fibers, y_fibers);

    // Chain segments into closed 2D loops, then attach the constant Z.
    chain_oriented(&segments)
        .into_iter()
        .map(|loop2d| loop2d.into_iter().map(|p| P3::new(p.x, p.y, z)).collect())
        .collect()
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Build a 2D boolean grid from fiber intervals.
fn build_boolean_grid(x_fibers: &[Fiber], y_fibers: &[Fiber]) -> Vec<Vec<bool>> {
    let n_rows = x_fibers.len();
    let n_cols = y_fibers.len();

    let mut grid = vec![vec![false; n_cols]; n_rows];

    for (row, x_fiber) in x_fibers.iter().enumerate() {
        for (col, y_fiber) in y_fibers.iter().enumerate() {
            // X-coordinate of Y-fiber, in X-fiber's parameter space
            let y_fiber_x = y_fiber.p1.x;
            let x_t = x_fiber.tval(&P3::new(y_fiber_x, x_fiber.p1.y, x_fiber.p1.z));

            // Y-coordinate of X-fiber, in Y-fiber's parameter space
            let x_fiber_y = x_fiber.p1.y;
            let y_t = y_fiber.tval(&P3::new(y_fiber.p1.x, x_fiber_y, y_fiber.p1.z));

            // Cell is inside if both fibers are blocked at this intersection
            let x_blocked = x_fiber.is_blocked(x_t);
            let y_blocked = y_fiber.is_blocked(y_t);

            grid[row][col] = x_blocked && y_blocked;
        }
    }

    grid
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Run marching squares on the boolean grid.
/// Returns 2D line segments at boundaries between inside/outside cells (Z is
/// constant across a single weave and is reattached by the caller). Each
/// segment comes from `ORIENTED_CASES`: the blocked side lies on its right.
///
/// Grid orientation: cell `(r, c)` has corners `bl = grid[r][c]`,
/// `br = grid[r][c+1]`, `tr = grid[r+1][c+1]`, `tl = grid[r+1][c]` — i.e.
/// increasing row index moves away from the grid origin ("up"). This is the
/// same local frame `marching_squares::cell_case` expects, so no adapter is
/// needed here (see that module's doc for why the *other* marching-squares
/// entry point in this file, `ms_bool_segments`, indexes rows the opposite
/// way and still agrees). The lattice edges of cell `(r, c)`: LEFT =
/// `Vertical { r, c }`, RIGHT = `Vertical { r, c + 1 }`, BOTTOM =
/// `Horizontal { r, c }`, TOP = `Horizontal { r + 1, c }`.
fn fiber_marching_squares(
    grid: &[Vec<bool>],
    n_rows: usize,
    n_cols: usize,
    x_fibers: &[Fiber],
    y_fibers: &[Fiber],
) -> Vec<OrientedSegment> {
    let mut segments = Vec::new();

    // Marching squares operates on cells between grid vertices.
    // Grid vertex (row, col) maps to the intersection of x_fiber[row] and y_fiber[col].
    for r in 0..n_rows.saturating_sub(1) {
        for c in 0..n_cols.saturating_sub(1) {
            // The 4 corners of this cell (in CCW order from bottom-left)
            let bl = grid[r][c]; // bottom-left
            let br = grid[r][c + 1]; // bottom-right
            let tr = grid[r + 1][c + 1]; // top-right
            let tl = grid[r + 1][c]; // top-left

            let case = cell_case(bl, br, tr, tl);
            let pairs = &ORIENTED_CASES[case as usize];
            if pairs[0].is_none() {
                continue;
            }

            // Edge midpoints (exact positions from fiber geometry).
            // Left = bl-tl, Bottom = bl-br, Right = br-tr, Top = tl-tr.
            let bottom = edge_point_x(x_fibers, y_fibers, r, c, c + 1);
            let right = edge_point_y(x_fibers, y_fibers, c + 1, r, r + 1);
            let top = edge_point_x(x_fibers, y_fibers, r + 1, c, c + 1);
            let left = edge_point_y(x_fibers, y_fibers, c, r, r + 1);
            let pts = [left, bottom, right, top];
            let edges = [
                LatticeEdge::Vertical { row: r, col: c },
                LatticeEdge::Horizontal { row: r, col: c },
                LatticeEdge::Vertical { row: r, col: c + 1 },
                LatticeEdge::Horizontal { row: r + 1, col: c },
            ];

            for &(a, b) in pairs.iter().flatten() {
                segments.push(OrientedSegment {
                    from: edges[a as usize],
                    to: edges[b as usize],
                    p1: pts[a as usize],
                    p2: pts[b as usize],
                });
            }
        }
    }

    segments
}

/// One lattice edge: `Horizontal { row, col }` joins node (row, col) and
/// (row, col + 1); `Vertical { row, col }` joins (row, col) and (row + 1, col).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum LatticeEdge {
    Horizontal { row: usize, col: usize },
    Vertical { row: usize, col: usize },
}

/// One oriented weave segment with the lattice edges of its two ends: the
/// segment runs from the crossing point `p1` on edge `from` to the crossing
/// point `p2` on edge `to`, with the blocked side on its right.
#[derive(Clone, Copy, Debug)]
struct OrientedSegment {
    from: LatticeEdge,
    to: LatticeEdge,
    p1: P2,
    p2: P2,
}

/// Chain oriented segments by topology. On a bool grid each crossed edge
/// holds one crossing point, one segment that ends on it and one that
/// starts on it, so the successor of a segment is the ONE segment whose
/// `from` is its `to`. No eps, no float hash. Rings come out in the push
/// order of their first segment and start at its `p1` (the ring-start
/// rule: `p1` of the first segment in row-major cell order). Then each
/// point bit-equal to the point before it goes (and a last point bit-equal
/// to the first). A ring of fewer than three points goes.
///
/// A chain whose successor is missing (an edge on the grid border; the pad
/// of `waterline_contours_with_cancel` makes this unreachable) stays open:
/// `debug_assert!` plus the open chain, started at its segment with no
/// predecessor.
#[expect(
    clippy::indexing_slicing,
    reason = "segment indices come from the segment list itself"
)]
fn chain_oriented(segments: &[OrientedSegment]) -> Vec<Vec<P2>> {
    let n = segments.len();
    // The successor and the predecessor index of each lattice edge, by a
    // binary search in two sorted lists.
    let mut by_from: Vec<(LatticeEdge, usize)> = segments
        .iter()
        .enumerate()
        .map(|(i, s)| (s.from, i))
        .collect();
    let mut by_to: Vec<(LatticeEdge, usize)> = segments
        .iter()
        .enumerate()
        .map(|(i, s)| (s.to, i))
        .collect();
    by_from.sort_unstable();
    by_to.sort_unstable();
    debug_assert!(
        by_from.windows(2).all(|w| w[0].0 != w[1].0),
        "two weave segments start on one lattice edge"
    );
    let find = |list: &[(LatticeEdge, usize)], edge: LatticeEdge| -> Option<usize> {
        list.binary_search_by(|probe| probe.0.cmp(&edge))
            .ok()
            .map(|k| list[k].1)
    };
    let successor = |i: usize| find(&by_from, segments[i].to);
    let predecessor = |i: usize| find(&by_to, segments[i].from);

    let mut used = vec![false; n];
    let mut loops: Vec<Vec<P2>> = Vec::new();
    for start in 0..n {
        if used[start] {
            continue;
        }
        // A ring starts at `start`. An open chain starts at its segment with
        // no predecessor.
        let mut head = start;
        let mut steps = 0;
        loop {
            match predecessor(head) {
                // The walk back meets `start` again: a ring.
                Some(prev) if prev == start => {
                    head = start;
                    break;
                }
                Some(prev) if !used[prev] && steps <= n => {
                    head = prev;
                    steps += 1;
                }
                Some(_) | None => break,
            }
        }
        let mut chain = Vec::new();
        let mut cur = head;
        loop {
            used[cur] = true;
            chain.push(segments[cur].p1);
            match successor(cur) {
                Some(next) if next == head => break,
                Some(next) if !used[next] => cur = next,
                Some(_) | None => {
                    debug_assert!(false, "a weave chain is open at {:?}", segments[cur].p2);
                    chain.push(segments[cur].p2);
                    break;
                }
            }
        }
        let mut ring: Vec<P2> = Vec::with_capacity(chain.len());
        for p in chain {
            if ring.last().is_none_or(|q: &P2| !bit_equal(*q, p)) {
                ring.push(p);
            }
        }
        while ring.len() > 1 && bit_equal(ring[0], ring[ring.len() - 1]) {
            ring.pop();
        }
        if ring.len() >= 3 {
            loops.push(ring);
        }
    }
    loops
}

/// True when two points have the same bits in X and in Y.
fn bit_equal(a: P2, b: P2) -> bool {
    a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits()
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Compute a point on a horizontal cell edge (between two columns at the same row).
/// The point lies at the X-coordinate where the X-fiber's interval boundary crosses.
fn edge_point_x(
    x_fibers: &[Fiber],
    y_fibers: &[Fiber],
    row: usize,
    col_a: usize,
    col_b: usize,
) -> P2 {
    let x_fiber = &x_fibers[row];
    let xa = y_fibers[col_a].p1.x;
    let xb = y_fibers[col_b].p1.x;

    // Find the exact X where the interval boundary lies between xa and xb
    // by checking interval endpoints
    let y = x_fiber.p1.y;
    let boundary_x = find_interval_boundary_x(x_fiber, xa, xb);

    P2::new(boundary_x, y)
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Compute a point on a vertical cell edge (between two rows at the same column).
fn edge_point_y(
    x_fibers: &[Fiber],
    y_fibers: &[Fiber],
    col: usize,
    row_a: usize,
    row_b: usize,
) -> P2 {
    let y_fiber = &y_fibers[col];
    let ya = x_fibers[row_a].p1.y;
    let yb = x_fibers[row_b].p1.y;

    let x = y_fiber.p1.x;
    let boundary_y = find_interval_boundary_y(y_fiber, ya, yb);

    P2::new(x, boundary_y)
}

/// Find the exact X-coordinate where an interval boundary lies between xa and xb.
fn find_interval_boundary_x(fiber: &Fiber, xa: f64, xb: f64) -> f64 {
    let (x_min, x_max) = if xa < xb { (xa, xb) } else { (xb, xa) };

    // Check each interval endpoint
    for interval in fiber.intervals() {
        let p_lower = fiber.point(interval.lower);
        let p_upper = fiber.point(interval.upper);

        if p_lower.x >= x_min - 1e-10 && p_lower.x <= x_max + 1e-10 {
            return p_lower.x;
        }
        if p_upper.x >= x_min - 1e-10 && p_upper.x <= x_max + 1e-10 {
            return p_upper.x;
        }
    }

    // Fallback: midpoint
    (xa + xb) * 0.5
}

/// Find the exact Y-coordinate where an interval boundary lies between ya and yb.
fn find_interval_boundary_y(fiber: &Fiber, ya: f64, yb: f64) -> f64 {
    let (y_min, y_max) = if ya < yb { (ya, yb) } else { (yb, ya) };

    for interval in fiber.intervals() {
        let p_lower = fiber.point(interval.lower);
        let p_upper = fiber.point(interval.upper);

        if p_lower.y >= y_min - 1e-10 && p_lower.y <= y_max + 1e-10 {
            return p_lower.y;
        }
        if p_upper.y >= y_min - 1e-10 && p_upper.y <= y_max + 1e-10 {
            return p_upper.y;
        }
    }

    (ya + yb) * 0.5
}

// ---------------------------------------------------------------------------
// Standalone marching squares for boolean grids (2D, no fiber dependency)
// ---------------------------------------------------------------------------

/// Extract 2D contour loops from a boolean grid using marching squares.
///
/// Each cell in `grid` is `true` (material) or `false` (air).
/// The grid is row-major with `rows` rows and `cols` columns
/// (i.e. `grid.len() == rows * cols`).
///
/// Returns closed contour loops as `Vec<Vec<P2>>`.
/// Contour points lie on cell edges (midpoints between material/air cells).
pub fn marching_squares_bool_grid(
    grid: &[bool],
    rows: usize,
    cols: usize,
    origin_x: f64,
    origin_y: f64,
    cell_size: f64,
) -> Vec<Vec<P2>> {
    if rows < 2 || cols < 2 || grid.len() != rows * cols {
        return Vec::new();
    }

    let segments = ms_bool_segments(grid, rows, cols, origin_x, origin_y, cell_size);
    marching_squares::chain_segments(&segments)
}

/// Build marching-squares segments from a flat boolean grid.
///
/// Grid orientation: cell `(r, c)` has corners `tl = grid[r*cols+c]`,
/// `tr = grid[r*cols+c+1]`, `br = grid[(r+1)*cols+c+1]`, `bl = grid[(r+1)*cols+c]`
/// — i.e. increasing row index moves the OPPOSITE way from `fiber_marching_squares`
/// above (image/raster convention rather than "row increases up"). That's
/// just a labeling choice at this call site: the corners are still fed into
/// `cell_case`/`cell_segments` as `(bl, br, tr, tl)`, and the edge-midpoint
/// array below (`[left, bottom, right, top]`) already lines up with those
/// local labels (Left = bl-tl, Bottom = bl-br, Right = br-tr, Top = tl-tr),
/// so no further adapter is needed. See `marching_squares`'s module doc.
#[expect(
    clippy::indexing_slicing,
    reason = "row/col bounded by loop ranges checked above"
)]
fn ms_bool_segments(
    grid: &[bool],
    rows: usize,
    cols: usize,
    origin_x: f64,
    origin_y: f64,
    cell_size: f64,
) -> Vec<(P2, P2)> {
    let mut segments = Vec::new();

    // Marching squares iterates over (rows-1) x (cols-1) cells.
    // Cell (r, c) has corners at grid positions:
    //   top-left  = (r, c)       top-right = (r, c+1)
    //   bot-left  = (r+1, c)     bot-right = (r+1, c+1)
    for r in 0..rows - 1 {
        for c in 0..cols - 1 {
            // SAFETY: r+1 < rows, c+1 < cols guaranteed by loop bounds
            let tl = grid[r * cols + c];
            let tr = grid[r * cols + (c + 1)];
            let br = grid[(r + 1) * cols + (c + 1)];
            let bl = grid[(r + 1) * cols + c];

            let case = cell_case(bl, br, tr, tl);
            let edges = cell_segments(case);
            if edges.is_empty() {
                continue;
            }

            // Precompute the 4 edge midpoints in world coordinates.
            //
            // Edge 0 (left):   midpoint between (r, c) and (r+1, c)
            //   x = origin_x + c * cell_size
            //   y = origin_y + (r as f64 + 0.5) * cell_size
            //
            // Edge 1 (bottom): midpoint between (r+1, c) and (r+1, c+1)
            //   x = origin_x + (c as f64 + 0.5) * cell_size
            //   y = origin_y + (r + 1) as f64 * cell_size
            //
            // Edge 2 (right):  midpoint between (r, c+1) and (r+1, c+1)
            //   x = origin_x + (c + 1) as f64 * cell_size
            //   y = origin_y + (r as f64 + 0.5) * cell_size
            //
            // Edge 3 (top):    midpoint between (r, c) and (r, c+1)
            //   x = origin_x + (c as f64 + 0.5) * cell_size
            //   y = origin_y + r as f64 * cell_size

            let rf = r as f64;
            let cf = c as f64;

            let edge_pts = [
                P2::new(origin_x + cf * cell_size, origin_y + (rf + 0.5) * cell_size), // 0: left
                P2::new(
                    origin_x + (cf + 0.5) * cell_size,
                    origin_y + (rf + 1.0) * cell_size,
                ), // 1: bottom
                P2::new(
                    origin_x + (cf + 1.0) * cell_size,
                    origin_y + (rf + 0.5) * cell_size,
                ), // 2: right
                P2::new(origin_x + (cf + 0.5) * cell_size, origin_y + rf * cell_size), // 3: top
            ];

            for &(a, b) in edges {
                // SAFETY: a, b are 0..3 from the lookup table
                segments.push((edge_pts[a as usize], edge_pts[b as usize]));
            }
        }
    }

    segments
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geometry::fiber::{Fiber, Interval};

    /// The X and Y fibers of a node grid with spacing 1 and the origin at
    /// node (0, 0). `rows[r]` is the node row at y = r; `#` is a blocked
    /// node. A blocked run of nodes gets one interval that reaches
    /// `0.25` past each end node. The border nodes must be free.
    fn fibers_of(rows: &[&str]) -> (Vec<Fiber>, Vec<Fiber>) {
        let grid: Vec<Vec<bool>> = rows
            .iter()
            .map(|row| row.chars().map(|ch| ch == '#').collect())
            .collect();
        let (n_rows, n_cols) = (grid.len(), grid[0].len());
        let x_max = (n_cols - 1) as f64;
        let y_max = (n_rows - 1) as f64;
        // The blocked runs of one line of nodes, as (first, last) indices.
        let runs = |line: Vec<bool>| -> Vec<(usize, usize)> {
            let mut out = Vec::new();
            let mut start = None;
            for (i, &b) in line.iter().chain(std::iter::once(&false)).enumerate() {
                match (b, start) {
                    (true, None) => start = Some(i),
                    (false, Some(s)) => {
                        out.push((s, i - 1));
                        start = None;
                    }
                    (true, Some(_)) | (false, None) => {}
                }
            }
            out
        };
        let x_fibers = (0..n_rows)
            .map(|r| {
                let mut f = Fiber::new_x(r as f64, 0.0, 0.0, x_max);
                for (a, b) in runs(grid[r].clone()) {
                    f.add_interval(Interval::new(
                        (a as f64 - 0.25) / x_max,
                        (b as f64 + 0.25) / x_max,
                    ));
                }
                f
            })
            .collect();
        let y_fibers = (0..n_cols)
            .map(|c| {
                let mut f = Fiber::new_y(c as f64, 0.0, 0.0, y_max);
                for (a, b) in runs(grid.iter().map(|row| row[c]).collect()) {
                    f.add_interval(Interval::new(
                        (a as f64 - 0.25) / y_max,
                        (b as f64 + 0.25) / y_max,
                    ));
                }
                f
            })
            .collect();
        (x_fibers, y_fibers)
    }

    /// The signed area of a ring in XY (positive: counter-clockwise).
    fn signed_area(ring: &[P3]) -> f64 {
        let n = ring.len();
        (0..n)
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>()
            * 0.5
    }

    /// The ring as bits, with each point by `to_bits`.
    fn ring_bits(ring: &[P2]) -> Vec<(u64, u64)> {
        ring.iter()
            .map(|p| (p.x.to_bits(), p.y.to_bits()))
            .collect()
    }

    /// True when `b` is `a` turned by some shift (a cyclic rotation).
    fn cyclic_equal(a: &[(u64, u64)], b: &[(u64, u64)]) -> bool {
        a.len() == b.len()
            && (0..a.len().max(1)).any(|k| a.iter().cycle().skip(k).take(a.len()).eq(b.iter()))
    }

    /// WATERLINE_DIRECTION_DESIGN 6.1 on synthetic grids: the oriented weave
    /// has the undirected segment multiset of the unoriented weave
    /// (`MS_CASES`, `chain_segments`), and each old ring comes back equal
    /// (a boss ring, with the same start) or reversed (a hole ring).
    #[test]
    fn the_oriented_weave_keeps_the_segments_of_the_unoriented_weave() {
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        let (mut kept, mut reversed) = (0, 0);
        for _ in 0..200 {
            let rows: Vec<String> = (0..8)
                .map(|r| {
                    (0..8)
                        .map(|c| {
                            state = state
                                .wrapping_mul(6_364_136_223_846_793_005)
                                .wrapping_add(1);
                            let inner = (1..7).contains(&r) && (1..7).contains(&c);
                            if inner && (state >> 33).is_multiple_of(2) {
                                '#'
                            } else {
                                '.'
                            }
                        })
                        .collect()
                })
                .collect();
            let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
            let (xf, yf) = fibers_of(&refs);
            let grid = build_boolean_grid(&xf, &yf);
            let new = fiber_marching_squares(&grid, xf.len(), yf.len(), &xf, &yf);
            // The old weave: the same cells, the unoriented table.
            let mut old = Vec::new();
            for r in 0..xf.len() - 1 {
                for c in 0..yf.len() - 1 {
                    let case = cell_case(
                        grid[r][c],
                        grid[r][c + 1],
                        grid[r + 1][c + 1],
                        grid[r + 1][c],
                    );
                    let pts = [
                        edge_point_y(&xf, &yf, c, r, r + 1),
                        edge_point_x(&xf, &yf, r, c, c + 1),
                        edge_point_y(&xf, &yf, c + 1, r, r + 1),
                        edge_point_x(&xf, &yf, r + 1, c, c + 1),
                    ];
                    for &(a, b) in cell_segments(case) {
                        old.push((pts[a as usize], pts[b as usize]));
                    }
                }
            }
            let undirected = |pairs: Vec<(P2, P2)>| {
                let mut out: Vec<_> = pairs
                    .iter()
                    .map(|&(a, b)| {
                        let (a, b) = (ring_bits(&[a])[0], ring_bits(&[b])[0]);
                        (a.min(b), a.max(b))
                    })
                    .collect();
                out.sort_unstable();
                out
            };
            assert_eq!(
                undirected(new.iter().map(|s| (s.p1, s.p2)).collect()),
                undirected(old.clone()),
                "the segment multiset moved on grid {rows:?}"
            );
            let old_rings = marching_squares::chain_segments(&old);
            let new_rings = chain_oriented(&new);
            assert_eq!(new_rings.len(), old_rings.len(), "grid {rows:?}");
            for (o, n) in old_rings.iter().zip(&new_rings) {
                let (o, n) = (ring_bits(o), ring_bits(n));
                if o == n {
                    kept += 1;
                } else {
                    let mut back = o.clone();
                    back.reverse();
                    assert!(
                        cyclic_equal(&back, &n),
                        "a ring is neither equal nor reversed on grid {rows:?}"
                    );
                    reversed += 1;
                }
            }
        }
        assert!(kept > 0 && reversed > 0, "kept {kept}, reversed {reversed}");
    }

    /// WATERLINE_DIRECTION_DESIGN S2: every weave ring keeps the blocked
    /// nodes on its right. A boss ring is clockwise, a hole ring
    /// counter-clockwise. A boss ring starts at the RIGHT point of its
    /// first cell (case 4 keeps its pair); a hole ring starts at the TOP
    /// point of its first cell (case 11 turns its pair).
    #[test]
    fn a_boss_ring_and_a_hole_ring_run_with_the_material_on_the_right() {
        // Evidence E1: 3x3 nodes, only node (1, 1) blocked.
        let (xf, yf) = fibers_of(&["...", ".#.", "..."]);
        let boss = weave_contours(&xf, &yf, 0.0);
        assert_eq!(boss.len(), 1, "the boss gives {} rings", boss.len());
        assert!(
            signed_area(&boss[0]) < 0.0,
            "the boss ring is not clockwise: {:?}",
            boss[0]
        );
        assert_eq!(
            (boss[0][0].x, boss[0][0].y),
            (1.0, 0.75),
            "the boss ring does not start at the RIGHT point of cell (0, 0)"
        );

        // The complement inside a free border: a blocked block of 3x3 nodes
        // with the centre node (2, 2) free. The outer ring is a boss ring,
        // the inner ring a hole ring.
        let (xf, yf) = fibers_of(&[".....", ".###.", ".#.#.", ".###.", "....."]);
        let rings = weave_contours(&xf, &yf, 0.0);
        assert_eq!(rings.len(), 2, "the block gives {} rings", rings.len());
        let (outer, inner) = if signed_area(&rings[0]).abs() > signed_area(&rings[1]).abs() {
            (&rings[0], &rings[1])
        } else {
            (&rings[1], &rings[0])
        };
        assert!(
            signed_area(outer) < 0.0,
            "the outer (boss) ring is not clockwise: {outer:?}"
        );
        assert!(
            signed_area(inner) > 0.0,
            "the inner (hole) ring is not counter-clockwise: {inner:?}"
        );
        assert_eq!(
            (inner[0].x, inner[0].y),
            (1.25, 2.0),
            "the hole ring does not start at the TOP point of cell (1, 1)"
        );
    }

    #[test]
    fn test_weave_no_intervals() {
        let xf = Fiber::new_x(5.0, 0.0, 0.0, 10.0);
        let yf = Fiber::new_y(5.0, 0.0, 0.0, 10.0);

        let contours = weave_contours(&[xf], &[yf], 0.0);
        assert!(
            contours.is_empty(),
            "No intervals should produce no contours"
        );
    }

    #[test]
    fn test_boolean_grid_basic() {
        // One X-fiber at y=5, blocked from x=3 to x=7
        let mut xf = Fiber::new_x(5.0, 0.0, 0.0, 10.0);
        xf.add_interval(Interval::new(0.3, 0.7));

        // Three Y-fibers at x=2, x=5, x=8
        let mut yf2 = Fiber::new_y(2.0, 0.0, 0.0, 10.0);
        let mut yf5 = Fiber::new_y(5.0, 0.0, 0.0, 10.0);
        let mut yf8 = Fiber::new_y(8.0, 0.0, 0.0, 10.0);
        yf2.add_interval(Interval::new(0.3, 0.7));
        yf5.add_interval(Interval::new(0.3, 0.7));
        yf8.add_interval(Interval::new(0.3, 0.7));

        let grid = build_boolean_grid(&[xf], &[yf2, yf5, yf8]);

        // Row 0 (the only X-fiber):
        // col 0 (x=2): x_fiber blocked at x=2? x=2 is below x=3, so NO
        assert!(!grid[0][0], "x=2 outside interval [3,7]");
        // col 1 (x=5): x_fiber blocked at x=5? YES (between 3 and 7)
        assert!(grid[0][1], "x=5 inside interval [3,7]");
        // col 2 (x=8): x_fiber blocked at x=8? NO
        assert!(!grid[0][2], "x=8 outside interval [3,7]");
    }

    #[test]
    fn test_weave_grid_produces_contour() {
        // Create a grid of fibers simulating a central obstruction
        let mut x_fibers = Vec::new();
        for y_val in [0.0, 2.0, 4.0, 6.0, 8.0, 10.0] {
            let mut f = Fiber::new_x(y_val, 0.0, 0.0, 10.0);
            // Only middle fibers have intervals
            if (2.0..=8.0).contains(&y_val) {
                f.add_interval(Interval::new(0.2, 0.8));
            }
            x_fibers.push(f);
        }

        let mut y_fibers = Vec::new();
        for x_val in [0.0, 2.0, 4.0, 6.0, 8.0, 10.0] {
            let mut f = Fiber::new_y(x_val, 0.0, 0.0, 10.0);
            if (2.0..=8.0).contains(&x_val) {
                f.add_interval(Interval::new(0.2, 0.8));
            }
            y_fibers.push(f);
        }

        let contours = weave_contours(&x_fibers, &y_fibers, 0.0);

        // Should produce at least one contour
        assert!(
            !contours.is_empty(),
            "Grid with central obstruction should produce contours"
        );

        // All contours should have at least 3 points
        for contour in &contours {
            assert!(
                contour.len() >= 3,
                "Contour too short: {} points",
                contour.len()
            );
        }
    }

    #[test]
    fn test_chain_segments_closed_loop() {
        // Create a simple square of segments that should form one closed loop
        let segments = vec![
            (P2::new(0.0, 0.0), P2::new(1.0, 0.0)),
            (P2::new(1.0, 0.0), P2::new(1.0, 1.0)),
            (P2::new(1.0, 1.0), P2::new(0.0, 1.0)),
            (P2::new(0.0, 1.0), P2::new(0.0, 0.0)),
        ];

        let loops = marching_squares::chain_segments(&segments);
        assert_eq!(loops.len(), 1, "Should form one closed loop");
        assert_eq!(loops[0].len(), 4, "Loop should have 4 points");
    }

    #[test]
    fn test_chain_segments_two_loops() {
        // Two separate squares
        let segments = vec![
            // Square 1
            (P2::new(0.0, 0.0), P2::new(1.0, 0.0)),
            (P2::new(1.0, 0.0), P2::new(1.0, 1.0)),
            (P2::new(1.0, 1.0), P2::new(0.0, 1.0)),
            (P2::new(0.0, 1.0), P2::new(0.0, 0.0)),
            // Square 2 (far away)
            (P2::new(10.0, 10.0), P2::new(11.0, 10.0)),
            (P2::new(11.0, 10.0), P2::new(11.0, 11.0)),
            (P2::new(11.0, 11.0), P2::new(10.0, 11.0)),
            (P2::new(10.0, 11.0), P2::new(10.0, 10.0)),
        ];

        let loops = marching_squares::chain_segments(&segments);
        assert_eq!(loops.len(), 2, "Should form two separate loops");
    }

    // -----------------------------------------------------------------------
    // Tests for marching_squares_bool_grid
    // -----------------------------------------------------------------------

    #[test]
    fn test_marching_squares_empty_grid() {
        // All false (air) → no contours
        let grid = vec![false; 4 * 4];
        let contours = marching_squares_bool_grid(&grid, 4, 4, 0.0, 0.0, 1.0);
        assert!(
            contours.is_empty(),
            "All-air grid should produce no contours"
        );
    }

    #[test]
    fn test_marching_squares_full_grid() {
        // All true (material) → single contour around the boundary
        let grid = vec![true; 4 * 4];
        let contours = marching_squares_bool_grid(&grid, 4, 4, 0.0, 0.0, 1.0);

        // All-true means every cell is case 15, so no boundary segments.
        // A fully filled grid actually produces *no* contours because there are
        // no inside/outside transitions.
        assert!(
            contours.is_empty(),
            "Fully filled grid has no boundaries, so no contours"
        );
    }

    #[test]
    fn test_marching_squares_full_grid_with_border() {
        // To get a contour "around the boundary", we need false border cells.
        // 6×6 grid with a 4×4 true core surrounded by false.
        let rows = 6;
        let cols = 6;
        let mut grid = vec![false; rows * cols];
        for r in 1..5 {
            for c in 1..5 {
                grid[r * cols + c] = true;
            }
        }
        let contours = marching_squares_bool_grid(&grid, rows, cols, 0.0, 0.0, 1.0);
        assert_eq!(
            contours.len(),
            1,
            "Solid block with air border should produce one contour loop"
        );
        // The contour should form a closed loop with multiple points
        assert!(
            contours[0].len() >= 4,
            "Contour should have at least 4 points, got {}",
            contours[0].len()
        );
    }

    #[test]
    fn test_marching_squares_single_block() {
        // 4×4 grid with a 2×2 true block in the center
        let rows = 4;
        let cols = 4;
        let mut grid = vec![false; rows * cols];
        // Place material at (1,1), (1,2), (2,1), (2,2)
        grid[cols + 1] = true;
        grid[cols + 2] = true;
        grid[2 * cols + 1] = true;
        grid[2 * cols + 2] = true;

        let contours = marching_squares_bool_grid(&grid, rows, cols, 0.0, 0.0, 1.0);
        assert_eq!(
            contours.len(),
            1,
            "Single 2×2 block should produce one contour loop"
        );

        let loop0 = &contours[0];
        assert!(
            loop0.len() >= 4,
            "Contour should have at least 4 points, got {}",
            loop0.len()
        );

        // Verify all contour points are roughly centered around the block
        for pt in loop0 {
            assert!(
                pt.x >= 0.5 && pt.x <= 3.5,
                "x out of expected range: {}",
                pt.x
            );
            assert!(
                pt.y >= 0.5 && pt.y <= 3.5,
                "y out of expected range: {}",
                pt.y
            );
        }
    }

    #[test]
    fn test_marching_squares_ring() {
        // Material ring with hole → two contours (outer + inner)
        // 8×8 grid: border of air, ring of material, center of air
        let rows = 8;
        let cols = 8;
        let mut grid = vec![false; rows * cols];

        // Fill a 6×6 block (rows 1..7, cols 1..7) with material
        for r in 1..7 {
            for c in 1..7 {
                grid[r * cols + c] = true;
            }
        }
        // Hollow out the center (rows 3..5, cols 3..5) back to air
        for r in 3..5 {
            for c in 3..5 {
                grid[r * cols + c] = false;
            }
        }

        let contours = marching_squares_bool_grid(&grid, rows, cols, 0.0, 0.0, 1.0);
        assert_eq!(
            contours.len(),
            2,
            "Ring (material with hole) should produce 2 contour loops (outer + inner)"
        );

        // Both contours should be closed loops with enough points
        for (i, contour) in contours.iter().enumerate() {
            assert!(
                contour.len() >= 4,
                "Contour {} should have at least 4 points, got {}",
                i,
                contour.len()
            );
        }

        // One contour should be larger (outer) and one smaller (inner).
        // Measure by counting points — the outer contour has more boundary cells.
        let (len0, len1) = (contours[0].len(), contours[1].len());
        assert_ne!(
            len0, len1,
            "Outer and inner contours should have different point counts"
        );
    }
}
