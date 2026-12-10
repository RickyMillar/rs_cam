//! Row-band decomposition of a [`DexelGrid`] — the substrate for
//! `PERF_REVIEW.md` **S3** (parallel stamping).
//!
//! A [`GridBand`] is a contiguous run of grid rows carrying exclusive mutable
//! access to *its own* rays and `conservative_top` entries and to nothing
//! else. The stamp kernels work on a band rather than on a whole grid, so the
//! serial path (one band covering every row) and the parallel path (many
//! bands, one per rayon task) run **the same code**.
//!
//! # Why row bands, and why per-cell order survives
//!
//! `ray_blend_above` with `f < 1` is not commutative: blending `f₁` then `f₂`
//! is not blending `f₂` then `f₁` unless one of them is 1. So a decomposition
//! is only safe if every cell still sees its stamps in the same sequence.
//! Row bands give that for free — a cell belongs to exactly one band, and a
//! band applies stamps in the order it was handed them. No cell is ever
//! touched by two workers, so there is nothing to order between workers.
//!
//! The rays and the sliver-safe channel are split with the **same** chunk
//! size and zipped, so a band's two slices always describe the same rows.
//!
//! # What is NOT preserved, and it is not a detail
//!
//! `stamp_segment_with_metrics` accumulates `pre_volume` and `post_volume` as
//! two running `f64` sums over covered cells in row-major order and
//! *differences them at the end*. Splitting the rows splits those sums, and
//! `(a₁+a₂)+(a₃+a₄) != ((a₁+a₂)+a₃)+a₄` in floating point. So banding
//! **reassociates the removed-volume sum**; it does not reproduce the serial
//! value bit-for-bit. Everything else does: the rays, `conservative_top`,
//! `axial_doc_mm` (a max), `radial_engagement` (from a min and a max), the arc
//! derived from it, and the sample stream's order, indices and timings.
//!
//! The band decomposition is a function of the grid's row count alone — never
//! of `rayon::current_num_threads()` — so the reassociation is *fixed*: one
//! thread and N threads produce bit-identical results, which is what
//! `band_decomposition_is_thread_count_independent` pins.

use rayon::prelude::*;

use crate::stock::dexel::{DexelGrid, LevelPool, NO_SLOT, RayBandMut, ToolpathCell, band_cells};

/// A contiguous run of rows of a [`DexelGrid`].
pub(super) struct GridBand<'a> {
    pub(super) rays: RayBandMut<'a>,
    pub(super) conservative_top: &'a mut [f32],
    /// G-LIVELINK: the rows of [`DexelGrid::machined`], as `conservative_top`.
    pub(super) machined: &'a mut [bool],
    /// Global row index of this band's local row 0.
    pub(super) row_offset: usize,
    /// Rows in this band.
    pub(super) rows: usize,
    /// Rows in the WHOLE grid. A band's stamp kernel clamps the stamp's
    /// *global* bounding box before clipping to its own rows — the mip query
    /// and the off-grid reject are both global questions — so it needs the
    /// grid's extent, not only its own.
    pub(super) grid_rows: usize,
    /// Columns — the same for every band, and the row stride.
    pub(super) cols: usize,
    pub(super) origin_u: f64,
    pub(super) origin_v: f64,
    pub(super) cell_size: f64,
    /// S1: the grid's [`DexelGrid::has_added_material`]. The metric kernels
    /// sum the removed volume per material slot only when it is set.
    pub(super) has_added_material: bool,
    /// G-SIMSCAN F4: this band's rows of [`DexelGrid::toolpath_cells`];
    /// empty when the grid has no replay base.
    pub(super) toolpath_cells: &'a mut [ToolpathCell],
    /// The sub-sample level pool of this band (G-SIMSCAN F4); `None`
    /// outside a replay.
    pub(super) toolpath_pool: Option<&'a mut LevelPool>,
}

impl GridBand<'_> {
    /// Flat index into this band's slices for a **global** (row, col).
    #[inline]
    pub(super) fn local(&self, row: usize, col: usize) -> usize {
        (row - self.row_offset) * self.cols + col
    }

    /// Last global row this band owns. Callers clamp their stamp bounding box
    /// to `[row_offset, last_row]` before indexing.
    #[inline]
    pub(super) fn last_row(&self) -> usize {
        self.row_offset + self.rows - 1
    }

    /// Monotone min on the sliver-safe channel — the band-local twin of
    /// [`DexelGrid::lower_conservative_top`], with the same contract: a caller
    /// that stamps the same ground twice cannot walk the bound back up.
    #[inline]
    #[expect(
        clippy::indexing_slicing,
        reason = "caller derives `local` from clamped bounds"
    )]
    pub(super) fn lower_conservative_top(&mut self, local: usize, surface: f32) {
        if surface < self.conservative_top[local] {
            self.conservative_top[local] = surface;
            self.machined[local] = true;
        }
    }

    /// K1: `true` when the replay record of the cell holds sub-sample levels
    /// (a partial stamp of this replay cut the cell). Outside a replay, or
    /// for a cell with no slot, `false`.
    #[inline]
    pub(super) fn has_level_slot(&self, local: usize) -> bool {
        self.toolpath_cells
            .get(local)
            .is_some_and(|cell| cell.slot != NO_SLOT)
    }
}

/// Rows per band. W2.2: the constant lives in `stock/dexel.rs`, because the
/// overflow pools of the ray storage use the same partition. Its doc gives
/// the reason for the value.
pub(super) use crate::stock::dexel::BAND_ROWS;

// Coarsening the rayon split with `with_min_len` was tried and is NOT here.
// Grouping the 16 bands of a `flat12/cs0.1` stamp into 4 fatter tasks made
// every thread count slower — 105 ms at 4 threads against 78.5 ms without it,
// and 172 ms at 24 against 108.6 — so the fan-out is left at one band per
// task. The scaling table in `DELTA_sim_w2.md` is the measurement that
// matters; the ceiling is the per-stamp dispatch itself, not how the bands
// are grouped inside it.

impl DexelGrid {
    /// The band index range that can possibly overlap global rows
    /// `[row_lo, row_hi]`, as `(skip, take)`.
    ///
    /// Restricting the fan-out to the stamp's own rows is not an optimisation
    /// of the *result* — a band outside the stamp returns
    /// `StampPartial::empty()`, which is the identity of `merge` — but it is
    /// the difference between visiting `grid_rows / BAND_ROWS` bands per stamp
    /// and visiting `footprint_rows / BAND_ROWS`. On a 500-row grid with a Ø6
    /// tool at 0.1 mm that is 125 bands versus 17, per subsegment.
    pub(super) fn band_span(&self, row_lo: usize, row_hi: usize) -> (usize, usize) {
        let total = self.rows.div_ceil(BAND_ROWS);
        if self.rows == 0 || self.cols == 0 || row_lo > row_hi || row_lo >= self.rows {
            return (0, 0);
        }
        let first = row_lo / BAND_ROWS;
        let last = (row_hi.min(self.rows - 1)) / BAND_ROWS;
        (first, (last + 1 - first).min(total.saturating_sub(first)))
    }

    /// The same decomposition as [`Self::par_bands`], driven serially.
    ///
    /// This exists so the parallel/serial choice is **purely a scheduling
    /// decision**. Both paths see the identical band boundaries and merge in
    /// the identical order, so switching between them cannot move a single
    /// bit — which is what makes the small-stamp cutoff safe to tune, and
    /// what the determinism sentry rests on.
    pub(super) fn serial_bands(
        &mut self,
        row_lo: usize,
        row_hi: usize,
    ) -> impl Iterator<Item = GridBand<'_>> {
        let (skip, take) = self.band_span(row_lo, row_hi);
        let cols = self.cols;
        let grid_rows = self.rows;
        let (origin_u, origin_v, cell_size) = (self.origin_u, self.origin_v, self.cell_size);
        let has_added_material = self.has_added_material;
        let chunk = band_cells(cols);
        let parts = self.parts_mut();
        let cells = band_records(
            parts.toolpath_cells,
            parts.toolpath_pools,
            chunk,
            skip,
            take,
        );
        parts
            .rays
            .bands()
            .zip(parts.conservative_top.chunks_mut(chunk))
            .zip(parts.machined.chunks_mut(chunk))
            .enumerate()
            .skip(skip)
            .take(take)
            .zip(cells)
            .map(
                move |(
                    (i, ((rays, conservative_top), machined)),
                    (toolpath_cells, toolpath_pool),
                )| GridBand {
                    rows: rays.len().checked_div(cols).unwrap_or(0),
                    grid_rows,
                    row_offset: i * BAND_ROWS,
                    cols,
                    origin_u,
                    origin_v,
                    cell_size,
                    has_added_material,
                    toolpath_cells,
                    toolpath_pool,
                    rays,
                    conservative_top,
                    machined,
                },
            )
    }

    /// Split into row bands of [`BAND_ROWS`] rows for parallel stamping.
    ///
    /// The two side arrays are chunked with the same stride and zipped, so a
    /// band's rays and `conservative_top` always describe the same rows.
    pub(super) fn par_bands(
        &mut self,
        row_lo: usize,
        row_hi: usize,
    ) -> impl IndexedParallelIterator<Item = GridBand<'_>> {
        let (skip, take) = self.band_span(row_lo, row_hi);
        let cols = self.cols;
        let grid_rows = self.rows;
        let (origin_u, origin_v, cell_size) = (self.origin_u, self.origin_v, self.cell_size);
        let has_added_material = self.has_added_material;
        let chunk = band_cells(cols);
        let parts = self.parts_mut();
        let cells = band_records(
            parts.toolpath_cells,
            parts.toolpath_pools,
            chunk,
            skip,
            take,
        );
        parts
            .rays
            .par_bands()
            .zip(parts.conservative_top.par_chunks_mut(chunk))
            .zip(parts.machined.par_chunks_mut(chunk))
            .enumerate()
            .skip(skip)
            .take(take)
            .zip(cells)
            .map(
                move |(
                    (i, ((rays, conservative_top), machined)),
                    (toolpath_cells, toolpath_pool),
                )| GridBand {
                    rows: rays.len().checked_div(cols).unwrap_or(0),
                    grid_rows,
                    row_offset: i * BAND_ROWS,
                    cols,
                    origin_u,
                    origin_v,
                    cell_size,
                    has_added_material,
                    toolpath_cells,
                    toolpath_pool,
                    rays,
                    conservative_top,
                    machined,
                },
            )
    }
}

/// The bands `skip..skip + take` of a toolpath record (`chunk` cells per
/// band) with the level pool of each, or an empty slice and no pool for each
/// band when the grid has no record.
fn band_records<'g>(
    cells: &'g mut [ToolpathCell],
    pools: &'g mut [LevelPool],
    chunk: usize,
    skip: usize,
    take: usize,
) -> Vec<(&'g mut [ToolpathCell], Option<&'g mut LevelPool>)> {
    if cells.is_empty() {
        (0..take)
            .map(|_| (<&mut [ToolpathCell]>::default(), None))
            .collect()
    } else {
        // Item T: the level pools come from the partition of the cells
        // (`pool_count`), so a second partition fails here.
        debug_assert_eq!(
            pools.len(),
            cells.len().div_ceil(chunk),
            "one level pool per band"
        );
        cells
            .chunks_mut(chunk)
            .zip(
                pools
                    .iter_mut()
                    .map(Some)
                    .chain(std::iter::repeat_with(|| None)),
            )
            .skip(skip)
            .take(take)
            .collect()
    }
}

/// Global row range a stamp can possibly touch — a **superset** of the range
/// the kernel itself computes, which is all the band fan-out needs.
///
/// The kernel's own scan radius is `radius + cs·(3/8)·√2 ≈ radius + 0.53·cs`;
/// this uses `radius + 2·cs`, so it can only be wider. A band the kernel would
/// have found empty contributes `StampPartial::empty()`, the identity of
/// `merge`, so widening costs time and narrowing would cost correctness.
///
/// `None` means the stamp's rows miss the grid entirely, so **no** band is
/// visited. That is not just an optimisation: the old form clamped a
/// below-the-grid span to `(0, 0)` and handed band 0 a stamp with no cells in
/// it, which then walked a whole row of the grid rejecting every cell on
/// coverage. Same defect class as the underflow in `clamped_cell_bbox`, one
/// level up (`DELTA_sim_w3.md` §6).
pub(super) fn stamp_row_span(
    grid: &DexelGrid,
    radius: f64,
    start: (f64, f64, f64),
    end: (f64, f64, f64),
) -> Option<(usize, usize)> {
    let cs = grid.cell_size;
    if cs <= 0.0 || grid.rows == 0 || grid.cols == 0 {
        return None;
    }
    let scan = radius + 2.0 * cs;
    let v_min = start.1.min(end.1) - scan;
    let v_max = start.1.max(end.1) + scan;
    let lo = ((v_min - grid.origin_v) / cs).floor() as isize;
    let hi = ((v_max - grid.origin_v) / cs).ceil() as isize;
    let last = (grid.rows - 1) as isize;
    if hi < 0 || lo > last {
        return None;
    }
    Some((lo.max(0) as usize, hi.min(last) as usize))
}

/// Cells in a stamp's swept bounding box below which the bands are driven
/// serially instead of through rayon.
///
/// Purely a scheduling threshold: [`DexelGrid::serial_bands`] and
/// [`DexelGrid::par_bands`] produce the same bands in the same order, so
/// crossing it cannot change a result.
///
/// **Measured, not guessed, and the number is the finding.** A stamp is a few
/// tens of microseconds of work — the whole `sim_kernel_lateral/flat6/cs0.1`
/// arm is 960 subsegments in ~50 ms, i.e. 52 µs each — and a rayon dispatch
/// plus the cache traffic of handing a row band to whichever worker steals it
/// is not free. Paired A/B at 24 threads, S2-only versus S3:
///
/// | arm | est. bbox cells | S3 / S2 |
/// |---|---:|---:|
/// | `flat6/cs0.1` | ~4.3 k | **0.72×** — a 28 % LOSS |
/// | `flat12/cs0.1` | ~15.7 k | **1.48×** |
///
/// So the crossover is somewhere in between, and this is set above the losing
/// point. The deeper reading is in `DELTA_sim_w2.md`: per-*stamp* dispatch
/// cannot reach the review's predicted 6–12× at any threshold, because the
/// work per dispatch is bounded by one subsegment's footprint. Amortising the
/// dispatch over a whole toolpath — which also gives each band cache affinity
/// instead of letting rows migrate between cores on every subsegment — is a
/// different piece of work.
const PARALLEL_MIN_BBOX_CELLS: f64 = 12_000.0;

/// Should this stamp be dispatched across threads?
///
/// Estimated from the geometry rather than measured, because the real cell
/// count is only known after the bands have run. The estimate is the swept
/// bounding box the kernel will compute, and it is used for **nothing but the
/// serial/parallel choice**.
pub(super) fn stamp_wants_threads(
    grid: &DexelGrid,
    radius: f64,
    start: (f64, f64, f64),
    end: (f64, f64, f64),
) -> bool {
    if grid.rows <= BAND_ROWS {
        return false;
    }
    stamp_bbox_cells(grid, radius, start, end) >= PARALLEL_MIN_BBOX_CELLS
}

/// Cells in a stamp's swept bounding box, estimated from the geometry.
///
/// Used for **scheduling only** — the per-stamp serial/parallel cutoff above,
/// and the whole-toolpath dispatcher's batch budget (`whole_path.rs`). Nothing
/// that reaches a result reads it, which is why an estimate is enough.
pub(super) fn stamp_bbox_cells(
    grid: &DexelGrid,
    radius: f64,
    start: (f64, f64, f64),
    end: (f64, f64, f64),
) -> f64 {
    let cs = grid.cell_size;
    if cs <= 0.0 {
        return 0.0;
    }
    let scan = radius + cs;
    let span_u = (end.0 - start.0).abs() + 2.0 * scan;
    let span_v = (end.1 - start.1).abs() + 2.0 * scan;
    (span_u / cs + 2.0) * (span_v / cs + 2.0)
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geo::{BoundingBox3, P3};

    fn grid(cs: f64) -> DexelGrid {
        DexelGrid::z_grid_from_bounds(
            &BoundingBox3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(11.0, 9.0, 10.0),
            },
            cs,
        )
    }

    /// Every cell must belong to exactly one band, and the band's own
    /// `local()` must map it back to the same slot the whole-grid layout uses.
    /// That equivalence is what lets the parallel and serial paths be the same
    /// code.
    #[test]
    fn bands_partition_every_cell_exactly_once() {
        let mut g = grid(0.25);
        let (rows, cols) = (g.rows, g.cols);
        // Stamp a unique value into every cell through the band view, then
        // check it landed at the flat index the grid itself would use.
        let mut seen = vec![0u32; rows * cols];
        let stamped: Vec<(usize, usize, f32)> = g
            .par_bands(0, rows - 1)
            .flat_map_iter(|band| {
                let mut out = Vec::new();
                for row in band.row_offset..=band.last_row() {
                    for col in 0..band.cols {
                        let local = band.local(row, col);
                        let v = (row * 1000 + col) as f32;
                        band.conservative_top[local] = v;
                        out.push((row, col, v));
                    }
                }
                out
            })
            .collect();
        assert_eq!(
            stamped.len(),
            rows * cols,
            "band coverage is not a partition"
        );
        for (row, col, v) in stamped {
            seen[row * cols + col] += 1;
            assert_eq!(
                g.conservative_top[row * cols + col].to_bits(),
                v.to_bits(),
                "band write landed at the wrong flat index for ({row}, {col})"
            );
        }
        assert!(
            seen.iter().all(|&n| n == 1),
            "some cell was visited by zero or more than one band"
        );
    }

    /// Item T: ONE row partition. After `begin_toolpath`, the level pools,
    /// the overflow pools and the stamp bands have the same count, and each
    /// stamp band holds the rows of its chunk and the pool of its chunk.
    #[test]
    fn the_level_pools_the_overflow_pools_and_the_stamp_bands_are_one_partition() {
        use crate::stock::dexel::{DexelAxis, DexelRay, DexelSegment, MaterialSlot};
        let mut checked = 0usize;
        for rows in [1, 2, 3, BAND_ROWS, BAND_ROWS + 1, 19, 64] {
            for cols in [1, 7] {
                let ray: DexelRay =
                    std::iter::once(DexelSegment::new(0.0, 5.0, MaterialSlot::STOCK)).collect();
                let mut g = DexelGrid::from_rays(
                    rows,
                    cols,
                    (0.0, 0.0),
                    1.0,
                    DexelAxis::Z,
                    vec![ray; rows * cols],
                    vec![5.0; rows * cols],
                );
                g.begin_toolpath(true);
                let bands = rows.div_ceil(BAND_ROWS);
                assert_eq!(
                    g.toolpath_pools.len(),
                    bands,
                    "level pools of a {rows} x {cols} grid"
                );
                assert_eq!(
                    g.parts_mut().rays.bands().count(),
                    bands,
                    "overflow pools of a {rows} x {cols} grid"
                );
                let mut seen = 0usize;
                for (i, band) in g.serial_bands(0, rows - 1).enumerate() {
                    let chunk_rows = BAND_ROWS.min(rows - i * BAND_ROWS);
                    assert_eq!(
                        (band.row_offset, band.rows),
                        (i * BAND_ROWS, chunk_rows),
                        "rows of band {i} of a {rows} x {cols} grid"
                    );
                    assert_eq!(band.rays.len(), chunk_rows * cols, "ray cells of band {i}");
                    assert_eq!(
                        band.toolpath_cells.len(),
                        chunk_rows * cols,
                        "record cells of band {i}"
                    );
                    assert!(
                        band.toolpath_pool.is_some(),
                        "band {i} of a {rows} x {cols} grid has no level pool"
                    );
                    seen += 1;
                }
                assert_eq!(seen, bands, "stamp bands of a {rows} x {cols} grid");
                checked += 1;
            }
        }
        assert_eq!(checked, 14, "the sweep was thinned");
    }

    /// The band granularity must not move with the machine. If it did, the
    /// reassociated volume sum — and therefore every golden that pins it —
    /// would depend on the core count of whoever ran it.
    #[test]
    fn band_granularity_is_a_constant_not_a_thread_count() {
        let mut g = grid(0.5);
        let expected = g.rows.div_ceil(BAND_ROWS);
        let count = g.par_bands(0, g.rows - 1).count();
        assert_eq!(
            count, expected,
            "band count {count} is not rows/BAND_ROWS = {expected}"
        );
    }
}
