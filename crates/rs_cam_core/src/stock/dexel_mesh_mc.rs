//! Marching-cubes mesh extraction from a Z-grid (DEXEL roadmap Step 5 — J).
//!
//! Replaces the cell-centre heightmap mesh produced by the legacy
//! `z_grid_to_solid_mesh` with a corner-bilinear MC-equivalent extraction.
//!
//! Algorithm (per `planning/DEXEL_Z_ONLY_INVESTIGATION.md` §6.J revision):
//!
//! The §6.J spec defines the SDF as `sdf(u, v, z) = interp_ray_top(u, v) − z`
//! where `interp_ray_top` is bilinearly interpolated from the four neighbouring
//! cells' `ray_top` values. This SDF is **linear in z**, so the marching-cubes
//! iso-surface (`sdf = 0`) reduces to the height field `z = interp_ray_top`.
//! The MC extraction therefore collapses to a corner-bilinear heightmap
//! triangulation — vertices placed at cell-corner positions with z taken from
//! the bilinear average of the four surrounding cells' ray_top. This is the
//! mathematically equivalent MC result; we just skip the voxel sweep and emit
//! the height-field mesh directly.
//!
//! Closure (sides not described by the top-iso surface):
//!
//! - **Top face**: from corner-bilinear `ray_top`. Sub-cell accurate at
//!   boundaries thanks to F.a's coverage-weighted ray_top (Step 4).
//! - **Bottom face**: from corner-bilinear `ray_bottom` (mirror of top — also
//!   an iso-surface of the SDF if extended to `min(top - z, z - bot)`).
//! - **Perimeter skirt**: vertical quads at the grid bbox edge connecting the
//!   top-face boundary corners to the bottom-face boundary corners.
//! - **Internal hole walls**: vertical quads at corners adjacent to empty
//!   (through-hole) cells, connecting top to bottom.
//! - **Cavity floors / ceilings**: multi-segment ray fallback, per §6.J revision.
//!   When `max_segments > 1`, per-gap horizontal faces and vertical walls are
//!   emitted in addition to the top/bottom envelope.
//!
//! Material slots (S5, `planning/stock_additions_2026-10-09/PLAN.md`): when
//! the grid holds an added material (`DexelGrid::has_added_material`), each
//! vertex records a slot in `StockMesh::material_slots`. A top vertex takes
//! the top-segment slot of its neighbour cells, a bottom vertex the
//! bottom-segment slot ([`corner_slots`] gives the vote). A skirt or hole
//! wall joins a top and a bottom vertex, so its colour goes from the top
//! slot to the bottom slot. A cavity floor takes the slot of the segment
//! under the gap, a cavity ceiling the slot of the segment over it. A grid
//! with no added material writes no slot, so its mesh is the same bit for
//! bit as before S5.

use crate::stock::dexel::{DexelGrid, DexelSegment, ray_bottom, ray_top};
// Wood colors live in `dexel_mesh`, which is their home for the preview,
// side-grid and drill paths; this module reads them rather than keeping a
// second copy in step by hand.
use crate::stock::dexel_mesh::{CUT_B, CUT_G, CUT_R, UNCUT_B, UNCUT_G, UNCUT_R};
use crate::stock::material_slot::{MATERIAL_SLOT_CAPACITY, MaterialSlot};
use crate::stock::stock_mesh::{StockMesh, VertexIdOverflow, overflow_mesh, vertex_id};

/// Below this material thickness, a ray is treated as a through-hole.
/// The playback preview (`dexel_mesh::dexel_stock_to_entry_surface_mesh`)
/// reads the same value, so the preview and the paused mesh agree.
pub(crate) const MIN_MATERIAL_THICKNESS: f32 = 0.05;

/// Build a closed solid mesh from a Z-grid using marching cubes
/// (height-field reduction per §6.J).
///
/// Returns a [`StockMesh`] with consistent CCW winding around outward-facing
/// normals. The mesh is watertight for single-segment rays; multi-segment
/// rays additionally emit per-gap cavity surfaces.
pub fn z_grid_marching_cubes(grid: &DexelGrid, stock_top_z: f64, stock_bottom_z: f64) -> StockMesh {
    let rows = grid.rows;
    let cols = grid.cols;
    if rows < 1 || cols < 1 {
        return StockMesh::empty();
    }

    let stock_top = stock_top_z as f32;
    let stock_bot = stock_bottom_z as f32;
    let z_range = (stock_top - stock_bot).max(1e-6);

    // ── 1. Per-cell envelope: top / bottom Z, emptiness flag.
    let cells = rows * cols;
    let mut cell_top: Vec<f32> = Vec::with_capacity(cells);
    let mut cell_bot: Vec<f32> = Vec::with_capacity(cells);
    let mut cell_empty: Vec<bool> = Vec::with_capacity(cells);
    let mut max_segments = 1usize;
    let with_slots = grid.has_added_material;
    let mut cell_top_slot: Vec<MaterialSlot> =
        Vec::with_capacity(if with_slots { cells } else { 0 });
    let mut cell_bot_slot: Vec<MaterialSlot> =
        Vec::with_capacity(if with_slots { cells } else { 0 });
    for ray in grid.rays() {
        if with_slots {
            cell_top_slot.push(top_slot(ray));
            cell_bot_slot.push(bottom_slot(ray));
        }
        let top = ray_top(ray);
        let bot = ray_bottom(ray);
        let effectively_empty = match (top, bot) {
            (Some(t), Some(b)) => (t - b) < MIN_MATERIAL_THICKNESS,
            _ => true,
        };
        cell_empty.push(effectively_empty);
        cell_top.push(top.unwrap_or(stock_bot));
        cell_bot.push(bot.unwrap_or(stock_bot));
        if ray.len() > max_segments {
            max_segments = ray.len();
        }
    }

    // ── 2. Per-corner bilinear top/bottom (see [`corner_envelope`]).
    let (corner_top, corner_bot, corner_empty) = corner_envelope(
        rows,
        cols,
        &cell_top,
        &cell_bot,
        &cell_empty,
        stock_top,
        stock_bot,
    );
    let corner_slot_pair = with_slots.then(|| {
        (
            corner_slots(rows, cols, &cell_empty, &cell_top_slot),
            corner_slots(rows, cols, &cell_empty, &cell_bot_slot),
        )
    });

    // Corner world position helper. Cell-corner (ci, cj) sits at
    // `(origin_u + (cj - 0.5) * cs, origin_v + (ci - 0.5) * cs)` — exactly the
    // stock bbox boundary at ci=0, cj=0, etc.
    let corner_xy = |ci: usize, cj: usize| -> (f32, f32) {
        let u = grid.origin_u + (cj as f64 - 0.5) * grid.cell_size;
        let v = grid.origin_v + (ci as f64 - 0.5) * grid.cell_size;
        (u as f32, v as f32)
    };

    let Ok((mut vertices, mut colors, mut indices, mut material_slots)) = emit_envelope(
        &EnvelopeGrid {
            rows,
            cols,
            cell_empty: &cell_empty,
            corner_top: &corner_top,
            corner_bot: &corner_bot,
            corner_empty: &corner_empty,
            corner_slots: corner_slot_pair
                .as_ref()
                .map(|(top, bot)| (top.as_slice(), bot.as_slice())),
        },
        corner_xy,
        stock_top,
        stock_bot,
        z_range,
    ) else {
        return overflow_mesh("z_grid_marching_cubes");
    };

    // ── 7. Multi-segment cavity fallback (per-gap pass). Only runs when at
    //       least one ray has >1 segment.
    if max_segments > 1 {
        let cell_gaps: Vec<Vec<Gap>> = grid.rays().map(ray_gaps).collect();
        let cavities = emit_cavity_surfaces(
            rows,
            cols,
            &cell_gaps,
            |row, col, z| cell_center(grid, row, col, z),
            &mut MeshBuffers {
                vertices: &mut vertices,
                indices: &mut indices,
                colors: &mut colors,
                slots: with_slots.then_some(&mut material_slots),
            },
            stock_top,
            stock_bot,
            z_range,
        );
        if cavities.is_err() {
            return overflow_mesh("z_grid_marching_cubes");
        }
    }

    StockMesh {
        vertices,
        indices,
        colors,
        material_slots,
    }
}

/// Build the display mesh of a Z-grid on every `stride`-th row and column
/// (memory programme 2026-10-01, degrade 4b).
///
/// The simulation grid does not change. Only the display mesh is coarser:
/// it has about `1 / stride²` of the vertices and indices of
/// [`z_grid_marching_cubes`]. A `stride` of 0 or 1 gives the full-resolution
/// build, bit for bit (the `strided_one_is_the_full_build` test).
///
/// # The sampling rule
///
/// A display cell `(bi, bj)` covers the fine rows `bi·k .. min((bi+1)·k,
/// rows)` and the fine columns `bj·k .. min((bj+1)·k, cols)`. The last block
/// on each axis can be partial. Per block:
///
/// - the top is the MAXIMUM top of its non-empty fine cells;
/// - the bottom is the MINIMUM bottom of its non-empty fine cells;
/// - the block is empty only when every fine cell in it is empty.
///
/// The rule keeps material. A rib or a peak narrower than `k` cells stays
/// visible at its full height, and the display never shows a cut deeper
/// than a cell of the block really has. The cost: a groove or a through-hole
/// narrower than `k` cells can disappear from the display. The simulation,
/// the collision checks and the column deviations still see it.
///
/// A multi-segment block takes its cavity gaps and its cavity position from
/// one representative fine cell: the non-empty cell with the highest top
/// (the first one in row-major order on a tie), else the first cell.
///
/// The corner positions are fine-grid corners: display corner `bj` sits at
/// fine corner `min(bj·k, cols)`. So the bounding box is the same as the
/// full-resolution mesh, also when `k` does not divide the grid.
pub fn z_grid_marching_cubes_strided(
    grid: &DexelGrid,
    stock_top_z: f64,
    stock_bottom_z: f64,
    stride: u32,
) -> StockMesh {
    let k = usize::try_from(stride.max(1)).unwrap_or(usize::MAX);
    if k == 1 {
        return z_grid_marching_cubes(grid, stock_top_z, stock_bottom_z);
    }
    marching_cubes_on_blocks(grid, stock_top_z, stock_bottom_z, k)
}

/// The body of [`z_grid_marching_cubes_strided`] for a block size `k >= 1`.
///
/// The public function sends `k = 1` to [`z_grid_marching_cubes`]. The
/// `stride_tests` module calls this function with `k = 1` directly, and
/// checks that the block path gives the full-resolution mesh bit for bit.
#[expect(
    clippy::indexing_slicing,
    reason = "every index is below rows x cols by the block bounds."
)]
fn marching_cubes_on_blocks(
    grid: &DexelGrid,
    stock_top_z: f64,
    stock_bottom_z: f64,
    k: usize,
) -> StockMesh {
    let k = k.max(1);
    let rows = grid.rows;
    let cols = grid.cols;
    if rows < 1 || cols < 1 {
        return StockMesh::empty();
    }

    let stock_top = stock_top_z as f32;
    let stock_bot = stock_bottom_z as f32;
    let z_range = (stock_top - stock_bot).max(1e-6);

    // ── 1. Per-block envelope (the sampling rule above).
    let block_rows = rows.div_ceil(k);
    let block_cols = cols.div_ceil(k);
    let blocks = block_rows * block_cols;
    let mut cell_top: Vec<f32> = Vec::with_capacity(blocks);
    let mut cell_bot: Vec<f32> = Vec::with_capacity(blocks);
    let mut cell_empty: Vec<bool> = Vec::with_capacity(blocks);
    // The fine-cell index that represents each block for the cavity pass.
    let mut representative: Vec<usize> = Vec::with_capacity(blocks);
    let mut max_segments = 1usize;
    // S5: the top slot is the one of the representative (highest-top) cell,
    // the bottom slot the one of the lowest-bottom cell.
    let with_slots = grid.has_added_material;
    let mut cell_top_slot: Vec<MaterialSlot> =
        Vec::with_capacity(if with_slots { blocks } else { 0 });
    let mut cell_bot_slot: Vec<MaterialSlot> =
        Vec::with_capacity(if with_slots { blocks } else { 0 });
    for bi in 0..block_rows {
        let r_end = ((bi + 1) * k).min(rows);
        for bj in 0..block_cols {
            let c_end = ((bj + 1) * k).min(cols);
            let mut highest: Option<(f32, usize)> = None;
            let mut lowest_bot = f32::INFINITY;
            let mut lowest_idx: Option<usize> = None;
            for r in (bi * k)..r_end {
                for c in (bj * k)..c_end {
                    let idx = r * cols + c;
                    let ray = grid.ray(r, c);
                    let (Some(top), Some(bot)) = (ray_top(ray), ray_bottom(ray)) else {
                        continue;
                    };
                    if (top - bot) < MIN_MATERIAL_THICKNESS {
                        continue;
                    }
                    if highest.is_none_or(|(best, _)| top > best) {
                        highest = Some((top, idx));
                    }
                    if bot < lowest_bot {
                        lowest_idx = Some(idx);
                    }
                    lowest_bot = lowest_bot.min(bot);
                }
            }
            match highest {
                Some((top, idx)) => {
                    cell_empty.push(false);
                    cell_top.push(top);
                    cell_bot.push(lowest_bot);
                    representative.push(idx);
                }
                None => {
                    cell_empty.push(true);
                    cell_top.push(stock_bot);
                    cell_bot.push(stock_bot);
                    representative.push(bi * k * cols + bj * k);
                }
            }
            if with_slots {
                let top_idx = highest.map(|(_, idx)| idx);
                cell_top_slot.push(top_idx.map_or(MaterialSlot::STOCK, |i| {
                    top_slot(grid.ray(i / cols, i % cols))
                }));
                cell_bot_slot.push(lowest_idx.map_or(MaterialSlot::STOCK, |i| {
                    bottom_slot(grid.ray(i / cols, i % cols))
                }));
            }
            let rep_len = representative
                .last()
                .map_or(0, |&idx| grid.ray(idx / cols, idx % cols).len());
            max_segments = max_segments.max(rep_len);
        }
    }

    // ── 2. Per-corner bilinear top/bottom over the blocks.
    let (corner_top, corner_bot, corner_empty) = corner_envelope(
        block_rows,
        block_cols,
        &cell_top,
        &cell_bot,
        &cell_empty,
        stock_top,
        stock_bot,
    );
    let corner_slot_pair = with_slots.then(|| {
        (
            corner_slots(block_rows, block_cols, &cell_empty, &cell_top_slot),
            corner_slots(block_rows, block_cols, &cell_empty, &cell_bot_slot),
        )
    });

    // Display corner (ci, cj) sits at fine corner (min(ci·k, rows),
    // min(cj·k, cols)); the fine corner formula is the one of
    // `z_grid_marching_cubes`.
    let corner_xy = |ci: usize, cj: usize| -> (f32, f32) {
        let fine_cj = (cj * k).min(cols);
        let fine_ci = (ci * k).min(rows);
        let u = grid.origin_u + (fine_cj as f64 - 0.5) * grid.cell_size;
        let v = grid.origin_v + (fine_ci as f64 - 0.5) * grid.cell_size;
        (u as f32, v as f32)
    };

    // ── 3 to 7. The same triangulation as the full-resolution build.
    let Ok((mut vertices, mut colors, mut indices, mut material_slots)) = emit_envelope(
        &EnvelopeGrid {
            rows: block_rows,
            cols: block_cols,
            cell_empty: &cell_empty,
            corner_top: &corner_top,
            corner_bot: &corner_bot,
            corner_empty: &corner_empty,
            corner_slots: corner_slot_pair
                .as_ref()
                .map(|(top, bot)| (top.as_slice(), bot.as_slice())),
        },
        corner_xy,
        stock_top,
        stock_bot,
        z_range,
    ) else {
        return overflow_mesh("z_grid_marching_cubes");
    };

    // ── 7. Cavities, from the representative fine cell of each block.
    if max_segments > 1 {
        let cell_gaps: Vec<Vec<Gap>> = representative
            .iter()
            .map(|&idx| ray_gaps(grid.ray(idx / cols, idx % cols)))
            .collect();
        let cavities = emit_cavity_surfaces(
            block_rows,
            block_cols,
            &cell_gaps,
            |bi, bj, z| {
                let idx = representative[bi * block_cols + bj];
                cell_center(grid, idx / cols, idx % cols, z)
            },
            &mut MeshBuffers {
                vertices: &mut vertices,
                indices: &mut indices,
                colors: &mut colors,
                slots: with_slots.then_some(&mut material_slots),
            },
            stock_top,
            stock_bot,
            z_range,
        );
        if cavities.is_err() {
            return overflow_mesh("z_grid_marching_cubes");
        }
    }

    StockMesh {
        vertices,
        indices,
        colors,
        material_slots,
    }
}

/// The smallest display stride whose mesh fits `allowance_bytes`
/// (memory programme 2026-10-01, degrade 4b).
///
/// `cells` is the cell count of the simulation grid. `bytes_per_cell` is the
/// display-mesh cost of one cell: pass
/// [`crate::budget::estimate::mesh_cell_bytes`] for the CPU mesh, or a sum
/// with a GPU term when the caller counts the GPU copy too.
///
/// A stride `k` keeps `ceil(cells / k²)` cells, so the start value is
/// `k = ceil(sqrt(cells · bytes_per_cell / allowance_bytes))`. An integer
/// check then makes `k` the smallest stride that fits. The count ignores
/// the partial blocks at the grid edge and the `(rows + 1) x (cols + 1)`
/// corner layout, as the estimator does.
///
/// Returns:
/// - `Some(1)` when the full mesh fits, or when `cells` or
///   `bytes_per_cell` is 0;
/// - `Some(k)` with `k > 1` when a coarser mesh fits;
/// - `None` when not even a one-cell mesh fits (`allowance_bytes <
///   bytes_per_cell`, including an allowance of 0). The caller then drops
///   the display mesh or refuses; no stride helps.
#[must_use]
pub fn display_stride_for(allowance_bytes: u64, cells: u64, bytes_per_cell: u64) -> Option<u32> {
    if cells == 0 || bytes_per_cell == 0 {
        return Some(1);
    }
    let fits = |k: u64| -> bool {
        let kept = cells.div_ceil(k.saturating_mul(k));
        kept.saturating_mul(bytes_per_cell) <= allowance_bytes
    };
    if fits(1) {
        return Some(1);
    }
    if allowance_bytes < bytes_per_cell {
        return None;
    }
    let need = cells.saturating_mul(bytes_per_cell);
    // A float start value; the integer loops below correct any rounding.
    let start = (need as f64 / allowance_bytes as f64).sqrt().ceil();
    let mut k = if start.is_finite() && start >= 1.0 {
        start as u64
    } else {
        1
    };
    while k > 1 && fits(k - 1) {
        k -= 1;
    }
    while !fits(k) {
        k += 1;
    }
    u32::try_from(k).ok()
}

/// Step 2 of the extraction: the per-corner bilinear top and bottom,
/// `(rows + 1) x (cols + 1)` corners. Out-of-grid and effectively-empty
/// cells take no part in a corner average, so the corner-average dives at
/// boundaries and gives sub-cell-accurate walls. Returns `(corner_top,
/// corner_bot, corner_empty)`.
#[expect(
    clippy::indexing_slicing,
    reason = "every index is below (rows + 1) x (cols + 1) or rows x cols by the loop bounds."
)]
fn corner_envelope(
    rows: usize,
    cols: usize,
    cell_top: &[f32],
    cell_bot: &[f32],
    cell_empty: &[bool],
    stock_top: f32,
    stock_bot: f32,
) -> (Vec<f32>, Vec<f32>, Vec<bool>) {
    let corner_rows = rows + 1;
    let corner_cols = cols + 1;
    let corner_count = corner_rows * corner_cols;
    let mut corner_top: Vec<f32> = vec![0.0; corner_count];
    let mut corner_bot: Vec<f32> = vec![0.0; corner_count];
    let mut corner_empty: Vec<bool> = vec![false; corner_count];
    for ci in 0..corner_rows {
        for cj in 0..corner_cols {
            let mut sum_top = 0.0_f32;
            let mut sum_bot = 0.0_f32;
            let mut count = 0.0_f32;
            let mut all_empty = true;
            for di in 0..2usize {
                if ci + di == 0 || ci + di > rows {
                    continue;
                }
                let r = ci + di - 1;
                for dj in 0..2usize {
                    if cj + dj == 0 || cj + dj > cols {
                        continue;
                    }
                    let c = cj + dj - 1;
                    let idx = r * cols + c;
                    if !cell_empty[idx] {
                        sum_top += cell_top[idx];
                        sum_bot += cell_bot[idx];
                        count += 1.0;
                        all_empty = false;
                    }
                }
            }
            let cidx = ci * corner_cols + cj;
            if all_empty || count == 0.0 {
                corner_empty[cidx] = true;
                corner_top[cidx] = stock_top;
                corner_bot[cidx] = stock_bot;
            } else {
                corner_top[cidx] = sum_top / count;
                corner_bot[cidx] = sum_bot / count;
            }
        }
    }
    (corner_top, corner_bot, corner_empty)
}

/// The slot of the top segment of a ray; slot 0 for an empty ray.
fn top_slot(ray: &[DexelSegment]) -> MaterialSlot {
    ray.last().map_or(MaterialSlot::STOCK, |s| s.material)
}

/// The slot of the bottom segment of a ray; slot 0 for an empty ray.
fn bottom_slot(ray: &[DexelSegment]) -> MaterialSlot {
    ray.first().map_or(MaterialSlot::STOCK, |s| s.material)
}

/// The slot of each corner, `(rows + 1) x (cols + 1)`, from the slots of
/// its up to four non-empty neighbour cells (`cell_slot`, `rows x cols`).
///
/// The slot that most neighbour cells hold wins. On a tie, the higher slot
/// number wins, so an added material keeps the corners on its edge and a
/// one-cell inlay stays visible. A corner with no non-empty neighbour gets
/// slot 0; [`corner_envelope`] marks it empty, so no vertex reads it.
#[expect(
    clippy::indexing_slicing,
    reason = "every index is below (rows + 1) x (cols + 1), rows x cols or MATERIAL_SLOT_CAPACITY by the loop bounds and the slot-table cap."
)]
fn corner_slots(
    rows: usize,
    cols: usize,
    cell_empty: &[bool],
    cell_slot: &[MaterialSlot],
) -> Vec<MaterialSlot> {
    let corner_cols = cols + 1;
    let mut out = vec![MaterialSlot::STOCK; (rows + 1) * corner_cols];
    for ci in 0..=rows {
        for cj in 0..=cols {
            let mut votes = [0u8; MATERIAL_SLOT_CAPACITY];
            for di in 0..2usize {
                if ci + di == 0 || ci + di > rows {
                    continue;
                }
                let r = ci + di - 1;
                for dj in 0..2usize {
                    if cj + dj == 0 || cj + dj > cols {
                        continue;
                    }
                    let idx = r * cols + cj + dj - 1;
                    if !cell_empty[idx] {
                        let k = cell_slot[idx].index().min(MATERIAL_SLOT_CAPACITY - 1);
                        votes[k] += 1;
                    }
                }
            }
            let mut best = 0usize;
            for (k, &n) in votes.iter().enumerate() {
                if n > 0 && n >= votes[best] {
                    best = k;
                }
            }
            out[ci * corner_cols + cj] = MaterialSlot(best as u8);
        }
    }
    out
}

/// The per-cell and per-corner envelope that [`emit_envelope`] reads.
///
/// `cell_empty` has `rows x cols` entries. The three corner arrays have
/// `(rows + 1) x (cols + 1)` entries, row-major.
#[derive(Clone, Copy)]
struct EnvelopeGrid<'a> {
    rows: usize,
    cols: usize,
    cell_empty: &'a [bool],
    corner_top: &'a [f32],
    corner_bot: &'a [f32],
    corner_empty: &'a [bool],
    /// S5: the `(top, bottom)` slot of each corner, or `None` when the grid
    /// holds no added material (the mesh then records no slot).
    corner_slots: Option<(&'a [MaterialSlot], &'a [MaterialSlot])>,
}

/// Steps 3 to 7 of the extraction: the shared corner vertices, the top and
/// bottom faces, the perimeter skirt and the hole walls.
///
/// The full-resolution build and the strided build (memory programme
/// 2026-10-01, degrade 4b) both call this function, so the two builds
/// triangulate in the same way. `corner_xy(ci, cj)` gives the planar world
/// position of a corner. Returns `(vertices, colors, indices,
/// material_slots)`; the slots are empty when `env.corner_slots` is `None`.
///
/// # Winding
///
/// A corner row `ci` goes along +V (world Y) and a corner column `cj` goes
/// along +U (world X). Each triangle is counter-clockwise when you look at
/// it from outside the material, so `(b - a) x (c - a)` points out of the
/// solid. Render review 2026-10-09 F1: before the fix, every triangle here
/// had the opposite order and each normal pointed into the solid.
#[expect(
    clippy::indexing_slicing,
    reason = "every index is below the corner or cell count by the loop bounds."
)]
fn emit_envelope(
    env: &EnvelopeGrid<'_>,
    corner_xy: impl Fn(usize, usize) -> (f32, f32),
    stock_top: f32,
    stock_bot: f32,
    z_range: f32,
) -> Result<EnvelopeBuffers, VertexIdOverflow> {
    let EnvelopeGrid {
        rows,
        cols,
        cell_empty,
        corner_top,
        corner_bot,
        corner_empty,
        corner_slots,
    } = *env;
    let cells = rows * cols;
    let corner_rows = rows + 1;
    let corner_cols = cols + 1;
    let corner_count = corner_rows * corner_cols;

    // ── 3. Shared-vertex emit: build vertices at each non-empty corner once
    //       (top + bottom), record their indices, then emit triangles by
    //       index. This reduces vertex count from 6×cells to 2×corners — a
    //       ~6× reduction in allocations and per-vertex work.
    let mut top_idx: Vec<u32> = vec![u32::MAX; corner_count];
    let mut bot_idx: Vec<u32> = vec![u32::MAX; corner_count];
    // Reasonable capacity: top + bottom corner counts (most corners
    // non-empty), plus a small overhead for cavity emissions.
    let cap = (corner_count * 2 * 3) + (rows + cols) * 12;
    let mut vertices: Vec<f32> = Vec::with_capacity(cap);
    let mut colors: Vec<f32> = Vec::with_capacity(cap);
    let mut indices: Vec<u32> = Vec::with_capacity(cells * 12);
    let mut slots: Vec<MaterialSlot> = Vec::with_capacity(if corner_slots.is_some() {
        corner_count * 2
    } else {
        0
    });

    for ci in 0..corner_rows {
        for cj in 0..corner_cols {
            let cidx = ci * corner_cols + cj;
            if corner_empty[cidx] {
                continue;
            }
            let (u, v) = corner_xy(ci, cj);
            // Top vertex.
            let ti = vertex_id(vertices.len() / 3)?;
            let tz = corner_top[cidx];
            vertices.extend_from_slice(&[u, v, tz]);
            let (cr, cg, cb) = wood_color_at_z(tz, stock_top, stock_bot, z_range);
            colors.extend_from_slice(&[cr, cg, cb]);
            top_idx[cidx] = ti;
            // Bottom vertex.
            let bi = vertex_id(vertices.len() / 3)?;
            let bz = corner_bot[cidx];
            vertices.extend_from_slice(&[u, v, bz]);
            let (cr, cg, cb) = wood_color_at_z(bz, stock_top, stock_bot, z_range);
            colors.extend_from_slice(&[cr, cg, cb]);
            bot_idx[cidx] = bi;
            if let Some((top_slots, bot_slots)) = corner_slots {
                slots.push(top_slots[cidx]);
                slots.push(bot_slots[cidx]);
            }
        }
    }

    // ── 4. Top face: 2 triangles per cell using shared corner indices.
    for ci in 0..rows {
        for cj in 0..cols {
            if cell_empty[ci * cols + cj] {
                continue;
            }
            let c00 = ci * corner_cols + cj;
            let c01 = ci * corner_cols + cj + 1;
            let c10 = (ci + 1) * corner_cols + cj;
            let c11 = (ci + 1) * corner_cols + cj + 1;
            if corner_empty[c00] || corner_empty[c01] || corner_empty[c10] || corner_empty[c11] {
                continue;
            }
            // Winding for a +Z normal (CCW from +Z): c01 is +U from c00 and
            // c10 is +V, so (c00, c01, c10) and (c01, c11, c10).
            let v00 = top_idx[c00];
            let v01 = top_idx[c01];
            let v10 = top_idx[c10];
            let v11 = top_idx[c11];
            indices.extend_from_slice(&[v00, v01, v10, v01, v11, v10]);
        }
    }

    // ── 5. Bottom face: same cells, reversed winding (−Z normal):
    //       (c00, c10, c01) and (c01, c10, c11).
    for ci in 0..rows {
        for cj in 0..cols {
            if cell_empty[ci * cols + cj] {
                continue;
            }
            let c00 = ci * corner_cols + cj;
            let c01 = ci * corner_cols + cj + 1;
            let c10 = (ci + 1) * corner_cols + cj;
            let c11 = (ci + 1) * corner_cols + cj + 1;
            if corner_empty[c00] || corner_empty[c01] || corner_empty[c10] || corner_empty[c11] {
                continue;
            }
            let v00 = bot_idx[c00];
            let v01 = bot_idx[c01];
            let v10 = bot_idx[c10];
            let v11 = bot_idx[c11];
            indices.extend_from_slice(&[v00, v10, v01, v01, v10, v11]);
        }
    }

    // ── 6. Perimeter skirt — vertical quads using shared corner indices.
    // Front edge (ci = 0): normals face −V → CCW from −V.
    for cj in 0..cols {
        let cl = cj;
        let cr = cj + 1;
        if corner_empty[cl] || corner_empty[cr] {
            continue;
        }
        let tl = top_idx[cl];
        let tr = top_idx[cr];
        let bl = bot_idx[cl];
        let br = bot_idx[cr];
        indices.extend_from_slice(&[tl, bl, tr, tr, bl, br]);
    }
    // Back edge (ci = rows): normals face +V.
    for cj in 0..cols {
        let cl = rows * corner_cols + cj;
        let cr = rows * corner_cols + cj + 1;
        if corner_empty[cl] || corner_empty[cr] {
            continue;
        }
        let tl = top_idx[cl];
        let tr = top_idx[cr];
        let bl = bot_idx[cl];
        let br = bot_idx[cr];
        indices.extend_from_slice(&[tl, tr, bl, tr, br, bl]);
    }
    // Left edge (cj = 0): normals face −U.
    for ci in 0..rows {
        let cb = ci * corner_cols;
        let ct = (ci + 1) * corner_cols;
        if corner_empty[cb] || corner_empty[ct] {
            continue;
        }
        let tb = top_idx[cb];
        let tt = top_idx[ct];
        let bb = bot_idx[cb];
        let bt = bot_idx[ct];
        indices.extend_from_slice(&[tb, tt, bb, tt, bt, bb]);
    }
    // Right edge (cj = cols): normals face +U.
    for ci in 0..rows {
        let cb = ci * corner_cols + cols;
        let ct = (ci + 1) * corner_cols + cols;
        if corner_empty[cb] || corner_empty[ct] {
            continue;
        }
        let tb = top_idx[cb];
        let tt = top_idx[ct];
        let bb = bot_idx[cb];
        let bt = bot_idx[ct];
        indices.extend_from_slice(&[tb, bb, tt, tt, bb, bt]);
    }

    // ── 7. Hole walls — vertical quads at material/empty cell boundaries.
    // Column-direction edges (between cells (ci, cj) and (ci, cj+1)).
    for ci in 0..rows {
        for cj in 0..(cols.saturating_sub(1)) {
            let a_empty = cell_empty[ci * cols + cj];
            let b_empty = cell_empty[ci * cols + cj + 1];
            if a_empty == b_empty {
                continue;
            }
            let cb = ci * corner_cols + cj + 1;
            let ct = (ci + 1) * corner_cols + cj + 1;
            if corner_empty[cb] || corner_empty[ct] {
                continue;
            }
            let tb = top_idx[cb];
            let tt = top_idx[ct];
            let bb = bot_idx[cb];
            let bt = bot_idx[ct];
            if !a_empty {
                indices.extend_from_slice(&[tb, bb, tt, tt, bb, bt]);
            } else {
                indices.extend_from_slice(&[tb, tt, bb, tt, bt, bb]);
            }
        }
    }
    // Row-direction edges (between cells (ci, cj) and (ci+1, cj)).
    for ci in 0..(rows.saturating_sub(1)) {
        for cj in 0..cols {
            let a_empty = cell_empty[ci * cols + cj];
            let b_empty = cell_empty[(ci + 1) * cols + cj];
            if a_empty == b_empty {
                continue;
            }
            let cl = (ci + 1) * corner_cols + cj;
            let cr = (ci + 1) * corner_cols + cj + 1;
            if corner_empty[cl] || corner_empty[cr] {
                continue;
            }
            let tl = top_idx[cl];
            let tr = top_idx[cr];
            let bl = bot_idx[cl];
            let br = bot_idx[cr];
            if !a_empty {
                indices.extend_from_slice(&[tl, tr, bl, tr, br, bl]);
            } else {
                indices.extend_from_slice(&[tl, bl, tr, tr, bl, br]);
            }
        }
    }

    Ok((vertices, colors, indices, slots))
}

/// The buffers of [`emit_envelope`]: `(vertices, colors, indices,
/// material_slots)`.
type EnvelopeBuffers = (Vec<f32>, Vec<f32>, Vec<u32>, Vec<MaterialSlot>);

/// One gap between two segments of a ray.
#[derive(Clone, Copy)]
struct Gap {
    /// `[gap_bottom, gap_top]`.
    z: [f32; 2],
    /// The slot of the segment under the gap (its floor) and over it (its
    /// ceiling).
    slots: [MaterialSlot; 2],
}

/// The gaps between the segments of one ray. A ray with fewer than two
/// segments has none.
#[expect(
    clippy::indexing_slicing,
    reason = "`windows(2)` gives slices of length two."
)]
fn ray_gaps(ray: &[DexelSegment]) -> Vec<Gap> {
    if ray.len() < 2 {
        return Vec::new();
    }
    let mut gaps = Vec::with_capacity(ray.len() - 1);
    for w in ray.windows(2) {
        let (lo, hi) = (&w[0], &w[1]);
        let gap_bot = lo.exit;
        let gap_top = hi.enter;
        if gap_top - gap_bot > 1e-6 {
            gaps.push(Gap {
                z: [gap_bot, gap_top],
                slots: [lo.material, hi.material],
            });
        }
    }
    gaps
}

/// The output buffers of a mesh build. `slots` is `None` when the mesh
/// records no material slot (a grid with no added material).
struct MeshBuffers<'a> {
    vertices: &'a mut Vec<f32>,
    indices: &'a mut Vec<u32>,
    colors: &'a mut Vec<f32>,
    slots: Option<&'a mut Vec<MaterialSlot>>,
}

impl MeshBuffers<'_> {
    /// Push one vertex with its wood colour and, when slots are recorded,
    /// its slot.
    fn push(&mut self, p: (f32, f32, f32), slot: MaterialSlot, ramp: (f32, f32, f32)) {
        let (stock_top, stock_bot, z_range) = ramp;
        self.vertices.extend_from_slice(&[p.0, p.1, p.2]);
        let (cr, cg, cb) = wood_color_at_z(p.2, stock_top, stock_bot, z_range);
        self.colors.extend_from_slice(&[cr, cg, cb]);
        if let Some(slots) = self.slots.as_deref_mut() {
            slots.push(slot);
        }
    }
}

/// Multi-segment cavity emission. Walks each cell with gaps; per gap
/// between segments, emits a floor face (at gap_bot, the top of the lower
/// segment, normal +Z) and a ceiling face (at gap_top, the bottom of the
/// upper segment, normal −Z) for the 2x2 cell block sharing the gap. Both
/// normals point out of the material, into the gap. The function emits no
/// cavity walls (render review 2026-10-09, F14).
///
/// `cell_gaps` has `rows x cols` entries (see [`ray_gaps`]). `centre(row,
/// col, z)` gives the world position of a cell at height `z`. A floor
/// vertex takes the slot of the segment under its gap, a ceiling vertex the
/// slot of the segment over it.
#[expect(
    clippy::indexing_slicing,
    clippy::too_many_arguments,
    reason = "the indices stay inside `cell_gaps` (rows x cols) by the loop bounds; the arguments are the grid, the mesh buffers and the colour ramp."
)]
fn emit_cavity_surfaces(
    rows: usize,
    cols: usize,
    cell_gaps: &[Vec<Gap>],
    centre: impl Fn(usize, usize, f32) -> (f32, f32, f32),
    out: &mut MeshBuffers<'_>,
    stock_top: f32,
    stock_bot: f32,
    z_range: f32,
) -> Result<(), VertexIdOverflow> {
    let ramp = (stock_top, stock_bot, z_range);
    // Phase 2: 2x2 quad floors/ceilings.
    for row in 0..rows.saturating_sub(1) {
        for col in 0..cols.saturating_sub(1) {
            let tl_gaps = &cell_gaps[row * cols + col];
            let tr_gaps = &cell_gaps[row * cols + col + 1];
            let bl_gaps = &cell_gaps[(row + 1) * cols + col];
            let br_gaps = &cell_gaps[(row + 1) * cols + col + 1];

            for tl_gap in tl_gaps {
                let tr_m = find_matching_gap(tr_gaps, &tl_gap.z);
                let bl_m = find_matching_gap(bl_gaps, &tl_gap.z);
                let br_m = find_matching_gap(br_gaps, &tl_gap.z);
                if let (Some(tr_g), Some(bl_g), Some(br_g)) = (tr_m, bl_m, br_m) {
                    let cells = [
                        (row, col, *tl_gap),
                        (row, col + 1, tr_g),
                        (row + 1, col, bl_g),
                        (row + 1, col + 1, br_g),
                    ];
                    // The floor: side 0 of each gap.
                    let base = quad_base(out.vertices.len() / 3)?;
                    for &(r, c, gap) in &cells {
                        out.push(centre(r, c, gap.z[0]), gap.slots[0], ramp);
                    }
                    out.indices.extend_from_slice(&[
                        base,
                        base + 1,
                        base + 2,
                        base + 1,
                        base + 3,
                        base + 2,
                    ]);

                    // The ceiling: side 1 of each gap.
                    let base2 = quad_base(out.vertices.len() / 3)?;
                    for &(r, c, gap) in &cells {
                        out.push(centre(r, c, gap.z[1]), gap.slots[1], ramp);
                    }
                    out.indices.extend_from_slice(&[
                        base2,
                        base2 + 2,
                        base2 + 1,
                        base2 + 1,
                        base2 + 2,
                        base2 + 3,
                    ]);
                }
            }
        }
    }
    Ok(())
}

/// The id of the first vertex of a four-vertex quad that starts at vertex
/// `first`; all four ids fit `u32`.
fn quad_base(first: usize) -> Result<u32, VertexIdOverflow> {
    /// The last vertex of a quad is three after its first.
    const QUAD_LAST: usize = 3;
    vertex_id(first.saturating_add(QUAD_LAST))?;
    vertex_id(first)
}

fn cell_center(grid: &DexelGrid, row: usize, col: usize, z: f32) -> (f32, f32, f32) {
    let (u, v) = grid.cell_to_world(row, col);
    (u as f32, v as f32, z)
}

fn find_matching_gap(gaps: &[Gap], reference: &[f32; 2]) -> Option<Gap> {
    let ref_height = reference[1] - reference[0];
    let threshold = ref_height * 0.5;
    for gap in gaps {
        let overlap_lo = gap.z[0].max(reference[0]);
        let overlap_hi = gap.z[1].min(reference[1]);
        let overlap = (overlap_hi - overlap_lo).max(0.0);
        if overlap > threshold {
            return Some(*gap);
        }
    }
    None
}

#[inline]
fn wood_color_at_z(z: f32, stock_top: f32, _stock_bot: f32, range: f32) -> (f32, f32, f32) {
    let depth_t = ((stock_top - z) / range).clamp(0.0, 1.0);
    (
        UNCUT_R + (CUT_R - UNCUT_R) * depth_t,
        UNCUT_G + (CUT_G - UNCUT_G) * depth_t,
        UNCUT_B + (CUT_B - UNCUT_B) * depth_t,
    )
}

#[cfg(test)]
mod stride_tests;

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]
mod tests {
    use super::*;
    use crate::dexel_stock::TriDexelStock;

    /// Position-based watertightness: every undirected edge (by quantised
    /// endpoint positions) appears exactly twice. Degenerate (zero-length)
    /// edges are ignored. MC outputs per-triangle vertices without index
    /// dedup, so position-keyed counting is the right semantic.
    pub(super) fn is_watertight(mesh: &StockMesh) -> bool {
        use std::collections::HashMap;
        type Pt = (i64, i64, i64);
        type Edge = (Pt, Pt);
        let quant = |x: f32| (x * 10000.0).round() as i64;
        let n = mesh.vertices.len() / 3;
        let pos: Vec<Pt> = (0..n)
            .map(|i| {
                (
                    quant(mesh.vertices[i * 3]),
                    quant(mesh.vertices[i * 3 + 1]),
                    quant(mesh.vertices[i * 3 + 2]),
                )
            })
            .collect();
        let mut edges: HashMap<Edge, u32> = HashMap::new();
        for tri in mesh.indices.as_chunks::<3>().0 {
            let p0 = pos[tri[0] as usize];
            let p1 = pos[tri[1] as usize];
            let p2 = pos[tri[2] as usize];
            let mut e = [(p0, p1), (p1, p2), (p2, p0)];
            for (a, b) in e.iter_mut() {
                if *a > *b {
                    std::mem::swap(a, b);
                }
            }
            for &edge in &e {
                *edges.entry(edge).or_insert(0) += 1;
            }
        }
        let mut bad = 0;
        for (e, &c) in edges.iter() {
            if e.0 == e.1 {
                continue;
            }
            if c != 2 {
                bad += 1;
                if bad < 5 {
                    eprintln!("non-manifold edge {e:?} → count {c}");
                }
            }
        }
        bad == 0
    }

    #[test]
    fn mc_uncut_block_is_watertight() {
        let stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        let mesh = z_grid_marching_cubes(&stock.z_grid, 5.0, 0.0);
        assert!(!mesh.indices.is_empty());
        assert!(is_watertight(&mesh), "uncut block mesh must be watertight");
    }

    #[test]
    fn mc_uncut_block_closes_at_stock_top() {
        let stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        let mesh = z_grid_marching_cubes(&stock.z_grid, 5.0, 0.0);
        // Every top-face vertex must be at z = stock_top (= 5.0). Look for
        // any vertex with z in [4.9, 5.1].
        let mut found_top = false;
        for i in 0..mesh.vertices.len() / 3 {
            let z = mesh.vertices[i * 3 + 2];
            if (z - 5.0).abs() < 0.01 {
                found_top = true;
                break;
            }
        }
        assert!(found_top, "expected at least one vertex at stock_top");
    }

    #[test]
    fn mc_uncut_block_closes_at_stock_bottom() {
        let stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        let mesh = z_grid_marching_cubes(&stock.z_grid, 5.0, 0.0);
        let mut found_bot = false;
        for i in 0..mesh.vertices.len() / 3 {
            let z = mesh.vertices[i * 3 + 2];
            if z.abs() < 0.01 {
                found_bot = true;
                break;
            }
        }
        assert!(found_bot, "expected at least one vertex at stock_bottom");
    }

    #[test]
    fn mc_partial_cut_lowers_top_near_centre() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        // Lower the center cell only.
        stock.z_grid.ray_mut(2, 2).subtract_above(2.0);
        let mesh = z_grid_marching_cubes(&stock.z_grid, 5.0, 0.0);

        let mut found_low = false;
        let n = mesh.vertices.len() / 3;
        for i in 0..n {
            let x = mesh.vertices[i * 3];
            let y = mesh.vertices[i * 3 + 1];
            let z = mesh.vertices[i * 3 + 2];
            if (x - 2.0).abs() < 1.5 && (y - 2.0).abs() < 1.5 && z < 4.0 {
                found_low = true;
                break;
            }
        }
        assert!(
            found_low,
            "expected lowered vertex near centre after partial cut"
        );
    }

    #[test]
    fn mc_through_hole_produces_wall_geometry() {
        // A through-hole cell adjacent to material cells must produce wall
        // quads — the empty-cell skip in top/bottom faces opens a hole, and
        // the hole-wall emission closes it. Walls run from corner_top to
        // corner_bot at corner positions adjacent to the hole; with one
        // empty cell among 3 material at each owning corner, corner_top
        // averages to stock_top and corner_bot to stock_bot, so wall
        // vertices sit at z=stock_top and z=stock_bot.
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        stock.z_grid.ray_mut(2, 2).clear();
        let mesh = z_grid_marching_cubes(&stock.z_grid, 5.0, 0.0);
        assert!(!mesh.indices.is_empty(), "hole mesh must not be empty");

        // Wall vertices at corner positions surrounding cell (2, 2): corners
        // (2, 2) (1.5, 1.5), (2, 3) (2.5, 1.5), (3, 2) (1.5, 2.5),
        // (3, 3) (2.5, 2.5). Expect both top (z≈5) and bottom (z≈0)
        // representation in this region.
        let mut wall_top = 0;
        let mut wall_bot = 0;
        for i in 0..mesh.vertices.len() / 3 {
            let x = mesh.vertices[i * 3];
            let y = mesh.vertices[i * 3 + 1];
            let z = mesh.vertices[i * 3 + 2];
            if (x - 2.0).abs() < 1.0 && (y - 2.0).abs() < 1.0 {
                if (z - 5.0).abs() < 0.5 {
                    wall_top += 1;
                }
                if z.abs() < 0.5 {
                    wall_bot += 1;
                }
            }
        }
        assert!(
            wall_top > 0 && wall_bot > 0,
            "expected wall vertices at both top and bot near hole: top={wall_top}, bot={wall_bot}"
        );
    }

    #[test]
    fn mc_multi_cell_top_and_bottom_cut_shows_both_depths() {
        // Cut a 3×3 cell block top and bottom: corner-bilinear average of 4
        // identical neighbouring cells reproduces the actual cut depth at
        // interior corners of the cut region. Single-cell cuts get smoothed
        // to 0.75 of the depth by the corner-bilinear average; multi-cell
        // cuts match the legacy behaviour.
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 8.0, 8.0, 0.0, 10.0, 1.0);
        for r in 3..=5 {
            for c in 3..=5 {
                stock.z_grid.ray_mut(r, c).subtract_above(7.0);
                stock.z_grid.ray_mut(r, c).subtract_interval(0.0, 3.0);
            }
        }
        let mesh = z_grid_marching_cubes(&stock.z_grid, 10.0, 0.0);

        let mut hits_top = 0;
        let mut hits_bot = 0;
        for i in 0..mesh.vertices.len() / 3 {
            let x = mesh.vertices[i * 3];
            let y = mesh.vertices[i * 3 + 1];
            let z = mesh.vertices[i * 3 + 2];
            if (x - 4.0).abs() < 1.5 && (y - 4.0).abs() < 1.5 {
                if (z - 7.0).abs() < 0.5 {
                    hits_top += 1;
                }
                if (z - 3.0).abs() < 0.5 {
                    hits_bot += 1;
                }
            }
        }
        assert!(
            hits_top > 0 && hits_bot > 0,
            "expected vertices near both cut levels: top_hits={hits_top}, bot_hits={hits_bot}"
        );
    }
}
