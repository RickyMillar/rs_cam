//! Triangle mesh loading and spatial indexing.

use crate::geo::{BoundingBox3, P3, Triangle, V3};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::thread::LocalKey;
use thiserror::Error;
use tracing::warn;

pub mod bvh;

#[derive(Error, Debug)]
pub enum MeshError {
    #[error("Failed to read STL file: {0}")]
    StlRead(#[from] std::io::Error),
    #[error("Empty mesh: no triangles loaded")]
    EmptyMesh,
    #[error("Triangle index {index} out of bounds (vertex count: {vertex_count})")]
    IndexOutOfBounds { index: u32, vertex_count: usize },
}

/// Result of checking mesh winding consistency.
///
/// Stays `pub`: `TriangleMesh::check_winding` returns it, so a crate-private
/// form raises `private_interfaces` (S29, 2026-09-16).
#[derive(Debug, Clone)]
pub struct WindingReport {
    /// Number of edges with consistent winding (adjacent faces have opposite edge directions).
    pub consistent_edges: usize,
    /// Number of edges with inconsistent winding.
    pub inconsistent_edges: usize,
    /// Fraction of edges that are inconsistent (0.0 = perfect, 1.0 = all wrong).
    pub inconsistency_fraction: f64,
}

/// An indexed triangle mesh built from STL.
#[derive(Debug, Clone)]
pub struct TriangleMesh {
    pub vertices: Vec<P3>,
    pub triangles: Vec<[u32; 3]>,
    pub faces: Vec<Triangle>,
    pub bbox: BoundingBox3,
}

impl TriangleMesh {
    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Load from an STL file (binary or ASCII auto-detected).
    /// stl_io::read_stl already returns an IndexedMesh with welded vertices.
    /// `scale` multiplies all vertex positions (e.g., 1000.0 to convert meters to mm).
    pub fn from_stl_scaled(path: &Path, scale: f64) -> Result<Self, MeshError> {
        let mut file = std::fs::OpenOptions::new().read(true).open(path)?;
        let stl = stl_io::read_stl(&mut file)?;

        if stl.faces.is_empty() {
            return Err(MeshError::EmptyMesh);
        }

        // Convert stl_io vertices (Vector<f32>) to our P3 (nalgebra Point3<f64>)
        let vertices: Vec<P3> = stl
            .vertices
            .iter()
            .map(|v| {
                P3::new(
                    v.0[0] as f64 * scale,
                    v.0[1] as f64 * scale,
                    v.0[2] as f64 * scale,
                )
            })
            .collect();

        // Convert stl_io indexed triangles ([usize; 3]) to our [u32; 3]
        let triangles: Vec<[u32; 3]> = stl
            .faces
            .iter()
            .map(|f| {
                [
                    f.vertices[0] as u32,
                    f.vertices[1] as u32,
                    f.vertices[2] as u32,
                ]
            })
            .collect();

        // Validate triangle indices are within bounds
        let vert_count = vertices.len();
        for tri in &triangles {
            for &idx in tri {
                if (idx as usize) >= vert_count {
                    return Err(MeshError::IndexOutOfBounds {
                        index: idx,
                        vertex_count: vert_count,
                    });
                }
            }
        }

        // Build face list with recomputed normals
        let faces: Vec<Triangle> = triangles
            .iter()
            .map(|tri| {
                Triangle::new(
                    vertices[tri[0] as usize],
                    vertices[tri[1] as usize],
                    vertices[tri[2] as usize],
                )
            })
            .collect();

        let bbox = BoundingBox3::from_points(vertices.iter().copied());

        let mut mesh = Self {
            vertices,
            triangles,
            faces,
            bbox,
        };

        // Check and fix winding consistency
        let report = mesh.check_winding();
        if report.inconsistency_fraction > 0.01 {
            warn!(
                inconsistent = report.inconsistent_edges,
                total = report.consistent_edges + report.inconsistent_edges,
                fraction = format!("{:.1}%", report.inconsistency_fraction * 100.0),
                "STL has inconsistent normals"
            );
        }
        if report.inconsistency_fraction > 0.05 {
            let flipped = mesh.fix_winding();
            warn!(flipped = flipped, "Auto-fixed winding on STL load");
            // Recompute bounding box after winding fix
            mesh.bbox = BoundingBox3::from_points(mesh.vertices.iter().copied());
        }

        Ok(mesh)
    }

    /// Load from an STL file assuming mm (scale=1.0).
    pub fn from_stl(path: &Path) -> Result<Self, MeshError> {
        Self::from_stl_scaled(path, 1.0)
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Check winding consistency of the mesh.
    ///
    /// For each undirected edge shared by two faces, checks whether the
    /// two faces traverse the edge in opposite directions (consistent)
    /// or the same direction (inconsistent). Consistent winding means
    /// all normals point the same way.
    pub fn check_winding(&self) -> WindingReport {
        // Count how many faces traverse each directed edge (a,b)
        let mut edge_count: HashMap<(u32, u32), u32> = HashMap::new();
        for tri in &self.triangles {
            for i in 0..3 {
                let a = tri[i];
                let b = tri[(i + 1) % 3];
                *edge_count.entry((a, b)).or_insert(0) += 1;
            }
        }

        let mut consistent = 0usize;
        let mut inconsistent = 0usize;

        // For each undirected edge, check once
        let mut checked = HashMap::<(u32, u32), bool>::new();
        for &(a, b) in edge_count.keys() {
            let key = if a < b { (a, b) } else { (b, a) };
            if checked.contains_key(&key) {
                continue;
            }
            checked.insert(key, true);

            let fwd = edge_count.get(&(a, b)).copied().unwrap_or(0);
            let rev = edge_count.get(&(b, a)).copied().unwrap_or(0);

            if fwd == 1 && rev == 1 {
                // One face has (a,b), the other has (b,a) — consistent
                consistent += 1;
            } else if fwd >= 2 || rev >= 2 {
                // Two faces have the SAME directed edge — inconsistent
                inconsistent += 1;
            }
            // fwd==1,rev==0 or fwd==0,rev==1 → boundary edge, skip
        }

        let total = consistent + inconsistent;
        let fraction = if total > 0 {
            inconsistent as f64 / total as f64
        } else {
            0.0
        };

        WindingReport {
            consistent_edges: consistent,
            inconsistent_edges: inconsistent,
            inconsistency_fraction: fraction,
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Fix inconsistent winding using BFS from a seed triangle.
    ///
    /// Picks the triangle with the most upward-pointing normal as seed,
    /// then BFS-propagates consistent winding. Flips triangles whose
    /// shared edge direction doesn't match the seed's orientation.
    /// Recomputes normals after fixing. Returns the number of triangles flipped.
    pub fn fix_winding(&mut self) -> usize {
        if self.triangles.is_empty() {
            return 0;
        }

        let n = self.triangles.len();

        // Build adjacency: for each undirected edge, which faces share it?
        let mut edge_to_faces: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, tri) in self.triangles.iter().enumerate() {
            for i in 0..3 {
                let a = tri[i];
                let b = tri[(i + 1) % 3];
                let key = if a < b { (a, b) } else { (b, a) };
                edge_to_faces.entry(key).or_default().push(fi);
            }
        }

        // Pick seed: triangle with most upward normal (highest nz)
        let seed = self
            .faces
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                a.normal
                    .z
                    .partial_cmp(&b.normal.z)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
            .unwrap_or(0);

        // BFS to propagate winding
        let mut visited = vec![false; n];
        let mut flipped = vec![false; n];
        let mut queue = VecDeque::new();
        queue.push_back(seed);
        visited[seed] = true;

        while let Some(fi) = queue.pop_front() {
            let tri = self.triangles[fi];
            for i in 0..3 {
                let a = tri[i];
                let b = tri[(i + 1) % 3];
                let key = if a < b { (a, b) } else { (b, a) };

                if let Some(neighbors) = edge_to_faces.get(&key) {
                    for &nfi in neighbors {
                        if visited[nfi] {
                            continue;
                        }
                        visited[nfi] = true;

                        // Check if neighbor has the reverse edge (consistent)
                        // The current face has directed edge (a,b).
                        // Consistent neighbor should have (b,a).
                        let ntri = self.triangles[nfi];
                        let has_reverse = (0..3).any(|j| ntri[j] == b && ntri[(j + 1) % 3] == a);

                        if !has_reverse {
                            // Flip neighbor: swap two vertices
                            self.triangles[nfi] = [ntri[0], ntri[2], ntri[1]];
                            flipped[nfi] = true;
                        }

                        queue.push_back(nfi);
                    }
                }
            }
        }

        let flip_count = flipped.iter().filter(|&&f| f).count();

        // Recompute faces (normals) for flipped triangles
        if flip_count > 0 {
            for (fi, flipped_face) in flipped.iter().enumerate().take(n) {
                if *flipped_face {
                    let tri = &self.triangles[fi];
                    self.faces[fi] = Triangle::new(
                        self.vertices[tri[0] as usize],
                        self.vertices[tri[1] as usize],
                        self.vertices[tri[2] as usize],
                    );
                }
            }
        }

        flip_count
    }

    /// Create a copy of this mesh with all Z coordinates negated.
    ///
    /// Used by project-curve-from-below: flipping Z makes the bottom surface
    /// become the top surface so the standard drop-cutter can find it.
    /// Triangle winding is reversed to keep normals consistent.
    #[expect(
        clippy::indexing_slicing,
        reason = "bounded by triangle indices from source mesh"
    )]
    pub fn z_flipped(&self) -> Self {
        let vertices: Vec<P3> = self
            .vertices
            .iter()
            .map(|v| P3::new(v.x, v.y, -v.z))
            .collect();
        // Reverse winding (swap v1 and v2) so normals point outward after Z-flip.
        let triangles: Vec<[u32; 3]> = self
            .triangles
            .iter()
            .map(|tri| [tri[0], tri[2], tri[1]])
            .collect();
        let faces: Vec<Triangle> = triangles
            .iter()
            .map(|tri| {
                Triangle::new(
                    vertices[tri[0] as usize],
                    vertices[tri[1] as usize],
                    vertices[tri[2] as usize],
                )
            })
            .collect();
        let bbox = BoundingBox3::from_points(vertices.iter().copied());
        Self {
            vertices,
            triangles,
            faces,
            bbox,
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Build from raw vertices and triangle indices (for testing).
    pub fn from_raw(vertices: Vec<P3>, triangles: Vec<[u32; 3]>) -> Self {
        let faces: Vec<Triangle> = triangles
            .iter()
            .map(|tri| {
                Triangle::new(
                    vertices[tri[0] as usize],
                    vertices[tri[1] as usize],
                    vertices[tri[2] as usize],
                )
            })
            .collect();
        let bbox = BoundingBox3::from_points(vertices.iter().copied());
        Self {
            vertices,
            triangles,
            faces,
            bbox,
        }
    }
}

/// Cast a ray against a triangle mesh, returning the nearest hit triangle index and parametric t.
///
/// Uses AABB rejection on the mesh bounding box, then brute-force iterates triangles.
/// Suitable for single-ray picking (not per-pixel rendering).
pub fn ray_pick_triangle(mesh: &TriangleMesh, origin: &P3, dir: &V3) -> Option<(usize, f64)> {
    // Fast rejection: check mesh bounding box
    mesh.bbox.ray_intersect(origin, dir)?;

    let mut best_t = f64::INFINITY;
    let mut best_idx = None;

    for (i, face) in mesh.faces.iter().enumerate() {
        if let Some(t) = face.ray_intersect(origin, dir)
            && t < best_t
        {
            best_t = t;
            best_idx = Some(i);
        }
    }

    best_idx.map(|i| (i, best_t))
}

/// The per-cell data of the drop cut (G-DROPCUTTER3,
/// `planning/sim_perf_2026-12-09/GEN_DROPCUTTER3_DESIGN.md` §2.2), one per
/// [`SpatialIndex`] cell. [`SpatialIndex::build`] is the one owner: it
/// fills the table once, from the items of each cell. The drop cutter reads
/// it through the `skip` closure of [`SpatialIndex::with_query_cut`]
/// (`tool::CellCut::skips` holds the rule; this module does not import
/// `tool`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellTop {
    /// The maximum `bbox.max.z` of the items of the cell. NaN if an item
    /// has a NaN top, or if the cell is empty: a NaN makes each comparison
    /// of the rule false, so the cell is never skipped.
    pub top: f64,
    /// The cell is not empty and each item is level (`Triangle::is_level`).
    pub all_level: bool,
    /// The cell is not empty and `point_acceptance` gives each item
    /// `Within { margin }` with a finite `margin`. A facet value of an
    /// `Ill` sliver can be millimetres above its own `bbox.max.z`
    /// (`contains_point_xy` accepts a point far outside it), so only a
    /// `Within` cell can be skipped by its top.
    pub all_within: bool,
}

impl CellTop {
    /// The value of an empty cell: never skipped.
    const EMPTY: Self = Self {
        top: f64::NAN,
        all_level: false,
        all_within: false,
    };
}

/// Spatial index for fast triangle lookup during drop-cutter.
///
/// Uniform XY grid over triangle bounding boxes. For a given cutter at (x,y),
/// we find nearby triangles by querying cells within cutter radius.
/// Storage is **CSR** (compressed sparse row): two flat buffers rather than a
/// `Vec<Vec<usize>>`. The per-cell `Vec` form allocated one heap block per
/// non-empty cell and grew each one by repeated doubling — on the review's
/// 661 k-triangle terrain that is ~82 k allocations and ~330 k reallocations
/// for a structure that is written once and then only read
/// (`PERF_REVIEW.md` G8). `cell_starts` is a prefix sum with a trailing
/// sentinel, so cell `c`'s list is `cell_items[cell_starts[c]..cell_starts[c + 1]]`.
///
/// The conversion is **observationally identical**, not merely set-equivalent:
/// both the counting pass and the fill pass walk `mesh.faces` in index order,
/// so each cell's list comes out ascending by triangle index exactly as the
/// `push`-per-triangle form produced it. Several consumers break ties on
/// candidate order, so this is load-bearing and is pinned by
/// `tests/geometry_cache_g8.rs`, which asserts element-wise equality against a
/// verbatim transcript of the old builder.
pub struct SpatialIndex {
    /// Prefix sum of per-cell counts, length `cell_count_x * cell_count_y + 1`.
    cell_starts: Vec<usize>,
    /// Triangle indices, cell-major, ascending within each cell.
    cell_items: Vec<usize>,
    cell_count_x: usize,
    cell_count_y: usize,
    cell_size: f64,
    origin_x: f64,
    origin_y: f64,
    total_triangles: usize,
    /// The XY box past which no well-conditioned triangle accepts a point,
    /// and the list of ill-conditioned triangles. Read only by
    /// [`Self::with_point_candidates`].
    point_reach: PointReach,
    /// One [`CellTop`] per cell, in the order of `cell_starts`. Read only by
    /// [`Self::with_query_cut`].
    cell_tops: Vec<CellTop>,
}

impl SpatialIndex {
    /// Build a spatial index with automatic cell size based on mesh extent.
    ///
    /// Picks a cell size that balances spatial locality vs overhead:
    /// targets ~50 cells per axis, clamped to a minimum of 1.0mm.
    pub fn build_auto(mesh: &TriangleMesh) -> Self {
        let bbox = &mesh.bbox;
        let extent_x = bbox.max.x - bbox.min.x;
        let extent_y = bbox.max.y - bbox.min.y;
        let max_extent = extent_x.max(extent_y);
        // Density-aware cell size: target a handful of triangles per cell so
        // per-query work stays small on dense meshes. The old `extent/50` rule
        // ignored triangle count and gave very coarse cells — e.g. ~4mm / ~400
        // triangles per cell on a 661k-triangle terrain — which dominated
        // drop-cutter time (pencil, scallop, waterline, simulate, collision).
        let tri_count = (mesh.triangles.len().max(1)) as f64;
        let area = (extent_x * extent_y).max(1e-6);
        let density_cell = (8.0 * area / tri_count).sqrt();
        let coarse_cell = (max_extent / 50.0).max(1.0);
        // Memory guard: keep the grid under ~1M cells.
        let min_cell = (area / 1_000_000.0).sqrt();
        let cell_size = density_cell.min(coarse_cell).max(min_cell).max(0.1);
        Self::build(mesh, cell_size)
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Build a uniform grid spatial index over the mesh triangles.
    /// `cell_size` controls the grid resolution (should be ~2x cutter diameter).
    /// If `cell_size` is larger than mesh extent / 4, it is clamped down to avoid
    /// degenerate grids where all triangles land in one cell.
    pub fn build(mesh: &TriangleMesh, cell_size: f64) -> Self {
        let bbox = &mesh.bbox;
        let origin_x = bbox.min.x;
        let origin_y = bbox.min.y;

        // Clamp cell_size so we get at least 4 cells per axis when possible
        let extent_x = bbox.max.x - bbox.min.x;
        let extent_y = bbox.max.y - bbox.min.y;
        let max_extent = extent_x.max(extent_y);
        let cell_size = if max_extent > 0.0 {
            cell_size.min(max_extent / 4.0)
        } else {
            cell_size
        };

        let cell_count_x = ((bbox.max.x - bbox.min.x) / cell_size).ceil() as usize + 1;
        let cell_count_y = ((bbox.max.y - bbox.min.y) / cell_size).ceil() as usize + 1;
        let total_cells = cell_count_x * cell_count_y;

        // Pass 1: for each triangle, the cell rectangle its XY bbox covers,
        // recorded as `[first_cell, span_x, span_y]`, plus the per-cell count.
        //
        // The rectangle is kept rather than recomputed in the fill pass. The
        // arithmetic itself is cheap, but re-deriving it means streaming the
        // 144-byte-per-triangle `faces` array a second time — 95 MB on the
        // reference terrain — where this table is 24 B per triangle. Measured:
        // recomputing made the coarse-grid build (`build(mesh, 10.0)`, the
        // `spatial_index/build_terrain` bench) *slower* than the
        // `Vec<Vec<usize>>` form it replaced, because that case has few cells
        // and few allocations to save. Keeping the table wins at both
        // resolutions.
        //
        // Identical arithmetic to the pre-CSR builder. The `x1 as usize`
        // cast cannot wrap here: `origin` is `bbox.min`, so no face box is
        // left of or below it and `x1`, `y1` are never negative. The wrap
        // that does fire is in `query_rect_into` (see its doc).
        let mut cell_starts = vec![0usize; total_cells + 1];
        let mut spans: Vec<[usize; 3]> = Vec::with_capacity(mesh.faces.len());
        // One flag pair per face for `cell_tops`: (level, within).
        let mut face_flags: Vec<(bool, bool)> = Vec::with_capacity(mesh.faces.len());
        for face in &mesh.faces {
            face_flags.push((
                face.is_level(),
                matches!(
                    point_acceptance(face),
                    PointAcceptance::Within { margin } if margin.is_finite()
                ),
            ));
            let x0 = ((face.bbox.min.x - origin_x) / cell_size).floor() as isize;
            let x1 = ((face.bbox.max.x - origin_x) / cell_size).floor() as isize;
            let y0 = ((face.bbox.min.y - origin_y) / cell_size).floor() as isize;
            let y1 = ((face.bbox.max.y - origin_y) / cell_size).floor() as isize;
            let x0 = x0.max(0) as usize;
            let x1 = (x1 as usize).min(cell_count_x - 1);
            let y0 = y0.max(0) as usize;
            let y1 = (y1 as usize).min(cell_count_y - 1);

            // `x1 >= x0` and `y1 >= y0` always hold, so the record is exact.
            // Proof for X (Y is symmetric): if `floor((min.x - origin)/cs) < 0`
            // then `x0 = 0 <= x1`; otherwise `x0 = floor(min.x…) <=
            // floor(max.x…)` because `min.x <= max.x`, and `x0 <= ncx - 1`
            // because `min.x <= bbox.max.x` and `ncx - 1 = ceil(extent/cs)` —
            // so the `.min(ncx - 1)` clamp on `x1` cannot pull it below `x0`.
            // (`NaN as isize` is 0 under Rust's saturating float casts, which
            // lands both ends at 0.)
            //
            // The count below walks the *stored* span, not the local one, so
            // pass 1 and pass 3 write the same number of entries per cell by
            // construction — they cannot disagree even if that proof is ever
            // invalidated by a change upstream.
            let span = [y0 * cell_count_x + x0, x1 - x0, y1 - y0];
            spans.push(span);
            let [first, span_x, span_y] = span;
            for row_step in 0..=span_y {
                let row = first + row_step * cell_count_x;
                for col_step in 0..=span_x {
                    cell_starts[row + col_step] += 1;
                }
            }
        }

        // Pass 2: exclusive prefix sum in place. The trailing sentinel slot
        // stayed 0 through the count, so it ends up holding the total.
        let mut acc = 0usize;
        for slot in &mut cell_starts {
            let count = *slot;
            *slot = acc;
            acc += count;
        }

        // Pass 3: fill. `cursor` walks each cell's write head; because
        // triangles are visited in ascending index order, each cell's list
        // ends up ascending — the same order the `push`-per-triangle form
        // produced.
        let mut cell_items = vec![0usize; acc];
        let mut cursor = cell_starts.clone();
        for (i, &[first, span_x, span_y]) in spans.iter().enumerate() {
            for row_step in 0..=span_y {
                let row = first + row_step * cell_count_x;
                for col_step in 0..=span_x {
                    let c = row + col_step;
                    cell_items[cursor[c]] = i;
                    cursor[c] += 1;
                }
            }
        }

        // Pass 4: the `CellTop` of each cell, from its items.
        let cell_tops = (0..total_cells)
            .map(|c| {
                let items = &cell_items[cell_starts[c]..cell_starts[c + 1]];
                if items.is_empty() {
                    return CellTop::EMPTY;
                }
                let mut cell = CellTop {
                    top: f64::NEG_INFINITY,
                    all_level: true,
                    all_within: true,
                };
                for &i in items {
                    let z = mesh.faces[i].bbox.max.z;
                    cell.top = if z.is_nan() || cell.top.is_nan() {
                        f64::NAN
                    } else if z > cell.top {
                        z
                    } else {
                        cell.top
                    };
                    let (level, within) = face_flags[i];
                    cell.all_level &= level;
                    cell.all_within &= within;
                }
                cell
            })
            .collect();

        Self {
            cell_starts,
            cell_items,
            cell_count_x,
            cell_count_y,
            cell_size,
            origin_x,
            origin_y,
            total_triangles: mesh.faces.len(),
            point_reach: PointReach::of(mesh),
            cell_tops,
        }
    }

    /// Find all triangle indices whose bounding boxes potentially overlap with
    /// a cutter centered at (cx, cy) with given radius.
    ///
    /// The result is the same set in the same order as [`Self::query_into`].
    /// This function delegates to that primitive with a thread-local
    /// [`QueryScratch`]. It allocates only the returned `Vec`, and no
    /// whole-mesh bitset (P1, `planning/perf_sweep_2026-11-03/PLAN.md`).
    /// The pin is `tests/a_spatial_query_reuses_its_scratch_perf1.rs`.
    pub fn query(&self, cx: f64, cy: f64, radius: f64) -> Vec<usize> {
        let mut out = Vec::new();
        let mut scratch = take_local(&QUERY_SCRATCH);
        self.query_into(cx, cy, radius, &mut scratch, &mut out);
        put_local(&QUERY_SCRATCH, scratch);
        out
    }

    /// Call `f` with the result of [`Self::query`], without an allocation in
    /// steady state.
    ///
    /// The dedup scratch and the result buffer are thread-local. This
    /// function takes each buffer out of its slot and puts it back after
    /// use; it holds no borrow while `f` runs. A nested `with_query` (or
    /// `query`) inside `f` thus gets an empty result buffer of its own and
    /// cannot panic. Only that nested call allocates.
    pub fn with_query<R>(&self, cx: f64, cy: f64, radius: f64, f: impl FnOnce(&[usize]) -> R) -> R {
        let mut out = take_local(&QUERY_OUT);
        let mut scratch = take_local(&QUERY_SCRATCH);
        self.query_into(cx, cy, radius, &mut scratch, &mut out);
        // The scratch goes back before `f` runs, so a nested call reuses it.
        // `query_rect_into` clears every bit it set, so it is all zero here.
        put_local(&QUERY_SCRATCH, scratch);
        let result = f(&out);
        put_local(&QUERY_OUT, out);
        result
    }

    /// [`Self::with_query`] with a cell cut (G-DROPCUTTER3): the walk does
    /// not read a cell when `skip` gives `true` for its [`CellTop`]. The
    /// axis cell of `(cx, cy)` (the cell of [`Self::cell_triangles_at`]) is
    /// never skipped, and a point off the grid skips no cell.
    ///
    /// The result is the list of [`Self::with_query`] without the triangles
    /// that are only in skipped cells, in the same relative order. A
    /// skipped cell sets no bit in the dedup scratch, so a triangle of a
    /// skipped cell that is also in a later cell that is read keeps its
    /// place there. The caller owns the proof that a skipped triangle
    /// cannot change its result (`tool::CellCut`).
    pub fn with_query_cut<R>(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        skip: impl Fn(CellTop) -> bool,
        f: impl FnOnce(&[usize]) -> R,
    ) -> R {
        let mut out = take_local(&QUERY_OUT);
        let mut scratch = take_local(&QUERY_SCRATCH);
        let (x_min, x_max) = (cx - radius, cx + radius);
        let (y_min, y_max) = (cy - radius, cy + radius);
        match self.axis_cell(cx, cy) {
            Some(axis) => self.walk_rect(x_min, x_max, y_min, y_max, &mut scratch, &mut out, |c| {
                c != axis && self.cell_tops.get(c).is_some_and(|&top| skip(top))
            }),
            None => self.walk_rect(x_min, x_max, y_min, y_max, &mut scratch, &mut out, |_| {
                false
            }),
        }
        // As in `with_query`: the scratch is all zero again here.
        put_local(&QUERY_SCRATCH, scratch);
        let result = f(&out);
        put_local(&QUERY_OUT, out);
        result
    }

    /// Call `f` with the radius-0 candidates of `(x, y)` for a caller that
    /// keeps a triangle only when `Triangle::contains_point_xy(x, y)` holds.
    ///
    /// `mesh` must be the mesh that this index was built from.
    ///
    /// The contract: after that filter, the result is the same as for
    /// [`Self::query`] at radius 0, triangle for triangle and in the same
    /// order. The unfiltered list can be shorter. A radius-0 query left of
    /// or below the grid reads a whole row or column band, or the whole
    /// mesh at a low corner (the wrap in [`Self::query_rect_into`]). This
    /// door reads no band when it can prove that no triangle accepts the
    /// point. Three paths (W1, perf sweep round 2; the P4 proof):
    ///
    /// 1. The point is in an index cell that holds triangles. The list is
    ///    [`Self::cell_triangles_at`]. A point in the grid makes the radius-0
    ///    query take its single-cell path, so the list is the same list.
    /// 2. The point is outside the reach box of the well-conditioned
    ///    triangles, and no ill-conditioned triangle accepts it. Then no
    ///    triangle of the mesh accepts it, and the list is empty.
    ///    `PointReach` holds the proof of the box.
    /// 3. Any other point reads the radius-0 query, as before.
    ///
    /// The pin is `tests/an_off_grid_query_reads_no_band_perf5.rs`. A caller
    /// with another predicate (a cutter radius, a vertical-ray edge test)
    /// must use [`Self::query`]: the proof covers `contains_point_xy` only.
    pub fn with_point_candidates<R>(
        &self,
        mesh: &TriangleMesh,
        x: f64,
        y: f64,
        f: impl FnOnce(&[usize]) -> R,
    ) -> R {
        let cell = self.cell_triangles_at(x, y);
        if !cell.is_empty() {
            return f(cell);
        }
        if self.point_reach.excludes(mesh, x, y) {
            return f(&[]);
        }
        self.with_query(x, y, 0.0, f)
    }

    /// The CSR row for grid cell `cell_idx` — the triangle indices registered
    /// in it, ascending. Empty (never panics) for an out-of-range cell.
    ///
    /// This is the one place that decodes the CSR layout; every query path
    /// goes through it, so the three of them cannot drift apart.
    #[must_use]
    pub fn cell_slice(&self, cell_idx: usize) -> &[usize] {
        // Both bounds go through `get`, and `cell_starts` is monotone
        // non-decreasing by construction, so the range is always valid for
        // `cell_items` — no indexing lint to suppress and no panic path.
        let (Some(&start), Some(&end)) = (
            self.cell_starts.get(cell_idx),
            self.cell_starts.get(cell_idx + 1),
        ) else {
            return &[];
        };
        self.cell_items.get(start..end).unwrap_or(&[])
    }

    /// Number of grid cells (`cell_count_x * cell_count_y`).
    #[must_use]
    pub fn cell_count(&self) -> usize {
        self.cell_starts.len().saturating_sub(1)
    }

    /// Grid columns.
    #[must_use]
    pub const fn cell_count_x(&self) -> usize {
        self.cell_count_x
    }

    /// Grid rows.
    #[must_use]
    pub const fn cell_count_y(&self) -> usize {
        self.cell_count_y
    }

    /// The grid resolution actually used, after `build`'s clamp.
    #[must_use]
    pub const fn cell_size(&self) -> f64 {
        self.cell_size
    }

    /// Triangle count of the mesh this index was built over.
    #[must_use]
    pub const fn total_triangles(&self) -> usize {
        self.total_triangles
    }

    /// Allocation-free twin of [`Self::query`]: same triangle indices, same
    /// order, written into `out` using a caller-owned dedup `scratch`.
    ///
    /// Before P1 (perf sweep 2026-11-03), [`Self::query`] allocated **two**
    /// buffers per call: the result `Vec` and a
    /// `vec![0u64; total_triangles / 64]` dedup bitset sized by the whole
    /// mesh. Now it reuses a thread-local scratch and allocates only the
    /// result. On a 661 k-triangle terrain the bitset was a 82 KB zeroed
    /// allocation *per query* — and the classification grid issues two
    /// queries per cell, 1.44 M of them on the 849² production row (M3,
    /// `planning/review_2026-07-29/CLASSIFICATION_PERF_STUDY.md`). Hoisting
    /// both buffers out of the loop is a pure-plumbing change: the returned
    /// indices are identical, index for index, so any consumer that reduces
    /// over them with an order-independent operation (drop-cutter's
    /// `max`-of-Z) is bit-identical.
    ///
    /// Two fast paths, neither of which changes the output:
    /// - when the query rectangle lands in a **single** index cell, the cell's
    ///   own list is already duplicate-free, so the bitset is skipped
    ///   entirely and `scratch` never allocates;
    /// - otherwise the bitset is cleared afterwards by walking `out`, i.e. in
    ///   time proportional to the hits rather than to the mesh.
    pub fn query_into(
        &self,
        cx: f64,
        cy: f64,
        radius: f64,
        scratch: &mut QueryScratch,
        out: &mut Vec<usize>,
    ) {
        self.query_rect_into(
            cx - radius,
            cx + radius,
            cy - radius,
            cy + radius,
            scratch,
            out,
        );
    }

    /// Rectangle form of [`Self::query_into`] — the primitive both it and the
    /// push-cutter fiber query are expressed in.
    ///
    /// [`Self::query`] and [`Self::query_into`] take a *square* window around a
    /// centre, which is the right shape for a cutter sitting at one XY point.
    /// A push-cutter **fiber** is a long thin segment: an X-fiber at row `y`
    /// spans the whole part in X but reaches only `±reach` in Y, so a square
    /// window sized to cover its length is quadratically over-inclusive. On a
    /// bbox-spanning waterline fiber the square degenerates to "the whole
    /// mesh" and the index prunes nothing at all (`PERF_REVIEW.md` G1). This
    /// entry point lets the caller state the two axes independently.
    ///
    /// Output is the same *set* and the same (cell-major, first-occurrence)
    /// *order* as `query_into` would produce for a square of the same bounds;
    /// the two share one implementation, so they cannot drift.
    ///
    /// The `x1 as usize` cast wraps on a negative index. A rectangle wholly
    /// left of the grid thus reads columns `0..=ncx-1` of its rows, not
    /// nothing; below the grid it reads whole columns, and at a low corner
    /// the whole mesh. The high side gives nothing (`x0 > x1`). The wrap
    /// stays, on purpose (W1, perf sweep round 2):
    ///
    /// - The over-inclusion is visible to callers. `contains_point_xy`
    ///   accepts a point outside the triangle: for a safe triangle by up to
    ///   `3.4e-6 W` (see `PointReach`), and for an ill-conditioned sliver
    ///   by millimetres, from any column. `drop_cutter_can_contact` accepts
    ///   a triangle up to `DROP_CONTACT_SLACK_MM` past the cutter radius. A
    ///   narrower cell range must keep all of those, for every caller.
    /// - Radius-0 callers that filter by `contains_point_xy` use
    ///   [`SpatialIndex::with_point_candidates`]. It reads no band when it
    ///   can prove that no triangle accepts the point.
    /// - A caller with a radius reads the band only when its whole
    ///   rectangle is off the low side.
    ///
    /// `query`, `query_into` and `with_query` share this one body, so they
    /// agree on every cell.
    pub fn query_rect_into(
        &self,
        x_min: f64,
        x_max: f64,
        y_min: f64,
        y_max: f64,
        scratch: &mut QueryScratch,
        out: &mut Vec<usize>,
    ) {
        self.walk_rect(x_min, x_max, y_min, y_max, scratch, out, |_| false);
    }

    /// THE cell walk of [`Self::query_rect_into`] and
    /// [`Self::with_query_cut`]. `skip_cell` gives `true` for a cell that
    /// the multi-cell loop does not read; a skipped cell sets no bit in
    /// `seen`. The single-cell path reads its cell always (it is the axis
    /// cell of a caller that cuts).
    #[expect(
        clippy::indexing_slicing,
        clippy::too_many_arguments,
        reason = "bounded indexing in algorithmic code; the rectangle, the two buffers and the skip are separate inputs"
    )]
    #[inline]
    fn walk_rect(
        &self,
        x_min: f64,
        x_max: f64,
        y_min: f64,
        y_max: f64,
        scratch: &mut QueryScratch,
        out: &mut Vec<usize>,
        skip_cell: impl Fn(usize) -> bool,
    ) {
        out.clear();
        let x0 = ((x_min - self.origin_x) / self.cell_size).floor() as isize;
        let x1 = ((x_max - self.origin_x) / self.cell_size).floor() as isize;
        let y0 = ((y_min - self.origin_y) / self.cell_size).floor() as isize;
        let y1 = ((y_max - self.origin_y) / self.cell_size).floor() as isize;

        let x0 = x0.max(0) as usize;
        let x1 = (x1 as usize).min(self.cell_count_x.saturating_sub(1));
        let y0 = y0.max(0) as usize;
        let y1 = (y1 as usize).min(self.cell_count_y.saturating_sub(1));

        if x0 > x1 || y0 > y1 {
            return;
        }

        if x0 == x1 && y0 == y1 {
            let cell_idx = y0 * self.cell_count_x + x0;
            out.extend_from_slice(self.cell_slice(cell_idx));
            return;
        }

        scratch.ensure_capacity(self.total_triangles);
        let seen = &mut scratch.seen;
        for cy_idx in y0..=y1 {
            for cx_idx in x0..=x1 {
                let cell_idx = cy_idx * self.cell_count_x + cx_idx;
                if skip_cell(cell_idx) {
                    continue;
                }
                for &tri_idx in self.cell_slice(cell_idx) {
                    let word = tri_idx / 64;
                    let bit = 1u64 << (tri_idx % 64);
                    if seen[word] & bit == 0 {
                        seen[word] |= bit;
                        out.push(tri_idx);
                    }
                }
            }
        }
        for &tri_idx in out.iter() {
            seen[tri_idx / 64] = 0;
        }
    }

    /// The triangle list of the single index cell containing `(x, y)`, or an
    /// empty slice when the point is outside the index grid.
    ///
    /// A **vertical ray** at `(x, y)` can only pierce triangles whose XY
    /// bounding box contains `(x, y)`, and `build` registers every such
    /// triangle in that cell — so this slice is a sound (super)set for
    /// topmost-surface sampling, with no dedup and no allocation. Not a
    /// substitute for [`Self::query`] with a non-zero radius: a cutter of
    /// radius `r` reaches triangles this slice does not contain.
    #[must_use]
    pub fn cell_triangles_at(&self, x: f64, y: f64) -> &[usize] {
        self.axis_cell(x, y).map_or(&[], |c| self.cell_slice(c))
    }

    /// The [`CellTop`] of the cell that holds `(x, y)`, or `None` off the
    /// grid. A reader for the non-vacuity checks of the drop cut.
    #[must_use]
    pub fn cell_top_at(&self, x: f64, y: f64) -> Option<CellTop> {
        self.axis_cell(x, y)
            .and_then(|c| self.cell_tops.get(c).copied())
    }

    /// THE axis cell of `(x, y)`: the index of the grid cell that holds the
    /// point, or `None` off the grid. A NaN coordinate gives cell 0 (the
    /// saturating cast), as in [`Self::query_rect_into`].
    /// [`Self::cell_triangles_at`] and [`Self::with_query_cut`] read it.
    fn axis_cell(&self, x: f64, y: f64) -> Option<usize> {
        let cx = ((x - self.origin_x) / self.cell_size).floor();
        let cy = ((y - self.origin_y) / self.cell_size).floor();
        if cx < 0.0 || cy < 0.0 {
            return None;
        }
        let (cx, cy) = (cx as usize, cy as usize);
        if cx >= self.cell_count_x || cy >= self.cell_count_y {
            return None;
        }
        Some(cy * self.cell_count_x + cx)
    }
}

/// The XY box outside which `Triangle::contains_point_xy` accepts a point
/// for no triangle of the mesh with a safe condition, and the list of the
/// other triangles. [`SpatialIndex::with_point_candidates`] reads it.
///
/// `contains_point_xy` accepts barycentric coordinates down to `-1e-8`, and
/// it computes them in floating point. So it can accept a point a small
/// distance outside the triangle. The bound below holds for the computed
/// predicate, with its rounding.
///
/// Notation: `A = y1-y2`, `B = x2-x1`, `C = y2-y0`, `E = x0-x2`, the
/// computed `D = A*E + B*(y0-y2)`, `W = |A|+|B|+|C|+|E|`, `u = 2^-53`.
/// A triangle has a safe condition when `1e-9 * W^2 <= |D|`. Then:
///
/// - `|D - det| <= 2u * W^2`, so `q = 2u * W^2 / |det| <= 2.3e-7`;
/// - an accepted point has computed `a, b >= -1e-8` and `a + b <= 1 + 2e-8`
///   (from `c >= -1e-8`), so `alpha = N_a/det` and `beta = N_b/det` are in
///   the triangle `alpha, beta >= -L`, `alpha + beta <= 1 + L`, with
///   `L = 1e-6`;
/// - `dx = alpha*E + beta*(x1-x2) - err` with `|err| <= q * 1.01 * W`;
/// - so the point x is in `[min x - 3.4e-6 W, max x + 3.4e-6 W]`, and y is
///   in the same band of the y values.
///
/// The margin is `1e-5 * W` plus `1e-12` of the vertex magnitudes, which
/// covers the rounding of the margin itself. A point with an infinite
/// coordinate gives an infinite or NaN `a` or `b`, so the predicate refuses
/// it. A triangle with `|D| < 1e-15` never accepts a point and is left out.
/// A triangle with NaN or very large values fails the safe test and goes
/// to `ill`, which `excludes` tests point by point.
///
/// The `ill` list is necessary, not a formality. A near-collinear sliver
/// has a computed `D` that is rounding noise, and it can accept a point
/// millimetres outside its own box. The W1 sentry holds one that accepts a
/// point 3.39 mm left of its min X. No cell bound keeps such a triangle, so
/// the radius-0 query keeps its row band for a point this box cannot
/// exclude.
#[derive(Debug, Clone)]
struct PointReach {
    lo_x: f64,
    lo_y: f64,
    hi_x: f64,
    hi_y: f64,
    ill: Vec<usize>,
}

/// Where `Triangle::contains_point_xy` can accept a point for one triangle.
/// [`point_acceptance`] gives it; the proof is the one of [`PointReach`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PointAcceptance {
    /// `|D| < 1e-15`: the predicate accepts no point.
    Never,
    /// The triangle fails the safe condition `1e-9 * W^2 <= |D|` (a sliver,
    /// or a NaN or very large value). No bound holds: it can accept a point
    /// millimetres outside its box.
    Ill,
    /// An accepted point is at most `margin` (mm) outside the triangle's XY
    /// box, on each axis: `margin = 1e-5 * W + 1e-12 * size`.
    Within { margin: f64 },
}

/// THE owner of the acceptance margin of `Triangle::contains_point_xy`
/// (the proof is on [`PointReach`]). `PointReach::of` and the drop floor
/// (`tool::DropEnvelope::can_raise`) read it.
#[inline]
pub(crate) fn point_acceptance(face: &Triangle) -> PointAcceptance {
    let [p0, p1, p2] = face.v;
    let (x0, y0, x1, y1, x2, y2) = (p0.x, p0.y, p1.x, p1.y, p2.x, p2.y);
    // The same expression as `Triangle::contains_point_xy`, so the
    // same value.
    let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
    if denom.abs() < 1e-15 {
        return PointAcceptance::Never;
    }
    let w = (y1 - y2).abs() + (x2 - x1).abs() + (y2 - y0).abs() + (x0 - x2).abs();
    // A NaN fails this test, so a NaN triangle is `Ill`.
    let safe = 1e-9 * w * w <= denom.abs();
    if !safe {
        return PointAcceptance::Ill;
    }
    let size = x0.abs() + x1.abs() + x2.abs() + y0.abs() + y1.abs() + y2.abs();
    PointAcceptance::Within {
        margin: 1e-5 * w + 1e-12 * size,
    }
}

impl PointReach {
    fn of(mesh: &TriangleMesh) -> Self {
        let mut reach = Self {
            lo_x: f64::INFINITY,
            lo_y: f64::INFINITY,
            hi_x: f64::NEG_INFINITY,
            hi_y: f64::NEG_INFINITY,
            ill: Vec::new(),
        };
        for (i, face) in mesh.faces.iter().enumerate() {
            let margin = match point_acceptance(face) {
                PointAcceptance::Never => continue,
                PointAcceptance::Ill => {
                    reach.ill.push(i);
                    continue;
                }
                PointAcceptance::Within { margin } => margin,
            };
            let [p0, p1, p2] = face.v;
            let (x0, y0, x1, y1, x2, y2) = (p0.x, p0.y, p1.x, p1.y, p2.x, p2.y);
            reach.lo_x = reach.lo_x.min(x0.min(x1).min(x2) - margin);
            reach.lo_y = reach.lo_y.min(y0.min(y1).min(y2) - margin);
            reach.hi_x = reach.hi_x.max(x0.max(x1).max(x2) + margin);
            reach.hi_y = reach.hi_y.max(y0.max(y1).max(y2) + margin);
        }
        reach
    }

    /// True when no triangle of `mesh` accepts `(x, y)`. False says only
    /// that the box cannot prove it. A NaN coordinate gives false.
    fn excludes(&self, mesh: &TriangleMesh, x: f64, y: f64) -> bool {
        let outside = x < self.lo_x || x > self.hi_x || y < self.lo_y || y > self.hi_y;
        // An index that `mesh` does not hold means the caller passed another
        // mesh; it fails safe to "cannot prove".
        outside
            && !self.ill.iter().any(|&i| {
                mesh.faces
                    .get(i)
                    .is_none_or(|face| face.contains_point_xy(x, y))
            })
    }
}

/// Reusable dedup buffer for [`SpatialIndex::query_into`].
///
/// Constructing one is free — the bitset is allocated on first use and only
/// by queries that actually span more than one index cell — so a worker can
/// hold one per thread without paying for it on the single-cell fast path.
#[derive(Debug, Default)]
pub struct QueryScratch {
    /// Zero everywhere between calls: `query_into` clears the bits it set.
    seen: Vec<u64>,
}

impl QueryScratch {
    #[must_use]
    pub const fn new() -> Self {
        Self { seen: Vec::new() }
    }

    fn ensure_capacity(&mut self, total_triangles: usize) {
        let n_words = total_triangles.div_ceil(64);
        if self.seen.len() < n_words {
            self.seen.resize(n_words, 0);
        }
    }
}

thread_local! {
    /// The dedup scratch of [`SpatialIndex::query`] and
    /// [`SpatialIndex::with_query`]. It is all zero between calls. It grows to
    /// the largest mesh that the thread queried and does not shrink.
    static QUERY_SCRATCH: Cell<QueryScratch> = const { Cell::new(QueryScratch::new()) };
    /// The result buffer of [`SpatialIndex::with_query`].
    static QUERY_OUT: Cell<Vec<usize>> = const { Cell::new(Vec::new()) };
}

/// Take the buffer out of a thread-local slot and leave the default in it.
/// During thread teardown the slot is gone; then a fresh buffer is used.
fn take_local<T: Default + 'static>(slot: &'static LocalKey<Cell<T>>) -> T {
    slot.try_with(Cell::take).unwrap_or_default()
}

/// Put a buffer back into its thread-local slot. During thread teardown the
/// buffer is dropped.
fn put_local<T: 'static>(slot: &'static LocalKey<Cell<T>>, value: T) {
    // When the slot is gone, `try_with` does not call the closure. The
    // closure then drops `value`, and nothing panics.
    let _ = slot.try_with(|cell| cell.set(value));
}

/// Generate a test hemisphere mesh for testing drop-cutter.
///
/// **Test door.** Unit tests and the harnesses are the only callers, so it
/// exists only under `cfg(test)` or `test-support` (F085).
#[cfg(any(test, feature = "test-support"))]
pub fn make_test_hemisphere(radius: f64, divisions: usize) -> TriangleMesh {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();

    // Top vertex
    vertices.push(P3::new(0.0, 0.0, radius));

    // Generate rings of vertices from top to equator
    for i in 1..=divisions {
        let phi = std::f64::consts::FRAC_PI_2 * (1.0 - i as f64 / divisions as f64);
        let z = radius * phi.sin();
        let r_ring = radius * phi.cos();

        let n_around = (divisions * 4).max(8);
        for j in 0..n_around {
            let theta = 2.0 * std::f64::consts::PI * j as f64 / n_around as f64;
            vertices.push(P3::new(r_ring * theta.cos(), r_ring * theta.sin(), z));
        }
    }

    let n_around = (divisions * 4).max(8);

    // Top cap: triangles from apex to first ring
    for j in 0..n_around {
        let j_next = (j + 1) % n_around;
        triangles.push([0, (1 + j) as u32, (1 + j_next) as u32]);
    }

    // Strips between rings
    for i in 0..(divisions - 1) {
        let ring_start = 1 + i * n_around;
        let next_ring_start = 1 + (i + 1) * n_around;
        for j in 0..n_around {
            let j_next = (j + 1) % n_around;
            let a = (ring_start + j) as u32;
            let b = (ring_start + j_next) as u32;
            let c = (next_ring_start + j) as u32;
            let d = (next_ring_start + j_next) as u32;
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }

    TriangleMesh::from_raw(vertices, triangles)
}

/// Generate a simple flat square mesh at z=0 for testing.
///
/// **Test door.** Unit tests and the harnesses are the only callers, so it
/// exists only under `cfg(test)` or `test-support` (F085).
#[cfg(any(test, feature = "test-support"))]
pub fn make_test_flat(size: f64) -> TriangleMesh {
    let h = size / 2.0;
    let vertices = vec![
        P3::new(-h, -h, 0.0),
        P3::new(h, -h, 0.0),
        P3::new(h, h, 0.0),
        P3::new(-h, h, 0.0),
    ];
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    TriangleMesh::from_raw(vertices, triangles)
}

impl TriangleMesh {
    /// The unique edges of the triangles, each as its two vertex indices
    /// (lower first), sorted. An edge that two triangles share is one
    /// edge. The viewport wireframe draws them (FOLLOW_UPS §1).
    #[must_use]
    pub fn unique_edges(&self) -> Vec<[u32; 2]> {
        let mut edges: Vec<[u32; 2]> = self
            .triangles
            .iter()
            .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
            .map(|[p, q]| if p <= q { [p, q] } else { [q, p] })
            .collect();
        edges.sort_unstable();
        edges.dedup();
        edges
    }
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    /// The unique edges of a mesh: an edge that two triangles share counts
    /// once. On the terrain fixture every triangle side is one use of one
    /// edge key, and the unique edges are exactly those keys. The test
    /// prints the count (the wireframe line count, FOLLOW_UPS §1).
    #[test]
    #[expect(
        clippy::print_stderr,
        clippy::panic,
        reason = "the test prints the measured line count for the commit; a panic is how a test reports a failure"
    )]
    fn the_unique_edges_count_each_shared_edge_once() {
        let flat = make_test_flat(10.0);
        // Two triangles over a square: four sides and one diagonal.
        assert_eq!(flat.unique_edges().len(), 5);

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/terrain_small.stl");
        let terrain = TriangleMesh::from_stl(&path).unwrap_or_else(|e| panic!("{e:?}"));
        let edges = terrain.unique_edges();
        let mut uses = std::collections::BTreeMap::<[u32; 2], usize>::new();
        for &[a, b, c] in &terrain.triangles {
            for [p, q] in [[a, b], [b, c], [c, a]] {
                *uses
                    .entry(if p <= q { [p, q] } else { [q, p] })
                    .or_default() += 1;
            }
        }
        let boundary = uses.values().filter(|&&n| n == 1).count();
        let shared = uses.values().filter(|&&n| n == 2).count();
        let more = uses.values().filter(|&&n| n > 2).count();
        let triangles = terrain.triangles.len();
        eprintln!(
            "terrain_small.stl: {triangles} triangles, {} unique edges \
             ({boundary} boundary, {shared} shared, {more} used 3 or more times)",
            edges.len()
        );
        // The unique edges are the edge keys of the triangles, and every
        // triangle side is one use of one key.
        assert_eq!(edges.len(), uses.len());
        assert_eq!(edges.len(), boundary + shared + more);
        assert_eq!(uses.values().sum::<usize>(), 3 * triangles);
        assert!(edges.len() < 3 * triangles, "shared edges count once");
        // Measured by this test on 2026-10-29: the wireframe of the
        // terrain draws 60 580 segments (40 342 triangles).
        assert_eq!((triangles, edges.len()), (40_342, 60_580));
    }

    #[test]
    fn test_make_hemisphere() {
        let mesh = make_test_hemisphere(10.0, 4);
        assert!(!mesh.faces.is_empty());
        assert!((mesh.bbox.max.z - 10.0).abs() < 0.01);
    }

    #[test]
    fn test_make_flat() {
        let mesh = make_test_flat(100.0);
        assert_eq!(mesh.faces.len(), 2);
        assert!((mesh.bbox.min.z).abs() < 1e-10);
        assert!((mesh.bbox.max.z).abs() < 1e-10);
    }

    #[test]
    fn test_spatial_index() {
        let mesh = make_test_flat(100.0);
        let idx = SpatialIndex::build(&mesh, 20.0);
        let tris = idx.query(0.0, 0.0, 5.0);
        // Both triangles should be found since they share the center
        assert_eq!(tris.len(), 2);
    }

    #[test]
    fn test_spatial_index_auto_sizing() {
        let mesh = make_test_flat(100.0);
        let idx = SpatialIndex::build_auto(&mesh);
        // Should still find triangles near center
        let tris = idx.query(0.0, 0.0, 5.0);
        assert_eq!(tris.len(), 2, "Auto-sized index should find triangles");
        // Auto-size should produce reasonable cell count (not 1 cell)
        assert!(
            idx.cell_count_x >= 4,
            "Should have multiple X cells, got {}",
            idx.cell_count_x
        );
        assert!(
            idx.cell_count_y >= 4,
            "Should have multiple Y cells, got {}",
            idx.cell_count_y
        );
    }

    #[test]
    fn test_spatial_index_oversized_cell_clamped() {
        // When user passes a cell_size larger than mesh, it should be clamped
        let mesh = make_test_flat(100.0);
        let idx = SpatialIndex::build(&mesh, 10000.0); // way too big
        // Should still have multiple cells due to clamping
        assert!(
            idx.cell_count_x >= 4,
            "Oversized cell should be clamped, got {} X cells",
            idx.cell_count_x
        );
        // And still find triangles
        let tris = idx.query(0.0, 0.0, 5.0);
        assert_eq!(tris.len(), 2);
    }

    // ── Winding consistency tests ─────────────────────────────────────

    #[test]
    fn test_winding_consistent_hemisphere() {
        let mesh = make_test_hemisphere(10.0, 8);
        let report = mesh.check_winding();
        assert_eq!(
            report.inconsistent_edges, 0,
            "Hemisphere should have consistent winding, got {} inconsistent",
            report.inconsistent_edges
        );
        assert!(report.consistent_edges > 0);
    }

    #[test]
    fn test_winding_consistent_flat() {
        let mesh = make_test_flat(50.0);
        let report = mesh.check_winding();
        assert_eq!(
            report.inconsistent_edges, 0,
            "Flat mesh should have consistent winding"
        );
    }

    #[test]
    fn test_winding_detect_flipped() {
        // Create a simple 4-triangle mesh with one triangle flipped
        let vertices = vec![
            P3::new(0.0, 0.0, 0.0),   // 0
            P3::new(10.0, 0.0, 0.0),  // 1
            P3::new(10.0, 10.0, 0.0), // 2
            P3::new(0.0, 10.0, 0.0),  // 3
        ];
        // Normal: [0,1,2] + [0,2,3] — consistent CCW
        // Flipped: [0,1,2] + [0,3,2] — second has opposite winding
        let triangles = vec![
            [0, 1, 2], // CCW
            [0, 3, 2], // CW (flipped!)
        ];
        let mesh = TriangleMesh::from_raw(vertices, triangles);
        let report = mesh.check_winding();
        assert!(
            report.inconsistent_edges > 0,
            "Should detect flipped triangle, got {} inconsistent",
            report.inconsistent_edges
        );
    }

    #[test]
    fn test_fix_winding_corrects_flip() {
        let vertices = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(10.0, 10.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        ];
        let triangles = vec![
            [0, 1, 2], // CCW
            [0, 3, 2], // CW (flipped!)
        ];
        let mut mesh = TriangleMesh::from_raw(vertices, triangles);

        // Verify it's broken
        let before = mesh.check_winding();
        assert!(before.inconsistent_edges > 0);

        // Fix it
        let flipped = mesh.fix_winding();
        assert!(flipped > 0, "Should flip at least one triangle");

        // Verify it's now consistent
        let after = mesh.check_winding();
        assert_eq!(
            after.inconsistent_edges, 0,
            "After fix, should be consistent, got {} inconsistent",
            after.inconsistent_edges
        );
    }

    #[test]
    fn test_fix_winding_normals_updated() {
        let vertices = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(10.0, 10.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        ];
        let triangles = vec![
            [0, 1, 2], // CCW → normal +Z
            [0, 3, 2], // CW → normal -Z (flipped!)
        ];
        let mut mesh = TriangleMesh::from_raw(vertices, triangles);

        // Before fix: normals point opposite directions
        let nz_0_before = mesh.faces[0].normal.z;
        let nz_1_before = mesh.faces[1].normal.z;
        assert!(
            nz_0_before * nz_1_before < 0.0,
            "Before fix, normals should disagree: {:.1} vs {:.1}",
            nz_0_before,
            nz_1_before
        );

        mesh.fix_winding();

        // After fix: all normals should agree in direction
        let nz_0 = mesh.faces[0].normal.z;
        let nz_1 = mesh.faces[1].normal.z;
        assert!(
            nz_0 * nz_1 > 0.0,
            "After fix, normals should agree: {:.1} vs {:.1}",
            nz_0,
            nz_1
        );
    }

    #[test]
    fn test_bbox_correct_after_winding_fix() {
        // Create a mesh with inconsistent winding
        let vertices = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(10.0, 10.0, 5.0),
            P3::new(0.0, 10.0, 0.0),
        ];
        let triangles = vec![
            [0, 1, 2], // CCW
            [0, 3, 2], // CW (flipped!)
        ];
        let mut mesh = TriangleMesh::from_raw(vertices, triangles);

        // Fix winding
        mesh.fix_winding();
        // Recompute bbox as the production code does
        mesh.bbox = BoundingBox3::from_points(mesh.vertices.iter().copied());

        // Verify bbox covers all vertices
        assert!((mesh.bbox.min.x - 0.0).abs() < 1e-10);
        assert!((mesh.bbox.min.y - 0.0).abs() < 1e-10);
        assert!((mesh.bbox.min.z - 0.0).abs() < 1e-10);
        assert!((mesh.bbox.max.x - 10.0).abs() < 1e-10);
        assert!((mesh.bbox.max.y - 10.0).abs() < 1e-10);
        assert!((mesh.bbox.max.z - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_from_raw_invalid_indices_panics() {
        // from_raw does not validate indices (it's for testing).
        // But from_stl_scaled does validate.
        // This test verifies that from_raw with valid indices works.
        let vertices = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(1.0, 0.0, 0.0),
            P3::new(0.0, 1.0, 0.0),
        ];
        let triangles = vec![[0, 1, 2]];
        let mesh = TriangleMesh::from_raw(vertices, triangles);
        assert_eq!(mesh.faces.len(), 1);
    }

    /// A height field over `[x0, x1] x [y0, y1]`.
    fn reach_field(x0: f64, x1: f64, y0: f64, y1: f64, nx: u32, ny: u32) -> TriangleMesh {
        let mut v = Vec::new();
        for j in 0..=ny {
            for i in 0..=nx {
                let x = x0 + (x1 - x0) * f64::from(i) / f64::from(nx);
                let y = y0 + (y1 - y0) * f64::from(j) / f64::from(ny);
                v.push(P3::new(x, y, 3.0 + (x * 0.7).sin() * (y * 0.3).cos()));
            }
        }
        let at = |i: u32, j: u32| j * (nx + 1) + i;
        let mut t = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                t.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                t.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        TriangleMesh::from_raw(v, t)
    }

    /// P4, moved with the box in W1: a point far off the low sides is
    /// excluded without the band query, and a point in the tolerance band
    /// is not.
    #[test]
    fn a_point_far_off_the_low_sides_is_excluded_p4() {
        let mesh = reach_field(6.0, 32.0, 5.0, 22.0, 27, 18);
        let reach = PointReach::of(&mesh);
        assert!(reach.ill.is_empty());
        for (x, y) in [
            (0.0, 0.0),
            (0.0, 10.0),
            (10.0, 0.0),
            (40.0, 30.0),
            (5.99, 10.0),
        ] {
            assert!(reach.excludes(&mesh, x, y), "({x}, {y}) is not excluded");
        }
        assert!(!reach.excludes(&mesh, 6.0 - 1e-12, 10.0));
    }

    /// A needle, a near-collinear sliver and a NaN triangle go to `ill`; an
    /// exactly collinear triangle is left out (it accepts no point).
    #[test]
    fn slivers_and_bad_triangles_go_to_ill_p4() {
        let base = reach_field(2.0, 12.0, 1.0, 9.0, 5, 4);
        let mut v = base.vertices.clone();
        let mut t = base.triangles.clone();
        let n = u32::try_from(v.len()).unwrap_or(u32::MAX);
        v.extend([
            P3::new(2.0, 1.0, 4.0),
            P3::new(2.0 + 1e-9, 9.0, 4.0),
            P3::new(2.0, 9.0, 4.5),
            P3::new(2.0, 1.0, 1.0),
            P3::new(12.0, 1.0 + 1e-13, 1.0),
            P3::new(7.0, 1.0, 1.5),
            P3::new(3.0, 3.0, 2.0),
            P3::new(4.0, 4.0, 2.0),
            P3::new(5.0, 5.0, 2.0),
            P3::new(f64::NAN, 2.0, 2.0),
        ]);
        t.extend([
            [n, n + 1, n + 2],
            [n + 3, n + 4, n + 5],
            [n + 6, n + 7, n + 8],
            [n, n + 9, n + 2],
        ]);
        let mesh = TriangleMesh::from_raw(v, t);
        let first = base.faces.len();
        let reach = PointReach::of(&mesh);
        assert!(reach.ill.contains(&(first + 1)), "the sliver is not ill");
        assert!(
            reach.ill.contains(&(first + 3)),
            "the NaN triangle is not ill"
        );
        assert!(
            !reach.ill.contains(&(first + 2)),
            "the collinear one is ill"
        );
        // The index carries the same box.
        let index = SpatialIndex::build_auto(&mesh);
        assert_eq!(index.point_reach.ill, reach.ill);
    }
}
