//! Repair 5, S3-small: a level leaves no wood that the next level takes in
//! one cut deeper than the one-pass limit
//! (`planning/cut_safety_review_2026-12-23/design_one_pass.md`, A5).
//!
//! A cut of a tool with a core that leaves a plateau goes down at the slope
//! of the core (`CoreZone::clamp_descents`). No path of that level cuts the
//! wedge under the slope, and the next level then takes the wedge and its
//! own pass in one cut. An entry that has no legal descent, and a band that
//! no plan of a level reaches, have the same effect.
//!
//! After the plan of each level but the last, [`complete_level`] finds such
//! wood and cuts it.
//!
//! - **The place** ([`places`]): a wood cell that stands more than the
//!   one-pass limit above the lowest cutter that the next level puts over
//!   ALL of it, and that one legal centre of THIS level takes under the
//!   limit. The read is `stock_top_z_at`. It is the mean of a cell, so it
//!   can only be too low: a cell that it shows is there.
//! - **The line** ([`Walk`]): from an open centre (the tool goes down in
//!   air) over the legal centres that cover the place in full. A tool with a
//!   core only climbs on the way in: it cuts up into the wedge, and a climb
//!   has no core limit. With no open centre it goes to and fro on one line
//!   down to the floor, at the zigzag slope of the core.
//! - **The depth**: the level floor, raised to one Depth/Pass under the
//!   `StripTops` bound in the disc. The bound can only be too high, so it is
//!   the safe read for a cut. Tall wood goes in rounds.
//! - **The same line at a lower level** ([`ShippedLines`]): the bound of a
//!   cell that the disc covers in part stays at the block top, so each level
//!   would take the same air in rounds. On a chord that a visit fed before,
//!   the disc holds no stock above the cutter of that visit.
//!
//! The pass is part of the one-pass promise of a fresh rough
//! (`WallRule::FreshStock`). It has no dial and no depth rule at a segment
//! door: the entry and the cut go through `push_segment_with_stamp`.

use std::collections::{HashMap, VecDeque};

use crate::dexel_stock::TriDexelStock;
use crate::geo::{P2, P3};
use crate::interrupt::{CancelCheck, Cancelled, check_cancel};
use crate::surface::slope::SurfaceHeightmap;
use crate::tool::body::CoreZone;

use super::clearing::{AreaMask, ClearZLevelContext, PlannerCursor, cell_has_material};
use super::intended_floor::level_floor_z;
use super::level_contour::{
    LevelContourStats, MATERIAL_MARGIN_MM, RunStart, StripHold, StripTops, WallRule, emit_run,
    hold_shipped_chords, run_feed_cap, strip_z,
};
use super::path::Adaptive3dSegment;
use super::{Adaptive3dRuntimeEvent, stock_top_z_at};

/// The largest distance between two places that are the same place: the
/// rounding of the arithmetic, far under the last digit of the G-code
/// (0.001 mm).
pub(super) const SAME_PLACE_MM: f64 = 1e-6;

/// The chords that the cuts of this pass fed, over all levels of the plan.
///
/// The stamp of a cut records its fed polyline (`stamp_emitted_segment`):
/// after the simplification, the blend, the chord lift and the core clamp,
/// from where the tool stood. When the tool has fed over a point at a Z, no
/// stock in its disc there stands above the cutter at that Z. A later cut
/// only takes wood, so this stays true. It is true at that point only: the
/// disc of a point beside the chord holds a crescent that the cut did not
/// take. An entry is not recorded.
#[derive(Debug, Clone, Default)]
pub(super) struct ShippedLines {
    /// The pass emits: the stamp records.
    on: bool,
    /// The size of an index cell: the planner cell.
    cell: f64,
    chords: Vec<[P3; 2]>,
    /// The chords that pass each index cell.
    index: HashMap<(i64, i64), Vec<usize>>,
}

impl ShippedLines {
    fn key(&self, p: P2) -> (i64, i64) {
        #[expect(clippy::cast_possible_truncation, reason = "a position in cells")]
        let k = |v: f64| (v / self.cell).floor() as i64;
        (k(p.x), k(p.y))
    }

    /// Record the fed polyline of a cut, while the pass emits.
    pub(super) fn record(&mut self, fed: &[P3]) {
        if !self.on || self.cell <= 0.0 {
            return;
        }
        for pair in fed.windows(2) {
            let &[a, b] = pair else { continue };
            let id = self.chords.len();
            self.chords.push([a, b]);
            let n = crate::util::steps::steps((b.x - a.x).hypot(b.y - a.y), self.cell / 2.0)
                .unwrap_or(1)
                .max(1);
            for j in 0..=n {
                let t = j as f64 / n as f64;
                let key = self.key(P2::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y)));
                let ids = self.index.entry(key).or_default();
                if ids.last() != Some(&id) {
                    ids.push(id);
                }
            }
        }
    }

    /// The highest Z of the tool over the piece `a` to `b` (at most one
    /// planner cell long) when it last fed over it: at each point the lowest
    /// chord that holds the point. `None`: a point of the piece is on no
    /// recorded chord.
    fn over(&self, a: P2, b: P2) -> Option<f64> {
        if self.chords.is_empty() {
            return None;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        // The part of the piece on each chord, with its Z at the two ends.
        let mut parts: Vec<[(f64, f64); 2]> = Vec::new();
        let (ka, kb) = (self.key(a), self.key(b));
        let mut ids: Vec<usize> = Vec::new();
        for kx in ka.0.min(kb.0) - 1..=ka.0.max(kb.0) + 1 {
            for ky in ka.1.min(kb.1) - 1..=ka.1.max(kb.1) + 1 {
                ids.extend(self.index.get(&(kx, ky)).into_iter().flatten());
            }
        }
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let Some(&[p, q]) = self.chords.get(id) else {
                continue;
            };
            let (ux, uy) = (q.x - p.x, q.y - p.y);
            let u_sq = ux * ux + uy * uy;
            // The Z of the chord at the point `t` of the piece, when the
            // chord holds that point.
            let z_at = |t: f64| -> Option<f64> {
                let (x, y) = (a.x + t * dx, a.y + t * dy);
                let s = if u_sq > 0.0 {
                    (((x - p.x) * ux + (y - p.y) * uy) / u_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ((x - p.x - s * ux).hypot(y - p.y - s * uy) <= SAME_PLACE_MM)
                    .then_some(p.z + s * (q.z - p.z))
            };
            let (lo, hi) = if len > SAME_PLACE_MM {
                let t_of = |r: P3| ((r.x - a.x) * dx + (r.y - a.y) * dy) / (len * len);
                let (tp, tq) = (t_of(p), t_of(q));
                (tp.min(tq).clamp(0.0, 1.0), tp.max(tq).clamp(0.0, 1.0))
            } else {
                (0.0, 1.0)
            };
            if let (Some(z_lo), Some(z_hi)) = (z_at(lo), z_at(hi)) {
                parts.push([(lo, z_lo), (hi, z_hi)]);
            }
        }
        let same = if len > SAME_PLACE_MM {
            SAME_PLACE_MM / len
        } else {
            0.0
        };
        let mut ends: Vec<f64> = parts.iter().flatten().map(|e| e.0).collect();
        ends.extend([0.0, 1.0]);
        ends.sort_unstable_by(f64::total_cmp);
        ends.dedup_by(|x, y| *x - *y <= same);
        let mut highest = f64::NEG_INFINITY;
        for pair in ends.windows(2) {
            let &[lo, hi] = pair else { continue };
            let lowest = parts
                .iter()
                .filter(|[from, to]| from.0 <= lo + same && to.0 >= hi - same)
                .map(|&[from, to]| {
                    let z = |t: f64| {
                        if to.0 - from.0 > same {
                            from.1 + (to.1 - from.1) * ((t - from.0) / (to.0 - from.0))
                        } else {
                            from.1.max(to.1)
                        }
                    };
                    z(lo).max(z(hi))
                })
                .fold(f64::INFINITY, f64::min);
            if lowest.is_infinite() {
                return None;
            }
            highest = highest.max(lowest);
        }
        highest.is_finite().then_some(highest)
    }

    /// The one-pass Z at `p`, between its neighbours `from` and `to` on the
    /// line: one Depth/Pass under the cutter of the last visit. `None`: no
    /// visit fed over both pieces.
    fn next_z(&self, [from, p, to]: [P2; 3], depth_per_pass: f64) -> Option<f64> {
        Some(self.over(from, p)?.max(self.over(p, to)?) - depth_per_pass)
    }
}

/// The level that the pass completes.
#[derive(Clone, Copy)]
pub(super) struct LevelStep<'r> {
    pub(super) z_level: f64,
    /// The next level of this plan. `None`: the last level.
    pub(super) next_z: Option<f64>,
    /// The cells of the By Area job.
    pub(super) region: Option<&'r AreaMask>,
}

/// The tool centres of one level on the planner grid.
struct Centres {
    rows: usize,
    cols: usize,
    cell: f64,
    origin: P2,
    /// The level floor of the centre at each cell. `+inf`: no centre of the
    /// level stands there.
    floor: Vec<f64>,
}

impl Centres {
    /// The centres of the level at `z`: inside the boundary clip, the region
    /// clip and the By Area job. `with_material`: only where the level has
    /// material to plan.
    fn of(
        ctx: &ClearZLevelContext<'_>,
        stock: &TriDexelStock,
        surface_hm: &SurfaceHeightmap,
        z: f64,
        region: Option<&AreaMask>,
        with_material: bool,
    ) -> Self {
        let grid = &stock.z_grid;
        let (rows, cols) = (grid.rows, grid.cols);
        let (padded_rows, padded_cols) = (rows + 2, cols + 2);
        let mut padded = vec![true; padded_rows * padded_cols];
        if let Some(clip) = ctx.region_clip.as_ref() {
            clip.restrict_regions(&mut padded, padded_rows, padded_cols);
        }
        let mut floor = Vec::with_capacity(rows * cols);
        for row in 0..rows {
            for col in 0..cols {
                let (x, y) = grid.cell_to_world(row, col);
                let stands = padded
                    .get((row + 1) * padded_cols + col + 1)
                    .copied()
                    .unwrap_or(false)
                    && region.is_none_or(|mask| mask.owns(row, col))
                    && (!with_material
                        || cell_has_material(stock, surface_hm, row, col, z, ctx.stock_to_leave))
                    && ctx.centre_clip.is_none_or(|clip| clip.contains(x, y));
                floor.push(if stands {
                    level_floor_z(
                        surface_hm.z_or_bbox_floor_at(row, col),
                        ctx.stock_to_leave,
                        z,
                    )
                } else {
                    f64::INFINITY
                });
            }
        }
        Self {
            rows,
            cols,
            cell: grid.cell_size,
            origin: P2::new(grid.origin_u, grid.origin_v),
            floor,
        }
    }

    fn at(&self, i: usize) -> f64 {
        self.floor.get(i).copied().unwrap_or(f64::INFINITY)
    }

    fn point(&self, i: usize) -> P2 {
        P2::new(
            self.origin.x + (i % self.cols) as f64 * self.cell,
            self.origin.y + (i / self.cols) as f64 * self.cell,
        )
    }

    /// The cell `(dr, dc)` from the cell `i`, inside the grid.
    fn step(&self, i: usize, dr: isize, dc: isize) -> Option<usize> {
        let row = (i / self.cols)
            .checked_add_signed(dr)
            .filter(|&v| v < self.rows)?;
        let col = (i % self.cols)
            .checked_add_signed(dc)
            .filter(|&v| v < self.cols)?;
        Some(row * self.cols + col)
    }

    /// The cell nearest `p`, clamped to the grid.
    fn nearest(&self, p: P2) -> usize {
        let index = |v: f64, n: usize| -> usize {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to 0..n before the cast"
            )]
            {
                (v / self.cell)
                    .round()
                    .clamp(0.0, n.saturating_sub(1) as f64) as usize
            }
        };
        index(p.y - self.origin.y, self.rows) * self.cols + index(p.x - self.origin.x, self.cols)
    }

    /// The points of the chord from the centre `a` to the centre `b`, half a
    /// cell apart at most, `a` left out.
    fn chord(&self, a: usize, b: usize) -> impl Iterator<Item = P2> + use<> {
        let (from, to) = (self.point(a), self.point(b));
        let n = crate::util::steps::steps((to.x - from.x).hypot(to.y - from.y), self.cell / 2.0)
            .unwrap_or(1)
            .max(1);
        (1..=n).map(move |j| {
            let t = j as f64 / n as f64;
            P2::new(from.x + t * (to.x - from.x), from.y + t * (to.y - from.y))
        })
    }

    /// True when the tool can feed from `a` to `b` on the straight line: each
    /// point of it is a centre of the level, and none stands on a wall (its
    /// floor is at most one cell above the higher end, the rule of
    /// `level_contour::grow_open_side`).
    fn sees(&self, a: usize, b: usize) -> bool {
        let ceiling = self.at(a).max(self.at(b)) + self.cell;
        self.chord(a, b)
            .all(|p| self.at(self.nearest(p)) <= ceiling)
    }

    /// The centres with the outermost ring of cells taken off: where the
    /// line of a plan can stand. It is one cell plus the cut tolerance inside
    /// the raw outline (`level_contour::contour_line_inset`), and that
    /// outline is half a cell outside the outermost centres.
    fn inside(self) -> Self {
        let floor = (0..self.floor.len())
            .map(|i| {
                let inner = NEIGHBOURS
                    .iter()
                    .all(|&(dr, dc)| self.step(i, dr, dc).is_some_and(|n| self.at(n).is_finite()));
                if inner { self.at(i) } else { f64::INFINITY }
            })
            .collect();
        Self { floor, ..self }
    }
}

/// The eight neighbours of a cell.
const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// The disc of the tool on the planner grid.
struct Disc {
    /// Each cell whose centre the disc holds, with the cutter height over
    /// it; `true`: the disc covers the cell in full (the coverage of the
    /// stamp).
    cells: Vec<(isize, isize, f64, bool)>,
    /// The reach of the disc in cells.
    reach: isize,
}

impl Disc {
    fn of(ctx: &ClearZLevelContext<'_>, cell: f64) -> Self {
        let r_sq = ctx.tool_radius * ctx.tool_radius;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a radius over a cell size, positive and small"
        )]
        let reach = (ctx.tool_radius / cell).floor().max(0.0) as isize;
        let mut cells = Vec::new();
        for dr in -reach..=reach {
            for dc in -reach..=reach {
                let (du, dv) = (dc as f64 * cell, dr as f64 * cell);
                let d_sq = du * du + dv * dv;
                if d_sq > r_sq {
                    continue;
                }
                let height = ctx
                    .lut
                    .height_at_dist_sq(d_sq.min(ctx.lut.radius_sq()))
                    .unwrap_or(0.0);
                let full = TriDexelStock::disc_cell_coverage(du, dv, r_sq, cell) >= 1.0;
                cells.push((dr, dc, height, full));
            }
        }
        Self { cells, reach }
    }
}

/// The lowest value of `values` in the square of `reach` cells round each
/// cell: a bound for the read of a disc.
fn lowest_in_square(values: &[f64], cols: usize, reach: isize) -> Vec<f64> {
    let pass = |from: &[f64], stride: usize, row_bound: bool| -> Vec<f64> {
        (0..from.len())
            .map(|i| {
                (-reach..=reach)
                    .filter_map(|k| {
                        let j = i.checked_add_signed(k * stride.cast_signed())?;
                        if row_bound && j / cols != i / cols {
                            return None;
                        }
                        from.get(j).copied()
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .collect()
    };
    if cols == 0 {
        return Vec::new();
    }
    pass(&pass(values, 1, true), cols, false)
}

/// The wood cells to cut at a level.
struct Places {
    /// The lowest cutter that the next level puts over all of each cell.
    /// `-inf`: not a place.
    next_cutter: Vec<f64>,
    count: usize,
}

impl Places {
    fn at(&self, i: usize) -> f64 {
        self.next_cutter
            .get(i)
            .copied()
            .unwrap_or(f64::NEG_INFINITY)
    }

    fn take(&mut self, i: usize) {
        if let Some(z) = self.next_cutter.get_mut(i)
            && z.is_finite()
        {
            *z = f64::NEG_INFINITY;
            self.count -= 1;
        }
    }

    fn cells(&self) -> impl Iterator<Item = usize> + '_ {
        self.next_cutter
            .iter()
            .enumerate()
            .filter_map(|(i, z)| z.is_finite().then_some(i))
    }
}

/// The places of a level (module text). `spent`: the cells that a visit did
/// not lower.
fn places(
    ctx: &ClearZLevelContext<'_>,
    stock: &TriDexelStock,
    here: &Centres,
    next: &Centres,
    disc: &Disc,
    spent: &[bool],
) -> Places {
    let bound = lowest_in_square(&next.floor, next.cols, disc.reach);
    let mut out = Places {
        next_cutter: vec![f64::NEG_INFINITY; here.floor.len()],
        count: 0,
    };
    for (i, slot) in out.next_cutter.iter_mut().enumerate() {
        let top = stock_top_z_at(stock, i / here.cols, i % here.cols);
        let bound = bound.get(i).copied().unwrap_or(f64::INFINITY);
        if !ctx.one_pass.over_limit(top - bound) || spent.get(i).copied().unwrap_or(false) {
            continue;
        }
        let lowest = disc
            .cells
            .iter()
            .filter(|cell| cell.3)
            .filter_map(|&(dr, dc, height, _)| Some(next.at(next.step(i, dr, dc)?) + height))
            .fold(f64::INFINITY, f64::min);
        if !ctx.one_pass.over_limit(top - lowest) {
            continue;
        }
        let reached = disc.cells.iter().any(|&(dr, dc, height, full)| {
            full && here
                .step(i, dr, dc)
                .is_some_and(|c| !ctx.one_pass.over_limit(here.at(c) + height - lowest))
        });
        if reached {
            *slot = lowest;
            out.count += 1;
        }
    }
    out
}

/// The line of the tool over the places of one round.
struct Walk<'a> {
    ctx: &'a ClearZLevelContext<'a>,
    here: &'a Centres,
    disc: &'a Disc,
    core: Option<CoreZone>,
}

impl Walk<'_> {
    /// The count of the place cells that the tool takes under the limit when
    /// it stands at the centre `c` at `z`.
    fn gain(&self, left: &Places, c: usize, z: f64) -> usize {
        if z.is_infinite() {
            return 0;
        }
        self.disc
            .cells
            .iter()
            .filter(|&&(dr, dc, height, full)| {
                full && self.here.step(c, dr, dc).is_some_and(|w| {
                    let next = left.at(w);
                    next.is_finite() && !self.ctx.one_pass.over_limit(z + height - next)
                })
            })
            .count()
    }

    /// The points of the chord `a` to `b` with the Z of the tool, from the Z
    /// `from`: the floor, but a tool with a core goes down no steeper than
    /// its slope.
    fn glide(&self, a: usize, from: f64, b: usize) -> Vec<P3> {
        let mut at = self.here.point(a);
        let mut z = from;
        self.here
            .chord(a, b)
            .map(|p| {
                let floor = self.here.at(self.here.nearest(p));
                z = match self.core.as_ref() {
                    Some(core) => {
                        floor.max(z - core.max_descent_slope() * (p.x - at.x).hypot(p.y - at.y))
                    }
                    None => floor,
                };
                at = p;
                P3::new(p.x, p.y, z)
            })
            .collect()
    }

    /// Take from `left` the cells that the tool takes at `path`.
    fn sweep(&self, left: &mut Places, path: &[P3]) {
        let r_sq = self.ctx.tool_radius * self.ctx.tool_radius;
        for p in path {
            let c = self.here.nearest(P2::new(p.x, p.y));
            for dr in -self.disc.reach - 1..=self.disc.reach + 1 {
                for dc in -self.disc.reach - 1..=self.disc.reach + 1 {
                    let Some(w) = self.here.step(c, dr, dc) else {
                        continue;
                    };
                    let next = left.at(w);
                    if next.is_infinite() {
                        continue;
                    }
                    let q = self.here.point(w);
                    let (du, dv) = (q.x - p.x, q.y - p.y);
                    if TriDexelStock::disc_cell_coverage(du, dv, r_sq, self.here.cell) < 1.0 {
                        continue;
                    }
                    let height = self
                        .ctx
                        .lut
                        .height_at_dist_sq((du * du + dv * dv).min(self.ctx.lut.radius_sq()))
                        .unwrap_or(0.0);
                    if !self.ctx.one_pass.over_limit(p.z + height - next) {
                        left.take(w);
                    }
                }
            }
        }
    }

    /// The way from the nearest open centre to a centre that takes a place
    /// cell: a breadth-first search from all such centres. An open centre
    /// has no stock above its floor in the disc that the entry reads, so the
    /// tool goes down there in air. From there a tool with a core only
    /// climbs. `Err`: no way to an open centre; the centres that take a
    /// place cell.
    fn way_in(&self, stock: &TriDexelStock, left: &Places) -> Result<Vec<usize>, Vec<usize>> {
        let mut from: Vec<Option<usize>> = vec![None; self.here.floor.len()];
        let mut sources = Vec::new();
        for w in left.cells() {
            for &(dr, dc, height, full) in &self.disc.cells {
                if let Some(c) = self.here.step(w, dr, dc)
                    && full
                    && !self
                        .ctx
                        .one_pass
                        .over_limit(self.here.at(c) + height - left.at(w))
                    && let Some(slot) = from.get_mut(c)
                    && slot.is_none()
                {
                    *slot = Some(c);
                    sources.push(c);
                }
            }
        }
        sources.sort_unstable();
        let mut queue: VecDeque<usize> = sources.iter().copied().collect();
        while let Some(c) = queue.pop_front() {
            let p = self.here.point(c);
            let open = stock
                .max_conservative_top_z_in_disc(p.x, p.y, self.ctx.entry_floor_radius)
                .is_none_or(|top| top <= self.here.at(c) + 1e-6);
            if open {
                let mut way = vec![c];
                let mut at = c;
                while let Some(Some(back)) = from.get(at).copied() {
                    if back == at {
                        break;
                    }
                    way.push(back);
                    at = back;
                }
                return Ok(self.straight(&way));
            }
            for (dr, dc) in NEIGHBOURS {
                if let Some(n) = self.here.step(c, dr, dc)
                    && (self.here.at(n) - self.here.at(c)).abs() <= self.here.cell
                    && (self.core.is_none() || self.here.at(n) <= self.here.at(c) + 1e-6)
                    && let Some(slot) = from.get_mut(n)
                    && slot.is_none()
                {
                    *slot = Some(c);
                    queue.push_back(n);
                }
            }
        }
        Err(sources)
    }

    /// `way` with each point dropped that the tool can pass on a straight
    /// line. A tool with a core passes no floor above the end of the line:
    /// after such a rise the slope of the core holds the tool above the
    /// floor of the place, and the run takes no cell of it.
    fn straight(&self, way: &[usize]) -> Vec<usize> {
        let mut out: Vec<usize> = way.first().copied().into_iter().collect();
        for pair in way.windows(2) {
            if let (&[a, b], Some(&last)) = (pair, out.last())
                && !(self.here.sees(last, b) && self.climbs(last, b))
            {
                out.push(a);
            }
        }
        if way.len() > 1 {
            out.extend(way.last().copied());
        }
        out
    }

    /// True when a tool with a core that feeds from the floor of `a` to `b`
    /// arrives on the floor of `b`. Always true for a centre-cutting tool.
    fn climbs(&self, a: usize, b: usize) -> bool {
        let end = self.here.at(b) + 1e-6;
        self.core.is_none()
            || (self.here.at(a) <= end
                && self
                    .here
                    .chord(a, b)
                    .all(|p| self.here.at(self.here.nearest(p)) <= end))
    }

    /// The centres within one tool diameter of `at` that the tool can feed to
    /// on a straight line, with their distance in cells squared.
    fn round_about(&self, at: usize) -> Vec<(isize, usize)> {
        let span = 2 * self.disc.reach;
        let mut found = Vec::new();
        for dr in -span..=span {
            for dc in -span..=span {
                if let Some(c) = self.here.step(at, dr, dc)
                    && c != at
                    && self.here.at(c).is_finite()
                {
                    found.push((dr * dr + dc * dc, c));
                }
            }
        }
        found
    }

    /// The centre that the tool can feed to from `at` with the least rise of
    /// the floor; a tie goes to the nearest, then to the grid order. A line
    /// up a wall holds its first point high too, and the place stays.
    fn beside(&self, at: usize) -> Option<usize> {
        let floor = self.here.at(at);
        self.round_about(at)
            .into_iter()
            .filter(|&(_, c)| self.here.sees(at, c))
            .min_by(|a, b| {
                let rise = |c: usize| (self.here.at(c) - floor).max(0.0);
                rise(a.1).total_cmp(&rise(b.1)).then(a.cmp(b))
            })
            .map(|(_, c)| c)
    }

    /// The path to the next centre from the centre `at` at `z`: of the
    /// centres round about, the one that takes the most place cells; a tie
    /// goes to the nearest, then to the grid order.
    fn next(&self, left: &Places, at: usize, z: f64) -> Option<(usize, Vec<P3>)> {
        let mut found: Vec<(usize, isize, usize)> = self
            .round_about(at)
            .into_iter()
            .filter_map(|(d, c)| {
                let gain = self.gain(left, c, self.here.at(c));
                (gain > 0).then_some((gain, d, c))
            })
            .collect();
        found.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        found.into_iter().find_map(|(_, _, c)| {
            if !self.here.sees(at, c) {
                return None;
            }
            let path = self.glide(at, z, c);
            // The slope can hold the tool above the floor of the centre.
            let end = path.last()?.z;
            (self.gain(left, c, end) > 0).then_some((c, path))
        })
    }

    /// The highest `StripTops` bound in the disc of the centre `c`, less the
    /// cutter profile.
    fn strip_top(&self, strip: &StripTops, c: usize) -> f64 {
        self.disc
            .cells
            .iter()
            .filter_map(|&(dr, dc, height, _)| {
                let w = self.here.step(c, dr, dc)?;
                Some(strip.at(w / self.here.cols, w % self.here.cols) - height)
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The start of a run on standing wood, on the lowest of `sources`. A
    /// centre-cutting tool enters there. A tool with a core stands on the
    /// wood and goes to and fro on the longest line round about, down to the
    /// floor at the slope of a zigzag ramp. Empty: no line is as long as
    /// the least leg of such a ramp.
    fn start_on_wood(&self, strip: &StripTops, sources: Vec<usize>) -> Vec<usize> {
        let Some((top, first)) = sources
            .into_iter()
            .map(|c| (self.strip_top(strip, c), c))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        else {
            return Vec::new();
        };
        let Some(core) = self.core.as_ref() else {
            return vec![first];
        };
        let floor = self.here.at(first);
        let far = self
            .round_about(first)
            .into_iter()
            .filter(|&(_, c)| {
                (self.here.at(c) - floor).abs() <= 1e-6
                    && self.here.sees(first, c)
                    && self.climbs(c, first)
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        let Some((d, far)) = far else {
            return Vec::new();
        };
        let leg = (d as f64).sqrt() * self.here.cell;
        if leg < core.min_ramp_leg_mm() {
            return Vec::new();
        }
        let legs = crate::util::steps::steps((top - floor) / core.max_ramp_slope(), leg)
            .unwrap_or(1)
            .max(1);
        // One leg more: the last leg cuts the line at the floor.
        (0..=legs + 1)
            .map(|k| if k % 2 == 0 { first } else { far })
            .collect()
    }

    /// The centres of the next run, and whether it starts in the open. The
    /// cells that it takes leave `left`. Empty: the wood that is left has no
    /// legal way down, or the run takes no cell, so it is not emitted and the
    /// visits of the round end.
    fn run(
        &self,
        stock: &TriDexelStock,
        strip: &StripTops,
        left: &mut Places,
    ) -> (Vec<usize>, bool) {
        let had = left.count;
        let (mut run, open) = match self.way_in(stock, left) {
            Ok(way) => (way, true),
            Err(sources) => (self.start_on_wood(strip, sources), false),
        };
        let Some(&first) = run.first() else {
            return (run, open);
        };
        // On wood the start takes the line down to the floor, so the marks
        // read the floor there.
        let mut z = self.here.at(first);
        let p = self.here.point(first);
        self.sweep(left, &[P3::new(p.x, p.y, z)]);
        for pair in run.windows(2) {
            if let &[a, b] = pair {
                let path = self.glide(a, z, b);
                self.sweep(left, &path);
                z = path.last().map_or(z, |p| p.z);
            }
        }
        while left.count > 0
            && let Some(&at) = run.last()
            && let Some((c, path)) = self.next(left, at, z)
        {
            self.sweep(left, &path);
            z = path.last().map_or(z, |p| p.z);
            run.push(c);
        }
        if left.count >= had {
            run.clear();
        }
        // One centre can take every cell. The emitter ships no cut of one
        // point, and the entry goes with the cut.
        if let &[only] = run.as_slice() {
            run.extend(self.beside(only));
        }
        (run, open)
    }
}

/// Cut the wood of the level that the next level would take over the
/// one-pass limit (module text). Nothing on remaining stock, at the last
/// level and for a level with no such wood: the plan is then the same, bit
/// for bit.
pub(super) fn complete_level(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &mut TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    step: LevelStep<'_>,
    segments: &mut Vec<Adaptive3dSegment>,
    cursor: &mut PlannerCursor,
    cancel: &dyn CancelCheck,
) -> Result<LevelContourStats, Cancelled> {
    let mut stats = LevelContourStats {
        min_factor: 1.0,
        ..LevelContourStats::default()
    };
    let cell = material_stock.z_grid.cell_size;
    let fresh = ctx
        .wall_pass
        .as_ref()
        .is_some_and(|wall| wall.rule == WallRule::FreshStock);
    let Some(next_z) = step.next_z.filter(|_| fresh && cell > 0.0) else {
        return Ok(stats);
    };
    let z_level = step.z_level;
    let disc = Disc::of(ctx, cell);
    let here = Centres::of(ctx, material_stock, surface_hm, z_level, step.region, false);
    let next = Centres::of(ctx, material_stock, surface_hm, next_z, step.region, true).inside();
    let walk = Walk {
        ctx,
        here: &here,
        disc: &disc,
        core: crate::tool::body::core_of(ctx.cutter),
    };
    let mut spent = vec![false; here.floor.len()];
    let mut strip: Option<StripTops> = None;
    let mut rounds = 0usize;
    loop {
        check_cancel(cancel)?;
        let mut left = places(ctx, material_stock, &here, &next, &disc, &spent);
        if left.count == 0 {
            break;
        }
        rounds += 1;
        let before: Vec<(usize, f64)> = left
            .cells()
            .map(|i| {
                (
                    i,
                    stock_top_z_at(material_stock, i / here.cols, i % here.cols),
                )
            })
            .collect();
        if strip.is_none() {
            segments.push(Adaptive3dSegment::Marker(
                Adaptive3dRuntimeEvent::WaterlineCleanup,
            ));
        }
        let state = strip.get_or_insert_with(|| StripTops::new(material_stock, segments.len()));
        while left.count > 0 {
            check_cancel(cancel)?;
            let (centres, open) = walk.run(material_stock, state, &mut left);
            if centres.is_empty() {
                break;
            }
            let hold = StripHold {
                state,
                surface_hm,
                z_level,
            };
            // The one-pass Z at a point of the line: the `StripTops` read, or
            // the last visit to the same place when that is lower.
            let stock: &TriDexelStock = material_stock;
            let lines = &cursor.shipped;
            let read = |line: [P2; 3]| {
                let [_, p, _] = line;
                let (z, floor) = strip_z(ctx, stock, hold, p);
                if z <= floor {
                    return z;
                }
                lines
                    .next_z(line, ctx.depth_per_pass)
                    .map_or(z, |again| z.min(again.max(floor)))
            };
            let mut path = depths(&here, &centres, read);
            // No open centre and a tool with a core: the run starts on the
            // wood, and the core clamp of the cut gives the slope down.
            if !open
                && walk.core.is_some()
                && let Some(first) = path.first_mut()
                && let Some(top) =
                    material_stock.max_conservative_top_z_in_disc(first.x, first.y, ctx.tool_radius)
            {
                first.z = first.z.max(top);
            }
            let path = hold_shipped_chords(ctx, path, cell, read);
            let top_at = |row: usize, col: usize| stock_top_z_at(stock, row, col);
            let cap = run_feed_cap(ctx, stock, &top_at, &path, &mut stats);
            tracing::debug!(
                z = z_level,
                rounds,
                open,
                centres = centres.len(),
                length = crate::geo::polyline_length(&path),
                cap = ?cap,
                start = ?path.first(),
                end = ?path.last(),
                "complete_level run"
            );
            let recorded = cursor.shipped.chords.len();
            cursor.shipped.cell = cell;
            cursor.shipped.on = true;
            if let Some(&entry) = path.first() {
                emit_run(
                    ctx,
                    material_stock,
                    RunStart::Entry(entry),
                    path,
                    cap,
                    segments,
                    cursor,
                    &mut stats,
                );
            }
            cursor.shipped.on = false;
            for &[a, b] in cursor.shipped.chords.get(recorded..).unwrap_or(&[]) {
                state.lower_under(ctx.lut, a, b);
            }
        }
        // A cell that a visit did not lower takes no other visit, so the
        // rounds end.
        let mut lowered = 0usize;
        for &(i, top) in &before {
            if stock_top_z_at(material_stock, i / here.cols, i % here.cols)
                < top - MATERIAL_MARGIN_MM
            {
                lowered += 1;
            } else if let Some(s) = spent.get_mut(i) {
                *s = true;
            }
        }
        tracing::debug!(
            z = z_level,
            rounds,
            cells = before.len(),
            lowered,
            "complete_level round"
        );
    }
    Ok(stats)
}

/// The path over `centres`, one planner cell apart at most: each point at
/// the one-pass Z of `read`, and not under the Z of its two neighbours (the
/// move to a neighbour with a higher Z would pass under its stock).
fn depths(here: &Centres, centres: &[usize], read: impl Fn([P2; 3]) -> f64) -> Vec<P3> {
    let mut line: Vec<P2> = centres
        .first()
        .map(|&c| here.point(c))
        .into_iter()
        .collect();
    for pair in centres.windows(2) {
        if let &[a, b] = pair {
            line.extend(here.chord(a, b));
        }
    }
    let own: Vec<P3> = line
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let from = i.checked_sub(1).and_then(|j| line.get(j)).copied();
            let to = line.get(i + 1).copied();
            P3::new(p.x, p.y, read([from.unwrap_or(p), p, to.unwrap_or(p)]))
        })
        .collect();
    (0..own.len())
        .filter_map(|i| {
            let p = own.get(i)?;
            let z = [i.checked_sub(1), Some(i + 1)]
                .into_iter()
                .flatten()
                .filter_map(|j| own.get(j))
                .fold(p.z, |z, q| z.max(q.z));
            Some(P3::new(p.x, p.y, z))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::panic,
        clippy::unwrap_used,
        reason = "test code: a panic is how a test reports a failure"
    )]

    use super::{Centres, Disc, Places, ShippedLines, StripTops, Walk};
    use crate::adaptive3d::tests::{ContextFixture, make_stock_with_cells};
    use crate::compute::tool_config::{
        CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
    };
    use crate::geo::{P2, P3};
    use crate::tool::body::CoreZone;

    const CELL: f64 = 0.5;
    const COLS: usize = 61;
    const ROWS: usize = 29;
    /// The grid starts at (0, -6).
    const Y0: f64 = -6.0;
    /// A rise under one cell: the tool can feed over it.
    const LOW: f64 = 0.3;
    /// A rise over one cell: the tool cannot.
    const WALL: f64 = 2.0;

    fn index(x: f64, y: f64) -> usize {
        ((y - Y0) / CELL).round() as usize * COLS + (x / CELL).round() as usize
    }

    /// The core of a 6 mm end mill (the tool of the fixture): 2 mm wide,
    /// with blades that reach 0.25 mm past it. It goes down 1 in 8.
    fn core() -> CoreZone {
        let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
        tool.diameter = 6.0;
        tool.set_cutting_length(ToolFact::Stated(25.0));
        tool.set_stickout(ToolFact::Stated(45.0));
        tool.set_shank_diameter(ToolFact::Stated(6.0));
        tool.set_flute_count(ToolFact::Stated(2));
        tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
            NonCentreCuttingGeometry {
                centre_core_diameter_mm: 2.0,
                blade_protrusion_mm: 0.25,
            },
        )));
        let cutter = crate::compute::cutter::build_cutter(&tool)
            .unwrap_or_else(|e| panic!("a valid tool: {e:?}"));
        crate::tool::body::core_of(&cutter).unwrap()
    }

    /// The runs of one round on a lane of centres (X 0 to 20, Y 0 to 2, the
    /// floor at Z 0) with a ridge `rise` high across it, from (18.5, 0) to
    /// the corner `ridge_to`. A block 10 mm high starts at X 14. The one
    /// place cell is at (22.5, 0): the next cutter is exactly one limit under
    /// the floor, so only a tool ON the floor at the end of the lane takes
    /// it. One line for each run (its centres, open or not), and the place
    /// cells that are left.
    fn runs(ridge_to: P2, rise: f64, core: Option<CoreZone>) -> (Vec<(Vec<P2>, bool)>, usize) {
        let fixture = ContextFixture::new();
        let ctx = fixture.ctx();
        let mut floor = vec![f64::INFINITY; ROWS * COLS];
        let mut tops = vec![0.0; ROWS * COLS];
        for i in 0..ROWS * COLS {
            let (x, y) = ((i % COLS) as f64 * CELL, Y0 + (i / COLS) as f64 * CELL);
            if x <= 20.0 && (0.0..=2.0).contains(&y) {
                let ridge = (18.5..=ridge_to.x).contains(&x) && y <= ridge_to.y;
                *floor.get_mut(i).unwrap() = if ridge { rise } else { 0.0 };
            }
            if x >= 14.0 {
                *tops.get_mut(i).unwrap() = 10.0;
            }
        }
        let stock = make_stock_with_cells(ROWS, COLS, 0.0, Y0, CELL, -5.0, &tops);
        let here = Centres {
            rows: ROWS,
            cols: COLS,
            cell: CELL,
            origin: P2::new(0.0, Y0),
            floor,
        };
        let disc = Disc::of(&ctx, CELL);
        let walk = Walk {
            ctx: &ctx,
            here: &here,
            disc: &disc,
            core,
        };
        let mut next_cutter = vec![f64::NEG_INFINITY; ROWS * COLS];
        *next_cutter.get_mut(index(22.5, 0.0)).unwrap() =
            -(ctx.depth_per_pass + ctx.stay_down_clearance_mm);
        let mut left = Places {
            next_cutter,
            count: 1,
        };
        let strip = StripTops::new(&stock, 0);
        let mut runs = Vec::new();
        while left.count > 0 {
            // Each run takes one cell at least, so the cells bound the runs.
            assert!(runs.len() < 2, "a run takes no place cell: {runs:?}");
            let (centres, open) = walk.run(&stock, &strip, &mut left);
            if centres.is_empty() {
                break;
            }
            runs.push((centres.iter().map(|&c| here.point(c)).collect(), open));
        }
        (runs, left.count)
    }

    /// A tool with a core arrives on the floor of the place: its straight
    /// line does not go over a ridge that the way goes round. Over the ridge
    /// the slope of the core holds the tool above the floor, the run takes no
    /// cell, and the same run came again without an end.
    #[test]
    fn a_run_goes_round_a_ridge_and_takes_its_place() {
        let (runs, left) = runs(P2::new(19.0, 1.5), LOW, Some(core()));
        assert_eq!((runs.len(), left), (1, 0), "{runs:?}");
        assert!(runs.iter().all(|r| r.1), "the way starts in the open");
    }

    /// With the ridge across all of the lane there is no way that only
    /// climbs. The run then starts on the wood at the end of the lane, on a
    /// line that does not cross the ridge.
    #[test]
    fn a_run_with_no_climbing_way_starts_on_the_wood() {
        let (runs, left) = runs(P2::new(19.0, 2.0), LOW, Some(core()));
        assert_eq!((runs.len(), left), (1, 0), "{runs:?}");
        assert!(
            runs.iter()
                .all(|(line, open)| !open && line.iter().all(|p| p.x > 19.0)),
            "the line stays on the floor behind the ridge: {runs:?}"
        );
    }

    /// A centre-cutting tool takes the place from one centre. The run has a
    /// second centre, because the emitter ships no cut of one point.
    #[test]
    fn a_run_of_one_centre_has_a_line_to_ship() {
        // No open centre feeds over the wall, so the tool enters on the wood.
        let (runs, left) = runs(P2::new(19.5, 2.0), WALL, None);
        assert_eq!((runs.len(), left), (1, 0), "{runs:?}");
        assert!(runs.iter().all(|r| r.0.len() > 1), "{runs:?}");
        // The second centre is on the floor of the lane, not on the wall.
        assert!(
            runs.iter().flat_map(|r| &r.0).all(|p| p.x > 19.5),
            "{runs:?}"
        );
    }

    /// The Z of the last visit is a fact at the points of its chord only. The
    /// disc of a point one cell beside it holds wood that the visit did not
    /// take.
    #[test]
    fn a_shipped_chord_counts_at_its_own_points_only() {
        let mut lines = ShippedLines {
            cell: CELL,
            ..ShippedLines::default()
        };
        let (a, b) = (P3::new(0.0, 0.0, 5.0), P3::new(10.0, 0.0, 3.0));
        lines.record(&[a, b]);
        let at = |x: f64, y: f64| P2::new(x, y);
        assert_eq!(lines.over(at(2.0, 0.0), at(2.5, 0.0)), None, "not on");
        lines.on = true;
        lines.record(&[a, b]);
        let z = |p, q| lines.over(p, q);
        let near = |got: Option<f64>, want: f64| {
            assert!(
                got.is_some_and(|z| (z - want).abs() < 1e-9),
                "{got:?} {want}"
            );
        };
        // The highest Z of the piece.
        near(z(at(2.0, 0.0), at(2.5, 0.0)), 4.6);
        near(z(at(2.5, 0.0), at(2.0, 0.0)), 4.6);
        near(z(at(2.0, 0.0), at(2.0, 0.0)), 4.6);
        // One cell beside, across the chord, and past its end.
        assert_eq!(z(at(2.0, CELL), at(2.5, CELL)), None);
        assert_eq!(z(at(2.0, 0.0), at(2.0, CELL)), None);
        assert_eq!(z(at(9.75, 0.0), at(10.25, 0.0)), None);
        // A later chord counts where it runs, and only there.
        lines.record(&[P3::new(2.0, 0.0, 1.0), P3::new(4.0, 0.0, 1.0)]);
        near(lines.over(at(3.0, 0.0), at(3.5, 0.0)), 1.0);
        near(lines.over(at(3.75, 0.0), at(4.25, 0.0)), 4.2);
        near(
            lines
                .next_z([at(2.5, 0.0), at(3.0, 0.0), at(3.5, 0.0)], 0.75)
                .map(|z| z + 0.75),
            1.0,
        );
        assert_eq!(
            lines.next_z([at(3.0, 0.0), at(3.5, 0.0), at(3.5, CELL)], 0.75),
            None
        );
    }
}
