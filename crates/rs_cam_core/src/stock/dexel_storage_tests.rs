//! W2.2 sentry (sim perf 2026-12-09): the ray storage of a grid keeps every
//! stock bit.
//!
//! The model is a plain `Vec<DexelRay>` (the `SmallVec` ray of W2.1). The
//! free ray helpers of this module write it. The real `DexelGrid` takes the
//! same operations through its interface: `ray_mut`, `ray_mut_at`,
//! `set_ray`, `union_interval_at`, `subtract_interval_at`, the bands of
//! `parts_mut`, `into_ray_mut`, `copy_rays_from`, `clone`, and the stock
//! doors `restore_z_window_from`, `clear_above_at` and `clear_below_at`.
//! A small xorshift generator picks the operations and the values. After
//! each step the test compares every cell of both grids with its model:
//! the segment count, and `enter`, `exit` and the slot of each segment, by
//! bits and in order.
//!
//! The values come from a lattice of 0.5 mm steps, so ends are often equal,
//! and a share of them moves one `f32` step up or down. Unions of several
//! slots and interval cuts inside a segment give rays of two, three and
//! four segments. Blends and cuts take them back to one and to zero.

use super::*;
use crate::dexel_stock::TriDexelStock;
use crate::geo::P3;

/// A xorshift64 generator (Marsaglia 2003): deterministic, no dependency.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // A zero state stays zero; the seed is mixed with an odd constant.
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, num: u64, den: u64) -> bool {
        self.next() % den < num
    }

    /// A coordinate on the 0.5 mm lattice from -1 to 12, moved one `f32`
    /// step up or down in one case of eight.
    fn z(&mut self) -> f32 {
        let base = self.below(27) as f32 * 0.5 - 1.0;
        match self.below(16) {
            0 => base.next_up(),
            1 => base.next_down(),
            _ => base,
        }
    }

    /// An ordered pair of coordinates; one case of eight gives a zero
    /// length.
    fn pair(&mut self) -> (f32, f32) {
        let a = self.z();
        if self.chance(1, 8) {
            return (a, a);
        }
        let b = self.z();
        if a <= b { (a, b) } else { (b, a) }
    }

    /// A blend fraction: the edge cases (NaN, 0, 1, out of range) and
    /// values between.
    fn fraction(&mut self) -> f32 {
        match self.below(10) {
            0 => f32::NAN,
            1 => 0.0,
            2 => 1.0,
            3 => 1.5,
            4 => -0.25,
            5 => 0.5,
            6 => 0.25,
            _ => (self.below(1000) as f32 + 1.0) / 1001.0,
        }
    }

    fn slot(&mut self) -> MaterialSlot {
        MaterialSlot(self.below(4) as u8)
    }

    /// A sorted list of 0 to 5 segments without overlap. Neighbours can
    /// touch, and two touching neighbours can have the same slot.
    fn segments(&mut self) -> Vec<DexelSegment> {
        let n = self.below(6);
        let mut ends: Vec<f32> = (0..2 * n).map(|_| self.z()).collect();
        ends.sort_by(f32::total_cmp);
        ends.chunks(2)
            .map(|p| DexelSegment::new(p[0], p[1], self.slot()))
            .collect()
    }
}

/// One grid under test and its model.
struct Pair {
    stock: TriDexelStock,
    model: Vec<DexelRay>,
}

impl Pair {
    fn new(rows: usize, cols: usize) -> Self {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(cols as f64 - 1.0, rows as f64 - 1.0, 10.0),
        };
        let stock = TriDexelStock::from_bounds(&bbox, 1.0);
        assert_eq!((stock.z_grid.rows, stock.z_grid.cols), (rows, cols));
        let model = stock
            .z_grid
            .rays()
            .map(|r| r.iter().copied().collect())
            .collect();
        Self { stock, model }
    }

    fn grid(&self) -> &DexelGrid {
        &self.stock.z_grid
    }

    fn grid_mut(&mut self) -> &mut DexelGrid {
        &mut self.stock.z_grid
    }
}

/// The counts of the spill moments that a run saw.
#[derive(Default, Debug)]
struct Moments {
    steps: usize,
    /// A step after which at least one cell of the main grid has more than
    /// one segment.
    steps_with_overflow: usize,
    /// A cell went from zero or one segment to more than one.
    spills: usize,
    /// A cell that spilled before, and came back, spilled again.
    respills: usize,
    /// A cell went from more than one segment to one.
    to_one: usize,
    /// A cell went from more than one segment to zero.
    to_zero: usize,
    /// The most segments in one cell.
    max_len: usize,
}

/// Compare every cell of `pair` with its model, by bits.
fn assert_same(pair: &Pair, what: &str, step: usize) {
    let g = pair.grid();
    assert_eq!(g.cell_count(), pair.model.len(), "{what} step {step}");
    for (idx, (got, want)) in g.rays().zip(&pair.model).enumerate() {
        let same = got.len() == want.len()
            && got.iter().zip(want.iter()).all(|(a, b)| {
                a.enter.to_bits() == b.enter.to_bits()
                    && a.exit.to_bits() == b.exit.to_bits()
                    && a.material == b.material
            });
        assert!(
            same,
            "{what} step {step} cell {idx}: got {got:?}, want {:?}",
            want.as_slice()
        );
    }
}

/// The shrink-only cut of one cell in a band: a pure function of the flat
/// index and the step seed, so the order of the bands does not matter.
#[derive(Clone, Copy)]
enum BandCut {
    BlendAbove(f32, f32),
    BlendBelow(f32, f32),
    SubtractAbove(f32),
    SubtractBelow(f32),
    Nothing,
}

impl BandCut {
    fn of(idx: usize, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ (idx as u64).wrapping_mul(0xA24B_AED4_963E_E407));
        let z = rng.z();
        let f = rng.fraction();
        match rng.below(5) {
            0 => Self::BlendAbove(z, f),
            1 => Self::BlendBelow(z, f),
            2 => Self::SubtractAbove(z),
            3 => Self::SubtractBelow(z),
            _ => Self::Nothing,
        }
    }

    fn on_grid(self, ray: &mut RayMut<'_>) {
        match self {
            Self::BlendAbove(z, f) => ray.blend_above(z, f),
            Self::BlendBelow(z, f) => ray.blend_below(z, f),
            Self::SubtractAbove(z) => ray.subtract_above(z),
            Self::SubtractBelow(z) => ray.subtract_below(z),
            Self::Nothing => {}
        }
    }

    fn on_model(self, ray: &mut DexelRay) {
        match self {
            Self::BlendAbove(z, f) => ray_blend_above(ray, z, f),
            Self::BlendBelow(z, f) => ray_blend_below(ray, z, f),
            Self::SubtractAbove(z) => ray_subtract_above(ray, z),
            Self::SubtractBelow(z) => ray_subtract_below(ray, z),
            Self::Nothing => {}
        }
    }
}

/// Apply one random operation to `pair` (and, for a copy, read `other`).
fn step(rng: &mut Rng, pair: &mut Pair, other: &Pair) {
    let idx = rng.below(pair.model.len());
    let kind = rng.below(20);
    if kind < 13 {
        step_on_one_ray(kind, idx, rng, pair);
    } else {
        step_on_the_grid(kind, idx, rng, pair, other);
    }
}

/// The operations on the ray of cell `idx` (`kind` 0 to 12).
fn step_on_one_ray(kind: usize, idx: usize, rng: &mut Rng, pair: &mut Pair) {
    let cols = pair.grid().cols;
    let (row, col) = (idx / cols, idx % cols);
    match kind {
        0 => {
            let z = rng.z();
            pair.grid_mut().ray_mut(row, col).subtract_above(z);
            ray_subtract_above(&mut pair.model[idx], z);
        }
        1 => {
            let z = rng.z();
            pair.grid_mut().ray_mut_at(idx).subtract_below(z);
            ray_subtract_below(&mut pair.model[idx], z);
        }
        2 => {
            let (z, f) = (rng.z(), rng.fraction());
            pair.grid_mut().ray_mut(row, col).blend_above(z, f);
            ray_blend_above(&mut pair.model[idx], z, f);
        }
        3 => {
            let (z, f) = (rng.z(), rng.fraction());
            pair.grid_mut().ray_mut_at(idx).blend_below(z, f);
            ray_blend_below(&mut pair.model[idx], z, f);
        }
        4 | 5 => {
            let (a, b) = rng.pair();
            pair.grid_mut().ray_mut(row, col).subtract_interval(a, b);
            ray_subtract_interval(&mut pair.model[idx], a, b);
        }
        6 => {
            let (a, b) = rng.pair();
            pair.grid_mut().subtract_interval_at(idx, a, b);
            if a < b {
                ray_subtract_interval(&mut pair.model[idx], a, b);
            }
        }
        7..=9 => {
            let (a, b) = rng.pair();
            let slot = rng.slot();
            pair.grid_mut().ray_mut_at(idx).union_interval(a, b, slot);
            ray_union_interval(&mut pair.model[idx], a, b, slot);
        }
        10 => {
            let (a, b) = rng.pair();
            let slot = rng.slot();
            pair.grid_mut().union_interval_at(idx, a, b, slot);
            ray_union_interval(&mut pair.model[idx], a, b, slot);
        }
        11 => {
            pair.grid_mut().ray_mut(row, col).clear();
            pair.model[idx].clear();
        }
        _ => {
            // 12: a whole new ray.
            let segs = rng.segments();
            if rng.chance(1, 2) {
                pair.grid_mut().set_ray(idx, &segs);
            } else {
                pair.grid_mut().ray_mut_at(idx).set(&segs);
            }
            pair.model[idx] = segs.iter().copied().collect();
        }
    }
}

/// The operations on many rays, on the stock or through the bands (`kind`
/// 13 to 19). `idx` is the cell of a one-cell operation.
fn step_on_the_grid(kind: usize, idx: usize, rng: &mut Rng, pair: &mut Pair, other: &Pair) {
    let cells = pair.model.len();
    let cols = pair.grid().cols;
    let rows = pair.grid().rows;
    let (row, col) = (idx / cols, idx % cols);
    match kind {
        13 => {
            // A span of the other grid, often across a band edge; one case
            // of eight runs off the grid and copies nothing.
            let start = rng.below(cells);
            let len = rng.below(3 * cols + 2);
            let end = if rng.chance(1, 8) {
                cells + 1 + len
            } else {
                (start + len).min(cells)
            };
            pair.grid_mut().copy_rays_from(other.grid(), start..end);
            if end <= cells {
                for i in start..end {
                    pair.model[i] = other.model[i].clone();
                }
            }
        }
        14 => {
            let r0 = rng.below(rows);
            let r1 = r0 + rng.below(BAND_ROWS + 2);
            let c0 = rng.below(cols);
            let c1 = c0 + rng.below(cols + 1);
            assert!(
                pair.stock
                    .restore_z_window_from(&other.stock, r0..=r1, c0..=c1)
            );
            for r in r0..=r1.min(rows - 1) {
                for c in c0..=c1.min(cols - 1) {
                    let i = r * cols + c;
                    pair.model[i] = other.model[i].clone();
                }
            }
        }
        15 => {
            let z = rng.z();
            if rng.chance(1, 2) {
                pair.stock.clear_above_at(row, col, z);
                ray_subtract_above(&mut pair.model[idx], z);
            } else {
                pair.stock.clear_below_at(row, col, z);
                ray_subtract_below(&mut pair.model[idx], z);
            }
        }
        16 => {
            // Serial bands: a cut on a few cells of each band, by the
            // band-local index.
            let seed = rng.next();
            let picks: Vec<usize> = (0..4).map(|_| rng.below(band_cells(cols))).collect();
            let model = &mut pair.model;
            for (b, mut band) in pair.stock.z_grid.parts_mut().rays.bands().enumerate() {
                let base = b * band_cells(cols);
                for &local in &picks {
                    if local < band.len() {
                        let cut = BandCut::of(base + local, seed);
                        cut.on_grid(&mut band.get_mut(local));
                        cut.on_model(&mut model[base + local]);
                    }
                }
            }
        }
        17 => {
            // Parallel bands: a cut on every cell.
            use rayon::prelude::*;
            let seed = rng.next();
            let bc = band_cells(cols);
            pair.stock
                .z_grid
                .parts_mut()
                .rays
                .par_bands()
                .enumerate()
                .for_each(|(b, mut band)| {
                    for local in 0..band.len() {
                        BandCut::of(b * bc + local, seed).on_grid(&mut band.get_mut(local));
                    }
                });
            for (i, m) in pair.model.iter_mut().enumerate() {
                BandCut::of(i, seed).on_model(m);
            }
        }
        18 => {
            let z = rng.z();
            pair.grid_mut()
                .parts_mut()
                .rays
                .into_ray_mut(idx)
                .subtract_above(z);
            ray_subtract_above(&mut pair.model[idx], z);
        }
        _ => {
            // A union of two slots over one cell: a quick way back to
            // several segments after the blends drained the ray.
            let (a, b) = rng.pair();
            let (c, d) = rng.pair();
            let (s, t) = (rng.slot(), rng.slot());
            let mut ray = pair.grid_mut().ray_mut_at(idx);
            ray.union_interval(a, b, s);
            ray.subtract_interval(c, d);
            ray.union_interval(c, d, t);
            let m = &mut pair.model[idx];
            ray_union_interval(m, a, b, s);
            ray_subtract_interval(m, c, d);
            ray_union_interval(m, c, d, t);
        }
    }
}

/// Run `ops` random steps on a grid of `rows` x `cols` cells and its side
/// grid (a clone that the run takes again from time to time).
fn run(seed: u64, rows: usize, cols: usize, ops: usize, moments: &mut Moments) {
    let mut rng = Rng::new(seed);
    let mut main = Pair::new(rows, cols);
    let mut side = Pair::new(rows, cols);
    let mut lens: Vec<usize> = main.model.iter().map(|r| r.len()).collect();
    let mut spilled_before = vec![false; lens.len()];
    let mut returned = vec![false; lens.len()];
    for n in 0..ops {
        match rng.below(100) {
            // A clone of the main grid becomes the side grid. Both go on.
            0 => {
                side = Pair {
                    stock: main.stock.checkpoint(),
                    model: main.model.clone(),
                };
            }
            // A clone of the side grid becomes the main grid.
            1 => {
                main = Pair {
                    stock: side.stock.clone(),
                    model: side.model.clone(),
                };
            }
            2..=71 => step(&mut rng, &mut main, &side),
            _ => step(&mut rng, &mut side, &main),
        }
        assert_same(&main, "main", n);
        assert_same(&side, "side", n);
        if n % 64 == 0 {
            pool_rule_holds(main.grid());
            pool_rule_holds(side.grid());
        }
        moments.steps += 1;
        let mut any = false;
        for (i, ray) in main.model.iter().enumerate() {
            let (was, now) = (lens[i], ray.len());
            any |= now > 1;
            moments.max_len = moments.max_len.max(now);
            if was <= 1 && now > 1 {
                moments.spills += 1;
                if spilled_before[i] && returned[i] {
                    moments.respills += 1;
                }
                spilled_before[i] = true;
            }
            if was > 1 && now <= 1 {
                returned[i] = true;
                if now == 1 {
                    moments.to_one += 1;
                } else {
                    moments.to_zero += 1;
                }
            }
            lens[i] = now;
        }
        if any {
            moments.steps_with_overflow += 1;
        }
    }
    pool_rule_holds(main.grid());
    pool_rule_holds(side.grid());
}

/// The pool rule of [`OverflowPool`], band by band:
///
/// - `live` is the sum of the counts of the overflow cells of the band;
/// - the runs lie in the pool and do not overlap;
/// - the pool holds at most `2 * live + cells / BAND_ROWS` segments, and
///   none when `live` is zero;
/// - its capacity is at most twice its length (at least 4).
fn pool_rule_holds(g: &DexelGrid) {
    let chunk = band_cells(g.cols);
    assert_eq!(
        g.overflow.len(),
        g.rays.len().div_ceil(chunk),
        "one pool for each band"
    );
    for (b, (cells, pool)) in g.rays.chunks(chunk).zip(&g.overflow).enumerate() {
        let mut runs: Vec<(usize, usize)> = cells
            .iter()
            .filter_map(|c| match c.kind() {
                CellKind::Overflow { offset, len } => Some((offset, len)),
                CellKind::Empty | CellKind::Single => None,
            })
            .collect();
        let live: usize = runs.iter().map(|r| r.1).sum();
        assert_eq!(pool.live, live, "band {b}: live slots");
        runs.sort_unstable();
        let mut end = 0;
        for &(offset, len) in &runs {
            assert!(len >= 2, "band {b}: an overflow run of {len} segments");
            assert!(offset >= end, "band {b}: two runs overlap");
            end = offset + len;
        }
        assert!(end <= pool.segs.len(), "band {b}: a run past the pool");
        let slack = cells.len().div_ceil(BAND_ROWS);
        assert!(
            pool.segs.len() <= 2 * live + slack,
            "band {b}: the pool holds {} segments for {live} live",
            pool.segs.len()
        );
        // The bytes follow the segments: between two compactions the pool
        // only grows, so the `Vec` doubling keeps the capacity within twice
        // the length (or the smallest capacity of a `Vec` that grew).
        assert!(
            pool.segs.capacity() <= (2 * pool.segs.len()).max(4),
            "band {b}: capacity {} for {} segments",
            pool.segs.capacity(),
            pool.segs.len()
        );
        if live == 0 {
            assert_eq!(
                pool.segs.capacity(),
                0,
                "band {b}: an empty pool holds memory"
            );
        }
    }
}

#[test]
fn every_ray_operation_keeps_the_bits_of_the_reference_model() {
    // (rows, cols): one cell (one band); band edges after rows 4 and 8 with
    // a short last band (5, 9, 17, 13 rows: not a multiple of BAND_ROWS);
    // an exact multiple of BAND_ROWS (24 rows).
    let shapes = [(1, 1), (5, 3), (9, 7), (17, 5), (24, 4), (13, 11)];
    let seeds = [0x5EED_0001_u64, 0x5EED_0002];
    let ops = 17_000;
    let mut moments = Moments::default();
    for &(rows, cols) in &shapes {
        for &seed in &seeds {
            run(
                seed ^ (rows * 131 + cols) as u64,
                rows,
                cols,
                ops,
                &mut moments,
            );
        }
    }
    let total = shapes.len() * seeds.len() * ops;
    assert_eq!(moments.steps, total);
    assert!(total >= 200_000, "{total} steps");
    // The run reaches each spill moment many times.
    assert!(moments.spills >= 10_000, "{moments:?}");
    assert!(moments.respills >= 2_000, "{moments:?}");
    assert!(moments.to_one >= 2_000, "{moments:?}");
    assert!(moments.to_zero >= 1_000, "{moments:?}");
    assert!(moments.max_len >= 4, "{moments:?}");
    assert!(
        moments.steps_with_overflow * 2 >= total,
        "fewer than half of the steps hold an overflow ray: {moments:?}"
    );
}
