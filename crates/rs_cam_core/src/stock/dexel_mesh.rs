//! Mesh extraction from a tri-dexel stock.
//!
//! The Z-grid produces a **closed solid mesh** — top face, bottom face,
//! perimeter skirt walls, and **internal cavity surfaces** — so the simulation
//! looks like a block of material being progressively carved, with proper
//! through-cuts and multi-segment voids.
//!
//! Side-face grids (X, Y) produce per-segment surface meshes appended with
//! index offsets.

use crate::dexel_stock::{StockCutDirection, TriDexelStock};
use crate::stock::dexel::{DexelAxis, DexelGrid, DexelSegment, ray_bottom, ray_top};
use crate::stock::dexel_mesh_mc::MIN_MATERIAL_THICKNESS;
use crate::stock::material_slot::MaterialSlot;
use crate::stock::stock_mesh::{StockMesh, VertexIdOverflow, overflow_mesh, vertex_id};

// Wood colors: uncut = light tan, cut = dark walnut. This is their one
// home; `dexel_mesh_mc` reads them from here.
pub(crate) const UNCUT_R: f32 = 0.76;
pub(crate) const UNCUT_G: f32 = 0.60;
pub(crate) const UNCUT_B: f32 = 0.42;
pub(crate) const CUT_R: f32 = 0.45;
pub(crate) const CUT_G: f32 = 0.25;
pub(crate) const CUT_B: f32 = 0.10;

/// Extract a fast preview mesh from the active tool-entry side.
///
/// This intentionally skips bottom faces, side walls, and internal cavity
/// surfaces. It is meant for interactive playback where smooth frame cadence
/// matters more than a fully closed solid. The final/pause mesh still uses
/// [`dexel_stock_to_mesh`]. Direction matters for multi-setup playback: a
/// bottom setup previews the Z-grid bottom surface, and side setups preview
/// the appropriate X/Y side grid.
///
/// # Holes
///
/// An empty ray, or a ray with less material than
/// `dexel_mesh_mc::MIN_MATERIAL_THICKNESS` (the rule of the
/// paused mesh), has no surface. The preview emits no triangle on such a
/// cell, so a through-hole shows as a gap. The vertex array stays dense (one
/// vertex per cell, row-major); the vertex of an empty cell is not used.
///
/// An earlier version put an empty cell at the uncut entry face and joined
/// it to its neighbours. A through-channel then showed as a column of uncut
/// stock with tall false walls down to the cut floor around it. The cost of
/// the gap: the hole edge in the preview is up to one cell wider than the
/// true edge. The paused mesh draws the true hole walls.
///
/// # Material slots (S5)
///
/// When the grid holds an added material, each vertex records the slot of
/// the segment it shows: the top segment for a high-side entry, the bottom
/// segment for a low-side entry. A grid with no added material records no
/// slot.
#[expect(
    clippy::indexing_slicing,
    reason = "every index is below rows x cols by the row and column loops."
)]
pub fn dexel_stock_to_entry_surface_mesh(
    stock: &TriDexelStock,
    direction: StockCutDirection,
) -> StockMesh {
    let Some(grid) = preview_grid_for_direction(stock, direction) else {
        return StockMesh::empty();
    };
    let rows = grid.rows;
    let cols = grid.cols;
    if rows < 2 || cols < 2 {
        return StockMesh::empty();
    }

    let cells = rows * cols;
    let from_high = direction.cuts_from_high_side();
    let (axis_min, axis_max) = axis_depth_bounds(stock, direction.grid_axis());
    let fallback_depth = if from_high { axis_max } else { axis_min };
    let axis_range = (axis_max - axis_min).max(1e-6);

    let mut vertices = Vec::with_capacity(cells * 3);
    let mut colors = Vec::with_capacity(cells * 3);
    let mut depths = Vec::with_capacity(cells);
    let mut empty = Vec::with_capacity(cells);
    let with_slots = grid.has_added_material;
    let mut material_slots: Vec<MaterialSlot> =
        Vec::with_capacity(if with_slots { cells } else { 0 });

    for ray in grid.rays() {
        if with_slots {
            let seg = if from_high { ray.last() } else { ray.first() };
            material_slots.push(seg.map_or(MaterialSlot::STOCK, |s| s.material));
        }
        let (top, bottom) = (ray_top(ray), ray_bottom(ray));
        let is_empty = match (top, bottom) {
            (Some(t), Some(b)) => (t - b) < MIN_MATERIAL_THICKNESS,
            _ => true,
        };
        empty.push(is_empty);
        // An empty cell is never indexed; the fallback only fills the slot.
        let depth = if from_high { top } else { bottom }.unwrap_or(fallback_depth);
        depths.push(depth);
    }

    for row in 0..rows {
        for col in 0..cols {
            let idx = row * cols + col;
            let (u, v) = grid.cell_to_world(row, col);
            let depth = depths[idx];
            let (x, y, z) = preview_vertex_from_grid(grid.axis, u as f32, v as f32, depth);
            vertices.push(x);
            vertices.push(y);
            vertices.push(z);

            let depth_t = if from_high {
                ((axis_max - depth) / axis_range).clamp(0.0, 1.0)
            } else {
                ((depth - axis_min) / axis_range).clamp(0.0, 1.0)
            };
            colors.push(UNCUT_R + (CUT_R - UNCUT_R) * depth_t);
            colors.push(UNCUT_G + (CUT_G - UNCUT_G) * depth_t);
            colors.push(UNCUT_B + (CUT_B - UNCUT_B) * depth_t);
        }
    }

    // The surface faces the tool: +depth for a high-side entry, -depth for
    // a low-side entry (render review 2026-10-09, F1).
    let uv_order = uv_order_faces_plus_depth(grid.axis) == from_high;
    let mut indices = Vec::with_capacity((rows - 1) * (cols - 1) * 6);
    for row in 0..(rows - 1) {
        for col in 0..(cols - 1) {
            let top_left = row * cols + col;
            let bottom_left = (row + 1) * cols + col;
            let (Ok(tl), Ok(tr), Ok(bl), Ok(br)) = (
                vertex_id(top_left),
                vertex_id(top_left + 1),
                vertex_id(bottom_left),
                vertex_id(bottom_left + 1),
            ) else {
                return overflow_mesh("entry_surface");
            };
            // Each triangle needs material at its three cells. A triangle
            // that touches a hole would draw a false wall to the fallback.
            let solid = |i: u32| !empty[i as usize];
            if solid(tl) && solid(bl) && solid(tr) {
                if uv_order {
                    indices.extend_from_slice(&[tl, tr, bl]);
                } else {
                    indices.extend_from_slice(&[tl, bl, tr]);
                }
            }
            if solid(tr) && solid(bl) && solid(br) {
                if uv_order {
                    indices.extend_from_slice(&[tr, br, bl]);
                } else {
                    indices.extend_from_slice(&[tr, bl, br]);
                }
            }
        }
    }

    StockMesh {
        vertices,
        indices,
        colors,
        material_slots,
    }
}

/// Backwards-compatible helper for callers that specifically want the top
/// surface. Prefer [`dexel_stock_to_entry_surface_mesh`] for playback.
///
/// **Test door.** The harnesses under `crates/rs_cam_core/tests` and the
/// bench `benches/perf_suite.rs` are the only callers. No production path
/// reads it, so it sits behind `test-support` (F085).
#[cfg(feature = "test-support")]
pub fn dexel_stock_to_top_surface_mesh(stock: &TriDexelStock) -> StockMesh {
    dexel_stock_to_entry_surface_mesh(stock, StockCutDirection::FromTop)
}

fn preview_grid_for_direction(
    stock: &TriDexelStock,
    direction: StockCutDirection,
) -> Option<&DexelGrid> {
    match direction.grid_axis() {
        DexelAxis::Z => Some(&stock.z_grid),
        DexelAxis::Y => stock.y_grid.as_ref(),
        DexelAxis::X => stock.x_grid.as_ref(),
    }
}

fn axis_depth_bounds(stock: &TriDexelStock, axis: DexelAxis) -> (f32, f32) {
    match axis {
        DexelAxis::X => (stock.stock_bbox.min.x as f32, stock.stock_bbox.max.x as f32),
        DexelAxis::Y => (stock.stock_bbox.min.y as f32, stock.stock_bbox.max.y as f32),
        DexelAxis::Z => (stock.stock_bbox.min.z as f32, stock.stock_bbox.max.z as f32),
    }
}

/// Whether a grid triangle in `(+u, then +v)` order, for example
/// `(tl, tr, bl)`, has its normal along +depth in the world frame.
///
/// The three grids map `(u, v, depth)` to the world in different orders
/// (see [`preview_vertex_from_grid`]). The cross product `u x v` gives:
///
/// - Z grid, `u = X`, `v = Y`: `X x Y = +Z`, the +depth direction.
/// - Y grid, `u = X`, `v = Z`: `X x Z = -Y`, the -depth direction.
/// - X grid, `u = Y`, `v = Z`: `Y x Z = +X`, the +depth direction.
///
/// A sheet builder reads this value to give each triangle an outward
/// normal (render review 2026-10-09, F1).
fn uv_order_faces_plus_depth(axis: DexelAxis) -> bool {
    match axis {
        DexelAxis::Z | DexelAxis::X => true,
        DexelAxis::Y => false,
    }
}

fn preview_vertex_from_grid(axis: DexelAxis, u: f32, v: f32, depth: f32) -> (f32, f32, f32) {
    match axis {
        DexelAxis::Z => (u, v, depth),
        // Y-grid stores u=X, v=Z, depth=Y.
        DexelAxis::Y => (u, depth, v),
        // X-grid stores u=Y, v=Z, depth=X.
        DexelAxis::X => (depth, u, v),
    }
}

/// Extract a combined mesh from all active grids of a [`TriDexelStock`].
pub fn dexel_stock_to_mesh(stock: &TriDexelStock) -> StockMesh {
    let mut mesh = z_grid_to_solid_mesh(
        &stock.z_grid,
        stock.stock_bbox.max.z,
        stock.stock_bbox.min.z,
    );

    if append_side_grids(stock, &mut mesh).is_err() {
        return overflow_mesh("dexel_stock");
    }
    mesh
}

/// [`dexel_stock_to_mesh`] with the Z-grid sampled on every `stride`-th row
/// and column (memory programme 2026-10-01, degrade 4b).
///
/// A `stride` of 0 or 1 calls [`dexel_stock_to_mesh`], so the mesh is the
/// same bit for bit. A larger stride builds the Z-grid solid with
/// [`crate::stock::dexel_mesh_mc::z_grid_marching_cubes_strided`]; that
/// function documents the sampling rule.
///
/// The side grids (X and Y) keep their full resolution. Only a stock with a
/// lateral setup has them, and they cover a side face, not the top. This is
/// a known gap of the degrade: a side grid emits one vertex per cell and per
/// segment layer, so a large side face still costs its full mesh.
pub fn dexel_stock_to_mesh_strided(stock: &TriDexelStock, stride: u32) -> StockMesh {
    if stride <= 1 {
        return dexel_stock_to_mesh(stock);
    }
    let mut mesh = crate::stock::dexel_mesh_mc::z_grid_marching_cubes_strided(
        &stock.z_grid,
        stock.stock_bbox.max.z,
        stock.stock_bbox.min.z,
        stride,
    );

    if append_side_grids(stock, &mut mesh).is_err() {
        return overflow_mesh("dexel_stock");
    }
    mesh
}

/// Append the open side-grid surfaces (Y, then X) of a stock to `mesh`.
fn append_side_grids(stock: &TriDexelStock, mesh: &mut StockMesh) -> Result<(), VertexIdOverflow> {
    if let Some(y_grid) = &stock.y_grid {
        let y_mesh = side_grid_to_mesh(y_grid, stock.stock_bbox.max.y, stock.stock_bbox.min.y);
        append_mesh(mesh, &y_mesh)?;
    }

    if let Some(x_grid) = &stock.x_grid {
        let x_mesh = side_grid_to_mesh(x_grid, stock.stock_bbox.max.x, stock.stock_bbox.min.x);
        append_mesh(mesh, &x_mesh)?;
    }
    Ok(())
}

/// Build a closed solid mesh from a Z-grid via marching cubes
/// (DEXEL roadmap Step 5 — J, see `planning/DEXEL_Z_ONLY_INVESTIGATION.md` §6.J).
///
/// Delegates to [`crate::stock::dexel_mesh_mc::z_grid_marching_cubes`]. The MC path
/// is watertight, topology-aware, and composes single-segment, multi-segment,
/// cavity, through-hole, and dual-direction (top + bottom) cuts uniformly via
/// a per-cell SDF derived from the ray data. Replaces the prior heightmap-
/// style six-part decomposition (top/bottom faces + perimeter skirt + hole
/// walls + cavity floors/ceilings + cavity walls) with a single MC pass.
///
/// The MC mesh has consistent CCW winding around outward-facing normals
/// (each `(b - a) x (c - a)` points out of the solid). The `F1` sentries in
/// `tests/stock_mesh_faces_outward_f1.rs` hold this.
pub fn z_grid_to_solid_mesh(grid: &DexelGrid, stock_top_z: f64, stock_bottom_z: f64) -> StockMesh {
    crate::stock::dexel_mesh_mc::z_grid_marching_cubes(grid, stock_top_z, stock_bottom_z)
}

/// Extract a **per-segment** surface mesh from a side-face grid (X or Y).
///
/// For each segment in each ray, a vertex is emitted at the segment's `exit`
/// (the outermost material surface toward the tool entry direction) **and** at
/// its `enter`. This correctly represents cuts that leave multiple material
/// layers visible from the side.
///
/// When the grid holds an added material, each vertex records the slot of
/// its segment; a cell without the segment records slot 0 (its vertex is
/// not used by a triangle).
///
/// Vertex positions are mapped back to (x, y, z) world coordinates:
/// - Y-grid (u=X, v=Z, depth=Y): vertex = (u, depth, v)
/// - X-grid (u=Y, v=Z, depth=X): vertex = (depth, u, v)
#[expect(
    clippy::indexing_slicing,
    reason = "grid indexing bounded by row*cols iteration"
)]
fn side_grid_to_mesh(grid: &DexelGrid, stock_top_depth: f64, stock_bottom_depth: f64) -> StockMesh {
    let rows = grid.rows;
    let cols = grid.cols;

    // For single-segment rays, this produces the same result as before.
    // For multi-segment rays, we emit one surface per segment boundary.

    // Phase 1: collect per-cell segment data.
    let cell_segs: Vec<&[DexelSegment]> = grid.rays().collect();

    // Compute depth range for coloring.
    let mut d_min = f64::INFINITY;
    for segs in &cell_segs {
        for seg in *segs {
            let d = seg.exit as f64;
            if d < d_min {
                d_min = d;
            }
        }
    }
    if d_min == f64::INFINITY {
        d_min = stock_bottom_depth;
    }
    let d_range = (stock_top_depth - d_min).max(1e-6);

    // Phase 2: For each segment index k, emit a heightmap-like surface at
    // segment[k].exit for cells that have at least k+1 segments.
    // Also emit surfaces at segment[k].enter for internal boundaries.
    //
    // Find the maximum segment count across all cells.
    let max_segs = cell_segs.iter().map(|s| s.len()).max().unwrap_or(0);
    if max_segs == 0 {
        return StockMesh::empty();
    }

    let mut vertices = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let mut material_slots: Vec<MaterialSlot> = Vec::new();
    let with_slots = grid.has_added_material;
    let uv_order = uv_order_faces_plus_depth(grid.axis);

    // For each segment layer, emit the outermost surface (exit).
    // The topmost segment's exit is the most visible from the tool side.
    for seg_idx in 0..max_segs {
        let base = vertices.len() / 3;

        // Emit one vertex per cell at this segment's exit depth (or fallback).
        for row in 0..rows {
            for col in 0..cols {
                let (wu, wv) = grid.cell_to_world(row, col);
                let segs = cell_segs[row * cols + col];

                // Use this segment's exit if it exists, otherwise skip in tiling.
                let d = if seg_idx < segs.len() {
                    segs[seg_idx].exit as f64
                } else {
                    stock_bottom_depth
                };

                let (x, y, z) = match grid.axis {
                    DexelAxis::Y => (wu, d, wv),
                    DexelAxis::X => (d, wu, wv),
                    DexelAxis::Z => (wu, wv, d),
                };
                vertices.push(x as f32);
                vertices.push(y as f32);
                vertices.push(z as f32);

                let depth_t = ((stock_top_depth - d) / d_range).clamp(0.0, 1.0) as f32;
                colors.push(UNCUT_R + (CUT_R - UNCUT_R) * depth_t);
                colors.push(UNCUT_G + (CUT_G - UNCUT_G) * depth_t);
                colors.push(UNCUT_B + (CUT_B - UNCUT_B) * depth_t);
                if with_slots {
                    material_slots.push(
                        segs.get(seg_idx)
                            .map_or(MaterialSlot::STOCK, |s| s.material),
                    );
                }
            }
        }

        // Tile quads only where all four corners have this segment.
        for row in 0..(rows.saturating_sub(1)) {
            for col in 0..(cols.saturating_sub(1)) {
                let has_seg = |r: usize, c: usize| cell_segs[r * cols + c].len() > seg_idx;
                if !has_seg(row, col)
                    || !has_seg(row, col + 1)
                    || !has_seg(row + 1, col)
                    || !has_seg(row + 1, col + 1)
                {
                    continue;
                }
                let top_left = base + row * cols + col;
                let bottom_left = base + (row + 1) * cols + col;
                let (Ok(tl), Ok(tr), Ok(bl), Ok(br)) = (
                    vertex_id(top_left),
                    vertex_id(top_left + 1),
                    vertex_id(bottom_left),
                    vertex_id(bottom_left + 1),
                ) else {
                    return overflow_mesh("side_grid");
                };
                // The sheet sits at the segment `exit`, the high end of the
                // material, so its normal points along +depth (F1).
                if uv_order {
                    indices.extend_from_slice(&[tl, tr, bl, tr, br, bl]);
                } else {
                    indices.extend_from_slice(&[tl, bl, tr, tr, bl, br]);
                }
            }
        }
    }

    StockMesh {
        vertices,
        indices,
        colors,
        material_slots,
    }
}

/// Append `other` mesh onto `base`, offsetting indices. The material slots
/// stay one per vertex ([`StockMesh::append`]).
fn append_mesh(base: &mut StockMesh, other: &StockMesh) -> Result<(), VertexIdOverflow> {
    base.append(other)
}

/// One wall column of a drill decoration: the wall point (XY) and the
/// clipped material span `(low z, high z)`; `None` = no material there.
type WallColumn = ([f32; 2], Option<(f32, f32)>);

/// Append analytic drill-hole walls to a stock mesh where the display grid
/// cannot show the hole — DEXEL roadmap §6.E Step 3.
///
/// [`TriDexelStock::apply_drill_op`] carves every hole into the dexel stock.
/// The display mesh samples that stock on a grid of `cell_size × stride`. By
/// the sampling theorem, the grid resolves a hole when the hole diameter
/// spans at least two display cells. The mesh then already shows the hole,
/// and this function adds nothing for it.
///
/// A smaller hole gets a 16-sided wall, and a floor (`Flat`) or a cone tip.
/// The wall is clipped to the CURRENT `stock`: each wall column spans only
/// the material of the ray one cell outside the wall. A later cut that
/// removes the material of the hole thus also removes its wall, and the
/// wall is never drawn as a pillar outside the stock (drill-pillar defect,
/// 2026-10-09). The floor is drawn only when every wall column reaches it,
/// so a through hole has no floating floor.
///
/// The walls and the floor are slot 0 (the stock material): a drill
/// decoration records no slot, so its colour is the wood ramp.
///
/// Frame: `stock` and `drill_ops` are in the same frame, and `base` is the
/// mesh of `stock` at the same `stride`.
pub fn append_drill_cylinders(
    base: &mut StockMesh,
    stock: &TriDexelStock,
    stride: u32,
    drill_ops: &[&crate::ops::drill_op::DrillOp],
) {
    const AZIMUTH_SEGMENTS: usize = 16;
    let grid = &stock.z_grid;
    let display_cell = grid.cell_size * f64::from(stride.max(1));
    let azimuth: Vec<(f64, f64)> = (0..AZIMUTH_SEGMENTS)
        .map(|i| {
            let theta = (i as f64) * std::f64::consts::TAU / AZIMUTH_SEGMENTS as f64;
            (theta.cos(), theta.sin())
        })
        .collect();

    for drill_op in drill_ops {
        let radius = drill_op.tool_diameter_mm * 0.5;
        // The display grid resolves the hole: the mesh already shows it.
        if radius <= 0.0 || drill_op.tool_diameter_mm >= 2.0 * display_cell {
            continue;
        }
        // Cone-tip protrusion for non-flat profiles. For Flat, the tip is at
        // bottom_z; for coned profiles, the cylindrical shoulder starts at
        // bottom_z + tip_protrusion.
        let tip_protrusion = drill_op.tool_profile.tip_protrusion_mm(radius) as f32;
        // One full cell outside the wall: this hole did not clear that ray.
        let sample_r = radius + grid.cell_size;

        for hole in &drill_op.holes {
            let (cx, cy) = (hole.xy[0], hole.xy[1]);
            let bottom_z = hole.bottom_z as f32;
            let top_z = hole.top_z as f32;
            // Skip degenerate holes (e.g. zero-depth).
            if top_z <= bottom_z {
                continue;
            }
            let cylinder_bottom = bottom_z + tip_protrusion;

            // Per azimuth: the wall point and the material span of the ray
            // outside it, clipped to the hole. `None` = no material there.
            let columns: Vec<WallColumn> = azimuth
                .iter()
                .map(|&(cos_t, sin_t)| {
                    let wall = [(cx + radius * cos_t) as f32, (cy + radius * sin_t) as f32];
                    let span = grid
                        .world_to_cell(cx + sample_r * cos_t, cy + sample_r * sin_t)
                        .and_then(|(row, col)| {
                            let ray = grid.ray(row, col);
                            let lo = ray_bottom(ray)?.max(cylinder_bottom);
                            let hi = ray_top(ray)?.min(top_z);
                            (hi > lo).then_some((lo, hi))
                        });
                    (wall, span)
                })
                .collect();

            let mut cyl = StockMesh::empty();
            // One decoration holds at most `4 x AZIMUTH_SEGMENTS + 1 +
            // AZIMUTH_SEGMENTS` vertices, so a local id is far below
            // `u32::MAX`; the join into `base` is the checked step.
            let push = |cyl: &mut StockMesh, x: f32, y: f32, z: f32| -> u32 {
                let idx = vertex_id(cyl.vertices.len() / 3).unwrap_or(u32::MAX);
                cyl.vertices.extend_from_slice(&[x, y, z]);
                cyl.colors.extend_from_slice(&[CUT_R, CUT_G, CUT_B]);
                idx
            };

            // ── Wall: one quad per azimuth step where both columns hold
            // material. The normal points out of the material, which is
            // toward the hole axis: `lo_i, hi_i, lo_{i+1}` gives
            // `+z x +θ = -r` (render review 2026-10-09, F1).
            for (&(wall_i, span_i), &(wall_n, span_n)) in
                columns.iter().zip(columns.iter().cycle().skip(1))
            {
                let (Some((lo_i, hi_i)), Some((lo_n, hi_n))) = (span_i, span_n) else {
                    continue;
                };
                let bi = push(&mut cyl, wall_i[0], wall_i[1], lo_i);
                let ti = push(&mut cyl, wall_i[0], wall_i[1], hi_i);
                let bn = push(&mut cyl, wall_n[0], wall_n[1], lo_n);
                let tn = push(&mut cyl, wall_n[0], wall_n[1], hi_n);
                cyl.indices.extend_from_slice(&[bi, ti, bn, ti, tn, bn]);
            }

            // ── Floor or cone tip: only when every column reaches the
            // shoulder, i.e. the hole bottom is inside the material.
            let floor_in_material = columns
                .iter()
                .all(|(_, span)| span.is_some_and(|(lo, _)| lo <= cylinder_bottom));
            if floor_in_material {
                // Flat: a fan from the centre at bottom_z out to the ring at
                // cylinder_bottom (= bottom_z); the normal is +Z. Coned: the
                // apex is at bottom_z, and the normal points up and toward
                // the axis. Both are CCW seen from above: `centre, i, i+1`
                // (F1).
                let centre = push(&mut cyl, cx as f32, cy as f32, bottom_z);
                let ring: Vec<u32> = columns
                    .iter()
                    .map(|&(wall, _)| push(&mut cyl, wall[0], wall[1], cylinder_bottom))
                    .collect();
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    cyl.indices.extend_from_slice(&[centre, a, b]);
                }
            }

            if append_mesh(base, &cyl).is_err() {
                *base = overflow_mesh("drill_cylinders");
                return;
            }
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::dexel_stock::{StockCutDirection, TriDexelStock};
    use crate::tool::{FlatEndmill, MillingCutter};

    /// A Ø6 through hole drilled from the top of a 25.5 mm block, the shape
    /// of the `testpiece.toml` dowel holes (31.8 mm deep).
    fn dowel_drill() -> crate::ops::drill_op::DrillOp {
        use crate::ops::drill_op::{DrillHole, DrillOp, HoleSource, ToolProfile};
        DrillOp {
            holes: vec![DrillHole {
                xy: [20.0, 15.0],
                top_z: 25.5,
                bottom_z: 25.5 - 31.8,
                retract_z: 30.5,
            }],
            holes_left_out: 0,
            hole_source: HoleSource::ModelDerived,
            tool_profile: ToolProfile::Flat,
            tool_diameter_mm: 6.0,
            cycle: crate::ops::drill::DrillCycle::Simple,
            feed_rate_mm_min: 300.0,
            spindle_rpm: 18_000,
            flute_count: 2,
            material: crate::material::Material::default(),
        }
    }

    /// The drilled block after a Bottom setup cuts its face into a 10 %
    /// ramp. In the global frame a Bottom setup removes from below: the
    /// material bottom rises from z 2 at x 0 to z 6 at x 40, so the hole
    /// keeps material only above the ramp.
    fn drilled_then_bottom_ramp(cell: f64) -> TriDexelStock {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 40.0, 30.0, 0.0, 25.5, cell);
        let _ = stock.apply_drill_op(&dowel_drill(), StockCutDirection::FromTop);
        for row in 0..stock.z_grid.rows {
            for col in 0..stock.z_grid.cols {
                let (x, _) = stock.z_grid.cell_to_world(row, col);
                stock
                    .z_grid
                    .ray_mut(row, col)
                    .subtract_below((2.0 + 0.1 * x) as f32);
            }
        }
        stock
    }

    /// Every decoration vertex lies inside the material span of the cells
    /// within one cell of its XY: never above the top surface, never below
    /// the bottom surface (which is the top in the flipped frame).
    fn assert_decoration_inside_stock(stock: &TriDexelStock, decoration: &StockMesh) {
        let grid = &stock.z_grid;
        for v in decoration.vertices.as_chunks::<3>().0 {
            let (row, col) = grid
                .world_to_cell(f64::from(v[0]), f64::from(v[1]))
                .expect("decoration vertex on the grid");
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for r in row.saturating_sub(1)..=(row + 1).min(grid.rows - 1) {
                for c in col.saturating_sub(1)..=(col + 1).min(grid.cols - 1) {
                    let ray = grid.ray(r, c);
                    if let (Some(b), Some(t)) = (ray_bottom(ray), ray_top(ray)) {
                        lo = lo.min(b);
                        hi = hi.max(t);
                    }
                }
            }
            assert!(
                v[2] >= lo - 1e-4 && v[2] <= hi + 1e-4,
                "decoration vertex {v:?} is outside the stock span [{lo}, {hi}] at its XY"
            );
        }
    }

    #[test]
    fn a_resolved_drill_hole_gets_no_decoration_after_a_bottom_cut() {
        // Cell 0.5 mm: the Ø6 hole spans 12 cells, so the dexel mesh shows
        // it. The old code drew a fixed tube from z -6.3 to z 25.5 here: a
        // pillar below the ramp, which is above it in the flipped view.
        let stock = drilled_then_bottom_ramp(0.5);
        let mut decoration = StockMesh::empty();
        append_drill_cylinders(&mut decoration, &stock, 1, &[&dowel_drill()]);
        assert!(
            decoration.vertices.is_empty(),
            "a resolved hole needs no decoration: {} vertices",
            decoration.vertices.len() / 3
        );
    }

    #[test]
    fn an_unresolved_drill_decoration_is_clipped_to_the_current_stock() {
        // Cell 1 mm at stride 4: the 4 mm display cell cannot resolve the
        // Ø6 hole (6 < 2 x 4), so the decoration is drawn. It must follow
        // the ramp, and the through hole must get no floor.
        let stock = drilled_then_bottom_ramp(1.0);
        let mut decoration = StockMesh::empty();
        append_drill_cylinders(&mut decoration, &stock, 4, &[&dowel_drill()]);
        assert!(!decoration.indices.is_empty(), "the wall is drawn");
        assert_decoration_inside_stock(&stock, &decoration);
        // At the hole (x 17..23) the ramp bottom is 3.7..4.3: no vertex of
        // the wall reaches below it, and no floor sits at z -6.3.
        let min_z = decoration
            .vertices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| v[2])
            .fold(f32::INFINITY, f32::min);
        assert!(min_z > 3.5, "lowest decoration vertex {min_z}");
    }

    #[test]
    fn solid_mesh_is_non_empty_and_well_formed() {
        // DEXEL roadmap Step 5 (J): MC heightmap mesh replaces the hard-coded
        // 50-vertex / 288-index layout of the legacy heightmap. Assert
        // topology invariants instead.
        let stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        let mesh = dexel_stock_to_mesh(&stock);
        assert!(
            !mesh.vertices.is_empty(),
            "uncut block must produce vertices"
        );
        assert_eq!(mesh.vertices.len() % 3, 0);
        assert_eq!(mesh.indices.len() % 3, 0);
        assert_eq!(mesh.colors.len(), mesh.vertices.len());
        // No indices should be out of range.
        let n_verts = mesh.vertices.len() / 3;
        for &i in &mesh.indices {
            assert!(
                (i as usize) < n_verts,
                "index {i} out of range (verts: {n_verts})"
            );
        }
    }

    #[test]
    fn uncut_solid_includes_stock_top_and_bottom() {
        let stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        let mesh = dexel_stock_to_mesh(&stock);
        let mut saw_top = false;
        let mut saw_bot = false;
        for i in 0..mesh.vertices.len() / 3 {
            let z = mesh.vertices[i * 3 + 2];
            if (z - 5.0).abs() < 0.01 {
                saw_top = true;
            }
            if z.abs() < 0.01 {
                saw_bot = true;
            }
        }
        assert!(saw_top, "uncut mesh must include a stock-top vertex");
        assert!(saw_bot, "uncut mesh must include a stock-bottom vertex");
    }

    #[test]
    fn through_hole_alters_mesh_and_emits_walls() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 2.0, 2.0, 0.0, 10.0, 1.0);
        // Clear the center ray entirely (through-hole).
        stock.z_grid.ray_mut(1, 1).clear();

        let mesh = dexel_stock_to_mesh(&stock);
        let mesh_without_hole = {
            let s = TriDexelStock::from_stock(0.0, 0.0, 2.0, 2.0, 0.0, 10.0, 1.0);
            dexel_stock_to_mesh(&s)
        };
        // MC heightmap mesh: hole skips one top + one bottom quad and adds
        // four hole-wall quads. Net index count differs from the solid case
        // (typically larger, since 4 wall quads > 2 skipped face quads).
        assert_ne!(
            mesh.indices.len(),
            mesh_without_hole.indices.len(),
            "Hole should alter the index count vs solid"
        );
        assert!(
            !mesh.indices.is_empty(),
            "Mesh with hole must still have faces"
        );
        // Verify wall presence: hole-wall corners sit at u or v ≈ 0.5 / 1.5
        // (cell-corner positions on the (1,1) cell boundary) and z=stock_top
        // (= 10) or z=stock_bottom (= 0).
        let mut found_wall = false;
        for i in 0..mesh.vertices.len() / 3 {
            let x = mesh.vertices[i * 3];
            let y = mesh.vertices[i * 3 + 1];
            let z = mesh.vertices[i * 3 + 2];
            if ((x - 0.5).abs() < 0.01 || (x - 1.5).abs() < 0.01)
                && ((y - 0.5).abs() < 0.01 || (y - 1.5).abs() < 0.01)
                && ((z - 10.0).abs() < 0.01 || z.abs() < 0.01)
            {
                found_wall = true;
                break;
            }
        }
        assert!(
            found_wall,
            "expected hole-wall vertex on the (1,1) cell perimeter"
        );
    }

    #[test]
    fn uncut_top_face_colors_are_light_tan() {
        let stock = TriDexelStock::from_stock(0.0, 0.0, 1.0, 1.0, 0.0, 5.0, 1.0);
        let mesh = dexel_stock_to_mesh(&stock);
        // Find vertices at z = stock_top — they should all be uncut color.
        let mut found = 0;
        for i in 0..mesh.vertices.len() / 3 {
            let z = mesh.vertices[i * 3 + 2];
            if (z - 5.0).abs() < 0.01 {
                let r = mesh.colors[i * 3];
                let g = mesh.colors[i * 3 + 1];
                let b = mesh.colors[i * 3 + 2];
                assert!((r - UNCUT_R).abs() < 0.01, "top-face vertex {i} R={r}");
                assert!((g - UNCUT_G).abs() < 0.01, "top-face vertex {i} G={g}");
                assert!((b - UNCUT_B).abs() < 0.01, "top-face vertex {i} B={b}");
                found += 1;
            }
        }
        assert!(found > 0, "expected at least one top-face vertex");
    }

    #[test]
    fn deep_cut_produces_dark_walnut_colors() {
        // Cut a 3×3 region deep — corner-bilinear average produces interior
        // corners at the cut depth, yielding dark-walnut top-face vertices.
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 6.0, 6.0, 0.0, 5.0, 1.0);
        for r in 2..=4 {
            for c in 2..=4 {
                stock.z_grid.ray_mut(r, c).subtract_above(0.1);
            }
        }
        let mesh = dexel_stock_to_mesh(&stock);
        // Find a vertex near the centre with z near the cut depth.
        let mut found_dark = false;
        for i in 0..mesh.vertices.len() / 3 {
            let x = mesh.vertices[i * 3];
            let y = mesh.vertices[i * 3 + 1];
            let z = mesh.vertices[i * 3 + 2];
            if (x - 3.0).abs() < 1.0 && (y - 3.0).abs() < 1.0 && z < 1.0 {
                let r = mesh.colors[i * 3];
                let g = mesh.colors[i * 3 + 1];
                let b = mesh.colors[i * 3 + 2];
                if (r - CUT_R).abs() < 0.05 && (g - CUT_G).abs() < 0.05 && (b - CUT_B).abs() < 0.05
                {
                    found_dark = true;
                    break;
                }
            }
        }
        assert!(found_dark, "expected dark-walnut vertex near deep cut");
    }

    /// Top + Bottom two-setup simulation: the solid mesh must have both
    /// top-surface vertices (from ray_top) and bottom-surface vertices
    /// (from ray_bottom) reflecting cuts from both directions. Under MC
    /// heightmap extraction (Step 5), assert via point-cloud query rather
    /// than the legacy fixed-index layout.
    #[test]
    fn top_bottom_job_mesh_shows_both_cuts() {
        use crate::stock::dexel::{ray_bottom, ray_top};
        use crate::stock::radial_profile::RadialProfileLUT;

        let stock_h = 10.6;
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 110.0, 110.0, 0.0, stock_h, 1.0);

        let tool = FlatEndmill::new(6.35, 25.0);
        let lut = RadialProfileLUT::from_cutter(&tool, crate::stock::radial_profile::LUT_SAMPLES);

        // Top cut: ray_top → 7.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            55.0,
            55.0,
            7.0,
            StockCutDirection::FromTop,
        );
        // Bottom cut: ray_bottom → 3.
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            55.0,
            55.0,
            3.0,
            StockCutDirection::FromBottom,
        );

        let (row, col) = stock
            .z_grid
            .world_to_cell(55.0, 55.0)
            .expect("center of 110x110 stock should be inside the grid");
        let ray = stock.z_grid.ray(row, col);
        assert!((ray_top(ray).expect("ray should have material") - 7.0).abs() < 0.1);
        assert!((ray_bottom(ray).expect("ray should have material") - 3.0).abs() < 0.1);

        let mesh = dexel_stock_to_mesh(&stock);
        // The cutter footprint (Ø6.35) clears several cells; MC heightmap
        // emits top-face vertices at z≈7 and bottom-face vertices at z≈3
        // within the cut region. Query by point cloud.
        let mut hits_top = 0;
        let mut hits_bot = 0;
        for i in 0..mesh.vertices.len() / 3 {
            let x = mesh.vertices[i * 3];
            let y = mesh.vertices[i * 3 + 1];
            let z = mesh.vertices[i * 3 + 2];
            if (x - 55.0).abs() < 2.0 && (y - 55.0).abs() < 2.0 {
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
            "expected MC vertices at both cut levels: top_hits={hits_top}, bot_hits={hits_bot}"
        );
    }

    #[test]
    fn multi_grid_mesh_has_more_vertices() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 10.0, 10.0, 0.0, 10.0, 1.0);
        let z_only_mesh = dexel_stock_to_mesh(&stock);

        let tool = FlatEndmill::new(4.0, 20.0);
        let lut = crate::stock::radial_profile::RadialProfileLUT::from_cutter(
            &tool,
            crate::stock::radial_profile::LUT_SAMPLES,
        );
        stock.stamp_tool_at(
            &lut,
            tool.radius(),
            5.0,
            5.0,
            5.0,
            StockCutDirection::FromBack,
        );

        let multi_mesh = dexel_stock_to_mesh(&stock);
        assert!(
            multi_mesh.vertices.len() > z_only_mesh.vertices.len(),
            "Multi-grid mesh ({} verts) should have more vertices than Z-only ({} verts)",
            multi_mesh.vertices.len() / 3,
            z_only_mesh.vertices.len() / 3,
        );
    }

    // ── Segment-aware mesh tests ──────────────────────────────────────

    #[test]
    fn single_segment_rays_produce_no_cavity_emission() {
        // Under MC heightmap extraction (Step 5), single-segment rays bypass
        // the per-gap cavity fallback. The mesh should be exactly the
        // top + bottom + perimeter envelope; introducing a multi-segment ray
        // strictly grows the vertex count via cavity emission.
        let stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 5.0, 1.0);
        let envelope_mesh = dexel_stock_to_mesh(&stock);
        let envelope_verts = envelope_mesh.vertices.len() / 3;
        assert!(envelope_verts > 0);

        // Introduce a 2×2 region of through-cuts so the cavity fallback
        // (which matches gaps across 2x2 cell blocks) actually emits
        // floor/ceiling quads. A single-cell gap won't match neighbours
        // and will not trigger the cavity fallback.
        let mut stock_with_gap = stock;
        for r in 2..=3 {
            for c in 2..=3 {
                stock_with_gap
                    .z_grid
                    .ray_mut(r, c)
                    .subtract_interval(2.0, 3.0);
            }
        }
        let gap_mesh = dexel_stock_to_mesh(&stock_with_gap);
        assert!(
            gap_mesh.vertices.len() / 3 > envelope_verts,
            "multi-segment ray should produce more vertices than single-segment envelope: \
             gap={}, envelope={}",
            gap_mesh.vertices.len() / 3,
            envelope_verts
        );
    }

    #[test]
    fn multi_segment_through_cut_produces_internal_surfaces() {
        // Create a 4x4 grid (5x5 cells), cut a through-slot in the middle.
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 10.0, 1.0);
        let cells = stock.z_grid.rows * stock.z_grid.cols;

        // Create multi-segment rays by subtracting an interval from the
        // center rows. This simulates a through-cut creating two segments
        // per ray: [0,3] and [7,10].
        for row in 1..=3 {
            for col in 1..=3 {
                let mut ray = stock.z_grid.ray_mut(row, col);
                ray.subtract_interval(3.0, 7.0);
                // Verify we now have 2 segments.
                assert_eq!(
                    ray.segments().len(),
                    2,
                    "Ray ({row},{col}) should have 2 segments after interval subtract"
                );
            }
        }

        let mesh = dexel_stock_to_mesh(&stock);

        // The mesh should have MORE vertices than 2*cells because of
        // internal cavity surfaces (ceiling and floor faces).
        assert!(
            mesh.vertices.len() / 3 > 2 * cells,
            "Multi-segment rays should produce extra cavity vertices: got {} vs baseline {}",
            mesh.vertices.len() / 3,
            2 * cells
        );

        // The mesh should also have more indices than an uncut stock
        // because of the internal horizontal and vertical faces.
        let uncut_mesh = {
            let s = TriDexelStock::from_stock(0.0, 0.0, 4.0, 4.0, 0.0, 10.0, 1.0);
            dexel_stock_to_mesh(&s)
        };
        assert!(
            mesh.indices.len() > uncut_mesh.indices.len(),
            "Multi-segment mesh should have more indices: {} vs {}",
            mesh.indices.len(),
            uncut_mesh.indices.len()
        );

        // Verify that internal surface vertices exist at the gap boundaries.
        // Gap is [3.0, 7.0], so we expect vertices at Z=3.0 (ceiling) and
        // Z=7.0 (floor).
        let extra_start = 2 * cells;
        let extra_verts = mesh.vertices.len() / 3 - extra_start;
        assert!(extra_verts > 0, "Should have extra cavity vertices");

        let mut has_ceiling = false;
        let mut has_floor = false;
        for i in extra_start..(mesh.vertices.len() / 3) {
            let z = mesh.vertices[i * 3 + 2];
            if (z - 3.0).abs() < 0.01 {
                has_ceiling = true;
            }
            if (z - 7.0).abs() < 0.01 {
                has_floor = true;
            }
        }
        assert!(has_ceiling, "Should have ceiling vertices at Z=3.0");
        assert!(has_floor, "Should have floor vertices at Z=7.0");
    }

    #[test]
    fn empty_ray_next_to_multi_segment_produces_walls() {
        // Create a 3x3 grid (4x4 cells).
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 3.0, 3.0, 0.0, 10.0, 1.0);

        // Create multi-segment ray at (1,1) and (1,2).
        for col in 1..=2 {
            stock.z_grid.ray_mut(1, col).subtract_interval(3.0, 7.0);
        }
        // Clear ray at (1,0) — empty next to multi-segment.
        stock.z_grid.ray_mut(1, 0).clear();

        let mesh = dexel_stock_to_mesh(&stock);

        // The mesh should still be valid (non-empty) and have wall faces
        // at the boundary between empty and material cells.
        assert!(
            !mesh.indices.is_empty(),
            "Mesh should have faces despite empty neighbor"
        );
        assert_eq!(
            mesh.vertices.len() / 3,
            mesh.colors.len() / 3,
            "Vertex and color counts must match"
        );
    }

    #[test]
    fn vertex_count_increases_with_segment_count() {
        // Create a 3x3 grid (4x4 cells).
        let stock_1seg = TriDexelStock::from_stock(0.0, 0.0, 3.0, 3.0, 0.0, 10.0, 1.0);
        let mesh_1seg = dexel_stock_to_mesh(&stock_1seg);

        // Create 2-segment rays in a 2x2 block.
        let mut stock_2seg = TriDexelStock::from_stock(0.0, 0.0, 3.0, 3.0, 0.0, 10.0, 1.0);
        for row in 1..=2 {
            for col in 1..=2 {
                stock_2seg
                    .z_grid
                    .ray_mut(row, col)
                    .subtract_interval(3.0, 7.0);
            }
        }
        let mesh_2seg = dexel_stock_to_mesh(&stock_2seg);

        // Create 3-segment rays (two gaps).
        let mut stock_3seg = TriDexelStock::from_stock(0.0, 0.0, 3.0, 3.0, 0.0, 10.0, 1.0);
        for row in 1..=2 {
            for col in 1..=2 {
                stock_3seg
                    .z_grid
                    .ray_mut(row, col)
                    .subtract_interval(2.0, 4.0);
                stock_3seg
                    .z_grid
                    .ray_mut(row, col)
                    .subtract_interval(6.0, 8.0);
            }
        }
        let mesh_3seg = dexel_stock_to_mesh(&stock_3seg);

        let v1 = mesh_1seg.vertices.len() / 3;
        let v2 = mesh_2seg.vertices.len() / 3;
        let v3 = mesh_3seg.vertices.len() / 3;

        assert!(
            v2 > v1,
            "2-segment mesh ({v2} verts) should have more vertices than 1-segment ({v1})"
        );
        assert!(
            v3 > v2,
            "3-segment mesh ({v3} verts) should have more vertices than 2-segment ({v2})"
        );
    }

    /// The largest `|dz|` over the edges of the emitted triangles, and a
    /// flag that is `true` when an edge touches an empty cell.
    ///
    /// The preview mesh has one vertex per grid cell, row-major, so vertex
    /// `i` is grid cell `i`. An edge is a "wall" of the preview when its two
    /// cells have a large depth difference.
    fn preview_edge_walls(mesh: &StockMesh, empty: &[bool], inside: &[bool]) -> (f32, bool) {
        let mut max_dz = 0.0_f32;
        let mut touches_empty = false;
        for tri in mesh.indices.as_chunks::<3>().0 {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let (a, b) = (a as usize, b as usize);
                if empty[a] || empty[b] {
                    touches_empty = true;
                }
                if inside[a] && inside[b] {
                    let dz = (mesh.vertices[a * 3 + 2] - mesh.vertices[b * 3 + 2]).abs();
                    max_dz = max_dz.max(dz);
                }
            }
        }
        (max_dz, touches_empty)
    }

    /// The playback preview must not draw a through-hole at the uncut face.
    ///
    /// A 20 x 20 stock (10 mm high) has a pocket cut to the same floor over
    /// rows and columns 4..16. A through-hole (empty rays) sits at rows and
    /// columns 8..12. Every material cell in the pocket is at the same floor,
    /// so the true step between two neighbouring material cells there is 0.
    /// An edge that touches an empty cell has no true step: the mesh must not
    /// emit it. The old mesh drew the hole cells at the uncut face and gave
    /// 7 mm walls (FromTop: 3 -> 10) inside the pocket.
    #[test]
    fn entry_surface_preview_draws_no_false_wall_at_a_through_hole() {
        for direction in [StockCutDirection::FromTop, StockCutDirection::FromBottom] {
            let mut stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, 10.0, 1.0);
            let rows = stock.z_grid.rows;
            let cols = stock.z_grid.cols;
            let mut empty = vec![false; rows * cols];
            let mut inside = vec![false; rows * cols];
            for r in 4..16 {
                for c in 4..16 {
                    let mut ray = stock.z_grid.ray_mut(r, c);
                    if direction == StockCutDirection::FromTop {
                        ray.subtract_above(3.0);
                    } else {
                        ray.subtract_below(7.0);
                    }
                    inside[r * cols + c] = true;
                    if (8..12).contains(&r) && (8..12).contains(&c) {
                        ray.clear();
                        empty[r * cols + c] = true;
                    }
                }
            }

            let mesh = dexel_stock_to_entry_surface_mesh(&stock, direction);
            let (max_dz, touches_empty) = preview_edge_walls(&mesh, &empty, &inside);

            // Non-vacuity: the uncut rim and the pocket floor still draw.
            let full_quads = (rows - 1) * (cols - 1);
            assert!(
                mesh.indices.len() / 6 >= full_quads / 2,
                "{direction:?}: preview lost too many faces ({} of {full_quads} quads)",
                mesh.indices.len() / 6
            );
            assert!(
                max_dz <= 1e-4,
                "{direction:?}: false wall of {max_dz} mm inside a flat pocket"
            );
            assert!(
                !touches_empty,
                "{direction:?}: preview emits a triangle on an empty (through-hole) cell"
            );
        }
    }

    /// A sliver thinner than the marching-cubes threshold counts as a hole
    /// in the preview too, so the preview and the paused mesh agree.
    #[test]
    fn entry_surface_preview_treats_a_sliver_as_a_hole() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 6.0, 6.0, 0.0, 10.0, 1.0);
        let cols = stock.z_grid.cols;
        let mut empty = vec![false; stock.z_grid.rows * cols];
        // A 0.01 mm sliver at the bottom of cell (3, 3).
        stock.z_grid.ray_mut(3, 3).subtract_above(0.01);
        empty[3 * cols + 3] = true;
        let mesh = dexel_stock_to_entry_surface_mesh(&stock, StockCutDirection::FromTop);
        let inside = vec![true; empty.len()];
        let (_, touches_empty) = preview_edge_walls(&mesh, &empty, &inside);
        assert!(!touches_empty, "a sliver cell must not draw as a 10 mm pit");
    }

    /// The memory cost of the preview mesh at the size of the operator's
    /// case (planning/rivmap_block_job/testpiece.toml: 120 x 120 mm, cell
    /// 0.2 mm) with through-channels over 10 % of the cells. The vertex
    /// arrays stay dense; the fix only removes indices. So the preview
    /// never costs more than the dense full-index mesh.
    #[test]
    #[expect(
        clippy::print_stderr,
        reason = "the test prints the measured byte count for the report."
    )]
    fn entry_surface_preview_bytes_do_not_grow() {
        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 120.0, 120.0, 0.0, 25.5, 0.2);
        let rows = stock.z_grid.rows;
        let cols = stock.z_grid.cols;
        // Through-channels: one band of 10 columns in every 100 columns is
        // cleared through the full height.
        let mut cleared = 0usize;
        for r in 0..rows {
            for c in 0..cols {
                if (c / 10) % 10 == 5 {
                    stock.z_grid.ray_mut(r, c).clear();
                    cleared += 1;
                }
            }
        }
        let mesh = dexel_stock_to_entry_surface_mesh(&stock, StockCutDirection::FromTop);
        let bytes = 4 * (mesh.vertices.len() + mesh.colors.len() + mesh.indices.len());
        let cells = rows * cols;
        let dense_bytes = 4 * (cells * 3 + cells * 3 + (rows - 1) * (cols - 1) * 6);
        eprintln!(
            "preview mesh {rows}x{cols} ({cleared} cleared cells): {bytes} B \
             (dense full-index layout {dense_bytes} B)"
        );
        assert_eq!(mesh.vertices.len(), cells * 3, "vertex layout stays dense");
        assert!(
            bytes <= dense_bytes,
            "preview bytes {bytes} > {dense_bytes}"
        );
    }
}
