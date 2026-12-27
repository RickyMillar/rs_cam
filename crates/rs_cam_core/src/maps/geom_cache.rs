//! Once-per-(model, setup) memo for the three geometry derivations that
//! generation used to redo per toolpath (`PERF_REVIEW.md` G8), plus the
//! flat regions of a mesh (geometry selection P4.7).
//!
//! # What is memoised
//!
//! | Function | Derivation | Cost on the reference 661 k-triangle terrain |
//! |---|---|---|
//! | [`cached_auto_index`] | [`SpatialIndex::build_auto`] | one full grid build |
//! | [`cached_silhouette`] | [`crate::geometry::boundary::model_silhouette`] at the default cell size | one full-mesh rasterisation + marching squares |
//! | [`cached_transform`] | [`SetupTransformInfo::apply_to_mesh`] | a ~111 MB deep copy, ~95 MB of it the re-derived `faces` array |
//! | [`cached_flat_regions`] | [`crate::selection::flat_region_items`] (geometry selection P4.7) | one union per flat plane; built only when a selection names a face |
//!
//! Before this module, `ProjectSession::resolve_generation_inputs` and the
//! GUI worker's `generate_via_core` each ran the first of these inside
//! per-toolpath resolution, so an 8-operation `generate_all` built the index
//! eight times — multiplied again by every fixpoint round.
//!
//! # Why the key is sound
//!
//! The review proposes keying on `Arc::as_ptr`. **A bare pointer is not a
//! sound key**: an `Arc` can be dropped and a fresh allocation can land at the
//! same address, so a later lookup would be answered with the previous mesh's
//! index — the ABA problem, and a live one in a GUI session that loads,
//! unloads and reloads models. A stale spatial index does not fail loudly; it
//! silently mis-answers every downstream query.
//!
//! Each entry therefore holds a [`Weak<TriangleMesh>`](std::sync::Weak) rather than a raw
//! pointer, and that closes the hole exactly:
//!
//! 1. A live `Weak` keeps the `Arc` *allocation* from being freed even after
//!    the last strong reference drops (only the `T` inside it is dropped), so
//!    while an entry exists **no other `Arc` can be handed that address**.
//!    Address collision between a cached entry and a different live mesh is
//!    therefore impossible, not merely unlikely.
//! 2. Lookup upgrades the `Weak` and compares with [`Arc::ptr_eq`]. A hit
//!    proves the cached entry refers to the very object being queried and that
//!    that object is still alive.
//!
//! This is strictly stronger than pairing the pointer with an element count
//! (`DELTA_viz_w2.md`'s mitigation), which narrows the collision window rather
//! than closing it. It costs one atomic increment per lookup and retains only
//! a control block — not the 111 MB of mesh — for a dropped model.
//!
//! # Why identity implies content
//!
//! Keying on object identity is only equivalent to keying on content if a
//! `TriangleMesh` cannot change behind a shared `Arc`. It cannot: the type has
//! no interior mutability, and the workspace contains **no** `Arc::get_mut` or
//! `Arc::make_mut` on an `Arc<TriangleMesh>` (the four `make_mut` sites in the
//! tree are on grids, polygon sets and cut traces). A mutation would need
//! `&mut TriangleMesh`, which an `Arc` does not hand out. Any edit that
//! introduces one must invalidate here — hence
//! `tests/geometry_cache_g8.rs::cached_index_equals_a_fresh_build`, which
//! compares a cached index cell-for-cell against a fresh build.
//!
//! # Invalidation
//!
//! There is no explicit invalidation, and none is needed, because every input
//! to every memoised derivation is in the key:
//!
//! - **Mesh content** — by identity, per the argument above. A re-import, a
//!   `fix_winding`, a units change or any other edit produces a *new*
//!   `TriangleMesh` and therefore a new `Arc`, which misses.
//! - **Cell size** — [`cached_auto_index`] memoises `build_auto` only, whose
//!   cell size is a pure function of the mesh (extent + triangle count). There
//!   is nothing left to vary. Explicit-`cell_size` builds are **not** cached;
//!   callers that pass their own resolution keep calling
//!   [`SpatialIndex::build`] directly. Likewise [`cached_silhouette`] covers
//!   only the `None` (default 0.5 mm) resolution, which is what both
//!   generation call sites request.
//! - **Setup transform** — [`cached_transform`] keys on the source mesh's
//!   identity *and* on every field of [`SetupTransformInfo`], floats compared
//!   by [`f64::to_bits`] so `-0.0` and `NaN` behave as exact bit patterns
//!   rather than by `PartialEq`.
//!
//! # What bounds it
//!
//! [`CAPACITY`] entries, one per distinct source mesh, evicted oldest-first;
//! entries whose mesh has been dropped are swept on every insert, so a closed
//! model's index is released at the next generation rather than held for the
//! life of the process. Each entry holds at most one index, one silhouette,
//! two transformed meshes and one flat-region item set, so the ceiling is a constant multiple of
//! `CAPACITY` — it cannot grow with the number of toolpaths, generations or
//! fixpoint rounds, which is the leak the naive version of this would have.
//!
//! The transformed-mesh slot is deliberately **one deep**: a project that
//! alternates two non-identity setups over one model rebuilds on each switch
//! rather than retaining two ~111 MB copies. Setups are generated
//! setup-major in practice, so the alternation is rare and the memory bound is
//! worth more than the hit rate.
//!
//! The stock-relative copy (Top, 0 degrees: only the stock origin moves the
//! mesh) has its own slot, also one deep. The GUI simulation reads it for the
//! deviation colours on each run, and generation never asks for it
//! (`SetupTransformInfo::needs_transform`). In one slot, a turned setup and
//! the simulation would each evict the copy of the other.
//!
//! # The instrument
//!
//! `stats` returns cumulative build/hit counts per derivation, and every
//! *build* logs one `tracing::debug!` line under target `rs_cam_core::maps::geom_cache`.
//! An 8-operation `generate_all` over one model should print exactly one
//! `geom cache build kind=index` line; a regression that reintroduces
//! per-toolpath rebuilding shows up as eight.

use std::sync::{Arc, Mutex, OnceLock};

use crate::compute::transform::SetupTransformInfo;
use crate::maps::memo::MeshMemo;
use crate::mesh::bvh::MeshBvh;
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::polygon::Polygon2;
use crate::selection::ItemSet;

/// Maximum number of distinct source meshes held at once.
///
/// A project with more models than this still generates correctly — it just
/// rebuilds when it cycles past the capacity. Four covers every shipped
/// fixture (single terrain, plus the project-curve surface-model case) with
/// headroom.
pub const CAPACITY: usize = 4;

/// Bit-exact key for a setup transform. `SetupTransformInfo` carries f64
/// dimensions; comparing them with `==` would make `-0.0 == 0.0` and
/// `NaN != NaN`, neither of which is the identity relation a memo needs.
///
/// The stamp of a holder check (`session::HolderCheckStamp`) names the
/// setup frame with it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TransformKey {
    face_up: crate::compute::transform::FaceUp,
    z_rotation: crate::compute::transform::ZRotation,
    dims: [u64; 6],
}

impl TransformKey {
    pub(crate) fn new(info: &SetupTransformInfo) -> Self {
        Self {
            face_up: info.face_up,
            z_rotation: info.z_rotation,
            dims: [
                info.stock_x.to_bits(),
                info.stock_y.to_bits(),
                info.stock_z.to_bits(),
                info.stock_origin_x.to_bits(),
                info.stock_origin_y.to_bits(),
                info.stock_origin_z.to_bits(),
            ],
        }
    }
}

/// The memoised products of one mesh. They are built independently, so
/// an entry can hold any subset of them.
#[derive(Default)]
struct Entry {
    index: Option<Arc<SpatialIndex>>,
    silhouette: Option<Arc<Vec<Polygon2>>>,
    transformed: Option<(TransformKey, Arc<TriangleMesh>)>,
    /// The same, for the transform that moves the mesh by the stock origin
    /// only.
    stock_relative: Option<(TransformKey, Arc<TriangleMesh>)>,
    /// The flat regions of the mesh as `Face` items, bound to
    /// `SourceRef::ToolpathModel` (geometry selection P4.7).
    flat_regions: Option<Arc<ItemSet>>,
}

/// The table itself is [`crate::maps::memo::MeshMemo`]: `Weak` mesh identity (the
/// module doc above argues why that is not a raw pointer), dead-mesh sweep
/// and oldest-first eviction at [`CAPACITY`]. The key is the mesh alone.
type Table = MeshMemo<(), Entry, CAPACITY>;

fn table() -> &'static Mutex<Table> {
    static TABLE: OnceLock<Mutex<Table>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(Table::new()))
}

/// Cumulative counters for the memo, since process start.
///
/// **Test door** (FLD-04). Only [`stats`] produces it, and only the harness
/// `crates/rs_cam_core/tests/geometry_cache_g8.rs` reads it. No product
/// surface shows these counters, so both sit behind `test-support`.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GeomCacheStats {
    pub index_builds: u64,
    pub index_hits: u64,
    pub silhouette_builds: u64,
    pub silhouette_hits: u64,
    pub transform_builds: u64,
    pub transform_hits: u64,
    pub flat_region_builds: u64,
    pub flat_region_hits: u64,
}

/// This cache's own counters, one pair per memoised product. The mechanism
/// is shared ([`crate::maps::memo::CacheCounters`]); the statics are per cache and,
/// here, per product.
static INDEX: crate::maps::memo::CacheCounters = crate::maps::memo::CacheCounters::new();
static SILHOUETTE: crate::maps::memo::CacheCounters = crate::maps::memo::CacheCounters::new();
static TRANSFORM: crate::maps::memo::CacheCounters = crate::maps::memo::CacheCounters::new();
static FLAT_REGIONS: crate::maps::memo::CacheCounters = crate::maps::memo::CacheCounters::new();

/// Read the counters. This is the measurement instrument for G8: the point of
/// the change is that these `*_builds` stay at one per model across a whole
/// `generate_all` instead of rising with the toolpath count.
///
/// **Test door** (FLD-04). No product path reads it.
#[cfg(feature = "test-support")]
#[must_use]
pub fn stats() -> GeomCacheStats {
    let (index_builds, index_hits) = INDEX.read();
    let (silhouette_builds, silhouette_hits) = SILHOUETTE.read();
    let (transform_builds, transform_hits) = TRANSFORM.read();
    let (flat_region_builds, flat_region_hits) = FLAT_REGIONS.read();
    GeomCacheStats {
        index_builds,
        index_hits,
        silhouette_builds,
        silhouette_hits,
        transform_builds,
        transform_hits,
        flat_region_builds,
        flat_region_hits,
    }
}

/// Zero the counters. For harnesses that want a per-run delta; the cached
/// values themselves are untouched, so this cannot change any result.
///
/// **Test door** (FLD-04/05 tail). The harnesses under
/// `crates/rs_cam_core/tests` are the only callers, so it sits behind
/// `test-support`.
#[cfg(feature = "test-support")]
pub fn reset_stats() {
    for counters in [&INDEX, &SILHOUETTE, &TRANSFORM, &FLAT_REGIONS] {
        counters.reset();
    }
}

/// Number of live entries — the capacity bound's instrument.
///
/// **Test door** (FLD-04/05 tail). The harnesses under
/// `crates/rs_cam_core/tests` are the only callers, so it sits behind
/// `test-support`.
#[cfg(feature = "test-support")]
#[must_use]
pub fn cache_len() -> usize {
    table().lock().map_or(0, |t| t.entry_count())
}

/// Drop every entry. Not needed for correctness — a stale entry is
/// unreachable once its mesh is gone — but lets a test start from a known
/// state.
///
/// **Test door** (FLD-04/05 tail). The harnesses under
/// `crates/rs_cam_core/tests` are the only callers, so it sits behind
/// `test-support`.
#[cfg(feature = "test-support")]
pub fn clear() {
    if let Ok(mut t) = table().lock() {
        t.clear();
    }
}

/// Run `read` against the entry for `mesh`, if there is a live one.
///
/// The lock is held only for the lookup: builders run **outside** it, because
/// a full index build over a 661 k-triangle mesh is not something to serialise
/// other threads behind. Two threads racing the same miss both build, and the
/// second insert wins; the results are equal by construction, so the race
/// costs one redundant build and nothing else.
fn get<T>(mesh: &Arc<TriangleMesh>, read: impl FnOnce(&Entry) -> Option<T>) -> Option<T> {
    table().lock().ok()?.read(mesh, &(), read)
}

/// Insert or update the entry for `mesh` via `write`, evicting as needed.
///
/// The memo sweeps entries whose mesh is gone. That is what keeps a closed
/// model's index (and its transformed copy) from being retained for the life
/// of the process.
fn put(mesh: &Arc<TriangleMesh>, write: impl FnOnce(&mut Entry)) {
    if let Ok(mut table) = table().lock() {
        table.write(mesh, (), Entry::default, write);
    }
}

/// [`SpatialIndex::build_auto`] over `mesh`, built at most once per mesh.
///
/// Returns exactly what a fresh `build_auto` would return — asserted, not
/// assumed, by `tests/geometry_cache_g8.rs`.
#[must_use]
pub fn cached_auto_index(mesh: &Arc<TriangleMesh>) -> Arc<SpatialIndex> {
    if let Some(hit) = get(mesh, |entry| entry.index.clone()) {
        INDEX.record_hit();
        return hit;
    }
    let built = Arc::new(SpatialIndex::build_auto(mesh));
    INDEX.record_build();
    tracing::debug!(
        target: "rs_cam_core::maps::geom_cache",
        kind = "index",
        triangles = mesh.faces.len(),
        cells = built.cell_count(),
        cell_size = built.cell_size(),
        "geom cache build"
    );
    let stored = Arc::clone(&built);
    put(mesh, move |entry| entry.index = Some(stored));
    built
}

/// A shared spatial index that is not built until something asks for it.
///
/// WP11b moved the GUI's generation submit onto the frame loop
/// (`ProjectSession::start`), and the index build over the reference
/// 661 k-triangle terrain is the most expensive step generation makes. A
/// bare [`cached_auto_index`] call inside `start` would therefore pay that
/// build on the frame loop, on the first Generate click for a fresh mesh.
///
/// [`ResolvedGenInputs`](crate::session::ResolvedGenInputs) carries one of
/// these instead. `start` constructs it and builds nothing; the executor,
/// which runs on the worker thread, calls [`force`](Self::force).
///
/// The BUILD is still memoised by [`cached_auto_index`], so the cell here
/// only stops one handle forcing twice. A second handle over the same mesh
/// hits the per-mesh memo and shares the same `Arc<SpatialIndex>`.
///
/// One production caller forces on the frame loop by necessity: a
/// `PlannedTierRegions` boundary walks the tier map inside `start`, and the
/// tier map reads the index.
pub struct LazyIndex {
    mesh: Arc<TriangleMesh>,
    cell: OnceLock<Arc<SpatialIndex>>,
}

impl LazyIndex {
    /// The index over this mesh, built on the first call.
    ///
    /// Two threads racing the first call both run
    /// [`OnceLock::get_or_init`], which serialises them; the loser drops
    /// its answer. Both answers come from the per-mesh memo, so they are
    /// the same object in practice.
    #[must_use]
    pub fn force(&self) -> &Arc<SpatialIndex> {
        self.cell.get_or_init(|| cached_auto_index(&self.mesh))
    }
}

/// A [`LazyIndex`] over `mesh`. Builds nothing.
#[must_use]
pub fn lazy_auto_index(mesh: &Arc<TriangleMesh>) -> Arc<LazyIndex> {
    Arc::new(LazyIndex {
        mesh: Arc::clone(mesh),
        cell: OnceLock::new(),
    })
}

/// [`crate::geometry::boundary::model_silhouette`] at the default resolution, computed
/// at most once per mesh.
#[must_use]
pub fn cached_silhouette(mesh: &Arc<TriangleMesh>) -> Arc<Vec<Polygon2>> {
    if let Some(hit) = get(mesh, |entry| entry.silhouette.clone()) {
        SILHOUETTE.record_hit();
        return hit;
    }
    let built = Arc::new(crate::geometry::boundary::model_silhouette(mesh, None));
    SILHOUETTE.record_build();
    tracing::debug!(
        target: "rs_cam_core::maps::geom_cache",
        kind = "silhouette",
        triangles = mesh.faces.len(),
        polygons = built.len(),
        "geom cache build"
    );
    let stored = Arc::clone(&built);
    put(mesh, move |entry| entry.silhouette = Some(stored));
    built
}

/// The flat regions of `mesh` as `Face` items
/// ([`crate::selection::flat_region_items`]), built at most once per mesh
/// (geometry selection P4.7). The items are bound to
/// `SourceRef::ToolpathModel`; the session binds them to the model.
///
/// This BUILDS on a miss. Call it only where a build is allowed: the
/// generation path (on the worker thread or in the CLI), an explicit
/// `list_model_items { kind: face }`, and the GUI job that fills the cache.
/// A read on the frame loop calls [`peek_flat_regions`].
///
/// A union that breaks a face invariant (a defect, not a mesh property)
/// gives an empty set and a warning, so a pick then reads as lost.
#[must_use]
pub fn cached_flat_regions(mesh: &Arc<TriangleMesh>) -> Arc<ItemSet> {
    if let Some(hit) = get(mesh, |entry| entry.flat_regions.clone()) {
        FLAT_REGIONS.record_hit();
        return hit;
    }
    let built = Arc::new(
        crate::selection::flat_region_items(mesh).unwrap_or_else(|error| {
            tracing::warn!(
                target: "rs_cam_core::maps::geom_cache",
                %error,
                "the flat regions of a mesh broke a face invariant"
            );
            ItemSet::default()
        }),
    );
    FLAT_REGIONS.record_build();
    tracing::debug!(
        target: "rs_cam_core::maps::geom_cache",
        kind = "flat_regions",
        triangles = mesh.triangles.len(),
        faces = built.len(),
        "geom cache build"
    );
    let stored = Arc::clone(&built);
    put(mesh, move |entry| entry.flat_regions = Some(stored));
    built
}

/// The cached flat regions of `mesh`, or `None` when no build has run
/// (geometry selection P4.7). It never builds and counts nothing, so a
/// read on the frame loop (the `selection_status` memo, a hover, a click)
/// costs one lock.
#[must_use]
pub fn peek_flat_regions(mesh: &Arc<TriangleMesh>) -> Option<Arc<ItemSet>> {
    get(mesh, |entry| entry.flat_regions.clone())
}

/// [`SetupTransformInfo::apply_to_mesh`] over `mesh`, computed at most once
/// per (mesh, transform).
///
/// Returning a shared `Arc` is what makes [`cached_auto_index`] hit on a
/// non-identity setup: before this, every toolpath produced a *fresh*
/// transformed mesh, so an identity-keyed index cache would have missed every
/// time however it was keyed.
#[must_use]
pub fn cached_transform(mesh: &Arc<TriangleMesh>, info: &SetupTransformInfo) -> Arc<TriangleMesh> {
    let key = TransformKey::new(info);
    let turned = info.needs_transform();
    if let Some(hit) = get(mesh, |entry| {
        let slot = if turned {
            &entry.transformed
        } else {
            &entry.stock_relative
        };
        slot.as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, m)| Arc::clone(m))
    }) {
        TRANSFORM.record_hit();
        return hit;
    }
    let built = Arc::new(info.apply_to_mesh(mesh));
    TRANSFORM.record_build();
    tracing::debug!(
        target: "rs_cam_core::maps::geom_cache",
        kind = "transform",
        triangles = mesh.faces.len(),
        "geom cache build"
    );
    let stored = Arc::clone(&built);
    put(mesh, move |entry| {
        let slot = if turned {
            &mut entry.transformed
        } else {
            &mut entry.stock_relative
        };
        *slot = Some((key, stored));
    });
    built
}

/// The pick table has no count cap: the dead-mesh sweep bounds it. A cap
/// would thrash, because the shared table also holds the setup-transformed
/// meshes of a generation, and five shown models would evict a BVH that the
/// GUI job then builds again, in a loop (design C §3).
const PICK_CAPACITY: usize = usize::MAX;

/// The pick table: one [`MeshBvh`] per live mesh, apart from the shared
/// [`Table`] so that a BVH never takes a slot of the four-mesh cap.
type PickTable = MeshMemo<(), Arc<MeshBvh>, PICK_CAPACITY>;

fn pick_table() -> &'static Mutex<PickTable> {
    static TABLE: OnceLock<Mutex<PickTable>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(PickTable::new()))
}

/// The build and hit counters of the pick table.
static BVH: crate::maps::memo::CacheCounters = crate::maps::memo::CacheCounters::new();

/// The pick BVH of `mesh` (SEL-2), built at most once per mesh. It BUILDS on
/// a miss, so call it only off the frame loop (the GUI job, a test). The
/// lock covers the lookup and the insert, not the build. `None` only when
/// the mesh has too many triangles for the BVH index (`BvhError`), with a
/// warning.
#[must_use]
pub fn cached_bvh(mesh: &Arc<TriangleMesh>) -> Option<Arc<MeshBvh>> {
    if let Some(hit) = pick_table().lock().ok().and_then(|t| t.get(mesh, &())) {
        BVH.record_hit();
        return Some(hit);
    }
    let built = match MeshBvh::build(mesh) {
        Ok(bvh) => Arc::new(bvh),
        Err(error) => {
            tracing::warn!(
                target: "rs_cam_core::maps::geom_cache",
                %error,
                "the pick BVH was not built; a ray pick on this mesh stays brute force"
            );
            return None;
        }
    };
    BVH.record_build();
    tracing::debug!(
        target: "rs_cam_core::maps::geom_cache",
        kind = "bvh",
        triangles = mesh.faces.len(),
        nodes = built.node_count(),
        heap_bytes = built.heap_bytes(),
        "geom cache build"
    );
    if let Ok(mut table) = pick_table().lock() {
        table.put(mesh, (), Arc::clone(&built));
    }
    Some(built)
}

/// The cached pick BVH of `mesh`, or `None`. It never builds and counts
/// nothing, so the frame loop may call it: one lock. A miss also sweeps the
/// entries of dead meshes, because the pick table has no count cap and the
/// memo sweeps only on a write.
#[must_use]
pub fn peek_bvh(mesh: &Arc<TriangleMesh>) -> Option<Arc<MeshBvh>> {
    let mut table = pick_table().lock().ok()?;
    let hit = table.get(mesh, &());
    if hit.is_none() {
        table.sweep();
    }
    hit
}

/// The pick-table counters as `(builds, hits)`.
///
/// **Test door** (FLD-04). No product path reads it.
#[cfg(feature = "test-support")]
#[must_use]
pub fn bvh_stats() -> (u64, u64) {
    BVH.read()
}

/// Number of live entries of the pick table.
///
/// **Test door** (FLD-04/05 tail). The harnesses under
/// `crates/rs_cam_core/tests` are the only callers, so it sits behind
/// `test-support`.
#[cfg(feature = "test-support")]
#[must_use]
pub fn bvh_cache_len() -> usize {
    pick_table().lock().map_or(0, |t| t.entry_count())
}

/// Drop every entry of the pick table, so a test starts from a known state.
///
/// **Test door** (FLD-04/05 tail). The harnesses under
/// `crates/rs_cam_core/tests` are the only callers, so it sits behind
/// `test-support`.
#[cfg(feature = "test-support")]
pub fn clear_bvh() {
    if let Ok(mut t) = pick_table().lock() {
        t.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{make_test_flat, make_test_hemisphere};

    /// The cache is one process-global table, and libtest runs this module's
    /// tests in PARALLEL — `a_dropped_mesh_releases_its_entry` clears it and
    /// counts entries while its siblings insert. The race was latent until
    /// 2026-08-27, when new unrelated lib tests shifted the schedule enough
    /// to interleave them. Same serialization device as
    /// `tier_map_cache::tests` / `tests/geometry_cache_g8.rs`.
    fn cache_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[test]
    fn second_lookup_reuses_the_same_allocation() {
        let _guard = cache_test_lock();
        let mesh = Arc::new(make_test_hemisphere(20.0, 10));
        let a = cached_auto_index(&mesh);
        let b = cached_auto_index(&mesh);
        assert!(Arc::ptr_eq(&a, &b));
    }

    #[test]
    fn distinct_meshes_get_distinct_indexes() {
        let _guard = cache_test_lock();
        let a = Arc::new(make_test_hemisphere(20.0, 10));
        let b = Arc::new(make_test_flat(40.0));
        let ia = cached_auto_index(&a);
        let ib = cached_auto_index(&b);
        assert!(!Arc::ptr_eq(&ia, &ib));
        assert_eq!(ia.total_triangles(), a.faces.len());
        assert_eq!(ib.total_triangles(), b.faces.len());
    }

    /// Reads two test doors (`clear`, `cache_len`), so it needs the feature
    /// those doors sit behind (FLD-04/05 tail).
    #[cfg(feature = "test-support")]
    #[test]
    fn a_dropped_mesh_releases_its_entry() {
        let _guard = cache_test_lock();
        clear();
        {
            let m = Arc::new(make_test_hemisphere(20.0, 8));
            let _ = cached_auto_index(&m);
            assert_eq!(cache_len(), 1);
        }
        // The sweep runs on insert, so provoke one with a second mesh.
        let other = Arc::new(make_test_flat(10.0));
        let _ = cached_auto_index(&other);
        assert_eq!(
            cache_len(),
            1,
            "the dropped mesh's entry should have been swept, not accumulated"
        );
    }

    /// A dropped mesh leaves the pick table at the next peek miss: the
    /// table has no count cap, so the sweep is its only bound.
    #[cfg(feature = "test-support")]
    #[test]
    fn a_dropped_mesh_leaves_the_pick_table_at_a_peek_miss() {
        let _guard = cache_test_lock();
        clear_bvh();
        let other = Arc::new(make_test_flat(10.0));
        {
            let m = Arc::new(make_test_hemisphere(20.0, 8));
            assert!(cached_bvh(&m).is_some());
            assert!(peek_bvh(&m).is_some(), "a peek on the built mesh hits");
            assert_eq!(bvh_cache_len(), 1);
        }
        assert_eq!(bvh_cache_len(), 1, "no write ran, so no sweep ran yet");
        assert!(peek_bvh(&other).is_none(), "the other mesh has no BVH");
        assert_eq!(bvh_cache_len(), 0, "the peek miss swept the dead entry");
    }

    /// A pick BVH never takes a slot of the shared four-mesh table. Other
    /// lib tests write the shared table without the lock, so the check reads
    /// the entries of these meshes, not the table length.
    #[cfg(feature = "test-support")]
    #[test]
    fn a_pick_bvh_never_enters_the_shared_table() {
        let _guard = cache_test_lock();
        clear_bvh();
        let meshes: Vec<Arc<TriangleMesh>> = (0..CAPACITY + 2)
            .map(|k| Arc::new(make_test_hemisphere(10.0 + k as f64, 4)))
            .collect();
        for m in &meshes {
            assert!(cached_bvh(m).is_some());
        }
        let in_shared = |m: &Arc<TriangleMesh>| get(m, |_| Some(())).is_some();
        assert!(
            !meshes.iter().any(in_shared),
            "a BVH build wrote the shared table"
        );
        assert_eq!(
            bvh_cache_len(),
            meshes.len(),
            "the pick table has no count cap"
        );
        assert!(meshes.iter().all(|m| peek_bvh(m).is_some()));
        for m in meshes.iter().take(1) {
            let _ = cached_auto_index(m);
            assert!(in_shared(m), "the index build did write the shared table");
        }
        assert_eq!(
            bvh_cache_len(),
            meshes.len(),
            "the shared table leaves the pick table alone"
        );
    }

    #[test]
    fn transform_key_distinguishes_rotations() {
        use crate::compute::transform::{FaceUp, ZRotation};
        let mesh = Arc::new(make_test_flat(20.0));
        let base = SetupTransformInfo {
            face_up: FaceUp::Top,
            z_rotation: ZRotation::Deg0,
            stock_x: 100.0,
            stock_y: 80.0,
            stock_z: 20.0,
            stock_origin_x: 0.0,
            stock_origin_y: 0.0,
            stock_origin_z: 0.0,
        };
        let rotated = SetupTransformInfo {
            z_rotation: ZRotation::Deg90,
            ..base
        };
        let a = cached_transform(&mesh, &base);
        let b = cached_transform(&mesh, &rotated);
        assert!(!Arc::ptr_eq(&a, &b), "a rotation change must miss");
        // And re-asking for the rotated one hits.
        assert!(Arc::ptr_eq(&b, &cached_transform(&mesh, &rotated)));
    }

    /// Row 46: the simulation asks for the stock-relative copy on each run,
    /// and generation asks for the copy of a turned setup. Neither asks the
    /// other to build again.
    #[test]
    fn a_turned_setup_keeps_the_stock_relative_copy_g_devframe() {
        use crate::compute::transform::{FaceUp, ZRotation};
        let mesh = Arc::new(make_test_flat(20.0));
        let moved = SetupTransformInfo {
            face_up: FaceUp::Top,
            z_rotation: ZRotation::Deg0,
            stock_x: 100.0,
            stock_y: 80.0,
            stock_z: 20.0,
            stock_origin_x: 5.0,
            stock_origin_y: -4.0,
            stock_origin_z: 3.0,
        };
        let turned = SetupTransformInfo {
            z_rotation: ZRotation::Deg90,
            ..moved
        };
        let a = cached_transform(&mesh, &moved);
        let b = cached_transform(&mesh, &turned);
        assert!(Arc::ptr_eq(&a, &cached_transform(&mesh, &moved)));
        assert!(Arc::ptr_eq(&b, &cached_transform(&mesh, &turned)));
        let (before, after) = (mesh.bbox.min, a.bbox.min);
        assert_eq!(after - before, crate::geo::V3::new(-5.0, 4.0, -3.0));
        // Another origin is another copy.
        let other = SetupTransformInfo {
            stock_origin_x: 6.0,
            ..moved
        };
        assert!(!Arc::ptr_eq(&a, &cached_transform(&mesh, &other)));
    }

    #[test]
    fn transform_key_distinguishes_negative_zero_origin() {
        use crate::compute::transform::{FaceUp, ZRotation};
        let pos = SetupTransformInfo {
            face_up: FaceUp::Top,
            z_rotation: ZRotation::Deg0,
            stock_x: 10.0,
            stock_y: 10.0,
            stock_z: 10.0,
            stock_origin_x: 0.0,
            stock_origin_y: 0.0,
            stock_origin_z: 0.0,
        };
        let neg = SetupTransformInfo {
            stock_origin_x: -0.0,
            ..pos
        };
        assert_ne!(
            TransformKey::new(&pos).dims,
            TransformKey::new(&neg).dims,
            "bit comparison must separate -0.0 from 0.0"
        );
    }
}
