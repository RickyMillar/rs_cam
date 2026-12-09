//! Core tri-dexel data types: segments, rays, and grids.
//!
//! A dexel ray is a sorted list of non-overlapping material segments along one
//! axis.  `SmallVec<[DexelSegment; 1]>` keeps the overwhelmingly common
//! single-segment case (fresh stock, top-only cuts) allocation-free.

use smallvec::SmallVec;

use crate::geo::BoundingBox3;
pub use crate::stock::material_slot::MaterialSlot;

// ── Segment ─────────────────────────────────────────────────────────────

/// A single contiguous material interval along a ray.
///
/// S1: 12 bytes (two `f32` and a one-byte [`MaterialSlot`], align 4). The
/// inline array of a one-segment [`DexelRay`] stays under the 16-byte heap
/// pair of `SmallVec`, so a plain cell costs the same as before S1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DexelSegment {
    /// Start of material (inclusive, toward ray origin).
    pub enter: f32,
    /// End of material (inclusive, toward ray tip).
    pub exit: f32,
    /// The material of this interval. A trim, a blend, a split and a carry
    /// keep it; only [`ray_union_interval`] writes a new one.
    pub material: MaterialSlot,
}

impl DexelSegment {
    #[inline]
    pub fn new(enter: f32, exit: f32, material: MaterialSlot) -> Self {
        debug_assert!(enter <= exit, "enter {enter} > exit {exit}");
        Self {
            enter,
            exit,
            material,
        }
    }

    #[inline]
    pub fn length(&self) -> f32 {
        self.exit - self.enter
    }
}

// ── Ray ─────────────────────────────────────────────────────────────────

/// One ray's segment list.  Segments are always sorted by `enter` and
/// non-overlapping.
pub type DexelRay = SmallVec<[DexelSegment; 1]>;

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Remove all material **above** `z` (i.e. with coordinate > z).
///
/// Used for top-down cuts on a Z-grid: material above the tool surface is air.
pub fn ray_subtract_above(ray: &mut DexelRay, z: f32) {
    // Walk from the end (highest segments first) for efficient removal.
    let mut i = ray.len();
    while i > 0 {
        i -= 1;
        let seg = &ray[i];
        if seg.enter >= z {
            // Entirely above z — remove.
            ray.remove(i);
        } else if seg.exit > z {
            // Straddles z — truncate.
            ray[i].exit = z;
        }
        // else: entirely below z — keep as-is.
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Remove all material **below** `z` (i.e. with coordinate < z).
///
/// Used for bottom-up cuts on a Z-grid.
pub fn ray_subtract_below(ray: &mut DexelRay, z: f32) {
    let mut i = 0;
    while i < ray.len() {
        let seg = &ray[i];
        if seg.exit <= z {
            // Entirely below z — remove.
            ray.remove(i);
            // don't increment i; next element shifted into this slot
        } else if seg.enter < z {
            // Straddles z — truncate.
            ray[i].enter = z;
            i += 1;
        } else {
            // Entirely above z — keep.
            i += 1;
        }
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Partial-blend variant of [`ray_subtract_above`]: shrink the above-`surface`
/// portion of each segment by a fraction `f ∈ [0, 1]` of its height.
///
/// Used by F.a sub-cell stamping (see `DEXEL_Z_ONLY_INVESTIGATION.md` §6.F):
/// when a cell is fractionally covered by the cutter footprint (coverage `f`),
/// the area-weighted view says `f` of the cell sits at the cutter surface and
/// `(1-f)` retains the original top. The resulting cell-averaged top equals
/// the original above-`surface` slice shortened by `f`.
///
/// `f = 1` is equivalent to `ray_subtract_above`; `f = 0` is a no-op. NaN /
/// out-of-range `f` is clamped.
pub fn ray_blend_above(ray: &mut DexelRay, surface: f32, f: f32) {
    if f.is_nan() {
        return;
    }
    let f = f.clamp(0.0, 1.0);
    if f <= 0.0 {
        return;
    }
    if f >= 1.0 {
        ray_subtract_above(ray, surface);
        return;
    }
    let mut i = ray.len();
    while i > 0 {
        i -= 1;
        let seg = ray[i];
        // Lower bound of the above-`surface` portion of this segment.
        let above_lo = seg.enter.max(surface);
        if seg.exit <= above_lo {
            // Segment is entirely at or below `surface` — no above portion.
            continue;
        }
        let above_part = seg.exit - above_lo;
        let new_exit = seg.exit - f * above_part;
        if new_exit <= seg.enter {
            ray.remove(i);
        } else {
            ray[i].exit = new_exit;
        }
    }
}

/// G-SIMSCAN F4 (2026-12-08): the levels of the 4 x 4 sub-samples of one
/// cell (index `4 v + u`, the bit order of a coverage mask).
pub type SubSampleLevels = [f32; 16];

/// The `slot` of a [`ToolpathCell`] that has no levels.
pub const NO_SLOT: u32 = u32::MAX;

/// G-SIMSCAN F4 (2026-12-08): the per-cell record of one toolpath replay
/// ([`DexelGrid::toolpath_cells`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolpathCell {
    /// The material end on the cut side of the ray when the replay started
    /// (the top for a cut from the high side, the bottom from the low side);
    /// NaN for an empty ray.
    pub base: f32,
    /// The index of the cell's [`SubSampleLevels`] in the pool of its row
    /// band, or [`NO_SLOT`]. Without levels all 16 sub-samples are at the
    /// ray end: no partial stamp of the replay has cut the cell yet.
    pub slot: u32,
}

impl ToolpathCell {
    /// The record of a ray when a replay starts.
    #[must_use]
    pub fn start(ray: &[DexelSegment], from_high: bool) -> Self {
        let end = if from_high {
            ray.last().map(|s| s.exit)
        } else {
            ray.first().map(|s| s.enter)
        };
        Self {
            base: end.unwrap_or(f32::NAN),
            slot: NO_SLOT,
        }
    }
}

/// The sub-sample levels of the partly cut cells of one row band. A cell
/// whose 16 levels become equal gives its slot back (`free`), and a later
/// partial stamp takes a free slot first. The cut does not change: a cell
/// without levels has all 16 sub-samples at the ray end, and a released
/// cell's ray end is that one level. So the pool holds only the cells at the
/// edge of the cut, not every cell that a stamp edge touched.
#[derive(Clone, Debug, Default)]
pub struct LevelPool {
    levels: Vec<SubSampleLevels>,
    free: Vec<u32>,
}

impl LevelPool {
    /// The most slots that were in use at one time.
    #[must_use]
    pub fn high_water(&self) -> usize {
        self.levels.len()
    }

    /// The slots in use now.
    #[must_use]
    pub fn live(&self) -> usize {
        self.levels.len() - self.free.len()
    }

    /// The bytes of the slots that exist.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.levels.len() * std::mem::size_of::<SubSampleLevels>()
            + self.free.len() * std::mem::size_of::<u32>()
    }

    fn take(&mut self, end: f32) -> Option<u32> {
        if let Some(slot) = self.free.pop()
            && let Some(levels) = self.levels.get_mut(slot as usize)
        {
            *levels = [end; 16];
            return Some(slot);
        }
        let slot = u32::try_from(self.levels.len()).ok()?;
        self.levels.push([end; 16]);
        Some(slot)
    }
}

/// One cell's part of the replay record: its [`ToolpathCell`] and the level
/// pool of its row band.
pub struct ToolpathRecord<'a> {
    pub cell: &'a mut ToolpathCell,
    pub pool: &'a mut LevelPool,
}

/// The area share of a sub-sample mask (`n / 16`).
#[inline]
#[must_use]
pub fn cover_fraction(mask: u16) -> f32 {
    mask.count_ones() as f32 / 16.0
}

/// G-SIMSCAN F4 (2026-12-08): the height to which a stamp cuts a cell from
/// the high side. `mask`: the sub-samples the stamp covers. `None`: nothing
/// to cut.
///
/// Each sub-sample keeps the lowest floor (the higher of `surface` and the
/// bottom of the material) of the stamps of the replay that covered it, and
/// the cell is cut to the area mean of the 16 levels. A min does not depend
/// on the count or the order of the stamps, so a repeated stamp changes no
/// bit, stamps that each cover a different part of a cell remove their
/// union, and the playback route and the metric route (which slice a move
/// into different stamps) agree. [`ray_blend_above`] instead shrinks what is
/// left on each stamp: `n` stamps leave `(1 - f)^n`, and a wall cut in short
/// moves is cut far into its rim (0.185 mm at a 0.4 mm cell).
///
/// The levels exist only for a cell that a partial stamp cut (the pool of
/// the row band, 64 B each); a full stamp on a cell without levels cuts to
/// `surface`, as [`ray_blend_above`] does. The first partial stamp on a
/// single-segment column writes the f32 value that `ray_blend_above` writes.
#[must_use]
pub fn union_cut_height_above(
    ray: &[DexelSegment],
    surface: f32,
    mask: u16,
    cell: &mut ToolpathCell,
    pool: &mut LevelPool,
) -> Option<f32> {
    let top = ray.last()?.exit;
    let floor = ray.first()?.enter.max(surface);
    let Some(levels) = sub_sample_levels(cell, pool, mask, top, floor < top) else {
        return (mask == u16::MAX).then_some(surface);
    };
    for (bit, level) in levels.iter_mut().enumerate() {
        if mask & (1 << bit) != 0 && floor < *level {
            *level = floor;
        }
    }
    let mean = area_mean_level(cell.base, levels);
    release_if_level(cell, pool, ray.len());
    Some(mean)
}

/// The mirror of [`union_cut_height_above`] for a cut from the low side:
/// each sub-sample keeps the highest ceiling (the lower of `surface` and the
/// top of the material).
#[must_use]
pub fn union_cut_height_below(
    ray: &[DexelSegment],
    surface: f32,
    mask: u16,
    cell: &mut ToolpathCell,
    pool: &mut LevelPool,
) -> Option<f32> {
    let bottom = ray.first()?.enter;
    let ceiling = ray.last()?.exit.min(surface);
    let Some(levels) = sub_sample_levels(cell, pool, mask, bottom, ceiling > bottom) else {
        return (mask == u16::MAX).then_some(surface);
    };
    for (bit, level) in levels.iter_mut().enumerate() {
        if mask & (1 << bit) != 0 && ceiling > *level {
            *level = ceiling;
        }
    }
    let mean = area_mean_level(cell.base, levels);
    release_if_level(cell, pool, ray.len());
    Some(mean)
}

/// Give the slot of `cell` back when its 16 levels are equal. The cut to
/// that level then leaves the ray end at the level, which is what a cell
/// without levels reads, so no later cut changes. Only on a ray of one
/// segment: on more segments the level can fall in a gap, and the ray end
/// after the cut is then not the level. A ray that the cut empties takes no
/// later cut, so its slot can go back too.
fn release_if_level(cell: &mut ToolpathCell, pool: &mut LevelPool, segments: usize) {
    if segments != 1 || cell.slot == NO_SLOT {
        return;
    }
    let Some(levels) = pool.levels.get(cell.slot as usize) else {
        return;
    };
    let Some(first) = levels.first() else {
        return;
    };
    if levels.iter().all(|l| l.total_cmp(first).is_eq()) {
        pool.free.push(cell.slot);
        cell.slot = NO_SLOT;
    }
}

/// The levels of a cell for a stamp of `mask`. A cell without levels has all
/// 16 sub-samples at `end` (the ray end on the cut side). It gets levels
/// from the pool only when a partial stamp cuts it (`cuts`); a full stamp
/// on it, or a stamp that cuts nothing, returns `None` and the caller's
/// default applies (the full stamp cuts to its surface).
fn sub_sample_levels<'p>(
    cell: &mut ToolpathCell,
    pool: &'p mut LevelPool,
    mask: u16,
    end: f32,
    cuts: bool,
) -> Option<&'p mut SubSampleLevels> {
    if cell.slot == NO_SLOT {
        if mask == u16::MAX || !cuts {
            return None;
        }
        cell.slot = pool.take(end)?;
    }
    pool.levels.get_mut(cell.slot as usize)
}

/// The area mean of 16 sub-sample levels, written as `base` plus the sum of
/// each group of equal levels, `n / 16 (level - base)`, in ascending order of
/// level. The groups and their order depend only on the set of levels, so
/// the result does not depend on the order in which the stamps set them.
/// With one group the mean is that level, and with the two groups of a first
/// stamp it is the f32 value of the single-stamp blend.
fn area_mean_level(base: f32, levels: &SubSampleLevels) -> f32 {
    let mut sorted = *levels;
    sorted.sort_unstable_by(f32::total_cmp);
    let (Some(&lowest), Some(&highest)) = (sorted.first(), sorted.last()) else {
        return base;
    };
    if lowest.total_cmp(&highest).is_eq() {
        return lowest;
    }
    let mut mean = base;
    let mut i = 0;
    while let Some(&level) = sorted.get(i) {
        let n = sorted
            .iter()
            .skip(i)
            .take_while(|l| l.total_cmp(&level).is_eq())
            .count();
        mean += n as f32 / 16.0 * (level - base);
        i += n;
    }
    mean
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Mirror of [`ray_blend_above`] for bottom-up cuts: shrink the below-`surface`
/// portion of each segment by `f ∈ [0, 1]`.
pub fn ray_blend_below(ray: &mut DexelRay, surface: f32, f: f32) {
    if f.is_nan() {
        return;
    }
    let f = f.clamp(0.0, 1.0);
    if f <= 0.0 {
        return;
    }
    if f >= 1.0 {
        ray_subtract_below(ray, surface);
        return;
    }
    let mut i = 0;
    while i < ray.len() {
        let seg = ray[i];
        let below_hi = seg.exit.min(surface);
        if seg.enter >= below_hi {
            i += 1;
            continue;
        }
        let below_part = below_hi - seg.enter;
        let new_enter = seg.enter + f * below_part;
        if new_enter >= seg.exit {
            ray.remove(i);
        } else {
            ray[i].enter = new_enter;
            i += 1;
        }
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Remove the interval `[a, b]` from the ray (general boolean subtract).
///
/// Any segment fully inside `[a, b]` is deleted.  Segments that partially
/// overlap are trimmed; a segment that straddles `[a, b]` is split in two.
pub fn ray_subtract_interval(ray: &mut DexelRay, a: f32, b: f32) {
    debug_assert!(a <= b);
    let mut i = 0;
    while i < ray.len() {
        let seg = ray[i];
        if seg.exit <= a || seg.enter >= b {
            // No overlap — keep.
            i += 1;
        } else if seg.enter >= a && seg.exit <= b {
            // Entirely inside interval — remove.
            ray.remove(i);
        } else if seg.enter < a && seg.exit > b {
            // Interval is strictly inside segment — split. Both parts keep
            // the material of the segment.
            ray[i].exit = a;
            ray.insert(i + 1, DexelSegment::new(b, seg.exit, seg.material));
            i += 2;
        } else if seg.enter < a {
            // Overlaps on the right — trim exit.
            ray[i].exit = a;
            i += 1;
        } else {
            // seg.exit > b, overlaps on the left — trim enter.
            ray[i].enter = b;
            i += 1;
        }
    }
}

/// Add material of `slot` over `[a, b]` (a boolean union).
///
/// - Only the EMPTY parts of `[a, b]` get `slot`. Where material already
///   exists, it keeps its own slot: a union never overwrites.
/// - The ray stays sorted and without overlap. Two segments that touch
///   (`exit == enter`) and have the same slot merge into one. Two segments of
///   different slots never merge.
///
/// `a >= b` adds nothing.
pub fn ray_union_interval(ray: &mut DexelRay, a: f32, b: f32, slot: MaterialSlot) {
    if a.is_nan() || b.is_nan() || a >= b {
        return;
    }
    // The gaps of [a, b]: walk the segments in order and emit what lies
    // between them. The ray is sorted, so one pass finds every gap.
    let mut gaps: SmallVec<[(f32, f32); 2]> = SmallVec::new();
    let mut cursor = a;
    for seg in ray.iter() {
        if seg.exit <= cursor {
            continue;
        }
        if seg.enter >= b {
            break;
        }
        if seg.enter > cursor {
            gaps.push((cursor, seg.enter));
        }
        cursor = cursor.max(seg.exit);
        if cursor >= b {
            break;
        }
    }
    if cursor < b {
        gaps.push((cursor, b));
    }
    if gaps.is_empty() {
        return;
    }
    for (lo, hi) in gaps {
        let at = ray.partition_point(|seg| seg.enter < lo);
        ray.insert(at, DexelSegment::new(lo, hi, slot));
    }
    ray_merge_touching(ray);
    // A merge back to one segment returns the ray to its inline slot, so a
    // union of the stock material costs no heap.
    if ray.spilled() && ray.len() <= ray.inline_size() {
        ray.shrink_to_fit();
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
/// Merge each pair of neighbour segments that touch (`exit == enter`) and
/// have the same slot.
fn ray_merge_touching(ray: &mut DexelRay) {
    let mut i = 1;
    while i < ray.len() {
        let prev = ray[i - 1];
        let seg = ray[i];
        if prev.material == seg.material && prev.exit >= seg.enter {
            ray[i - 1].exit = prev.exit.max(seg.exit);
            ray.remove(i);
        } else {
            i += 1;
        }
    }
}

/// The slot of the highest segment, or `None` if the ray is empty.
#[inline]
pub fn ray_top_material(ray: &[DexelSegment]) -> Option<MaterialSlot> {
    ray.last().map(|s| s.material)
}

/// Total material length along this ray.
pub fn ray_material_length(ray: &[DexelSegment]) -> f32 {
    ray.iter().map(|s| s.length()).sum()
}

/// Return the highest material coordinate on this ray, or `None` if empty.
#[inline]
pub fn ray_top(ray: &[DexelSegment]) -> Option<f32> {
    ray.last().map(|s| s.exit)
}

/// Return the lowest material coordinate on this ray, or `None` if empty.
#[inline]
pub fn ray_bottom(ray: &[DexelSegment]) -> Option<f32> {
    ray.first().map(|s| s.enter)
}

/// Total material length above a given Z value along this ray.
///
/// Used by simulation metrics to estimate volume removed when a cutter
/// subtracts material above a surface. Each segment contributes
/// `max(0, exit - max(z, enter))`.
pub fn ray_material_length_above(ray: &[DexelSegment], z: f32) -> f32 {
    let mut sum = 0.0;
    for seg in ray.iter() {
        if seg.exit <= z {
            continue;
        }
        let lower = seg.enter.max(z);
        sum += seg.exit - lower;
    }
    sum
}

// ── Grid axis ───────────────────────────────────────────────────────────

/// Which world axis the rays of a [`DexelGrid`] run along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DexelAxis {
    X,
    Y,
    Z,
}

impl DexelAxis {
    /// Decompose a 3-D point `(x, y, z)` into `(grid_u, grid_v, ray_depth)`
    /// for this axis.
    ///
    /// STK-02: this is the ONE axis permutation table. The grid constructor
    /// ([`DexelGrid::from_bounds`]) and
    /// [`crate::dexel_stock::StockCutDirection::decompose`] both read it, so
    /// a grid's origin and a stamped point can never disagree about which
    /// world component is `u`.
    #[inline]
    pub fn decompose(self, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
        match self {
            Self::Z => (x, y, z), // Z-grid: u=X, v=Y, depth=Z
            Self::Y => (x, z, y), // Y-grid: u=X, v=Z, depth=Y
            Self::X => (y, z, x), // X-grid: u=Y, v=Z, depth=X
        }
    }
}

// ── Grid ────────────────────────────────────────────────────────────────

/// A 2-D grid of dexel rays running along one axis.
///
/// For a Z-grid the grid is indexed by (row=Y, col=X) — matching
/// the heightmap layout — and each ray stores segments
/// along the Z axis.
pub struct DexelGrid {
    /// One ray per cell, row-major. W2.1: private. A reader uses
    /// [`Self::ray`], [`Self::ray_at`] or [`Self::rays()`]; a writer uses
    /// [`Self::ray_mut`], [`Self::ray_mut_at`] or [`Self::set_ray`].
    rays: Vec<DexelRay>,
    pub rows: usize,
    pub cols: usize,
    /// Grid origin in the first planar axis (X for a Z-grid).
    pub origin_u: f64,
    /// Grid origin in the second planar axis (Y for a Z-grid).
    pub origin_v: f64,
    pub cell_size: f64,
    pub axis: DexelAxis,
    /// **Sliver-safe upper bound** on where material may still stand anywhere
    /// inside each cell (parallel to `rays`), along the ray axis' high end.
    ///
    /// A/M10. `rays` answers *"how tall is the column AT this sample point"*,
    /// which is the wrong question for a safety ceiling: the cutter's swept
    /// region is stamped with fractional coverage, so a cell only PARTLY
    /// swept is blended down toward the cut surface (`ray_blend_above`) even
    /// though the unswept fraction still stands at its old height. On a
    /// coarse grid an uncut rib narrower than one cell therefore reads as a
    /// half-cut column; on a fine grid it reads at full stock height. That
    /// difference — not any property of the toolpath — is what made the same
    /// generated chain measure 0 / 15 / 20 rapid collisions at 0.5 / 0.25 /
    /// 0.1 mm (TP15 RCA `234c654`).
    ///
    /// This channel answers the question a descent ceiling actually asks:
    /// *"how high can material be ANYWHERE in this cell"*. It is lowered
    /// only when a stamp covers the cell **completely**, and then only to an
    /// upper bound of the cutter surface across the whole cell — never to
    /// the cell-centre sample. Two consequences follow, and they are the
    /// entire point:
    ///
    /// * it is a pointwise **over**-estimate of the true material top, so a
    ///   clearance derived from it is safe against any verification grid;
    /// * refining the cell can only LOWER it (a finer cell is covered
    ///   completely more often), so it converges downward to the truth
    ///   instead of jumping around it. Resolution stops changing the answer
    ///   in the direction that matters.
    ///
    /// Maintained for high-side (top-down) removal. Low-side cutting cannot
    /// raise a top, so it needs no mirror; where a mutation cannot be proven
    /// to lower the bound the value is simply left high, which fails safe.
    pub conservative_top: Vec<f32>,
    /// S1: `true` once a ray of this grid MAY hold a segment that is not
    /// the stock material ([`Self::union_interval_at`], the carry). The
    /// metric stamp kernels sum the removed volume per slot only when it is
    /// set, so a one-material stock pays nothing. It is never cleared: a
    /// stale `true` costs time, never a wrong number.
    pub has_added_material: bool,
    /// G-LIVELINK: `true` where a stamp of a tool lowered
    /// [`Self::conservative_top`] of the cell (parallel to `rays`), and no
    /// material was added to the cell after that.
    ///
    /// A stamp lowers the bound only where the cutter covers the whole
    /// cell. So in a machined cell the bound is a surface that a tool cut,
    /// and not the top the stock was built with. A link over machined
    /// ground reads this record (`TriDexelStock::machined_under_disc`).
    ///
    /// The writers: [`Self::lower_conservative_top`] sets it (the stamp
    /// kernels). [`Self::union_interval_at`] clears it (a stock change that
    /// adds material). [`Self::from_bounds`] starts it at `false`. A height
    /// test cannot give this answer: a stock change can add material below
    /// the box top, and a stock can stand below its box top with no cut.
    /// It costs one byte for each cell.
    pub machined: Vec<bool>,
    /// G-SIMSCAN F4 (2026-12-08): one [`ToolpathCell`] per ray for the
    /// current toolpath replay; empty outside a replay. The stamp kernels cut
    /// a partly covered cell to the area mean of its sub-sample levels
    /// ([`union_cut_height_above`]), so the count and the order of the stamps
    /// do not change the cell. [`Self::begin_toolpath`] fills it; a clone
    /// does not copy it (8 bytes per cell, only while a replay needs it).
    pub toolpath_cells: Vec<ToolpathCell>,
    /// The sub-sample levels of the partly cut cells of the replay, one pool
    /// per row band of `band_rows` rows (64 bytes for each cell at the edge
    /// of the cut; [`LevelPool`] reuses a released slot).
    pub toolpath_pools: Vec<LevelPool>,
}

/// G-RESTLEVELS: a rectangle of cells on the lattice of a [`DexelGrid`].
///
/// `row0` and `col0` are grid indices of the first cell. They can be
/// negative, and the window can extend past the grid. The cells are
/// row-major: `rows` along V, `cols` along U.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatticeWindow {
    pub row0: isize,
    pub col0: isize,
    pub rows: usize,
    pub cols: usize,
}

impl LatticeWindow {
    /// The number of cells in the window.
    #[must_use]
    pub const fn cell_count(&self) -> usize {
        self.rows * self.cols
    }
}

/// G-RESTLEVELS (`RestUse::LevelMask`): which cells of a [`LatticeWindow`]
/// hold material above one Z level. [`DexelGrid::material_mask`] makes it;
/// the 2D Adaptive planner seeds its material grid from it.
#[derive(Debug, Clone)]
pub struct MaterialMask {
    window: LatticeWindow,
    origin_u: f64,
    origin_v: f64,
    cell_size: f64,
    /// Row-major over `window`, as [`DexelGrid::material_above_mask`].
    material: Vec<bool>,
}

impl MaterialMask {
    /// Does material stand at the planar point (`u`, `v`)? The point reads
    /// the cell that contains it: a grid cell is centred on its ray, so the
    /// cell index is `round((u - origin_u) / cell_size)`, the rule of
    /// [`DexelGrid::world_to_cell`]. A point off the window counts as
    /// material, as a cell off the grid does.
    #[must_use]
    pub fn stands_at(&self, u: f64, v: f64) -> bool {
        let col = ((u - self.origin_u) / self.cell_size).round() as isize - self.window.col0;
        let row = ((v - self.origin_v) / self.cell_size).round() as isize - self.window.row0;
        if col < 0 || row < 0 {
            return true;
        }
        let (row, col) = (row as usize, col as usize);
        if col >= self.window.cols || row >= self.window.rows {
            return true;
        }
        self.material
            .get(row * self.window.cols + col)
            .copied()
            .unwrap_or(true)
    }

    /// The window cells, row-major: `true` where material stands.
    #[must_use]
    pub fn cells(&self) -> &[bool] {
        &self.material
    }
}

impl Clone for DexelGrid {
    fn clone(&self) -> Self {
        Self {
            rays: self.rays.clone(),
            rows: self.rows,
            cols: self.cols,
            origin_u: self.origin_u,
            origin_v: self.origin_v,
            cell_size: self.cell_size,
            axis: self.axis,
            conservative_top: self.conservative_top.clone(),
            has_added_material: self.has_added_material,
            machined: self.machined.clone(),
            toolpath_cells: Vec::new(),
            toolpath_pools: Vec::new(),
        }
    }
}

impl DexelGrid {
    /// Maximum total cells per grid. Prevents OOM from pathologically small
    /// cell sizes on large stock. B2: the value lives in
    /// [`crate::budget::grid::GRID_CELL_CEILING`], the one source of every
    /// grid cap. One column costs [`crate::budget::estimate::dexel_cell_bytes`].
    const MAX_GRID_CELLS: usize = crate::budget::grid::GRID_CELL_CEILING;

    /// Check whether the given cell size would exceed the grid cap for the given extents.
    /// Returns `Some(coarsened_size)` if clamping would occur, `None` if it fits.
    pub fn would_exceed_grid(cell_size: f64, extent_u: f64, extent_v: f64) -> Option<f64> {
        crate::budget::grid::ceiling_clamp(cell_size, extent_u, extent_v)
    }

    /// The cell size a grid over this extent will ACTUALLY use: the request
    /// after the minimum-size floor and the grid-cap coarsening.
    ///
    /// Same arithmetic as [`Self::clamp_cell_size`] but silent, so a caller
    /// can record the effective resolution as measurement provenance without
    /// emitting a second coarsening warning (M1: `SimulationResult::
    /// column_grid_cell_mm` — before it, `resolution_clamped` said *that* the
    /// cell changed and no field said *to what*).
    pub fn effective_cell_size(cell_size: f64, extent_u: f64, extent_v: f64) -> f64 {
        crate::budget::grid::effective_cell(cell_size, extent_u, extent_v)
    }

    /// Adjust cell_size upward if `rows * cols` would exceed [`Self::MAX_GRID_CELLS`].
    fn clamp_cell_size(cell_size: f64, extent_u: f64, extent_v: f64) -> f64 {
        let floored = crate::budget::grid::floor_cell(cell_size);
        match crate::budget::grid::ceiling_clamp(floored, extent_u, extent_v) {
            Some(new_cs) => {
                tracing::warn!(
                    requested_cell_size = floored,
                    clamped_cell_size = new_cs,
                    "Dexel grid would exceed {}M cells — coarsening resolution",
                    Self::MAX_GRID_CELLS / 1_000_000
                );
                new_cs
            }
            None => floored,
        }
    }

    /// Create a grid over `bbox` whose rays run along `axis`.
    ///
    /// The axis permutation comes from [`DexelAxis::decompose`], the one
    /// table [`crate::dexel_stock::StockCutDirection::decompose`] also reads.
    /// Every ray gets a single segment that spans the box along `axis`, and
    /// `conservative_top` starts at the high end of that span.
    /// `cell_size` is clamped to a minimum of 1e-6 if zero or negative.
    ///
    /// STK-02: the three axis constructors below were three copies of this
    /// body. They differed only in the permutation, and the permutation was
    /// already written down in `decompose`.
    pub fn from_bounds(bbox: &BoundingBox3, cell_size: f64, axis: DexelAxis) -> Self {
        let (u_min, v_min, depth_min) = axis.decompose(bbox.min.x, bbox.min.y, bbox.min.z);
        let (u_max, v_max, depth_max) = axis.decompose(bbox.max.x, bbox.max.y, bbox.max.z);
        let cell_size = Self::clamp_cell_size(cell_size, u_max - u_min, v_max - v_min);
        let cols = ((u_max - u_min) / cell_size).ceil() as usize + 1;
        let rows = ((v_max - v_min) / cell_size).ceil() as usize + 1;
        let seg = DexelSegment::new(depth_min as f32, depth_max as f32, MaterialSlot::STOCK);
        let ray: DexelRay = SmallVec::from_buf([seg]);
        let rays = vec![ray; rows * cols];
        Self {
            rays,
            rows,
            cols,
            origin_u: u_min,
            origin_v: v_min,
            cell_size,
            axis,
            conservative_top: vec![depth_max as f32; rows * cols],
            has_added_material: false,
            machined: vec![false; rows * cols],
            toolpath_cells: Vec::new(),
            toolpath_pools: Vec::new(),
        }
    }

    /// G-SIMSCAN F4: start the record of a toolpath replay
    /// ([`ToolpathCell::start`] for every ray, and one empty level pool for
    /// each row band of `band_rows` rows).
    pub fn begin_toolpath(&mut self, from_high: bool, band_rows: usize) {
        self.toolpath_cells.clear();
        self.toolpath_cells.extend(
            self.rays
                .iter()
                .map(|ray| ToolpathCell::start(ray, from_high)),
        );
        let bands = self.rows.div_ceil(band_rows.max(1));
        self.toolpath_pools = (0..bands).map(|_| LevelPool::default()).collect();
    }

    /// End the record: later stamps blend as single stamps.
    pub fn end_toolpath(&mut self) {
        self.toolpath_cells = Vec::new();
        self.toolpath_pools = Vec::new();
    }

    /// Create a Z-grid from a bounding box.
    ///
    /// Every ray gets a single segment spanning `[z_min, z_max]`.
    pub fn z_grid_from_bounds(bbox: &BoundingBox3, cell_size: f64) -> Self {
        Self::from_bounds(bbox, cell_size, DexelAxis::Z)
    }

    /// Create an X-grid from a bounding box.
    ///
    /// Rays run along X, indexed by (Y, Z).  `rows` = Z-cells, `cols` = Y-cells.
    pub fn x_grid_from_bounds(bbox: &BoundingBox3, cell_size: f64) -> Self {
        Self::from_bounds(bbox, cell_size, DexelAxis::X)
    }

    /// Create a Y-grid from a bounding box.
    ///
    /// Rays run along Y, indexed by (X, Z).  `rows` = Z-cells, `cols` = X-cells.
    pub fn y_grid_from_bounds(bbox: &BoundingBox3, cell_size: f64) -> Self {
        Self::from_bounds(bbox, cell_size, DexelAxis::Y)
    }

    /// Convert world (u, v) to cell (row, col).  Returns `None` if outside.
    #[inline]
    pub fn world_to_cell(&self, u: f64, v: f64) -> Option<(usize, usize)> {
        let col_f = (u - self.origin_u) / self.cell_size;
        let row_f = (v - self.origin_v) / self.cell_size;
        if col_f < -0.5 || row_f < -0.5 {
            return None;
        }
        let col = col_f.round() as isize;
        let row = row_f.round() as isize;
        if col < 0 || row < 0 || col >= self.cols as isize || row >= self.rows as isize {
            return None;
        }
        Some((row as usize, col as usize))
    }

    /// Convert cell (row, col) to world (u, v) center coordinates.
    #[inline]
    pub fn cell_to_world(&self, row: usize, col: usize) -> (f64, f64) {
        (
            self.origin_u + col as f64 * self.cell_size,
            self.origin_v + row as f64 * self.cell_size,
        )
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// The segments of the ray at (row, col).
    #[inline]
    pub fn ray(&self, row: usize, col: usize) -> &[DexelSegment] {
        self.rays[row * self.cols + col].as_slice()
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// The write handle of the ray at (row, col).
    #[inline]
    pub fn ray_mut(&mut self, row: usize, col: usize) -> RayMut<'_> {
        RayMut {
            ray: &mut self.rays[row * self.cols + col],
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Top material Z at cell. Returns `None` if the ray is empty.
    ///
    /// Equivalent to `Heightmap::get(row, col)` for cells with material.
    #[inline]
    pub fn top_z_at(&self, row: usize, col: usize) -> Option<f32> {
        let ray = &self.rays[row * self.cols + col];
        ray_top(ray)
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Does any material exist above `z_floor` at this cell?
    #[inline]
    pub fn has_material_above(&self, row: usize, col: usize, z_floor: f32) -> bool {
        let ray = &self.rays[row * self.cols + col];
        ray.iter().any(|seg| seg.exit > z_floor)
    }

    /// G-RESTLEVELS: the window of this grid's lattice that covers the
    /// planar box `[u_min, v_min, u_max, v_max]`, grown by `pad_cells` on
    /// every side.
    ///
    /// The window keeps the lattice of the grid, so each window cell is one
    /// grid cell. It can extend past the grid.
    #[must_use]
    pub fn lattice_window(&self, bbox_uv: [f64; 4], pad_cells: usize) -> LatticeWindow {
        let [u_min, v_min, u_max, v_max] = bbox_uv;
        let cell = self.cell_size;
        let pad = pad_cells as isize;
        let col0 = ((u_min - self.origin_u) / cell).floor() as isize - pad;
        let row0 = ((v_min - self.origin_v) / cell).floor() as isize - pad;
        let col1 = ((u_max - self.origin_u) / cell).ceil() as isize + pad;
        let row1 = ((v_max - self.origin_v) / cell).ceil() as isize + pad;
        LatticeWindow {
            row0,
            col0,
            rows: (row1 - row0 + 1).max(0) as usize,
            cols: (col1 - col0 + 1).max(0) as usize,
        }
    }

    /// The planar centre of the window cell (`row`, `col`).
    #[inline]
    #[must_use]
    pub fn window_cell_centre(&self, window: &LatticeWindow, row: usize, col: usize) -> (f64, f64) {
        (
            self.origin_u + (window.col0 + col as isize) as f64 * self.cell_size,
            self.origin_v + (window.row0 + row as isize) as f64 * self.cell_size,
        )
    }

    /// G-RESTLEVELS: for each cell of `window`, row-major, does material
    /// stand above `z_floor`? This is [`Self::has_material_above`] over a
    /// window.
    ///
    /// A cell off the grid counts as material. The caller then cuts that
    /// cell and never skips it, because the grid holds no answer there.
    #[must_use]
    pub fn material_above_mask(&self, window: &LatticeWindow, z_floor: f32) -> Vec<bool> {
        let mut mask = Vec::with_capacity(window.rows * window.cols);
        for r in 0..window.rows {
            let row = window.row0 + r as isize;
            for c in 0..window.cols {
                let col = window.col0 + c as isize;
                let on_grid = row >= 0
                    && col >= 0
                    && (row as usize) < self.rows
                    && (col as usize) < self.cols;
                mask.push(!on_grid || self.has_material_above(row as usize, col as usize, z_floor));
            }
        }
        mask
    }

    /// [`Self::material_above_mask`] with the lattice it was read on, so a
    /// reader on another grid can look up a point ([`MaterialMask`]).
    #[must_use]
    pub fn material_mask(&self, window: LatticeWindow, z_floor: f32) -> MaterialMask {
        MaterialMask {
            window,
            origin_u: self.origin_u,
            origin_v: self.origin_v,
            cell_size: self.cell_size,
            material: self.material_above_mask(&window, z_floor),
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Total material length at cell (sum of all segment lengths along the ray).
    #[inline]
    pub fn material_length_at(&self, row: usize, col: usize) -> f32 {
        ray_material_length(&self.rays[row * self.cols + col])
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Sliver-safe upper bound on material height anywhere inside this cell.
    /// See [`DexelGrid::conservative_top`] — this is the reading a clearance
    /// ceiling must use, not [`Self::top_z_at`].
    #[inline]
    pub fn conservative_top_at(&self, row: usize, col: usize) -> f32 {
        self.conservative_top[row * self.cols + col]
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// The slot of the top segment at cell, or `None` if the ray is empty.
    /// The display mesh reads it to colour a surface by material (S5).
    #[inline]
    pub fn top_material_at(&self, row: usize, col: usize) -> Option<MaterialSlot> {
        ray_top_material(&self.rays[row * self.cols + col])
    }

    /// Add material of `slot` over `[a, b]` on the ray at a flat cell index
    /// ([`ray_union_interval`]).
    ///
    /// The union can raise the material top, so it RAISES
    /// `conservative_top` to the new top when the new top is higher. The
    /// "lowered only" contract of [`Self::lower_conservative_top`] holds for a
    /// stamp; an addition is the one other writer. A slot other than the
    /// stock sets [`Self::has_added_material`]. An index off the grid adds
    /// nothing.
    pub fn union_interval_at(&mut self, idx: usize, a: f32, b: f32, slot: MaterialSlot) {
        let Some(ray) = self.rays.get_mut(idx) else {
            return;
        };
        ray_union_interval(ray, a, b, slot);
        if let (Some(top), Some(bound)) = (ray_top(ray), self.conservative_top.get_mut(idx))
            && top > *bound
        {
            *bound = top;
        }
        // G-LIVELINK: the cell holds material that no tool cut.
        if let Some(machined) = self.machined.get_mut(idx) {
            *machined = false;
        }
        if !slot.is_stock() {
            self.has_added_material = true;
        }
    }

    /// Remove `[a, b]` from the ray at a flat cell index, from every
    /// material ([`ray_subtract_interval`]).
    ///
    /// `conservative_top` stays as it is: a removal cannot raise a top, and
    /// a bound left high fails safe. `a >= b` and an index off the grid
    /// remove nothing.
    pub fn subtract_interval_at(&mut self, idx: usize, a: f32, b: f32) {
        if a.is_nan() || b.is_nan() || a >= b {
            return;
        }
        if let Some(ray) = self.rays.get_mut(idx) {
            ray_subtract_interval(ray, a, b);
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Lower the sliver-safe bound at a flat cell index — monotone, so a
    /// caller that stamps the same ground twice cannot walk the bound back
    /// up. `surface` must already be an upper bound of the removal surface
    /// across the WHOLE cell, not a cell-centre sample.
    ///
    /// G-LIVELINK: this is the door of the stamp kernels, so a call that
    /// lowers the bound marks the cell [`Self::machined`]. A caller that is
    /// not a tool calls [`Self::lower_conservative_top_no_cut`].
    #[inline]
    pub fn lower_conservative_top(&mut self, idx: usize, surface: f32) {
        if surface < self.conservative_top[idx] {
            self.conservative_top[idx] = surface;
            self.machined[idx] = true;
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// [`Self::lower_conservative_top`] for a caller that is not a tool
    /// (a border clear of a planner, a stock that a test shapes). It does
    /// not mark the cell [`Self::machined`].
    #[inline]
    pub fn lower_conservative_top_no_cut(&mut self, idx: usize, surface: f32) {
        if surface < self.conservative_top[idx] {
            self.conservative_top[idx] = surface;
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// G-LIVELINK: did a stamp lower this cell, with no material added
    /// after it? See [`Self::machined`].
    #[inline]
    pub fn machined_at(&self, row: usize, col: usize) -> bool {
        self.machined[row * self.cols + col]
    }
}

// ── Ray access (W2.1) ───────────────────────────────────────────────────
//
// The ray storage of a grid is private. Every reader gets a ray as a plain
// `&[DexelSegment]`. Every writer gets a `RayMut` (one cell) or a
// `RayBandMut` (the rays of one band). No method gives the storage type, so
// the storage can change without a change at a call site.

impl DexelGrid {
    /// Make a grid from a list of rays, row-major, and the sliver-safe bound
    /// of each cell. The grid has no added material, no machined cell and
    /// no replay record. A fixture uses it to build a stock cell by cell.
    #[must_use]
    pub fn from_rays(
        rows: usize,
        cols: usize,
        origin_uv: (f64, f64),
        cell_size: f64,
        axis: DexelAxis,
        rays: Vec<DexelRay>,
        conservative_top: Vec<f32>,
    ) -> Self {
        debug_assert_eq!(rays.len(), rows * cols, "one ray for each cell");
        debug_assert_eq!(
            conservative_top.len(),
            rows * cols,
            "one bound for each cell"
        );
        Self {
            rays,
            rows,
            cols,
            origin_u: origin_uv.0,
            origin_v: origin_uv.1,
            cell_size,
            axis,
            conservative_top,
            has_added_material: false,
            machined: vec![false; rows * cols],
            toolpath_cells: Vec::new(),
            toolpath_pools: Vec::new(),
        }
    }

    /// The bytes of one cell in the arrays that every grid holds: the ray,
    /// [`Self::conservative_top`] and [`Self::machined`]. Each size comes
    /// from `size_of`. The replay record is not in it: it exists only during
    /// a replay.
    #[must_use]
    pub const fn column_bytes() -> usize {
        std::mem::size_of::<DexelRay>() + std::mem::size_of::<f32>() + std::mem::size_of::<bool>()
    }

    /// The number of cells (`rows * cols`).
    #[inline]
    #[must_use]
    pub fn cell_count(&self) -> usize {
        self.rays.len()
    }

    /// The segments of the ray at a flat cell index, or `None` off the grid.
    #[inline]
    #[must_use]
    pub fn ray_at(&self, idx: usize) -> Option<&[DexelSegment]> {
        self.rays.get(idx).map(|ray| ray.as_slice())
    }

    /// The segments of each ray, row-major.
    #[inline]
    pub fn rays(&self) -> impl ExactSizeIterator<Item = &[DexelSegment]> + '_ {
        self.rays.iter().map(|ray| ray.as_slice())
    }

    /// Do the two grids hold the same segments in each cell? It compares the
    /// segments (`enter`, `exit` and the slot), not the storage.
    #[must_use]
    pub fn rays_eq(&self, other: &Self) -> bool {
        self.rays.len() == other.rays.len() && self.rays().eq(other.rays())
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// The write handle of the ray at a flat cell index.
    #[inline]
    pub fn ray_mut_at(&mut self, idx: usize) -> RayMut<'_> {
        RayMut {
            ray: &mut self.rays[idx],
        }
    }

    /// Replace the ray at a flat cell index with `segs` (sorted, without
    /// overlap).
    #[inline]
    pub fn set_ray(&mut self, idx: usize, segs: &[DexelSegment]) {
        self.ray_mut_at(idx).set(segs);
    }

    /// Copy the rays of the flat cell span `span` from `src`. A span that is
    /// off either grid copies nothing.
    pub(crate) fn copy_rays_from(&mut self, src: &Self, span: std::ops::Range<usize>) {
        if let (Some(d), Some(s)) = (self.rays.get_mut(span.clone()), src.rays.get(span)) {
            d.clone_from_slice(s);
        }
    }

    /// Borrow every per-cell array at one time, for the band split.
    #[inline]
    pub(crate) fn parts_mut(&mut self) -> GridPartsMut<'_> {
        GridPartsMut {
            rays: RayStoreMut {
                rays: &mut self.rays,
                cols: self.cols,
            },
            conservative_top: &mut self.conservative_top,
            machined: &mut self.machined,
            toolpath_cells: &mut self.toolpath_cells,
            toolpath_pools: &mut self.toolpath_pools,
        }
    }
}

/// The write handle of one ray of a grid.
///
/// W2.1: it holds the ray. Each operation calls the free helper of this
/// module, so a write through the handle gives the same bits as the helper.
pub struct RayMut<'a> {
    ray: &'a mut DexelRay,
}

impl RayMut<'_> {
    /// The segments of the ray.
    #[inline]
    #[must_use]
    pub fn segments(&self) -> &[DexelSegment] {
        self.ray.as_slice()
    }

    /// [`ray_subtract_above`].
    #[inline]
    pub fn subtract_above(&mut self, z: f32) {
        ray_subtract_above(self.ray, z);
    }

    /// [`ray_subtract_below`].
    #[inline]
    pub fn subtract_below(&mut self, z: f32) {
        ray_subtract_below(self.ray, z);
    }

    /// [`ray_blend_above`].
    #[inline]
    pub fn blend_above(&mut self, surface: f32, f: f32) {
        ray_blend_above(self.ray, surface, f);
    }

    /// [`ray_blend_below`].
    #[inline]
    pub fn blend_below(&mut self, surface: f32, f: f32) {
        ray_blend_below(self.ray, surface, f);
    }

    /// [`ray_subtract_interval`].
    #[inline]
    pub fn subtract_interval(&mut self, a: f32, b: f32) {
        ray_subtract_interval(self.ray, a, b);
    }

    /// [`ray_union_interval`].
    #[inline]
    pub fn union_interval(&mut self, a: f32, b: f32, slot: MaterialSlot) {
        ray_union_interval(self.ray, a, b, slot);
    }

    /// Remove every segment.
    #[inline]
    pub fn clear(&mut self) {
        self.ray.clear();
    }

    /// Replace the segments with `segs` (sorted, without overlap).
    #[inline]
    pub fn set(&mut self, segs: &[DexelSegment]) {
        *self.ray = segs.iter().copied().collect();
    }
}

/// The rays of one band of rows of a grid.
///
/// W2.1: it holds the rays of the band.
pub(crate) struct RayBandMut<'a> {
    rays: &'a mut [DexelRay],
}

impl RayBandMut<'_> {
    /// The number of cells in the band.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.rays.len()
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "caller derives idx from clamped bounds"
    )]
    /// The segments of the ray at a band-local flat index.
    #[inline]
    pub(crate) fn get(&self, idx: usize) -> &[DexelSegment] {
        self.rays[idx].as_slice()
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "caller derives idx from clamped bounds"
    )]
    /// The write handle of the ray at a band-local flat index.
    #[inline]
    pub(crate) fn get_mut(&mut self, idx: usize) -> RayMut<'_> {
        RayMut {
            ray: &mut self.rays[idx],
        }
    }
}

/// The rays of a whole grid, writable, as [`DexelGrid::parts_mut`] gives
/// them.
pub(crate) struct RayStoreMut<'a> {
    rays: &'a mut [DexelRay],
    cols: usize,
}

impl<'a> RayStoreMut<'a> {
    /// The cells in one band of `band_rows` rows (at least one cell).
    #[inline]
    fn band_cells(&self, band_rows: usize) -> usize {
        band_rows.saturating_mul(self.cols).max(1)
    }

    /// The bands of `band_rows` rows, in row order.
    pub(crate) fn bands(self, band_rows: usize) -> impl Iterator<Item = RayBandMut<'a>> {
        let chunk = self.band_cells(band_rows);
        self.rays.chunks_mut(chunk).map(|rays| RayBandMut { rays })
    }

    /// [`Self::bands`] as a parallel iterator.
    pub(crate) fn par_bands(
        self,
        band_rows: usize,
    ) -> impl rayon::iter::IndexedParallelIterator<Item = RayBandMut<'a>> {
        use rayon::prelude::*;
        let chunk = self.band_cells(band_rows);
        self.rays
            .par_chunks_mut(chunk)
            .map(|rays| RayBandMut { rays })
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "caller derives idx from clamped bounds"
    )]
    /// The write handle of the ray at a flat cell index.
    #[inline]
    pub(crate) fn into_ray_mut(self, idx: usize) -> RayMut<'a> {
        RayMut {
            ray: &mut self.rays[idx],
        }
    }
}

/// Every per-cell array of a grid, borrowed at one time
/// ([`DexelGrid::parts_mut`]).
pub(crate) struct GridPartsMut<'a> {
    pub(crate) rays: RayStoreMut<'a>,
    pub(crate) conservative_top: &'a mut [f32],
    pub(crate) machined: &'a mut [bool],
    pub(crate) toolpath_cells: &'a mut [ToolpathCell],
    pub(crate) toolpath_pools: &'a mut [LevelPool],
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geo::P3;

    fn seg(a: f32, b: f32) -> DexelSegment {
        DexelSegment::new(a, b, MaterialSlot::STOCK)
    }

    /// A segment of slot `k`.
    fn mseg(a: f32, b: f32, k: u8) -> DexelSegment {
        DexelSegment::new(a, b, MaterialSlot(k))
    }

    fn mray(segs: &[(f32, f32, u8)]) -> DexelRay {
        segs.iter().map(|&(a, b, k)| mseg(a, b, k)).collect()
    }

    // ── S1: material per segment ────────────────────────────────────────

    #[test]
    fn union_into_a_gap_fills_only_the_gap_with_the_new_slot() {
        // Stock below 3 and above 7; the union spans 2..8.
        let mut r = mray(&[(0.0, 3.0, 0), (7.0, 10.0, 0)]);
        ray_union_interval(&mut r, 2.0, 8.0, MaterialSlot(1));
        assert_eq!(
            r.as_slice(),
            &[mseg(0.0, 3.0, 0), mseg(3.0, 7.0, 1), mseg(7.0, 10.0, 0)]
        );
    }

    #[test]
    fn union_above_the_top_adds_a_segment_and_extends_past_it() {
        let mut r = mray(&[(0.0, 5.0, 0)]);
        ray_union_interval(&mut r, 4.0, 6.0, MaterialSlot(2));
        assert_eq!(r.as_slice(), &[mseg(0.0, 5.0, 0), mseg(5.0, 6.0, 2)]);
        // An empty ray takes the whole interval.
        let mut empty = DexelRay::new();
        ray_union_interval(&mut empty, 1.0, 2.0, MaterialSlot(2));
        assert_eq!(empty.as_slice(), &[mseg(1.0, 2.0, 2)]);
    }

    #[test]
    fn union_over_existing_material_changes_nothing() {
        let before = mray(&[(0.0, 4.0, 0), (4.0, 9.0, 1)]);
        let mut r = before.clone();
        ray_union_interval(&mut r, 1.0, 8.0, MaterialSlot(3));
        assert_eq!(r, before);
        ray_union_interval(&mut r, 1.0, 8.0, MaterialSlot::STOCK);
        assert_eq!(r, before);
    }

    #[test]
    fn union_merges_touching_segments_of_the_same_slot_only() {
        // Slot 1 at 2..3 and 5..6; a slot-1 union over 3..5 joins them.
        let mut r = mray(&[(0.0, 2.0, 0), (2.0, 3.0, 1), (5.0, 6.0, 1)]);
        ray_union_interval(&mut r, 3.0, 5.0, MaterialSlot(1));
        assert_eq!(r.as_slice(), &[mseg(0.0, 2.0, 0), mseg(2.0, 6.0, 1)]);
        // A slot-2 union that touches the slot-1 segment stays separate.
        ray_union_interval(&mut r, 6.0, 7.0, MaterialSlot(2));
        assert_eq!(
            r.as_slice(),
            &[mseg(0.0, 2.0, 0), mseg(2.0, 6.0, 1), mseg(6.0, 7.0, 2)]
        );
        // A stock union below the stock merges with it.
        let mut s = mray(&[(1.0, 2.0, 0)]);
        ray_union_interval(&mut s, 0.0, 1.0, MaterialSlot::STOCK);
        assert_eq!(s.as_slice(), &[mseg(0.0, 2.0, 0)]);
    }

    #[test]
    fn subtract_through_two_materials_keeps_the_slot_of_each_remaining_part() {
        // Stock 0..5, slot 1 from 5..9.
        let base = mray(&[(0.0, 5.0, 0), (5.0, 9.0, 1)]);

        let mut r = base.clone();
        ray_subtract_above(&mut r, 3.0);
        assert_eq!(r.as_slice(), &[mseg(0.0, 3.0, 0)]);

        let mut r = base.clone();
        ray_subtract_above(&mut r, 7.0);
        assert_eq!(r.as_slice(), &[mseg(0.0, 5.0, 0), mseg(5.0, 7.0, 1)]);

        let mut r = base.clone();
        ray_subtract_below(&mut r, 6.0);
        assert_eq!(r.as_slice(), &[mseg(6.0, 9.0, 1)]);

        // A split of the slot-1 segment keeps slot 1 on both parts.
        let mut r = base.clone();
        ray_subtract_interval(&mut r, 6.0, 7.0);
        assert_eq!(
            r.as_slice(),
            &[mseg(0.0, 5.0, 0), mseg(5.0, 6.0, 1), mseg(7.0, 9.0, 1)]
        );
        // The interval crosses the material boundary.
        let mut r = base.clone();
        ray_subtract_interval(&mut r, 4.0, 6.0);
        assert_eq!(r.as_slice(), &[mseg(0.0, 4.0, 0), mseg(6.0, 9.0, 1)]);

        // A blend keeps the slot too.
        let mut r = base.clone();
        ray_blend_above(&mut r, 3.0, 0.5);
        assert_eq!(r.as_slice(), &[mseg(0.0, 4.0, 0), mseg(5.0, 7.0, 1)]);
        let mut r = base;
        ray_blend_below(&mut r, 9.0, 0.5);
        assert_eq!(r.as_slice(), &[mseg(2.5, 5.0, 0), mseg(7.0, 9.0, 1)]);
    }

    #[test]
    fn grid_union_raises_the_conservative_top_and_marks_added_material() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(2.0, 2.0, 5.0),
        };
        let mut g = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        assert!(!g.has_added_material);
        let idx = g.cols + 1;
        g.ray_mut_at(idx).subtract_above(2.0);
        g.lower_conservative_top(idx, 2.0);
        g.union_interval_at(idx, 1.0, 6.0, MaterialSlot(1));
        assert!(g.has_added_material);
        assert_eq!(g.top_material_at(1, 1), Some(MaterialSlot(1)));
        assert_eq!(g.top_material_at(0, 0), Some(MaterialSlot::STOCK));
        assert_eq!(g.conservative_top_at(1, 1), 6.0);
        assert_eq!(g.ray(1, 1), &[mseg(0.0, 2.0, 0), mseg(2.0, 6.0, 1)]);
    }

    fn ray_from(segs: &[(f32, f32)]) -> DexelRay {
        segs.iter().map(|&(a, b)| seg(a, b)).collect()
    }

    // ── DexelSegment ────────────────────────────────────────────────────

    #[test]
    fn segment_length() {
        let s = seg(2.0, 7.5);
        assert!((s.length() - 5.5).abs() < 1e-6);
    }

    // ── subtract_above ──────────────────────────────────────────────────

    #[test]
    fn subtract_above_single_segment_truncates() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_above(&mut r, 7.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 7.0)]);
    }

    #[test]
    fn subtract_above_removes_entirely_above() {
        let mut r = ray_from(&[(0.0, 3.0), (5.0, 8.0), (9.0, 12.0)]);
        ray_subtract_above(&mut r, 6.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0), seg(5.0, 6.0)]);
    }

    #[test]
    fn subtract_above_below_all_is_noop() {
        let mut r = ray_from(&[(0.0, 3.0), (5.0, 8.0)]);
        ray_subtract_above(&mut r, 20.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0), seg(5.0, 8.0)]);
    }

    #[test]
    fn subtract_above_at_zero_clears() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_above(&mut r, 0.0);
        assert!(r.is_empty());
    }

    // ── subtract_below ──────────────────────────────────────────────────

    #[test]
    fn subtract_below_single_segment_truncates() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_below(&mut r, 3.0);
        assert_eq!(r.as_slice(), &[seg(3.0, 10.0)]);
    }

    #[test]
    fn subtract_below_removes_entirely_below() {
        let mut r = ray_from(&[(0.0, 3.0), (5.0, 8.0), (9.0, 12.0)]);
        ray_subtract_below(&mut r, 6.0);
        assert_eq!(r.as_slice(), &[seg(6.0, 8.0), seg(9.0, 12.0)]);
    }

    #[test]
    fn subtract_below_above_all_is_noop() {
        let mut r = ray_from(&[(5.0, 8.0)]);
        ray_subtract_below(&mut r, 0.0);
        assert_eq!(r.as_slice(), &[seg(5.0, 8.0)]);
    }

    #[test]
    fn subtract_below_at_top_clears() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_below(&mut r, 10.0);
        assert!(r.is_empty());
    }

    // ── blend_above ─────────────────────────────────────────────────────

    #[test]
    fn blend_above_f_zero_is_noop() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_blend_above(&mut r, 5.0, 0.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 10.0)]);
    }

    #[test]
    fn blend_above_f_one_equals_subtract() {
        let mut r = ray_from(&[(0.0, 10.0), (12.0, 15.0)]);
        let mut sub = r.clone();
        ray_blend_above(&mut r, 7.0, 1.0);
        ray_subtract_above(&mut sub, 7.0);
        assert_eq!(r.as_slice(), sub.as_slice());
    }

    #[test]
    fn blend_above_straddle_half_blends_top_half_of_above() {
        // Segment [0, 10], surface 6.0, f=0.5 → above_part = 4, new exit = 10 - 2 = 8.
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_blend_above(&mut r, 6.0, 0.5);
        assert_eq!(r.len(), 1);
        assert!((r[0].enter - 0.0).abs() < 1e-6);
        assert!((r[0].exit - 8.0).abs() < 1e-6);
    }

    #[test]
    fn blend_above_segment_fully_above_partial_shrink() {
        // Segment [6, 10], surface 4.0, f=0.25 → above_part = 4, new exit = 10 - 1 = 9.
        let mut r = ray_from(&[(6.0, 10.0)]);
        ray_blend_above(&mut r, 4.0, 0.25);
        assert!((r[0].exit - 9.0).abs() < 1e-6);
        assert!((r[0].enter - 6.0).abs() < 1e-6);
    }

    #[test]
    fn blend_above_multi_segment() {
        // surface = 2.0, f = 0.5.
        //   [0,1] fully below — untouched.
        //   [3,5] above_lo=3, above_part=2, new_exit = 5 - 1 = 4.
        //   [6,10] above_lo=6, above_part=4, new_exit = 10 - 2 = 8.
        let mut r = ray_from(&[(0.0, 1.0), (3.0, 5.0), (6.0, 10.0)]);
        ray_blend_above(&mut r, 2.0, 0.5);
        assert_eq!(r.len(), 3);
        assert!((r[0].exit - 1.0).abs() < 1e-6);
        assert!((r[1].exit - 4.0).abs() < 1e-6);
        assert!((r[2].enter - 6.0).abs() < 1e-6 && (r[2].exit - 8.0).abs() < 1e-6);
    }

    #[test]
    fn blend_above_clamps_nan_and_overshoot() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_blend_above(&mut r, 5.0, f32::NAN);
        assert_eq!(r.as_slice(), &[seg(0.0, 10.0)]);
        ray_blend_above(&mut r, 5.0, 1.5);
        // Clamped to 1.0 → equivalent to subtract_above.
        assert_eq!(r.as_slice(), &[seg(0.0, 5.0)]);
    }

    #[test]
    fn blend_above_volume_invariant() {
        // Per-stamp volume removed under blend equals f × pre_above_total.
        let mut r = ray_from(&[(0.0, 10.0), (12.0, 16.0)]);
        let surface = 4.0_f32;
        let pre_above = ray_material_length_above(&r, surface) as f64; // 6 + 4 = 10
        let f = 0.4_f32;
        let pre_total = ray_material_length(&r) as f64;
        ray_blend_above(&mut r, surface, f);
        let post_total = ray_material_length(&r) as f64;
        let removed = pre_total - post_total;
        assert!((removed - (f as f64) * pre_above).abs() < 1e-5);
    }

    // ── blend_below ─────────────────────────────────────────────────────

    #[test]
    fn blend_below_f_zero_is_noop() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_blend_below(&mut r, 5.0, 0.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 10.0)]);
    }

    #[test]
    fn blend_below_f_one_equals_subtract() {
        let mut r = ray_from(&[(0.0, 10.0), (12.0, 15.0)]);
        let mut sub = r.clone();
        ray_blend_below(&mut r, 3.0, 1.0);
        ray_subtract_below(&mut sub, 3.0);
        assert_eq!(r.as_slice(), sub.as_slice());
    }

    #[test]
    fn blend_below_straddle_half() {
        // Segment [0, 10], surface 4.0, f=0.5 → below_part = 4, new enter = 0 + 2 = 2.
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_blend_below(&mut r, 4.0, 0.5);
        assert_eq!(r.len(), 1);
        assert!((r[0].enter - 2.0).abs() < 1e-6);
        assert!((r[0].exit - 10.0).abs() < 1e-6);
    }

    // ── subtract_interval ───────────────────────────────────────────────

    #[test]
    fn subtract_interval_splits_segment() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_interval(&mut r, 3.0, 7.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0), seg(7.0, 10.0)]);
    }

    #[test]
    fn subtract_interval_removes_middle() {
        let mut r = ray_from(&[(0.0, 3.0), (5.0, 8.0), (9.0, 12.0)]);
        ray_subtract_interval(&mut r, 4.0, 9.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0), seg(9.0, 12.0)]);
    }

    #[test]
    fn subtract_interval_trims_both_ends() {
        let mut r = ray_from(&[(0.0, 5.0), (7.0, 12.0)]);
        ray_subtract_interval(&mut r, 3.0, 9.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0), seg(9.0, 12.0)]);
    }

    #[test]
    fn subtract_interval_no_overlap_noop() {
        let mut r = ray_from(&[(0.0, 3.0), (7.0, 10.0)]);
        ray_subtract_interval(&mut r, 4.0, 6.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0), seg(7.0, 10.0)]);
    }

    #[test]
    fn subtract_interval_entire_ray() {
        let mut r = ray_from(&[(2.0, 5.0)]);
        ray_subtract_interval(&mut r, 0.0, 10.0);
        assert!(r.is_empty());
    }

    // ── ray helpers ─────────────────────────────────────────────────────

    #[test]
    fn ray_material_length_multi() {
        let r = ray_from(&[(0.0, 3.0), (5.0, 8.0)]);
        assert!((ray_material_length(&r) - 6.0).abs() < 1e-6);
    }

    #[test]
    fn ray_top_bottom() {
        let r = ray_from(&[(2.0, 5.0), (8.0, 11.0)]);
        assert_eq!(ray_top(&r), Some(11.0));
        assert_eq!(ray_bottom(&r), Some(2.0));
    }

    #[test]
    fn ray_top_bottom_empty() {
        let r: DexelRay = SmallVec::new();
        assert_eq!(ray_top(&r), None);
        assert_eq!(ray_bottom(&r), None);
    }

    // ── DexelGrid ───────────────────────────────────────────────────────

    #[test]
    fn z_grid_from_bounds_dimensions() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, -5.0),
            max: P3::new(10.0, 10.0, 5.0),
        };
        let grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        assert_eq!(grid.cols, 11);
        assert_eq!(grid.rows, 11);
        assert_eq!(grid.cell_count(), 121);
        assert_eq!(grid.axis, DexelAxis::Z);
    }

    #[test]
    fn z_grid_initial_segments() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(5.0, 5.0, 10.0),
        };
        let grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        for ray in grid.rays() {
            assert_eq!(ray.len(), 1);
            assert!((ray[0].enter - 0.0).abs() < 1e-6);
            assert!((ray[0].exit - 10.0).abs() < 1e-6);
        }
    }

    #[test]
    fn world_cell_roundtrip() {
        let bbox = BoundingBox3 {
            min: P3::new(10.0, 20.0, 0.0),
            max: P3::new(30.0, 40.0, 5.0),
        };
        let grid = DexelGrid::z_grid_from_bounds(&bbox, 0.5);
        let (u, v) = grid.cell_to_world(4, 6);
        let (row, col) = grid
            .world_to_cell(u, v)
            .expect("cell_to_world output should be inside the grid");
        assert_eq!(row, 4);
        assert_eq!(col, 6);
    }

    #[test]
    fn world_to_cell_out_of_bounds() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 5.0),
        };
        let grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        assert!(grid.world_to_cell(-1.0, 5.0).is_none());
        assert!(grid.world_to_cell(5.0, 11.0).is_none());
    }

    #[test]
    fn grid_ray_access() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(4.0, 4.0, 10.0),
        };
        let mut grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        // Cut one ray
        grid.ray_mut(2, 3).subtract_above(5.0);
        assert_eq!(grid.ray(2, 3)[0].exit, 5.0);
        // Neighbors untouched
        assert_eq!(grid.ray(2, 2)[0].exit, 10.0);
    }

    // ── Compound operations ─────────────────────────────────────────────

    #[test]
    fn top_then_bottom_cut_leaves_middle() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_above(&mut r, 7.0); // remove top 3mm
        ray_subtract_below(&mut r, 2.0); // remove bottom 2mm
        assert_eq!(r.as_slice(), &[seg(2.0, 7.0)]);
    }

    #[test]
    fn through_cut_empties_ray() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_above(&mut r, 7.0);
        ray_subtract_below(&mut r, 2.0);
        // Now remove the middle
        ray_subtract_interval(&mut r, 2.0, 7.0);
        assert!(r.is_empty());
    }

    #[test]
    fn multiple_subtract_above_idempotent() {
        let mut r = ray_from(&[(0.0, 10.0)]);
        ray_subtract_above(&mut r, 5.0);
        ray_subtract_above(&mut r, 5.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 5.0)]);
        // Cutting deeper
        ray_subtract_above(&mut r, 3.0);
        assert_eq!(r.as_slice(), &[seg(0.0, 3.0)]);
    }

    #[test]
    fn interval_subtract_creates_multi_segment() {
        let mut r = ray_from(&[(0.0, 20.0)]);
        ray_subtract_interval(&mut r, 3.0, 7.0);
        ray_subtract_interval(&mut r, 12.0, 15.0);
        assert_eq!(
            r.as_slice(),
            &[seg(0.0, 3.0), seg(7.0, 12.0), seg(15.0, 20.0)]
        );
    }

    // ── X-grid constructor ─────────────────────────────────────────────

    #[test]
    fn x_grid_from_bounds_dimensions() {
        let bbox = BoundingBox3 {
            min: P3::new(-5.0, 0.0, 0.0),
            max: P3::new(15.0, 10.0, 8.0),
        };
        let grid = DexelGrid::x_grid_from_bounds(&bbox, 1.0);
        // cols = Y-cells, rows = Z-cells
        assert_eq!(grid.cols, 11); // (10-0)/1 + 1
        assert_eq!(grid.rows, 9); // (8-0)/1 + 1
        assert_eq!(grid.cell_count(), 9 * 11);
        assert_eq!(grid.axis, DexelAxis::X);
        assert!((grid.origin_u - 0.0).abs() < 1e-10); // y_min
        assert!((grid.origin_v - 0.0).abs() < 1e-10); // z_min
    }

    #[test]
    fn x_grid_initial_segments_span_x() {
        let bbox = BoundingBox3 {
            min: P3::new(-5.0, 0.0, 0.0),
            max: P3::new(15.0, 10.0, 8.0),
        };
        let grid = DexelGrid::x_grid_from_bounds(&bbox, 1.0);
        for ray in grid.rays() {
            assert_eq!(ray.len(), 1);
            assert!((ray[0].enter - (-5.0_f32)).abs() < 1e-6);
            assert!((ray[0].exit - 15.0).abs() < 1e-6);
        }
    }

    // ── Y-grid constructor ─────────────────────────────────────────────

    #[test]
    fn y_grid_from_bounds_dimensions() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, -3.0, 0.0),
            max: P3::new(10.0, 12.0, 6.0),
        };
        let grid = DexelGrid::y_grid_from_bounds(&bbox, 1.0);
        // cols = X-cells, rows = Z-cells
        assert_eq!(grid.cols, 11); // (10-0)/1 + 1
        assert_eq!(grid.rows, 7); // (6-0)/1 + 1
        assert_eq!(grid.cell_count(), 7 * 11);
        assert_eq!(grid.axis, DexelAxis::Y);
        assert!((grid.origin_u - 0.0).abs() < 1e-10); // x_min
        assert!((grid.origin_v - 0.0).abs() < 1e-10); // z_min
    }

    #[test]
    fn y_grid_initial_segments_span_y() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, -3.0, 0.0),
            max: P3::new(10.0, 12.0, 6.0),
        };
        let grid = DexelGrid::y_grid_from_bounds(&bbox, 1.0);
        for ray in grid.rays() {
            assert_eq!(ray.len(), 1);
            assert!((ray[0].enter - (-3.0_f32)).abs() < 1e-6);
            assert!((ray[0].exit - 12.0).abs() < 1e-6);
        }
    }

    #[test]
    fn x_grid_world_cell_roundtrip() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 5.0, 2.0),
            max: P3::new(20.0, 15.0, 10.0),
        };
        let grid = DexelGrid::x_grid_from_bounds(&bbox, 0.5);
        // u=Y, v=Z for X-grid
        let (u, v) = grid.cell_to_world(3, 7);
        let (row, col) = grid
            .world_to_cell(u, v)
            .expect("cell_to_world output should be inside the grid");
        assert_eq!(row, 3);
        assert_eq!(col, 7);
    }

    #[test]
    fn y_grid_world_cell_roundtrip() {
        let bbox = BoundingBox3 {
            min: P3::new(5.0, 0.0, 2.0),
            max: P3::new(15.0, 20.0, 10.0),
        };
        let grid = DexelGrid::y_grid_from_bounds(&bbox, 0.5);
        // u=X, v=Z for Y-grid
        let (u, v) = grid.cell_to_world(3, 7);
        let (row, col) = grid
            .world_to_cell(u, v)
            .expect("cell_to_world output should be inside the grid");
        assert_eq!(row, 3);
        assert_eq!(col, 7);
    }

    #[test]
    fn zero_cell_size_clamped_z_grid() {
        // cell_size=0 should be clamped to budget::grid::MIN_CELL_MM, not cause division by zero.
        // Use a tiny bbox so the clamped cell_size doesn't create a huge grid.
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(1e-5, 1e-5, 1e-5),
        };
        let grid = DexelGrid::z_grid_from_bounds(&bbox, 0.0);
        assert!(
            grid.cell_size > 0.0,
            "cell_size should be clamped above zero"
        );
        assert!(grid.cols > 0);
        assert!(grid.rows > 0);
    }

    #[test]
    fn negative_cell_size_clamped_x_grid() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(1e-5, 1e-5, 1e-5),
        };
        let grid = DexelGrid::x_grid_from_bounds(&bbox, -5.0);
        assert!(
            grid.cell_size > 0.0,
            "cell_size should be clamped above zero"
        );
        assert!(grid.cols > 0);
        assert!(grid.rows > 0);
    }

    #[test]
    fn zero_cell_size_clamped_y_grid() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(1e-5, 1e-5, 1e-5),
        };
        let grid = DexelGrid::y_grid_from_bounds(&bbox, 0.0);
        assert!(
            grid.cell_size > 0.0,
            "cell_size should be clamped above zero"
        );
        assert!(grid.cols > 0);
        assert!(grid.rows > 0);
    }

    // ── DexelGrid query helpers ────────────────────────────────────────

    #[test]
    fn test_top_z_at() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(4.0, 4.0, 10.0),
        };
        let mut grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);

        // Uncut cell should return stock top.
        assert_eq!(grid.top_z_at(0, 0), Some(10.0));

        // Cut a cell and verify top lowered.
        grid.ray_mut(2, 3).subtract_above(5.0);
        assert_eq!(grid.top_z_at(2, 3), Some(5.0));

        // Neighboring cell untouched.
        assert_eq!(grid.top_z_at(2, 2), Some(10.0));

        // Clear a ray entirely and verify None.
        grid.ray_mut(1, 1).clear();
        assert_eq!(grid.top_z_at(1, 1), None);
    }

    #[test]
    fn test_has_material_above() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(2.0, 2.0, 10.0),
        };
        let mut grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);

        // Full stock: material exists above z=5.
        assert!(grid.has_material_above(0, 0, 5.0));

        // Material does NOT exist above the stock top.
        assert!(!grid.has_material_above(0, 0, 10.0));

        // Cut to z=6: material above 5 still exists (exit=6 > 5).
        grid.ray_mut(1, 1).subtract_above(6.0);
        assert!(grid.has_material_above(1, 1, 5.0));

        // But no material above 6.
        assert!(!grid.has_material_above(1, 1, 6.0));

        // Empty ray has no material above anything.
        grid.ray_mut(0, 1).clear();
        assert!(!grid.has_material_above(0, 1, 0.0));
    }

    #[test]
    fn test_material_length_at() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(2.0, 2.0, 10.0),
        };
        let mut grid = DexelGrid::z_grid_from_bounds(&bbox, 1.0);

        // Full stock: length = 10.
        assert!((grid.material_length_at(0, 0) - 10.0).abs() < 1e-6);

        // Cut a gap: subtract interval [3, 7] leaves [0,3] + [7,10] = 6.
        grid.ray_mut(1, 1).subtract_interval(3.0, 7.0);
        assert!((grid.material_length_at(1, 1) - 6.0).abs() < 1e-6);

        // Empty ray: length = 0.
        grid.ray_mut(0, 1).clear();
        assert!((grid.material_length_at(0, 1) - 0.0).abs() < 1e-6);
    }

    // ── W2.1: the ray access interface ──────────────────────────────────

    /// The bits of a segment list: `enter`, `exit` and the slot.
    fn seg_bits(segs: &[DexelSegment]) -> Vec<(u32, u32, u8)> {
        segs.iter()
            .map(|s| (s.enter.to_bits(), s.exit.to_bits(), s.material.0))
            .collect()
    }

    /// A 3 x 4 grid with a different ray in each cell: empty, one segment,
    /// two and three segments, and two slots.
    fn mixed_grid() -> DexelGrid {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(3.0, 2.0, 10.0),
        };
        let mut g = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        assert_eq!((g.rows, g.cols), (3, 4));
        for idx in 0..g.rays.len() {
            let k = idx as f32;
            match idx % 4 {
                0 => g.rays[idx].clear(),
                1 => ray_subtract_above(&mut g.rays[idx], 3.0 + 0.25 * k),
                2 => ray_subtract_interval(&mut g.rays[idx], 2.0, 4.0 + 0.1 * k),
                _ => {
                    ray_subtract_interval(&mut g.rays[idx], 1.0, 2.0);
                    ray_union_interval(&mut g.rays[idx], 10.0, 11.0 + k, MaterialSlot(3));
                    ray_subtract_interval(&mut g.rays[idx], 5.0, 6.0);
                }
            }
        }
        g
    }

    #[test]
    fn the_read_views_give_the_bits_of_the_storage() {
        let g = mixed_grid();
        assert_eq!(g.cell_count(), g.rays.len());
        assert_eq!(g.rays().len(), g.rays.len());
        for (idx, view) in g.rays().enumerate() {
            assert_eq!(seg_bits(view), seg_bits(&g.rays[idx]), "rays() cell {idx}");
            let at = g.ray_at(idx).expect("on the grid");
            assert_eq!(seg_bits(at), seg_bits(&g.rays[idx]), "ray_at cell {idx}");
            let (row, col) = (idx / g.cols, idx % g.cols);
            assert_eq!(
                seg_bits(g.ray(row, col)),
                seg_bits(&g.rays[idx]),
                "ray cell {idx}"
            );
        }
        assert!(g.ray_at(g.rays.len()).is_none());
        // The grid holds a ray of each kind.
        let lens: Vec<usize> = g.rays.iter().map(|r| r.len()).collect();
        for n in [0, 1, 2, 4] {
            assert!(lens.contains(&n), "no ray of {n} segments: {lens:?}");
        }
        assert!(
            g.rays
                .iter()
                .flatten()
                .any(|s| s.material == MaterialSlot(3))
        );
    }

    #[test]
    fn rays_eq_compares_the_segments_and_the_slot() {
        let a = mixed_grid();
        let mut b = mixed_grid();
        assert!(a.rays_eq(&b));
        assert!(a.rays_eq(&a.clone()));
        // A changed slot is a different ray.
        let idx = 3;
        let at = b.rays[idx]
            .iter()
            .position(|s| s.material == MaterialSlot(3))
            .expect("slot 3 segment");
        b.rays[idx][at].material = MaterialSlot(4);
        assert!(!a.rays_eq(&b));
        // A changed bit is a different ray.
        let mut c = mixed_grid();
        c.rays[1][0].exit = f32::from_bits(c.rays[1][0].exit.to_bits() + 1);
        assert!(!a.rays_eq(&c));
        // A different cell count is a different grid.
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(2.0, 2.0, 10.0),
        };
        assert!(!a.rays_eq(&DexelGrid::z_grid_from_bounds(&bbox, 1.0)));
    }

    #[test]
    fn each_ray_mut_operation_gives_the_bits_of_its_helper() {
        type Op = (&'static str, fn(&mut DexelRay), fn(&mut RayMut<'_>));
        let ops: [Op; 10] = [
            (
                "subtract_above",
                |r| ray_subtract_above(r, 4.5),
                |r| r.subtract_above(4.5),
            ),
            (
                "subtract_below",
                |r| ray_subtract_below(r, 2.5),
                |r| r.subtract_below(2.5),
            ),
            (
                "blend_above",
                |r| ray_blend_above(r, 3.3, 0.37),
                |r| r.blend_above(3.3, 0.37),
            ),
            (
                "blend_above full",
                |r| ray_blend_above(r, 3.3, 1.0),
                |r| r.blend_above(3.3, 1.0),
            ),
            (
                "blend_below",
                |r| ray_blend_below(r, 6.1, 0.61),
                |r| r.blend_below(6.1, 0.61),
            ),
            (
                "subtract_interval",
                |r| ray_subtract_interval(r, 7.0, 8.0),
                |r| r.subtract_interval(7.0, 8.0),
            ),
            (
                "union_interval",
                |r| ray_union_interval(r, 1.5, 12.0, MaterialSlot(2)),
                |r| r.union_interval(1.5, 12.0, MaterialSlot(2)),
            ),
            ("clear", |r| r.clear(), |r| r.clear()),
            (
                "set",
                |r| *r = mray(&[(0.5, 1.5, 1), (2.0, 3.0, 0)]),
                |r| r.set(&[mseg(0.5, 1.5, 1), mseg(2.0, 3.0, 0)]),
            ),
            ("set empty", |r| *r = DexelRay::new(), |r| r.set(&[])),
        ];
        for (name, helper, handle) in ops {
            let mut want = mixed_grid();
            let mut got = mixed_grid();
            for idx in 0..want.rays.len() {
                helper(&mut want.rays[idx]);
                let mut ray = got.ray_mut_at(idx);
                handle(&mut ray);
                assert_eq!(
                    seg_bits(ray.segments()),
                    seg_bits(&want.rays[idx]),
                    "{name} cell {idx}: segments()"
                );
            }
            let (row, col) = (2, 3);
            let mut by_row = mixed_grid();
            handle(&mut by_row.ray_mut(row, col));
            let idx = row * by_row.cols + col;
            assert_eq!(
                seg_bits(&by_row.rays[idx]),
                seg_bits(&want.rays[idx]),
                "{name}: ray_mut"
            );
            assert!(got.rays_eq(&want), "{name}");
            for idx in 0..want.rays.len() {
                assert_eq!(
                    seg_bits(&got.rays[idx]),
                    seg_bits(&want.rays[idx]),
                    "{name} {idx}"
                );
            }
        }
    }

    #[test]
    fn set_ray_copy_rays_from_and_from_rays_write_the_same_bits() {
        let src = mixed_grid();
        // set_ray against a direct write of the storage.
        let mut g = mixed_grid();
        let segs = [mseg(1.0, 2.0, 0), mseg(3.0, 4.0, 5)];
        g.set_ray(5, &segs);
        assert_eq!(seg_bits(&g.rays[5]), seg_bits(&segs));
        g.set_ray(6, &[]);
        assert!(g.rays[6].is_empty());

        // copy_rays_from: the span gets the rays of the source; the rest stays.
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(3.0, 2.0, 10.0),
        };
        let fresh = DexelGrid::z_grid_from_bounds(&bbox, 1.0);
        let mut dst = fresh.clone();
        dst.copy_rays_from(&src, 5..9);
        for idx in 0..dst.rays.len() {
            let want = if (5..9).contains(&idx) {
                &src.rays[idx]
            } else {
                &fresh.rays[idx]
            };
            assert_eq!(seg_bits(&dst.rays[idx]), seg_bits(want), "cell {idx}");
        }
        // A span off the grid copies nothing.
        let before = dst.clone();
        dst.copy_rays_from(&src, 10..13);
        assert!(dst.rays_eq(&before));

        // from_rays keeps each ray and each bound.
        let tops: Vec<f32> = (0..src.rays.len()).map(|i| i as f32 * 0.5).collect();
        let built = DexelGrid::from_rays(
            src.rows,
            src.cols,
            (src.origin_u, src.origin_v),
            src.cell_size,
            src.axis,
            src.rays.clone(),
            tops.clone(),
        );
        assert!(built.rays_eq(&src));
        for idx in 0..src.rays.len() {
            assert_eq!(seg_bits(&built.rays[idx]), seg_bits(&src.rays[idx]));
        }
        assert_eq!(built.conservative_top, tops);
        assert!(built.machined.iter().all(|m| !m));
        assert!(!built.has_added_material);
        assert!(built.toolpath_cells.is_empty() && built.toolpath_pools.is_empty());
        assert_eq!(
            (built.rows, built.cols, built.axis),
            (src.rows, src.cols, src.axis)
        );
    }

    #[test]
    fn the_bands_of_parts_mut_cover_each_cell_once_in_order() {
        use rayon::prelude::*;
        let want = mixed_grid();
        for band_rows in [1, 2, 3, 8] {
            let mut g = mixed_grid();
            let cols = g.cols;
            let mut seen = Vec::new();
            for band in g.parts_mut().rays.bands(band_rows) {
                assert!(band.len() <= band_rows * cols);
                for i in 0..band.len() {
                    seen.push(seg_bits(band.get(i)));
                }
            }
            let all: Vec<_> = want.rays.iter().map(|r| seg_bits(r)).collect();
            assert_eq!(seen, all, "serial bands of {band_rows} rows");

            let par: Vec<Vec<_>> = g
                .parts_mut()
                .rays
                .par_bands(band_rows)
                .map(|band| (0..band.len()).map(|i| seg_bits(band.get(i))).collect())
                .collect();
            assert_eq!(par.concat(), all, "parallel bands of {band_rows} rows");

            // A write through a band handle lands on its own cell.
            let mut offset = 0;
            for mut band in g.parts_mut().rays.bands(band_rows) {
                let n = band.len();
                band.get_mut(n - 1).subtract_above(0.75);
                offset += n;
                let mut want_ray = want.rays[offset - 1].clone();
                ray_subtract_above(&mut want_ray, 0.75);
                assert_eq!(seg_bits(band.get(n - 1)), seg_bits(&want_ray));
            }
            assert_eq!(offset, g.rays.len());
        }
        // into_ray_mut writes the cell of its flat index.
        let mut g = mixed_grid();
        g.parts_mut().rays.into_ray_mut(7).subtract_below(9.0);
        let mut want_ray = want.rays[7].clone();
        ray_subtract_below(&mut want_ray, 9.0);
        assert_eq!(seg_bits(&g.rays[7]), seg_bits(&want_ray));
    }

    #[test]
    fn column_bytes_is_the_size_of_the_cell_arrays() {
        assert_eq!(
            DexelGrid::column_bytes(),
            std::mem::size_of::<DexelRay>()
                + std::mem::size_of::<f32>()
                + std::mem::size_of::<bool>()
        );
    }
}
