//! The uniform edge grid: a CSR index of segments by cell.
//!
//! Two readers share this grid: the point-to-boundary distance field
//! ([`super::edge_distance::EdgeDistanceField`]) and the clip intervals of
//! the machining boundary ([`super::boundary::ClipEdges`]). The grid moved
//! here unchanged from `edge_distance.rs` (GEN_ROUTE_STAGE_DESIGN step 2).
//!
//! # The stamp rule
//!
//! [`EdgeGrid::for_each_cell`] stamps each segment into every cell that it
//! crosses, plus a one-cell halo. A point on a segment is therefore always
//! in a cell that holds the segment, also when the cell boundary rounds.

use crate::geo::P2;

/// Maximum cells along either grid axis.
const MAX_DIM: usize = 1024;

/// Maximum total cells, so a pathological aspect ratio cannot blow the index
/// up past a few megabytes.
const MAX_CELLS: usize = 1 << 20;

/// Segments indexed by the cells of a uniform grid.
#[derive(Debug, Clone)]
pub(crate) struct EdgeGrid {
    /// Every segment, in the order that the builder gave them.
    pub(super) edges: Vec<(P2, P2)>,
    /// CSR row starts into [`Self::items`], length `nx * ny + 1`.
    pub(super) starts: Vec<u32>,
    /// CSR payload: indices into [`Self::edges`].
    pub(super) items: Vec<u32>,
    pub(super) min_x: f64,
    pub(super) min_y: f64,
    pub(super) cell_x: f64,
    pub(super) cell_y: f64,
    pub(super) nx: usize,
    pub(super) ny: usize,
}

/// Append one ring's edges using the pre-G9 closing rule: `windows(2)` pairs
/// followed by the `(last, first)` wrap-around when the ring is non-empty.
///
/// A one-vertex ring therefore contributes a single degenerate `(p, p)`
/// segment, exactly as the old helper did — `point_to_segment_distance`
/// treats that as a point, and dropping it would change the answer.
#[expect(
    clippy::indexing_slicing,
    reason = "`windows(2)` yields slices of exactly length 2, so w[0]/w[1] exist."
)]
pub(super) fn push_ring(edges: &mut Vec<(P2, P2)>, ring: &[P2]) {
    for w in ring.windows(2) {
        edges.push((w[0], w[1]));
    }
    if let (Some(last), Some(first)) = (ring.last(), ring.first()) {
        edges.push((*last, *first));
    }
}

impl EdgeGrid {
    fn empty(edges: Vec<(P2, P2)>) -> Self {
        Self {
            edges,
            starts: vec![0],
            items: Vec::new(),
            min_x: 0.0,
            min_y: 0.0,
            cell_x: 1.0,
            cell_y: 1.0,
            nx: 0,
            ny: 0,
        }
    }

    pub(super) fn from_edges(edges: Vec<(P2, P2)>) -> Self {
        if edges.is_empty() {
            return Self::empty(edges);
        }

        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (a, b) in &edges {
            // NaN coordinates fall through these chains untouched, which
            // matches the linear scan: `f64::min` ignores the NaN distance
            // such an edge produces, so it can never be the answer either way.
            min_x = min_x.min(a.x).min(b.x);
            min_y = min_y.min(a.y).min(b.y);
            max_x = max_x.max(a.x).max(b.x);
            max_y = max_y.max(a.y).max(b.y);
        }
        let w = max_x - min_x;
        let h = max_y - min_y;
        if !(w.is_finite() && h.is_finite() && min_x.is_finite() && min_y.is_finite()) {
            // Infinite/NaN extents: no useful grid exists. Keep the edges and
            // fall back to the linear scan on query.
            return Self::empty(edges);
        }

        let n = edges.len() as f64;
        let area = w * h;
        let (mut nx, mut ny) = if area > 0.0 {
            // Aim for roughly one edge per cell.
            let cell = (area / n).sqrt();
            if cell > 0.0 && cell.is_finite() {
                (
                    ((w / cell).ceil() as usize).clamp(1, MAX_DIM),
                    ((h / cell).ceil() as usize).clamp(1, MAX_DIM),
                )
            } else {
                (1, 1)
            }
        } else {
            // Zero-width or zero-height bbox (a horizontal/vertical run of
            // collinear edges): bucket along whichever axis has extent.
            let m = (n.sqrt().ceil() as usize).clamp(1, MAX_DIM);
            if w > 0.0 {
                (m, 1)
            } else if h > 0.0 {
                (1, m)
            } else {
                (1, 1)
            }
        };
        while nx.saturating_mul(ny) > MAX_CELLS && (nx > 1 || ny > 1) {
            nx = (nx / 2).max(1);
            ny = (ny / 2).max(1);
        }

        let cell_x = if w > 0.0 { w / nx as f64 } else { 1.0 };
        let cell_y = if h > 0.0 { h / ny as f64 } else { 1.0 };

        let mut field = Self {
            edges,
            starts: Vec::new(),
            items: Vec::new(),
            min_x,
            min_y,
            cell_x,
            cell_y,
            nx,
            ny,
        };
        field.build_csr();
        field
    }

    /// Two-pass CSR build: count per cell, prefix-sum, then fill.
    fn build_csr(&mut self) {
        let cells = self.nx * self.ny;
        let mut counts = vec![0u32; cells + 1];
        for (a, b) in &self.edges {
            Self::for_each_cell(
                self.min_x,
                self.min_y,
                self.cell_x,
                self.cell_y,
                self.nx,
                self.ny,
                a,
                b,
                |c| {
                    if let Some(slot) = counts.get_mut(c + 1) {
                        *slot = slot.saturating_add(1);
                    }
                },
            );
        }
        for i in 1..=cells {
            let prev = counts.get(i - 1).copied().unwrap_or(0);
            if let Some(slot) = counts.get_mut(i) {
                *slot = slot.saturating_add(prev);
            }
        }
        let total = counts.get(cells).copied().unwrap_or(0) as usize;
        let mut items = vec![0u32; total];
        let mut cursor = counts.clone();
        for (idx, (a, b)) in self.edges.iter().enumerate() {
            Self::for_each_cell(
                self.min_x,
                self.min_y,
                self.cell_x,
                self.cell_y,
                self.nx,
                self.ny,
                a,
                b,
                |c| {
                    if let Some(pos) = cursor.get_mut(c) {
                        if let Some(slot) = items.get_mut(*pos as usize) {
                            *slot = idx as u32;
                        }
                        *pos += 1;
                    }
                },
            );
        }
        self.starts = counts;
        self.items = items;
    }

    pub(super) fn ix_of(min: f64, cell: f64, n: usize, v: f64) -> usize {
        let raw = (v - min) / cell;
        if raw.is_nan() {
            return 0;
        }
        let f = raw.floor();
        if f < 0.0 {
            0
        } else if f >= n as f64 {
            n.saturating_sub(1)
        } else {
            f as usize
        }
    }

    /// Visit every cell index a segment could touch.
    ///
    /// Walks the segment column by column, clipping it to each column's x
    /// slab and stamping the cells its y range covers there — so a long
    /// diagonal edge costs O(cells crossed), not O(bbox area). Both the
    /// column range and the per-column row range carry a one-cell halo, which
    /// is what makes the "the closest point's cell is always stamped" claim
    /// robust to boundary rounding.
    #[expect(
        clippy::too_many_arguments,
        reason = "each parameter is a separate input that the callers supply"
    )]
    fn for_each_cell(
        min_x: f64,
        min_y: f64,
        cell_x: f64,
        cell_y: f64,
        nx: usize,
        ny: usize,
        a: &P2,
        b: &P2,
        mut f: impl FnMut(usize),
    ) {
        if nx == 0 || ny == 0 {
            return;
        }
        let x_lo = a.x.min(b.x);
        let x_hi = a.x.max(b.x);
        let ix0 = Self::ix_of(min_x, cell_x, nx, x_lo).saturating_sub(1);
        let ix1 = (Self::ix_of(min_x, cell_x, nx, x_hi) + 1).min(nx - 1);

        let dx = b.x - a.x;
        for ix in ix0..=ix1 {
            let slab_lo = min_x + ix as f64 * cell_x;
            let slab_hi = slab_lo + cell_x;
            let (y_lo, y_hi) = if dx.abs() < 1e-300 {
                (a.y.min(b.y), a.y.max(b.y))
            } else {
                let t0 = ((slab_lo - a.x) / dx).clamp(0.0, 1.0);
                let t1 = ((slab_hi - a.x) / dx).clamp(0.0, 1.0);
                let ya = a.y + t0 * (b.y - a.y);
                let yb = a.y + t1 * (b.y - a.y);
                (ya.min(yb), ya.max(yb))
            };
            let iy0 = Self::ix_of(min_y, cell_y, ny, y_lo).saturating_sub(1);
            let iy1 = (Self::ix_of(min_y, cell_y, ny, y_hi) + 1).min(ny - 1);
            for iy in iy0..=iy1 {
                f(iy * nx + ix);
            }
        }
    }

    /// Push the id of each edge in a cell that the rectangle `lo`..`hi`
    /// touches. An id can occur more than one time. With no grid (no
    /// edges, or a NaN or infinite extent) or a rectangle that is not
    /// finite, it pushes every id: the caller then scans all edges.
    pub(crate) fn edges_in_rect(&self, lo: P2, hi: P2, out: &mut Vec<u32>) {
        let finite = lo.x.is_finite() && lo.y.is_finite() && hi.x.is_finite() && hi.y.is_finite();
        if self.nx == 0 || self.ny == 0 || !finite {
            out.extend(0..self.edges.len() as u32);
            return;
        }
        let ix0 = Self::ix_of(self.min_x, self.cell_x, self.nx, lo.x);
        let ix1 = Self::ix_of(self.min_x, self.cell_x, self.nx, hi.x);
        let iy0 = Self::ix_of(self.min_y, self.cell_y, self.ny, lo.y);
        let iy1 = Self::ix_of(self.min_y, self.cell_y, self.ny, hi.y);
        for iy in iy0..=iy1 {
            for ix in ix0..=ix1 {
                let c = iy * self.nx + ix;
                let (Some(&s), Some(&e)) = (self.starts.get(c), self.starts.get(c + 1)) else {
                    continue;
                };
                if let Some(slice) = self.items.get(s as usize..e as usize) {
                    out.extend_from_slice(slice);
                }
            }
        }
    }

    /// The segment with id `id`.
    pub(crate) fn edge(&self, id: u32) -> Option<&(P2, P2)> {
        self.edges.get(id as usize)
    }
}
