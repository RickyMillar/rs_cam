//! 2D material grid for adaptive clearing engagement calculation.

use std::ops::RangeInclusive;

use crate::geo::P2;
use crate::polygon::Polygon2;
use crate::stock::dexel::MaterialMask;

/// 2D boolean grid tracking material presence for engagement calculation.
///
/// Cell values: 0 = outside polygon (air), 1 = uncut material, 2 = cleared.
#[derive(Clone)]
pub(crate) struct MaterialGrid {
    pub cells: Vec<u8>,
    pub rows: usize,
    pub cols: usize,
    pub origin_x: f64,
    pub origin_y: f64,
    pub cell_size: f64,
    /// Number of cells that are CELL_MATERIAL (tracked incrementally).
    pub(super) material_count: usize,
    /// Total number of non-air cells.
    total_solid: usize,
    /// G-ADAPTPASSLOAD round 3: per cell, which of its [`SUB`] x [`SUB`]
    /// sub-points still hold stock, when the grid keeps a fringe
    /// ([`Self::keep_fringe`]). `None`: the historical grid (a cell is cut
    /// when its centre is).
    sub: Option<Vec<u16>>,
}

/// Sub-points per cell side under a fringe: 4 x 4, a quarter-cell pitch
/// (0.125 mm on a 6 mm cutter's 0.5 mm cell). A sliver thinner than the
/// cell that the centre lattice misses is held on these.
pub(super) const SUB: usize = 4;

/// Offset of sub-point `i` (0..SUB) from its cell centre, in cells.
pub(super) fn sub_offset(i: usize) -> f64 {
    (i as f64 + 0.5) / SUB as f64 - 0.5
}

/// How near a wall counts as on it (mm). A wall cell is `origin + i * cell`
/// and the wall is the ring of the inset, so f64 rounds the two apart. One
/// rounding of a coordinate of 10 000 mm is at most 2^-40 mm = 9.1e-13 mm
/// (half of the f64 step there, 2^-39 mm); the constant holds a thousand of
/// them. It is one millionth of the last digit that a program prints
/// (0.001 mm), so no emitted move can show it.
pub(super) const LATTICE_EPS_MM: f64 = 1e-9;

/// One logged cell change: index, state before, sub-points before.
pub(super) type CellChange = (usize, u8, u16);

const CELL_AIR: u8 = 0;
pub(super) const CELL_MATERIAL: u8 = 1;
pub(super) const CELL_CLEARED: u8 = 2;
/// A cell whose centre a cut has reached while some of its sub-points
/// still hold stock (a sliver thinner than the lattice). Not material for
/// residue targets or the material count; the swept width reads its
/// standing sub-points ([`super::search::compute_swept_width`]).
pub(super) const CELL_FRINGE: u8 = 3;
/// A cell whose centre is outside the part while one or more of its
/// sub-points inside the part hold stock: the strip between the last
/// lattice column and a wall (G-ADAPTWALLSKIN). Only a grid with a fringe
/// has it. It is not material for the count, the residue targets, a stand
/// or an entry. The sliver reads and the last wall loop
/// ([`MaterialGrid::segment_cuts`]) see its standing sub-points.
pub(super) const CELL_WALL: u8 = 4;

/// The squared distance of a point from the segment `a → b`.
fn segment_dist_sq(a: P2, b: P2) -> impl Fn(f64, f64) -> f64 {
    let (ux, uy) = (b.x - a.x, b.y - a.y);
    let len_sq = ux * ux + uy * uy;
    move |x, y| {
        let t = if len_sq > 1e-20 {
            (((x - a.x) * ux + (y - a.y) * uy) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (dx, dy) = (x - a.x - t * ux, y - a.y - t * uy);
        dx * dx + dy * dy
    }
}

/// True for the states that can hold a standing sub-point.
fn holds_stock(cell: u8) -> bool {
    matches!(cell, CELL_MATERIAL | CELL_FRINGE | CELL_WALL)
}

/// The state of a cell after a stamp left `bits` of its sub-points
/// standing. `centre_cut`: the stamp reached the centre of the cell.
fn stamped_state(was: u8, centre_cut: bool, bits: u16) -> u8 {
    if was == CELL_WALL {
        if bits == 0 { CELL_AIR } else { CELL_WALL }
    } else if was == CELL_FRINGE || centre_cut {
        if bits == 0 { CELL_CLEARED } else { CELL_FRINGE }
    } else {
        was
    }
}

impl MaterialGrid {
    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Build a material grid from a polygon. Cells inside the polygon (and
    /// not inside holes) are marked as material.
    pub fn from_polygon(polygon: &Polygon2, cell_size: f64) -> Self {
        let (x_min, y_min, x_max, y_max) = polygon_bbox(&polygon.exterior);
        let margin = cell_size;
        let cols = ((x_max - x_min + 2.0 * margin) / cell_size).ceil() as usize + 1;
        let rows = ((y_max - y_min + 2.0 * margin) / cell_size).ceil() as usize + 1;
        let origin_x = x_min - margin;
        let origin_y = y_min - margin;

        let mut cells = vec![CELL_AIR; rows * cols];
        let mut material_count = 0usize;

        for row in 0..rows {
            let y = origin_y + row as f64 * cell_size;
            for col in 0..cols {
                let x = origin_x + col as f64 * cell_size;
                if polygon.contains_point(&P2::new(x, y)) {
                    cells[row * cols + col] = CELL_MATERIAL;
                    material_count += 1;
                }
            }
        }

        let total_solid = material_count;

        Self {
            cells,
            rows,
            cols,
            origin_x,
            origin_y,
            cell_size,
            material_count,
            total_solid,
            sub: None,
        }
    }

    /// Keep a fringe from now on (the 2D pass-load rule): each cell carries
    /// [`SUB`] x [`SUB`] sub-points, those inside `polygon` holding stock.
    /// A cut clears the sub-points its disc covers; a cell whose centre is
    /// cut becomes [`CELL_FRINGE`] while any sub-point stands and
    /// [`CELL_CLEARED`] when none does. Sub-points outside the part are
    /// never stock, so a cell straddling a wall clears when the cutter
    /// reaches the wall. A cell beside the part with its centre outside
    /// becomes [`CELL_WALL`] when it holds such a sub-point. An air cell with
    /// no material neighbour is not read: the cutter cannot enter a strip
    /// that narrow, and the part tests cost time.
    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    pub(super) fn keep_fringe(&mut self, polygon: &Polygon2) {
        let mut sub = vec![0u16; self.cells.len()];
        for row in 0..self.rows {
            let y = self.origin_y + row as f64 * self.cell_size;
            for col in 0..self.cols {
                let idx = row * self.cols + col;
                let outside = self.cells[idx] == CELL_AIR;
                if outside && !self.has_material_neighbour(idx) {
                    continue;
                }
                let x = self.origin_x + col as f64 * self.cell_size;
                let mut bits = 0u16;
                for j in 0..SUB {
                    for i in 0..SUB {
                        let p = P2::new(
                            x + sub_offset(i) * self.cell_size,
                            y + sub_offset(j) * self.cell_size,
                        );
                        if polygon.contains_point(&p) {
                            bits |= 1 << (j * SUB + i);
                        }
                    }
                }
                sub[idx] = bits;
                if outside && bits != 0 {
                    self.cells[idx] = CELL_WALL;
                }
            }
        }
        self.sub = Some(sub);
    }

    /// True when one of the 8 neighbours of the cell at `idx` is material.
    fn has_material_neighbour(&self, idx: usize) -> bool {
        let (row, col) = (idx / self.cols, idx % self.cols);
        (row.saturating_sub(1)..=(row + 1).min(self.rows - 1)).any(|r| {
            (col.saturating_sub(1)..=(col + 1).min(self.cols - 1))
                .any(|c| self.cells.get(r * self.cols + c) == Some(&CELL_MATERIAL))
        })
    }

    /// The standing sub-points of the cell at `idx` under a fringe.
    pub(super) fn fringe_bits(&self, idx: usize) -> u16 {
        self.sub
            .as_ref()
            .and_then(|sub| sub.get(idx).copied())
            .unwrap_or(0)
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Build a boolean grid caching which cells are inside the given polygon.
    /// Used to avoid repeated point-in-polygon calls during direction search.
    pub fn build_machinable_mask(
        polygon: &Polygon2,
        origin_x: f64,
        origin_y: f64,
        rows: usize,
        cols: usize,
        cell_size: f64,
    ) -> Vec<bool> {
        let mut mask = vec![false; rows * cols];
        for row in 0..rows {
            let y = origin_y + row as f64 * cell_size;
            for col in 0..cols {
                let x = origin_x + col as f64 * cell_size;
                if polygon.contains_point(&P2::new(x, y)) {
                    mask[row * cols + col] = true;
                }
            }
        }
        mask
    }

    /// Cell index from world coordinates. Returns None if out of bounds.
    #[inline]
    fn world_to_cell(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let col_f = (x - self.origin_x) / self.cell_size;
        let row_f = (y - self.origin_y) / self.cell_size;
        if col_f < 0.0 || row_f < 0.0 {
            return None;
        }
        let col = col_f as usize;
        let row = row_f as usize;
        if col >= self.cols || row >= self.rows {
            return None;
        }
        Some((row, col))
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Get cell value at world coordinates. Returns CELL_AIR for out-of-bounds.
    #[inline]
    pub(crate) fn get_at(&self, x: f64, y: f64) -> u8 {
        match self.world_to_cell(x, y) {
            Some((r, c)) => self.cells[r * self.cols + c],
            None => CELL_AIR,
        }
    }

    /// Check if a position has uncut material.
    #[inline]
    pub fn is_material(&self, x: f64, y: f64) -> bool {
        self.get_at(x, y) == CELL_MATERIAL
    }

    /// Clear a circle of material (mark as CELL_CLEARED).
    pub fn clear_circle(&mut self, cx: f64, cy: f64, radius: f64) {
        self.clear_circle_inner(cx, cy, radius, None);
    }

    /// [`Self::clear_circle`], recording every cell it clears in `log` so
    /// [`Self::restore_cleared`] can undo a trial cut.
    pub(super) fn clear_circle_logged(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        log: &mut Vec<CellChange>,
    ) {
        self.clear_circle_inner(cx, cy, radius, Some(log));
    }

    /// Cut the straight move `a → b` (the capsule the cutter sweeps). Under
    /// a fringe the sweep is read whole, so the stock between two stamps a
    /// step apart is cut as the machine cuts it (a disc per step would
    /// leave scallops a sub-point can hold: 0.094 mm deep between 1.5 mm
    /// steps of a 3 mm radius). The historical grid stamps the disc at `b`.
    pub(super) fn clear_segment(&mut self, a: P2, b: P2, radius: f64) {
        if self.sub.is_some() {
            self.clear_capsule_inner(a, b, radius, None);
        } else {
            self.clear_circle_inner(b.x, b.y, radius, None);
        }
    }

    /// [`Self::clear_segment`], logged for [`Self::restore_cleared`].
    pub(super) fn clear_segment_logged(
        &mut self,
        a: P2,
        b: P2,
        radius: f64,
        log: &mut Vec<CellChange>,
    ) {
        if self.sub.is_some() {
            self.clear_capsule_inner(a, b, radius, Some(log));
        } else {
            self.clear_circle_inner(b.x, b.y, radius, Some(log));
        }
    }

    /// Put back what a logged trial cut changed, newest change first.
    pub(super) fn restore_cleared(&mut self, log: &[CellChange]) {
        for &(idx, was, was_bits) in log.iter().rev() {
            if let Some(cell) = self.cells.get_mut(idx) {
                if was == CELL_MATERIAL && *cell != CELL_MATERIAL {
                    self.material_count += 1;
                }
                *cell = was;
            }
            if let Some(bits) = self.sub.as_mut().and_then(|sub| sub.get_mut(idx)) {
                *bits = was_bits;
            }
        }
    }

    /// The squared distance at which a cutter of `radius` still cuts a point.
    /// Under a fringe it holds [`LATTICE_EPS_MM`]: a cutter that stands on
    /// the wall line at R from a wall cell cuts that cell, also where f64
    /// puts the cell 4e-16 mm too far (G-ADAPTWALLDOTS). The historical grid
    /// reads R itself.
    fn reach_sq(&self, radius: f64) -> f64 {
        let reach = if self.sub.is_some() {
            radius + LATTICE_EPS_MM
        } else {
            radius
        };
        reach * reach
    }

    /// The rows and columns of the cells whose centre can lie within
    /// `reach` of the segment `a → b`.
    fn capsule_cells(
        &self,
        a: P2,
        b: P2,
        reach: f64,
    ) -> (RangeInclusive<usize>, RangeInclusive<usize>) {
        let span = |a: f64, b: f64, origin: f64, count: usize| {
            let min = ((a.min(b) - reach - origin) / self.cell_size)
                .floor()
                .max(0.0) as usize;
            let max =
                (((a.max(b) + reach - origin) / self.cell_size).ceil() as usize).min(count - 1);
            min..=max
        };
        (
            span(a.y, b.y, self.origin_y, self.rows),
            span(a.x, b.x, self.origin_x, self.cols),
        )
    }

    /// True when the straight move `a → b` of a cutter of `radius` reaches a
    /// standing sub-point: it removes wood, also where every lattice centre
    /// in reach is cut and the width of the move reads zero. It holds the
    /// reach of the stamp ([`Self::clear_segment`]), so it is false after
    /// that stamp. False on the historical grid, which has no sub-points.
    pub(super) fn segment_cuts(&self, a: P2, b: P2, radius: f64) -> bool {
        let Some(sub) = self.sub.as_ref() else {
            return false;
        };
        let r_sq = self.reach_sq(radius);
        let reach = radius + 0.5 * std::f64::consts::SQRT_2 * self.cell_size;
        let dist_sq = segment_dist_sq(a, b);
        let (rows, cols) = self.capsule_cells(a, b, reach);
        rows.into_iter().any(|row| {
            let y = self.origin_y + row as f64 * self.cell_size;
            cols.clone().any(|col| {
                let idx = row * self.cols + col;
                let bits = match (self.cells.get(idx), sub.get(idx)) {
                    (Some(&cell), Some(&bits)) if holds_stock(cell) => bits,
                    _ => return false,
                };
                let x = self.origin_x + col as f64 * self.cell_size;
                (0..SUB * SUB).any(|k| {
                    bits & (1 << k) != 0
                        && dist_sq(
                            x + sub_offset(k % SUB) * self.cell_size,
                            y + sub_offset(k / SUB) * self.cell_size,
                        ) <= r_sq
                })
            })
        })
    }

    /// The capsule stamp behind [`Self::clear_segment`] (fringe grids).
    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    fn clear_capsule_inner(
        &mut self,
        a: P2,
        b: P2,
        radius: f64,
        mut log: Option<&mut Vec<CellChange>>,
    ) {
        let r_sq = self.reach_sq(radius);
        let reach = radius + 0.5 * std::f64::consts::SQRT_2 * self.cell_size;
        let dist_sq = segment_dist_sq(a, b);
        let (rows, cols) = self.capsule_cells(a, b, reach);
        let Some(sub) = self.sub.as_mut() else {
            return;
        };
        for row in rows {
            let y = self.origin_y + row as f64 * self.cell_size;
            for col in cols.clone() {
                let idx = row * self.cols + col;
                let was = self.cells[idx];
                if !holds_stock(was) {
                    continue;
                }
                let x = self.origin_x + col as f64 * self.cell_size;
                let d_sq = dist_sq(x, y);
                if d_sq > reach * reach {
                    continue;
                }
                let centre_cut = d_sq <= r_sq;
                let was_bits = sub[idx];
                let mut bits = was_bits;
                for j in 0..SUB {
                    let sy = y + sub_offset(j) * self.cell_size;
                    for i in 0..SUB {
                        let sx = x + sub_offset(i) * self.cell_size;
                        if dist_sq(sx, sy) <= r_sq {
                            bits &= !(1 << (j * SUB + i));
                        }
                    }
                }
                let now = stamped_state(was, centre_cut, bits);
                if now == was && bits == was_bits {
                    continue;
                }
                sub[idx] = bits;
                self.cells[idx] = now;
                if was == CELL_MATERIAL && now != CELL_MATERIAL {
                    self.material_count -= 1;
                }
                if let Some(log) = log.as_deref_mut() {
                    log.push((idx, was, was_bits));
                }
            }
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    fn clear_circle_inner(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        mut log: Option<&mut Vec<CellChange>>,
    ) {
        let r_sq = self.reach_sq(radius);
        // Under a fringe a disc reaches the sub-points of cells whose centre
        // lies up to half a cell diagonal outside it.
        let reach = if self.sub.is_some() {
            radius + 0.5 * std::f64::consts::SQRT_2 * self.cell_size
        } else {
            radius
        };
        let reach_sq = reach * reach;
        let col_min = ((cx - reach - self.origin_x) / self.cell_size)
            .floor()
            .max(0.0) as usize;
        let col_max = ((cx + reach - self.origin_x) / self.cell_size).ceil() as usize;
        let row_min = ((cy - reach - self.origin_y) / self.cell_size)
            .floor()
            .max(0.0) as usize;
        let row_max = ((cy + reach - self.origin_y) / self.cell_size).ceil() as usize;

        let col_max = col_max.min(self.cols - 1);
        let row_max = row_max.min(self.rows - 1);

        for row in row_min..=row_max {
            let cell_y = self.origin_y + row as f64 * self.cell_size;
            let dy = cell_y - cy;
            let dy_sq = dy * dy;
            if dy_sq > reach_sq {
                continue;
            }
            for col in col_min..=col_max {
                let cell_x = self.origin_x + col as f64 * self.cell_size;
                let dx = cell_x - cx;
                let d_sq = dx * dx + dy_sq;
                if d_sq > reach_sq {
                    continue;
                }
                let idx = row * self.cols + col;
                let was = self.cells[idx];
                if !holds_stock(was) {
                    continue;
                }
                let centre_cut = d_sq <= r_sq;
                let Some(sub) = self.sub.as_mut() else {
                    if centre_cut {
                        self.cells[idx] = CELL_CLEARED;
                        self.material_count -= 1;
                        if let Some(log) = log.as_deref_mut() {
                            log.push((idx, was, 0));
                        }
                    }
                    continue;
                };
                let was_bits = sub[idx];
                let mut bits = was_bits;
                for j in 0..SUB {
                    let sy = dy + sub_offset(j) * self.cell_size;
                    for i in 0..SUB {
                        let sx = dx + sub_offset(i) * self.cell_size;
                        if sx * sx + sy * sy <= r_sq {
                            bits &= !(1 << (j * SUB + i));
                        }
                    }
                }
                let now = stamped_state(was, centre_cut, bits);
                if now == was && bits == was_bits {
                    continue;
                }
                sub[idx] = bits;
                self.cells[idx] = now;
                if was == CELL_MATERIAL && now != CELL_MATERIAL {
                    self.material_count -= 1;
                }
                if let Some(log) = log.as_deref_mut() {
                    log.push((idx, was, was_bits));
                }
            }
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// G-RESTLEVELS (`RestUse::LevelMask`): the start state of one level.
    /// Each material cell whose centre (`origin + index * cell_size`, the
    /// point [`Self::from_polygon`] samples) reads no material in `mask`
    /// becomes cleared. The mask is the raw stock read of the level, with
    /// no reach filter: the engagement model must see the wood that stands
    /// near a wall. The planner then tracks its own cuts on this grid.
    ///
    /// A [`CELL_WALL`] cell stays only beside a cell that the mask leaves
    /// standing. The mask is read at its nearest cell, which beside a wall
    /// can be the wood outside the part, so the mask cannot state the strip
    /// itself; without this rule each rest level walks its walls in air.
    pub fn seed_from_material_mask(&mut self, mask: &MaterialMask) {
        for row in 0..self.rows {
            let y = self.origin_y + row as f64 * self.cell_size;
            for col in 0..self.cols {
                let idx = row * self.cols + col;
                if self.cells[idx] != CELL_MATERIAL {
                    continue;
                }
                let x = self.origin_x + col as f64 * self.cell_size;
                if !mask.stands_at(x, y) {
                    self.cells[idx] = CELL_CLEARED;
                    self.material_count -= 1;
                }
            }
        }
        for idx in 0..self.cells.len() {
            if self.cells[idx] == CELL_WALL && !self.has_material_neighbour(idx) {
                self.cells[idx] = CELL_AIR;
                if let Some(sub) = self.sub.as_mut() {
                    sub[idx] = 0;
                }
            }
        }
    }

    /// The cells that hold material and that a cutter of `radius` can touch
    /// from a lattice point that `keep` accepts ([`Self::nearest_stand`]), as
    /// a mask for
    /// [`Self::seed_from_material_mask`]. `None` when they are fewer than
    /// `done_fraction` of the part.
    pub(super) fn reachable_material(
        &self,
        radius: f64,
        done_fraction: f64,
        keep: impl Fn(usize, P2) -> bool,
    ) -> Option<MaterialMask> {
        let material: Vec<bool> = self
            .cells
            .iter()
            .enumerate()
            .map(|(idx, &cell)| {
                let x = self.origin_x + (idx % self.cols) as f64 * self.cell_size;
                let y = self.origin_y + (idx / self.cols) as f64 * self.cell_size;
                cell == CELL_MATERIAL && self.nearest_stand(x, y, radius, &keep).is_some()
            })
            .collect();
        let count = material.iter().filter(|m| **m).count();
        (count as f64 >= done_fraction * self.total_solid as f64 && count > 0).then(|| {
            MaterialMask::from_lattice(
                self.origin_x,
                self.origin_y,
                self.cell_size,
                self.cols,
                material,
            )
        })
    }

    /// Count the fraction of total material cells that remain uncut. O(1).
    pub fn material_fraction(&self) -> f64 {
        if self.total_solid == 0 {
            return 0.0;
        }
        self.material_count as f64 / self.total_solid as f64
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Fast check if a position is inside the machinable region using the cached mask.
    #[inline]
    pub fn is_machinable(&self, mask: &[bool], x: f64, y: f64) -> bool {
        match self.world_to_cell(x, y) {
            Some((r, c)) => mask[r * self.cols + c],
            None => false,
        }
    }

    /// The lattice point nearest `(x, y)` from which a cutter of `radius`
    /// cuts `(x, y)` ([`Self::reach_sq`]) and that `keep` accepts. `keep`
    /// reads the cell index and the point: the caller states where the
    /// cutter may stand.
    pub(super) fn nearest_stand(
        &self,
        x: f64,
        y: f64,
        radius: f64,
        keep: impl Fn(usize, P2) -> bool,
    ) -> Option<P2> {
        let col_min = ((x - radius - self.origin_x) / self.cell_size)
            .floor()
            .max(0.0) as usize;
        let col_max = (((x + radius - self.origin_x) / self.cell_size).ceil() as usize)
            .min(self.cols.saturating_sub(1));
        let row_min = ((y - radius - self.origin_y) / self.cell_size)
            .floor()
            .max(0.0) as usize;
        let row_max = (((y + radius - self.origin_y) / self.cell_size).ceil() as usize)
            .min(self.rows.saturating_sub(1));
        let reach_sq = self.reach_sq(radius);
        let mut best: Option<(f64, P2)> = None;
        for row in row_min..=row_max {
            let cy = self.origin_y + row as f64 * self.cell_size;
            for col in col_min..=col_max {
                let cx = self.origin_x + col as f64 * self.cell_size;
                let d_sq = (cx - x) * (cx - x) + (cy - y) * (cy - y);
                if d_sq > reach_sq || best.is_some_and(|(b, _)| d_sq >= b) {
                    continue;
                }
                let p = P2::new(cx, cy);
                if keep(row * self.cols + col, p) {
                    best = Some((d_sq, p));
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Find the nearest cell with uncut material to the given position.
    /// Uses growing-radius search: starts small, doubles until found.
    /// Returns the world coordinates of the cell center, or None if no material remains.
    pub fn find_nearest_material(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        self.find_nearest_material_where(x, y, |_| true)
    }

    /// [`Self::find_nearest_material`] over the material cells whose index
    /// `keep` accepts.
    ///
    /// The last scan has no limit. The start can lie outside the grid (the
    /// first search of the 2D planner starts at XY zero), so a limit from the
    /// size of the grid loses all of a region that lies farther away (A-3,
    /// G-ADAPTREACH). The scan at `max_radius` stays before it: its box is a
    /// square, so the cell that it finds in a corner can be farther than a
    /// cell beside the box. A search that found a cell keeps that cell.
    pub(super) fn find_nearest_material_where(
        &self,
        x: f64,
        y: f64,
        keep: impl Fn(usize) -> bool,
    ) -> Option<(f64, f64)> {
        let initial_radius = self.cell_size * 8.0;
        let max_radius =
            (self.cols as f64 * self.cell_size).max(self.rows as f64 * self.cell_size) * 1.5;

        let mut radius = initial_radius;
        while radius <= max_radius {
            if let Some(result) = self.find_nearest_material_in_radius(x, y, radius, &keep) {
                return Some(result);
            }
            radius *= 2.0;
        }
        self.find_nearest_material_in_radius(x, y, max_radius, &keep)
            .or_else(|| self.find_nearest_material_in_radius(x, y, f64::INFINITY, &keep))
    }

    /// The cell index of the lattice point at world `(x, y)`, if on the grid.
    pub(super) fn cell_index(&self, x: f64, y: f64) -> Option<usize> {
        self.world_to_cell(x + LATTICE_EPS_MM, y + LATTICE_EPS_MM)
            .map(|(r, c)| r * self.cols + c)
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Search for nearest material within a given radius from (x, y).
    fn find_nearest_material_in_radius(
        &self,
        x: f64,
        y: f64,
        radius: f64,
        keep: &impl Fn(usize) -> bool,
    ) -> Option<(f64, f64)> {
        let col_min = ((x - radius - self.origin_x) / self.cell_size)
            .floor()
            .max(0.0) as usize;
        let col_max = ((x + radius - self.origin_x) / self.cell_size)
            .ceil()
            .min(self.cols.saturating_sub(1) as f64) as usize;
        let row_min = ((y - radius - self.origin_y) / self.cell_size)
            .floor()
            .max(0.0) as usize;
        let row_max = ((y + radius - self.origin_y) / self.cell_size)
            .ceil()
            .min(self.rows.saturating_sub(1) as f64) as usize;

        let mut best_dist_sq = f64::INFINITY;
        let mut best = None;

        for row in row_min..=row_max {
            let cy = self.origin_y + row as f64 * self.cell_size;
            for col in col_min..=col_max {
                let idx = row * self.cols + col;
                if self.cells[idx] != CELL_MATERIAL || !keep(idx) {
                    continue;
                }
                let cx = self.origin_x + col as f64 * self.cell_size;
                let dx = cx - x;
                let dy = cy - y;
                let d_sq = dx * dx + dy * dy;
                if d_sq < best_dist_sq {
                    best_dist_sq = d_sq;
                    best = Some((cx, cy));
                }
            }
        }
        best
    }

    // ── Boundary distance field ───────────────────────────────────────

    /// Compute distance-to-boundary for every cell (world units).
    ///
    /// Cells with their centre outside the part (AIR, [`CELL_WALL`]) have
    /// distance 0; material/cleared cells get their true
    /// **Euclidean** distance to the nearest AIR cell, via the shared
    /// Felzenszwalb EDT in `grid_field`. O(cells).
    ///
    /// Pre-Stage-0 this was a 4-connected BFS — a Manhattan metric that
    /// over-read up to ~41% wherever the nearest boundary is diagonal
    /// (the old `is_narrow_machinable` comment documented "~12 mm
    /// Manhattan vs ~8 mm Euclidean" on a donut-ring corner). The wall
    /// bias, the gradient-mode switch and the strip-centerline follower
    /// all consume this field, so they fired late near angled walls
    /// (algorithm review 2026-06-12, F4).
    pub fn compute_boundary_distances(&self) -> Vec<f64> {
        let air: Vec<bool> = self
            .cells
            .iter()
            .map(|&c| matches!(c, CELL_AIR | CELL_WALL))
            .collect();
        let mut dist =
            crate::geometry::grid_field::distance_transform_2d(&air, self.rows, self.cols);
        for d in &mut dist {
            *d *= self.cell_size;
        }
        dist
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Look up boundary distance at world coordinates (nearest cell).
    /// Returns 0.0 for out-of-bounds (treated as on-boundary).
    #[inline]
    pub fn boundary_distance_at(&self, distances: &[f64], x: f64, y: f64) -> f64 {
        match self.world_to_cell(x, y) {
            Some((r, c)) => distances[r * self.cols + c],
            None => 0.0,
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Compute gradient of the boundary distance field using central differences.
    /// Returns (gx, gy) pointing away from the nearest boundary (toward interior).
    pub fn boundary_gradient(&self, distances: &[f64], x: f64, y: f64) -> (f64, f64) {
        let Some((row, col)) = self.world_to_cell(x, y) else {
            return (0.0, 0.0);
        };
        let get = |r: usize, c: usize| -> f64 {
            if r < self.rows && c < self.cols {
                distances[r * self.cols + c]
            } else {
                0.0
            }
        };
        let gx = if col > 0 && col + 1 < self.cols {
            (get(row, col + 1) - get(row, col - 1)) / (2.0 * self.cell_size)
        } else if col + 1 < self.cols {
            (get(row, col + 1) - get(row, col)) / self.cell_size
        } else if col > 0 {
            (get(row, col) - get(row, col - 1)) / self.cell_size
        } else {
            0.0
        };
        let gy = if row > 0 && row + 1 < self.rows {
            (get(row + 1, col) - get(row - 1, col)) / (2.0 * self.cell_size)
        } else if row + 1 < self.rows {
            (get(row + 1, col) - get(row, col)) / self.cell_size
        } else if row > 0 {
            (get(row, col) - get(row - 1, col)) / self.cell_size
        } else {
            0.0
        };
        (gx, gy)
    }
}

pub(super) fn polygon_bbox(pts: &[P2]) -> (f64, f64, f64, f64) {
    let mut x_min = f64::INFINITY;
    let mut y_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for p in pts {
        x_min = x_min.min(p.x);
        y_min = y_min.min(p.y);
        x_max = x_max.max(p.x);
        y_max = y_max.max(p.y);
    }
    (x_min, y_min, x_max, y_max)
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod wall_cell_tests {
    //! [`CELL_WALL`], the strip between the last lattice column and a wall
    //! (G-ADAPTWALLSKIN).

    use super::*;

    const R: f64 = 2.0;
    const CELL: f64 = R / 6.0;

    /// A pocket with its low corner at `low` and its high corner at `high`
    /// on both axes: the grid before and after it keeps a fringe.
    fn pocket(low: f64, high: f64) -> (MaterialGrid, MaterialGrid) {
        let part = Polygon2::rectangle(low, low, high, high);
        let plain = MaterialGrid::from_polygon(&part, CELL);
        let mut fringe = plain.clone();
        fringe.keep_fringe(&part);
        (plain, fringe)
    }

    /// The high wall lies 0.1 cell before the centre of column 31. The
    /// lattice starts one cell before the low wall.
    fn high_wall_scene() -> (MaterialGrid, MaterialGrid, usize) {
        let (plain, fringe) = pocket(0.0, 29.9 * CELL);
        let idx = 15 * fringe.cols + 31;
        (plain, fringe, idx)
    }

    /// Every row of cells beside a wall, as `(row, col)`.
    fn wall_cells(grid: &MaterialGrid) -> Vec<(usize, usize)> {
        (0..grid.cells.len())
            .filter(|&i| grid.cells[i] == CELL_WALL)
            .map(|i| (i / grid.cols, i % grid.cols))
            .collect()
    }

    /// U1, a high wall.
    #[test]
    fn a_cell_outside_a_high_wall_keeps_its_strip() {
        let (plain, fringe, idx) = high_wall_scene();
        assert_eq!(plain.cells[idx], CELL_AIR);
        assert_eq!(fringe.cells[idx], CELL_WALL);
        // Sub-points at 0.375 and 0.125 cell before the centre: both lie
        // inside the wall. Four rows of two.
        assert_eq!(fringe.fringe_bits(idx).count_ones(), 8);
        assert_eq!(fringe.material_count, plain.material_count);
        assert_eq!(fringe.total_solid, plain.total_solid);
        // The first column is on the low wall and reads inside.
        assert!(wall_cells(&fringe).iter().all(|&(r, c)| r == 31 || c == 31));
    }

    /// U1, a low wall that f64 puts one ulp past its lattice column.
    #[test]
    fn a_cell_one_ulp_outside_a_low_wall_keeps_its_strip() {
        let (plain, fringe) = pocket(-0.9, 24.1);
        let x = plain.origin_x + plain.cell_size;
        assert!(x < -0.9 && x > -0.9 - 1e-12, "the fixture must round out");
        let idx = 15 * plain.cols + 1;
        assert_eq!(plain.cells[idx], CELL_AIR);
        assert_eq!(fringe.cells[idx], CELL_WALL);
        assert_eq!(fringe.fringe_bits(idx).count_ones(), 8);
        assert_eq!(fringe.material_count, plain.material_count);
    }

    /// U2: a stamp to the wall clears the strip, and a trial puts it back.
    #[test]
    fn a_stamp_to_the_wall_makes_the_strip_air_and_a_trial_restores_it() {
        let (_, mut grid, idx) = high_wall_scene();
        let before = grid.clone();
        let y = grid.origin_y + 15.0 * grid.cell_size;
        let (near, wall) = (28.9 * CELL - R, 29.9 * CELL - R);
        // One cell off the wall line the strip still stands.
        grid.clear_segment(P2::new(near, y - 1.0), P2::new(near, y + 1.0), R);
        assert_eq!(grid.cells[idx], CELL_WALL);
        assert_eq!(grid.fringe_bits(idx), before.fringe_bits(idx));
        let held = grid.clone();
        let mut log = Vec::new();
        let (a, b) = (P2::new(wall, y - 1.0), P2::new(wall, y + 1.0));
        grid.clear_segment_logged(a, b, R, &mut log);
        assert_eq!(grid.cells[idx], CELL_AIR);
        assert_eq!(grid.fringe_bits(idx), 0);
        let standing = grid.cells.iter().filter(|&&c| c == CELL_MATERIAL).count();
        assert_eq!(
            grid.material_count, standing,
            "the strip is not in the material count"
        );
        grid.restore_cleared(&log);
        assert_eq!(grid.cells, held.cells);
        assert_eq!(grid.sub, held.sub);
        assert_eq!(grid.material_count, held.material_count);
        // The disc stamp has the same rule.
        grid.clear_circle(wall, y, R);
        assert_eq!(grid.cells[idx], CELL_AIR);
    }

    /// U5: a step reads the one sub-point that stands at its reach, and reads
    /// nothing after its own stamp.
    #[test]
    fn a_segment_cuts_one_standing_sub_point_until_it_is_stamped() {
        let (_, mut grid, idx) = high_wall_scene();
        let sub = grid.sub.as_mut().expect("a fringe");
        // One sub-point of the strip, 0.125 cell before the centre.
        sub.fill(0);
        sub[idx] = 1 << (SUB + 1);
        grid.cells.fill(CELL_CLEARED);
        grid.cells[idx] = CELL_WALL;
        let x = grid.origin_x + (31.0 + sub_offset(1)) * grid.cell_size;
        let y = grid.origin_y + (15.0 + sub_offset(1)) * grid.cell_size;
        let step = |gap: f64| {
            let at = x - R - gap;
            (P2::new(at, y - 0.4), P2::new(at, y + 0.4))
        };
        let (a, b) = step(1e-6);
        assert!(!grid.segment_cuts(a, b, R), "out of reach");
        let (a, b) = step(0.0);
        let width = crate::adaptive::search::compute_swept_width(&grid, b.x, b.y, R, 0.0);
        assert!(width < 1e-12, "the width of the centres reads {width}");
        assert!(grid.segment_cuts(a, b, R));
        grid.clear_segment(a, b, R);
        assert!(!grid.segment_cuts(a, b, R));
        assert_eq!(grid.cells[idx], CELL_AIR);
    }

    /// U3: the distance to the boundary does not read the strip.
    #[test]
    fn the_strip_does_not_move_the_boundary_distances() {
        for (low, high) in [(0.0, 29.9 * CELL), (-0.9, 24.1)] {
            let (plain, fringe) = pocket(low, high);
            assert!(!wall_cells(&fringe).is_empty());
            assert_eq!(
                plain.compute_boundary_distances(),
                fringe.compute_boundary_distances()
            );
        }
    }

    /// U4: the strip stays beside standing cells and goes beside cleared ones.
    #[test]
    fn a_seed_keeps_the_strip_only_beside_standing_cells() {
        let (_, grid, idx) = high_wall_scene();
        let half = 15 * grid.cols;
        // The wood outside the part stands too, as in a real stock read.
        let mask_of = |stands: &dyn Fn(usize) -> bool| {
            let material = (0..grid.cells.len()).map(stands).collect();
            MaterialMask::from_lattice(
                grid.origin_x,
                grid.origin_y,
                grid.cell_size,
                grid.cols,
                material,
            )
        };
        let mut kept = grid.clone();
        kept.seed_from_material_mask(&mask_of(&|_| true));
        assert_eq!(kept.cells, grid.cells);
        assert_eq!(kept.sub, grid.sub);

        // The low half of the part is cut to the wall; the strip reads the
        // wood outside the part in the mask.
        let mut half_cut = grid.clone();
        half_cut
            .seed_from_material_mask(&mask_of(&|i| i >= half || grid.cells[i] != CELL_MATERIAL));
        assert_eq!(half_cut.cells[idx], CELL_WALL);
        let cut_row = idx - 10 * grid.cols;
        assert_eq!(half_cut.cells[cut_row], CELL_AIR);
        assert_eq!(half_cut.fringe_bits(cut_row), 0);
        assert!(wall_cells(&half_cut).iter().all(|&(r, _)| r >= 14));
    }
}
