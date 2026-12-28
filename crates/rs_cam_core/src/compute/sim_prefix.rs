//! S5 — prefix memoization for the `generate_all` fixpoint ladder
//! (`PERF_REVIEW.md` S5).
//!
//! # The finding
//!
//! `generate_all(fixpoint: true)` runs a simulation between generate rounds so
//! that `StockSource::FromRemainingStock` operations can see the stock the ops
//! ahead of them left. Every one of those simulations starts from a fresh
//! dexel grid and replays the **whole** project, so a chain of `k` rest ops
//! costs `O(k²)` op-simulations even though toolpaths `1..j-1` are
//! byte-identical between rounds.
//!
//! On the reference wanaka200 workload (`BASELINES.md` 0C) the ladder is 3
//! rounds / 2 simulations at 0.4 mm, and a standalone `run_simulation` at that
//! resolution is 84 s — so the second round re-does most of a minute and a half
//! of stamping, marching cubes and checkpoint cloning that it already has the
//! answer to.
//!
//! # What is memoized
//!
//! One snapshot of every loop-carried accumulator in
//! [`crate::compute::simulate::run_simulation_with_phase`], taken immediately
//! after the request's **last** toolpath entry has carved and *before* that
//! group's end-of-group work (composite mesh, tail phantom snapshot). The
//! next simulation whose group/entry sequence starts with the recorded one
//! restores that state verbatim and continues from the first new entry.
//!
//! Resume is **bit-identical by construction, not by argument**: nothing is
//! recomputed or approximated. The restored accumulators are the exact values
//! the previous run produced, and the per-entry code path that runs afterwards
//! is unchanged. The only thing the cache decides is *whether* the earlier
//! entries run again.
//!
//! The one place that needed explicit care is
//! [`crate::compute::simulate::SimGroupEntry::phantom_prior_stock`], which
//! moves between rounds and therefore must **not** be restored — see
//! "Phantom prior stock" below.
//!
//! # Why the key is sound
//!
//! The key is the closure of every input the memoized prefix depends on:
//!
//! | Input | How it is keyed |
//! |---|---|
//! | stock bbox, `stock_top_z`, resolution | `f64::to_bits`, in the global scalar |
//! | `spindle_rpm`, `rapid_feed_mm_min` | global scalar |
//! | the admitted display stride (`Admission`; the snapshot holds meshes built at it) | global scalar |
//! | `reads` (mesh on request) | `SimReadsKind`, global scalar: a `Batch` snapshot holds no composite mesh |
//! | the deviation models of `SimReads::Viewer` | content of each, in order; the keys of the snapshot are the first models of the request (row 48): counts and an FNV-1a digest of the vertex bits, the triangle indices, the face count and the `bbox` bits, with a `Weak` identity fast path (P1, `MeshKey`; it drives both deviation passes) |
//! | group order + count | position in the key vector |
//! | per-group `local_stock_bbox`, `local_to_global`, `direction` | group scalar, floats by bits |
//! | per-group `stock_changes` (S2): setup id, change id, effect digest, source kinds | group scalar |
//! | per-group stock-change model geometry (S2) | `Weak` identity of each source `Arc` |
//! | per-entry toolpath geometry, spans, move intents | `Weak<AnnotatedToolpath>` identity |
//! | per-entry semantic trace | `Weak<ToolpathSemanticTrace>` identity |
//! | per-entry analytic drill op | `Weak<DrillOp>` identity |
//! | per-entry cutter shape + assembly | [`hash_tool`] — parametric *and* probed |
//! | per-entry id, name, tool summary, flute count, rpm override, flags, op-config hash | entry scalar |
//! | `phantom_prior_stock` | deliberately **excluded**; re-derived (below) |
//! | `kinematics` | deliberately **excluded**; consumed only after the loop, by `apply_kinematics_cycle_time` |
//! | `TriDexelStock::stamp_dispatch` | deliberately **excluded**; a process constant — see below |
//!
//! ## The stamp dispatch is excluded, and that is a precondition, not a proof
//!
//! Since SIM w5b the dispatch shape **changes what a carve produces**:
//! `StampDispatch::Swept` (what `Auto` now resolves to) reports a different
//! `removed_volume_est_mm3`, air-cut fraction and axial DOC than
//! `WholeToolpath` does, and leaves a slightly different grid. A prefix carved
//! under one shape and resumed under another would be exactly the key-closure
//! defect this module exists to avoid.
//!
//! It cannot happen, for two reasons that are worth stating separately because
//! either one changing re-opens the question:
//!
//! 1. **The mode is a process constant.** `TriDexelStock::from_bounds` — the
//!    only constructor, and the one every simulation path goes through —
//!    stamps `StampDispatch::default()`, which resolves an `RS_CAM_STAMP_DISPATCH`
//!    read held in a `OnceLock`. No production code assigns `stamp_dispatch`;
//!    only benches and the S1/S3 sentries do, and they build their own stocks.
//!    So within one process every carve used the same kernel.
//! 2. **The cache is in-process and single-slot.** There is no on-disk form and
//!    no cross-process form, so a snapshot cannot reach a run with a different
//!    environment. `take_match` also removes on lookup, hit or miss.
//!
//! Note that `Clone` **preserves** `stamp_dispatch`, so a restored snapshot
//! carries the mode it was carved under rather than re-deriving it. Under (1)
//! that is a no-op. If a `SimulationRequest`-level or per-toolpath dispatch
//! setting is ever added, (1) fails and this row must move into the key —
//! `tests/sim_prefix_memo_s5.rs::prefix_key_may_omit_stamp_dispatch_only_while_it_is_a_process_constant`
//! pins the precondition so that lands as a red test rather than as a wrong
//! resumed metric.
//!
//! **Pointer keys are `Weak`, never bare pointers.** A bare `Arc::as_ptr` key
//! is ABA-unsound — an `Arc` can be dropped and a fresh allocation can land at
//! the same address (`geom_cache.rs` module doc; `DELTA_gen_w4.md` G8
//! correction, where address reuse was *observed* on this machine). A live
//! `Weak` keeps the allocation reserved, so no other `Arc` can be handed that
//! address while the entry exists, and lookup upgrades and compares with
//! `Arc::ptr_eq`.
//!
//! Identity implies content for all three pointer-keyed types for the same
//! reason it does in `geom_cache`: none has interior mutability, and an edit
//! would need `&mut T`, which an `Arc` does not hand out. A regenerated
//! toolpath produces a *new* `Arc<AnnotatedToolpath>`, which misses.
//!
//! ## The reference model mesh is keyed by content (P1)
//!
//! Before mesh on request, `ProjectSession::run_simulation_memoized` built
//! a new translated mesh `Arc` for each request, and the request dropped at
//! the end of the run. A `Weak` identity key therefore never hit on a
//! project with a mesh model (`planning/sim_perf_2026-12-09/P0_REPORT.md`).
//! The session door is `SimReads::Batch` now and holds no model; the GUI
//! lane (`SimReads::Viewer`) still keys its deviation models here. `MeshKey` holds the
//! vertex count, the triangle count and an FNV-1a digest of the vertex
//! bits, the triangle indices, the face count and the `bbox` bits. The
//! simulation reads `faces` and `bbox`; both are functions of the vertices
//! and the indices (`P1_REPORT.md`). The `Weak` stays as a fast path: when
//! it upgrades to the request `Arc` (the GUI builder keeps the model
//! `Arc`), the content is the same and no digest runs. A lookup digests the
//! request mesh at most once, and [`SimPrefixCache::store`] reuses that
//! value for the same `Arc`.
//!
//! ## The tool is the one input with no stable identity
//!
//! `SimToolpathEntry::tool` is an `Arc<ToolDefinition>` rebuilt from the
//! session's `Tool` on every request, so the pointer is fresh every time and
//! pins nothing — CMP-19 made it an `Arc` so the GUI's viewport playback can
//! share the one cutter, not to give the key an identity. Its
//! `cutter: Box<dyn MillingCutter>` is not `Serialize` and the trait carries no
//! `Any` bound (the same wall `DELTA_gen_w4.md` hit when it declined full
//! devirtualization), so the key is built from the trait's own observable
//! surface instead — see [`hash_tool`] for exactly what, and
//! `tests/sim_prefix_memo_s5.rs::tool_key_separates_every_shipped_shape` for
//! the net that keeps it honest.
//!
//! The provenance `tool_hashes` that `simulate.rs::build_simulation_provenance`
//! once wrote would **not** have been a sound key: it hashed diameter, length,
//! shank, stickout and flute count and carried **no cutter shape at all**, so a
//! Ø6 flat and a Ø6 ball of the same length hashed equal. It had no reader, and
//! F101 deleted it.
//!
//! # Phantom prior stock
//!
//! `phantom_prior_stock` records the one position at which a *not yet
//! generated* `FromRemainingStock` op gets a `prior_stocks` snapshot. It moves
//! down the group on every fixpoint round — which is precisely the thing that
//! changes between the runs this cache is built to connect — so putting it in
//! the key would make the cache never hit.
//!
//! Instead the snapshot stores `prior_stocks` **restricted to the ids of the
//! entries actually replayed**, and the phantom entry is re-derived from the
//! *current* request after restore. Two cases:
//!
//! * `pk < replayed` — the phantom shares its `Arc` with
//!   `prior_stocks[toolpaths[pk].id]`, exactly as the live path does
//!   (`simulate.rs`, F.4 `Arc::clone(&pre_carve_stock)`), so it is recovered
//!   from the restored map.
//! * `pk >= replayed` — the position has not been reached yet and the normal
//!   loop inserts it.
//!
//! The one case that cannot be recovered is `pk == toolpaths.len()` on a group
//! *strictly before* the resume group: that snapshot is the group's fully
//! carved stock, which the run drops when it moves to the next group. The cache
//! **refuses** rather than approximating it. It cannot arise in the shape this
//! optimisation targets (a single-setup project resumes inside its only group),
//! and a missed hit is a lost optimisation, not a wrong answer.
//!
//! # What bounds the memory
//!
//! * **At most one snapshot.** There is no table and no eviction ordering to
//!   get wrong.
//! * **Lookup takes.** `take_match` removes the snapshot whether it hits or
//!   misses, so a stale one is freed at the next simulation rather than held.
//!   A caller that wants the memo to persist across rounds re-stores at the end
//!   of the run; an ordinary user simulation does not, so the cache is empty
//!   again afterwards.
//! * **Checkpoints are `Arc`-shared with the result** they came from
//!   (`SimulationResult::checkpoints` is `Vec<Arc<SimCheckpointMesh>>`). Those
//!   are the heavy items — a full grid clone per toolpath — and the snapshot
//!   adds a refcount, not a copy, while the result lives.
//! * **A hard size ceiling.** [`SimPrefixCache::max_bytes`] (default
//!   `DEFAULT_MAX_BYTES`) is checked against the bytes the snapshot keeps
//!   alive (`SnapshotBytes`): what it owns, plus each grid behind a shared
//!   `Arc` at full cost, once per allocation (R1 stage 2: an edit drops the
//!   result, and the memo then is the only owner). Over it, the snapshot is
//!   dropped and `size_refusals` ticks.
//! * **Explicit `clear()`** for the owner to drop it at a known point (the GUI
//!   calls it when the fixpoint ladder settles).
//!
//! The residual copies are the prefix's `cut_samples` (the dominant one), the
//! group dexel grid, and the composite mesh (item A removed the global
//! playback grid). See
//! `DELTA_sim_w3.md` for measured figures.
//!
//! # The instrument
//!
//! [`SimPrefixCache::stats`] counts lookups, hits, reused entries, stored
//! snapshots and both refusal reasons. **A memoization that never fires is a
//! silent no-op** — the S2 lesson from `DELTA_sim_w2.md` §2e, where a stale mip
//! was sound, fired zero times and left the whole suite green. The sentries in
//! `tests/sim_prefix_memo_s5.rs` assert `hits > 0` and `entries_reused > 0`
//! wherever a hit is expected, so an inert cache fails red.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Weak};

use crate::compute::simulate::{
    SimBoundary, SimCheckpointMesh, SimGroupEntry, SimReadsKind, SimToolpathEntry,
    SimulationRequest,
};
use crate::compute::stock_change::StockChangeSource;
use crate::dexel_stock::TriDexelStock;
use crate::ids::ToolpathId;
use crate::mesh::TriangleMesh;
use crate::ops::drill_op::DrillOp;
use crate::stock::collision::RapidCollision;
use crate::stock::simulation_cut::SimulationCutSample;
use crate::stock::stock_mesh::StockMesh;
use crate::tool::{EngagementMode, MillingCutter, ToolDefinition};
use crate::trace::semantic_trace::ToolpathSemanticTrace;
use crate::trace::toolpath_spans::AnnotatedToolpath;

/// Default ceiling on what one snapshot may own, in bytes.
///
/// Sized so a wanaka-scale project (600 k cut samples, ~250 k-cell grids)
/// fits with headroom while a pathological one is refused rather than
/// doubling the process's footprint. R1 stage 2: the grids behind the
/// `Arc`s that the snapshot shares with the result count at full cost, once
/// per allocation, because the memo keeps them alive after the result goes.
pub(crate) const DEFAULT_MAX_BYTES: usize = 1_500_000_000;

/// How many points the tool key probes the radial profile at.
const PROFILE_PROBES: usize = 64;

// ── Stats ───────────────────────────────────────────────────────────────

/// Cumulative counters for one [`SimPrefixCache`].
///
/// `hits` and `entries_reused` are the non-vacuity instrument: a memo that
/// never hits is indistinguishable from no memo at all except in the numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimPrefixStats {
    /// Simulations that consulted the cache.
    pub lookups: u64,
    /// Lookups that found a usable prefix.
    pub hits: u64,
    /// Total toolpath entries skipped across all hits.
    pub entries_reused: u64,
    /// Snapshots accepted into the cache.
    pub snapshots_stored: u64,
    /// Snapshots dropped because they exceeded [`SimPrefixCache::max_bytes`].
    pub size_refusals: u64,
    /// Lookups refused because a group before the resume point carried a
    /// tail-position phantom snapshot (see the module doc).
    pub phantom_refusals: u64,
    /// Estimated bytes that the held snapshot keeps alive: what it owns
    /// plus the grids behind its shared `Arc`s (R1 stage 2).
    pub held_bytes: usize,
}

// ── Keys ────────────────────────────────────────────────────────────────

/// Identity key for one simulated toolpath entry.
struct EntryKey {
    scalar: u64,
    annotated: Weak<AnnotatedToolpath>,
    semantic_trace: Option<Weak<ToolpathSemanticTrace>>,
    drill_op: Option<Weak<DrillOp>>,
}

fn weak_matches<T>(stored: Option<&Weak<T>>, live: Option<&Arc<T>>) -> bool {
    match (stored, live) {
        (None, None) => true,
        (Some(w), Some(a)) => w.upgrade().is_some_and(|up| Arc::ptr_eq(&up, a)),
        _ => false,
    }
}

impl EntryKey {
    fn new(entry: &SimToolpathEntry) -> Self {
        Self {
            scalar: hash_entry_scalar(entry),
            annotated: Arc::downgrade(&entry.annotated),
            semantic_trace: entry.semantic_trace.as_ref().map(Arc::downgrade),
            drill_op: entry.drill_op.as_ref().map(Arc::downgrade),
        }
    }

    /// `Ok` when `entry` reproduces this key. The error names the first
    /// field that differs, in the check order (P0: the miss log).
    fn matches(&self, entry: &SimToolpathEntry) -> Result<(), EntryMiss> {
        if self.scalar != hash_entry_scalar(entry) {
            return Err(EntryMiss::Scalar);
        }
        if !weak_matches(Some(&self.annotated), Some(&entry.annotated)) {
            return Err(EntryMiss::Annotated);
        }
        if !weak_matches(self.semantic_trace.as_ref(), entry.semantic_trace.as_ref()) {
            return Err(EntryMiss::SemanticTrace);
        }
        if !weak_matches(self.drill_op.as_ref(), entry.drill_op.as_ref()) {
            return Err(EntryMiss::DrillOp);
        }
        Ok(())
    }
}

/// The first field of an [`EntryKey`] that a request entry does not
/// reproduce. Only the miss log reads it (P0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryMiss {
    /// `hash_entry_scalar` differs.
    Scalar,
    /// The `Weak<AnnotatedToolpath>` does not upgrade to the request `Arc`.
    Annotated,
    /// The semantic trace identity differs.
    SemanticTrace,
    /// The drill op identity differs.
    DrillOp,
}

/// The first check of a [`GroupKey`] that a request group fails. Only the
/// miss log reads it (P0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupMiss {
    /// `hash_group_scalar` differs.
    Scalar,
    /// The entry count does not fit: equal for an `exact` key, else the
    /// request holds at least `key` entries.
    Count {
        key: usize,
        request: usize,
        exact: bool,
    },
    /// The stock-change source count or a source identity differs.
    StockChangeSources,
    /// Entry `entry` of the group misses.
    Entry { entry: usize, miss: EntryMiss },
}

/// The content of a model mesh, as the prefix key holds it (P1).
///
/// The digest is FNV-1a ([`digest::Fnv1a`]) over, in order: the bits of
/// each vertex coordinate, each triangle index, the face count and the
/// bits of the six `bbox` values. Equal meshes give equal values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MeshContent {
    vertex_count: usize,
    triangle_count: usize,
    digest: u64,
}

impl MeshContent {
    fn of(mesh: &TriangleMesh) -> Self {
        // No `..`: a new field of `TriangleMesh` stops this build until a
        // person decides whether the key reads it (CMP-22). `faces` holds
        // `Triangle::new` of the vertices of each triangle, and every
        // constructor in `mesh.rs` writes it from `vertices` and
        // `triangles`. So the face content is a function of the digest
        // input, and only its count goes in (`P1_REPORT.md` has the proof).
        let TriangleMesh {
            vertices,
            triangles,
            faces,
            bbox,
        } = mesh;
        let mut hasher = digest::Fnv1a::new();
        for vertex in vertices {
            hash_f64_bits(&mut hasher, vertex.x);
            hash_f64_bits(&mut hasher, vertex.y);
            hash_f64_bits(&mut hasher, vertex.z);
        }
        for triangle in triangles {
            for index in triangle {
                hasher.write_u64(u64::from(*index));
            }
        }
        hasher.write_u64(faces.len() as u64);
        for value in [
            bbox.min.x, bbox.min.y, bbox.min.z, bbox.max.x, bbox.max.y, bbox.max.z,
        ] {
            hash_f64_bits(&mut hasher, value);
        }
        Self {
            vertex_count: vertices.len(),
            triangle_count: triangles.len(),
            digest: hasher.finish(),
        }
    }
}

/// The key of the reference model mesh (P1).
///
/// The content decides. The `Weak` is only a fast path: when it upgrades to
/// the request `Arc`, the content is the same, because a `TriangleMesh`
/// behind an `Arc` cannot change. The session door builds a new translated
/// `Arc` for each request, so there the content compare decides.
struct MeshKey {
    source: Weak<TriangleMesh>,
    content: MeshContent,
}

impl MeshKey {
    fn new(mesh: &Arc<TriangleMesh>) -> Self {
        Self {
            source: Arc::downgrade(mesh),
            content: MeshContent::of(mesh),
        }
    }

    /// True when the key was made from this `Arc`.
    fn is_of(&self, mesh: &Arc<TriangleMesh>) -> bool {
        self.source
            .upgrade()
            .is_some_and(|up| Arc::ptr_eq(&up, mesh))
    }
}

/// Why the request mesh does not match the stored mesh key. Only the miss
/// log reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MeshMiss {
    /// The snapshot has more meshes than the request.
    StoredOnly,
    /// The request has a mesh and the snapshot has none.
    RequestOnly,
    /// The vertex count or the triangle count differs. The digest is not
    /// computed.
    Counts,
    /// The counts are equal and the digests differ.
    Digest,
}

/// Compare the stored mesh keys with the request meshes.
///
/// The stored keys must be the first meshes of the request, in order (row
/// 48). A run lists its models in the order of first use, so a longer run
/// that cuts one more model still resumes: the state of a snapshot holds no
/// deviation, and the run computes the deviations from its own request.
///
/// The second value holds the key of each request mesh that this call
/// knows, so that [`SimPrefixCache::store`] does not digest it again.
fn match_meshes(
    stored: &[MeshKey],
    live: &[Arc<TriangleMesh>],
) -> (Result<(), MeshMiss>, Vec<MeshKey>) {
    let mut known = Vec::new();
    if stored.len() > live.len() {
        return (Err(MeshMiss::StoredOnly), known);
    }
    if stored.is_empty() && !live.is_empty() {
        return (Err(MeshMiss::RequestOnly), known);
    }
    for (key, mesh) in stored.iter().zip(live) {
        if key.is_of(mesh) {
            known.push(MeshKey {
                source: Arc::downgrade(mesh),
                content: key.content,
            });
            continue;
        }
        if key.content.vertex_count != mesh.vertices.len()
            || key.content.triangle_count != mesh.triangles.len()
        {
            return (Err(MeshMiss::Counts), known);
        }
        let request = MeshKey::new(mesh);
        let same = request.content == key.content;
        known.push(request);
        if !same {
            return (Err(MeshMiss::Digest), known);
        }
    }
    (Ok(()), known)
}

/// The identity of one model source a group's stock change reads (S2).
///
/// The source `Arc` is the one the session holds, so a model refresh swaps
/// it and the key misses. (The reference model mesh has a content key since
/// P1; this key stays an identity key.)
pub(crate) enum StockChangeSourceKey {
    Mesh(Weak<crate::mesh::TriangleMesh>),
    Outlines(Weak<Vec<crate::polygon::Polygon2>>),
    Missing,
}

impl StockChangeSourceKey {
    pub(crate) fn new(source: &StockChangeSource) -> Self {
        match source {
            StockChangeSource::Mesh(mesh) => Self::Mesh(Arc::downgrade(mesh)),
            StockChangeSource::Outlines(polys) => Self::Outlines(Arc::downgrade(polys)),
            StockChangeSource::Missing(_) => Self::Missing,
        }
    }

    pub(crate) fn matches(&self, source: &StockChangeSource) -> bool {
        match (self, source) {
            (Self::Mesh(w), StockChangeSource::Mesh(a)) => weak_matches(Some(w), Some(a)),
            (Self::Outlines(w), StockChangeSource::Outlines(a)) => weak_matches(Some(w), Some(a)),
            // The model id is in the group scalar.
            (Self::Missing, StockChangeSource::Missing(_)) => true,
            _ => false,
        }
    }
}

/// Every stock-change source of one group, in change order, then source
/// order.
fn stock_change_sources(group: &SimGroupEntry) -> impl Iterator<Item = &StockChangeSource> {
    group.stock_changes.iter().flat_map(|c| c.sources.iter())
}

/// Identity key for one simulated setup group.
struct GroupKey {
    scalar: u64,
    entries: Vec<EntryKey>,
    /// S2: the model geometry each stock change of the group reads. A group
    /// applies its stock changes before its first entry, so a source that
    /// moved invalidates every prefix of the group.
    stock_change_sources: Vec<StockChangeSourceKey>,
    /// `true` for a group the snapshot replayed in FULL — its end-of-group
    /// work (the composite-mesh append) is baked into the
    /// restored state, so it must match on the exact entry count, not merely
    /// on a prefix.
    ///
    /// Getting this wrong is not cosmetic. With a `>=` test on a complete
    /// group, a project that *gained* a toolpath in an earlier setup would
    /// resume past it: the group's composited mesh and deviations came from a
    /// stock the new op never carved, and the op would simply never be
    /// simulated. The degenerate form is worse still — an empty group keys as
    /// zero entries and would then match a group that has since grown any
    /// number of them.
    exact: bool,
}

impl GroupKey {
    /// Key covering `entry_count` leading entries of `group`. `exact` marks a
    /// fully replayed group (see the field doc).
    fn new(group: &SimGroupEntry, entry_count: usize, exact: bool) -> Self {
        Self {
            scalar: hash_group_scalar(group),
            entries: group
                .toolpaths
                .iter()
                .take(entry_count)
                .map(EntryKey::new)
                .collect(),
            stock_change_sources: stock_change_sources(group)
                .map(StockChangeSourceKey::new)
                .collect(),
            exact,
        }
    }

    /// `Ok` when `group`'s leading entries reproduce this key. The error
    /// names the first check that fails: the scalar, the count, the
    /// stock-change sources, then each entry in order (P0: the miss log).
    fn is_prefix_of(&self, group: &SimGroupEntry) -> Result<(), GroupMiss> {
        if self.scalar != hash_group_scalar(group) {
            return Err(GroupMiss::Scalar);
        }
        let count_ok = if self.exact {
            group.toolpaths.len() == self.entries.len()
        } else {
            group.toolpaths.len() >= self.entries.len()
        };
        if !count_ok {
            return Err(GroupMiss::Count {
                key: self.entries.len(),
                request: group.toolpaths.len(),
                exact: self.exact,
            });
        }
        if !self.sources_match(group) {
            return Err(GroupMiss::StockChangeSources);
        }
        for (index, (key, entry)) in self.entries.iter().zip(group.toolpaths.iter()).enumerate() {
            key.matches(entry)
                .map_err(|miss| GroupMiss::Entry { entry: index, miss })?;
        }
        Ok(())
    }

    /// True when the stock-change sources of `group` reproduce this key.
    fn sources_match(&self, group: &SimGroupEntry) -> bool {
        self.stock_change_sources.len() == stock_change_sources(group).count()
            && self
                .stock_change_sources
                .iter()
                .zip(stock_change_sources(group))
                .all(|(key, source)| key.matches(source))
    }

    /// R1: the count of leading entries of `group` that reproduce this key,
    /// for the last key group of a snapshot (not `exact`).
    ///
    /// The scalar, the count and the stock-change sources must match, as in
    /// [`Self::is_prefix_of`]; else the error names the first check that
    /// fails. The entries then match up to the first entry that differs.
    /// The second value names that entry miss, for the log; it is `None`
    /// when every keyed entry matches.
    fn matched_prefix(
        &self,
        group: &SimGroupEntry,
    ) -> Result<(usize, Option<GroupMiss>), GroupMiss> {
        if self.scalar != hash_group_scalar(group) {
            return Err(GroupMiss::Scalar);
        }
        if group.toolpaths.len() < self.entries.len() {
            return Err(GroupMiss::Count {
                key: self.entries.len(),
                request: group.toolpaths.len(),
                exact: false,
            });
        }
        if !self.sources_match(group) {
            return Err(GroupMiss::StockChangeSources);
        }
        for (index, (key, entry)) in self.entries.iter().zip(group.toolpaths.iter()).enumerate() {
            if let Err(miss) = key.matches(entry) {
                return Ok((index, Some(GroupMiss::Entry { entry: index, miss })));
            }
        }
        Ok((self.entries.len(), None))
    }
}

use digest::hash_f64_bits;

/// The one content-digest helper of the simulation keys (F101).
///
/// Two hashers serve the recipes, and each recipe keeps its own, so no
/// digest value moves:
///
/// - `DefaultHasher` (fixed keys) for the in-memory keys of this module,
///   `simulate.rs`, `obstacle.rs`, `stock_change.rs` and `machine/head.rs`;
/// - [`Fnv1a`] for `source_stock::carve_digest` and
///   `toolpath_stats::StockSnapshotStamp::of`.
///
/// [`hash_f64_bits`] writes an `f64` through either hasher. It writes the
/// bit pattern as one `u64`, so `-0.0` and `0.0` differ and a NaN keeps its
/// payload. Both hashers are equal within one build, not across releases.
pub(crate) mod digest {
    use std::hash::{Hash, Hasher};

    /// Write the bits of `value` to `hasher`, as one `u64`.
    pub(crate) fn hash_f64_bits<H: Hasher>(hasher: &mut H, value: f64) {
        value.to_bits().hash(hasher);
    }

    /// FNV-1a, 64 bit. The offset basis and the prime are the values that
    /// `tests/common/fingerprint.rs` prints too (FNV-1a 64-bit parameters).
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

    /// An FNV-1a [`Hasher`]. A `u64` goes in as its eight little-endian
    /// bytes on every target, so a digest does not depend on the byte order
    /// of the host.
    pub(crate) struct Fnv1a(u64);

    impl Fnv1a {
        pub(crate) const fn new() -> Self {
            Self(FNV_OFFSET_BASIS)
        }
    }

    impl Hasher for Fnv1a {
        fn write(&mut self, bytes: &[u8]) {
            for byte in bytes {
                self.0 ^= u64::from(*byte);
                self.0 = self.0.wrapping_mul(FNV_PRIME);
            }
        }

        fn write_u64(&mut self, word: u64) {
            self.write(&word.to_le_bytes());
        }

        fn finish(&self) -> u64 {
            self.0
        }
    }
}

/// Hash the observable surface of a cutter assembly.
///
/// There are two independent halves and they are deliberately redundant.
///
/// 1. **Parametric.** `geometry_hint()` is a complete parameterisation of every
///    shipped shape (Flat / Ball / Bull{corner_radius} / VBit{angle, tip} /
///    TaperedBall{tip_radius, taper_angle}), and the scalar accessors pin the
///    scales the simulator reads directly (`radius` for the stamp footprint,
///    `length` for flute-length normalisation, `helix_deg` and
///    `corner_radius_mm` for the chip model).
/// 2. **Probed.** `height_at_radius` sampled at [`PROFILE_PROBES`] radii is the
///    profile `RadialProfileLUT::from_cutter` is built from — i.e. the exact
///    function the stamp kernel consumes — and `engagement_radius_mm` /
///    `chip_geometry` probes cover the depth-dependent width and the chip model
///    that per-sample metrics read.
/// 3. **Body.** `ToolBody::digest` hashes the shank, the stickout and the
///    centre-core facts that `RadialProfileLUT::for_stock_stamp` and the
///    core gate read (D1, P22-0c-1).
///
/// A new cutter shape whose behaviour is not a function of the hint plus these
/// probes would need this extended. That is the residual risk and it is stated
/// rather than hidden: the probe half exists so such a shape has to differ at
/// *none* of 64 profile points, 9 engagement depths and 6 chip-model
/// evaluations to collide.
pub(crate) fn hash_tool(hasher: &mut DefaultHasher, tool: &ToolDefinition) {
    for value in [
        tool.diameter(),
        tool.radius(),
        tool.envelope_radius_mm(),
        tool.cusp_radius(),
        tool.length(),
        tool.helix_deg(),
        tool.corner_radius_mm(),
    ] {
        hash_f64_bits(hasher, value);
    }
    tool.flute_count.hash(hasher);
    format!("{:?}", tool.tool_material).hash(hasher);
    format!("{:?}", tool.geometry_hint()).hash(hasher);
    // D1 (P22-0c): the stamp of a non-centre-cutting tool cuts only the
    // blade ring (`RadialProfileLUT::for_stock_stamp`), and the core gate
    // reads every limit. P22-0c-1: the tool body holds the shank, the
    // stickout and the core facts the limits come from; its digest
    // destructures every fact, so a new fact does not compile until it is
    // in the key.
    tool.body().digest(hasher);

    let radius = tool.radius();
    let length = tool.length();
    for i in 0..=PROFILE_PROBES {
        let r = radius * (i as f64) / (PROFILE_PROBES as f64);
        match tool.height_at_radius(r) {
            Some(h) => {
                1_u8.hash(hasher);
                hash_f64_bits(hasher, h);
            }
            None => 0_u8.hash(hasher),
        }
    }
    for i in 0..=8 {
        let depth = length * (i as f64) / 8.0;
        hash_f64_bits(hasher, tool.engagement_radius_mm(depth));
    }
    for (doc, arc, fpt) in [
        (0.5_f64, 0.3_f64, 0.05_f64),
        (1.0, 1.0, 0.1),
        (2.0, 2.0, 0.2),
        (4.0, 3.0, 0.05),
        (0.1, 0.05, 0.01),
        (8.0, std::f64::consts::PI, 0.3),
    ] {
        match tool.chip_geometry(doc, arc, fpt, tool.flute_count.max(1), EngagementMode::Slot) {
            Ok(g) => {
                1_u8.hash(hasher);
                hash_f64_bits(hasher, g.max_chip_thickness_mm);
                hash_f64_bits(hasher, g.mean_chip_thickness_mm);
                hash_f64_bits(hasher, g.edge_engagement_length_mm);
                hash_f64_bits(hasher, g.instantaneous_flutes_in_cut);
            }
            Err(e) => {
                0_u8.hash(hasher);
                format!("{e:?}").hash(hasher);
            }
        }
    }
}

fn hash_entry_scalar(entry: &SimToolpathEntry) -> u64 {
    // CMP-22: destructured, `..`-free. This named its inputs one by one,
    // so a new field on `SimToolpathEntry` compiled and was silently
    // absent from the key — a wrong HIT, which is the one failure mode
    // `resumed_run_is_bit_identical_to_a_full_replay` cannot construct.
    // The `_`-bound fields are keyed by `Weak` pointer identity in
    // `PrefixKey`, not here; see the module doc's closure table. A new
    // field is now `E0027` until someone decides which side it is on.
    let SimToolpathEntry {
        id,
        name,
        tool,
        flute_count,
        tool_summary,
        spindle_rpm,
        metrics_not_applicable,
        operation_config_hash,
        annotated: _,
        semantic_trace: _,
        drill_op: _,
        // K1: the tool id moves no stock. Only the obstacle join check
        // reads it, and that check runs at the tail from the live request.
        tool_id: _,
        // H1: the head moves no stock. P22-0c-4: the walk tests the head
        // bands on the live stock, so the bands are in the key.
        head,
    } = entry;

    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    name.hash(&mut hasher);
    tool_summary.hash(&mut hasher);
    flute_count.hash(&mut hasher);
    spindle_rpm.hash(&mut hasher);
    metrics_not_applicable.hash(&mut hasher);
    operation_config_hash.hash(&mut hasher);
    hash_tool(&mut hasher, tool);
    // P22-0c-4: the head bands the walk reads at this tool's holder face.
    let bands = tool.mounted(head);
    bands.head().len().hash(&mut hasher);
    for band in bands.head() {
        let crate::machine::head::HeadBand {
            kind,
            name,
            offset_mm,
            radius_mm,
        } = band;
        format!("{kind:?}").hash(&mut hasher);
        name.hash(&mut hasher);
        hash_f64_bits(&mut hasher, *offset_mm);
        match radius_mm {
            Some(r) => {
                1_u8.hash(&mut hasher);
                hash_f64_bits(&mut hasher, *r);
            }
            None => 0_u8.hash(&mut hasher),
        }
    }
    hasher.finish()
}

pub(crate) fn hash_group_scalar(group: &SimGroupEntry) -> u64 {
    // CMP-22, as for `hash_entry_scalar`. `toolpaths` is keyed per entry
    // (position in the key vector plus the entry hash), and
    // `phantom_prior_stock` is deliberately excluded and re-derived — see
    // the module doc's "Phantom prior stock".
    let SimGroupEntry {
        direction,
        local_stock_bbox,
        local_to_global,
        stock_changes,
        toolpaths: _,
        phantom_prior_stock: _,
        // K1: the obstacles move no stock. The run checks them at its
        // tail from the live request, so a resume needs no key for them.
        obstacles: _,
    } = group;

    let mut hasher = DefaultHasher::new();
    format!("{direction:?}").hash(&mut hasher);
    // S2: every stock change of the group, in order. The record digest
    // covers the op, the geometry and the material; the source kinds and
    // the missing model ids are here, and `GroupKey` keys the source
    // `Arc`s by identity.
    stock_changes.len().hash(&mut hasher);
    for resolved in stock_changes {
        let crate::compute::stock_change::ResolvedStockChange {
            setup_id,
            change,
            sources,
        } = resolved;
        setup_id.hash(&mut hasher);
        change.id.hash(&mut hasher);
        change.effect_digest().hash(&mut hasher);
        sources.len().hash(&mut hasher);
        for source in sources {
            match source {
                StockChangeSource::Mesh(_) => 0_u8.hash(&mut hasher),
                StockChangeSource::Outlines(_) => 1_u8.hash(&mut hasher),
                StockChangeSource::Missing(model_id) => {
                    2_u8.hash(&mut hasher);
                    model_id.hash(&mut hasher);
                }
            }
        }
    }
    match local_stock_bbox.as_ref() {
        Some(bbox) => {
            1_u8.hash(&mut hasher);
            for value in [
                bbox.min.x, bbox.min.y, bbox.min.z, bbox.max.x, bbox.max.y, bbox.max.z,
            ] {
                hash_f64_bits(&mut hasher, value);
            }
        }
        None => 0_u8.hash(&mut hasher),
    }
    match local_to_global.as_ref() {
        Some(info) => {
            // Destructured too: every field of the transform decides where
            // a group's cuts land, so none of them may go missing.
            let crate::compute::transform::SetupTransformInfo {
                face_up,
                z_rotation,
                stock_x,
                stock_y,
                stock_z,
                stock_origin_x,
                stock_origin_y,
                stock_origin_z,
            } = info;
            1_u8.hash(&mut hasher);
            face_up.hash(&mut hasher);
            z_rotation.hash(&mut hasher);
            for value in [
                *stock_x,
                *stock_y,
                *stock_z,
                *stock_origin_x,
                *stock_origin_y,
                *stock_origin_z,
            ] {
                hash_f64_bits(&mut hasher, value);
            }
        }
        None => 0_u8.hash(&mut hasher),
    }
    hasher.finish()
}

/// The global inputs of the prefix key, held field by field (P0).
///
/// Each `f64` is held as its bits, so two keys are equal exactly when the
/// old `hash_global_scalar` hashed equal inputs. The miss log names the
/// first field that differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GlobalKey {
    stock_bbox_bits: [u64; 6],
    stock_top_z_bits: u64,
    resolution_bits: u64,
    rapid_feed_bits: u64,
    spindle_rpm: u32,
    display_stride: u32,
    group_count: usize,
    /// Mesh on request: a `Batch` snapshot holds no composite mesh, so it
    /// never serves a `Viewer` request, and the reverse.
    reads: SimReadsKind,
}

impl GlobalKey {
    fn of(request: &SimulationRequest, display_stride: u32) -> Self {
        // CMP-22, as above. `reads` keys by kind here; its deviation model is
        // keyed by content in `SimPrefixSnapshot::model_meshes` (P1,
        // `MeshKey`). The `_`-bound `kinematics` is consumed only AFTER the
        // memoized loop, by `apply_kinematics_cycle_time`. `groups` keys by
        // count here and by position in the key vector. The display stride is in
        // the key: a snapshot holds `composite_mesh` and checkpoints built at
        // that stride, so a resume at another stride would show the wrong mesh.
        // Sim perf item C: the stride is the admitted one (`Admission`), not a
        // request field.
        let SimulationRequest {
            groups,
            stock_bbox,
            stock_top_z,
            resolution,
            spindle_rpm,
            rapid_feed_mm_min,
            reads,
            kinematics: _,
        } = request;
        Self {
            stock_bbox_bits: [
                stock_bbox.min.x.to_bits(),
                stock_bbox.min.y.to_bits(),
                stock_bbox.min.z.to_bits(),
                stock_bbox.max.x.to_bits(),
                stock_bbox.max.y.to_bits(),
                stock_bbox.max.z.to_bits(),
            ],
            stock_top_z_bits: stock_top_z.to_bits(),
            resolution_bits: resolution.to_bits(),
            rapid_feed_bits: rapid_feed_mm_min.to_bits(),
            spindle_rpm: *spindle_rpm,
            display_stride,
            group_count: groups.len(),
            reads: reads.kind(),
        }
    }

    /// The name of the first field that differs, or `None` when the keys
    /// are equal.
    fn first_difference(&self, other: &Self) -> Option<&'static str> {
        let Self {
            stock_bbox_bits,
            stock_top_z_bits,
            resolution_bits,
            rapid_feed_bits,
            spindle_rpm,
            display_stride,
            group_count,
            reads,
        } = self;
        if *stock_bbox_bits != other.stock_bbox_bits {
            Some("stock_bbox")
        } else if *stock_top_z_bits != other.stock_top_z_bits {
            Some("stock_top_z")
        } else if *resolution_bits != other.resolution_bits {
            Some("resolution")
        } else if *rapid_feed_bits != other.rapid_feed_bits {
            Some("rapid_feed_mm_min")
        } else if *spindle_rpm != other.spindle_rpm {
            Some("spindle_rpm")
        } else if *display_stride != other.display_stride {
            Some("display_stride")
        } else if *group_count != other.group_count {
            Some("group_count")
        } else if *reads != other.reads {
            Some("reads")
        } else {
            None
        }
    }
}

// ── Snapshot state ──────────────────────────────────────────────────────

/// Every loop-carried accumulator of
/// [`crate::compute::simulate::run_simulation_with_phase`], captured at a
/// toolpath boundary.
///
/// This struct is the whole correctness argument for S5: if a value survives
/// across toolpath iterations in that function, it is a field here. Adding a
/// new accumulator there without adding it here would silently produce a
/// resumed run that differs from a full replay — which is what
/// `tests/sim_prefix_memo_s5.rs::resumed_run_is_bit_identical_to_a_full_replay`
/// exists to catch, since it fingerprints the entire `SimulationResult`.
#[derive(Clone)]
pub(crate) struct PrefixState {
    pub(crate) total_moves: usize,
    pub(crate) boundary_index: usize,
    pub(crate) boundaries: Vec<SimBoundary>,
    pub(crate) checkpoints: Vec<Arc<SimCheckpointMesh>>,
    pub(crate) cut_samples: Vec<SimulationCutSample>,
    pub(crate) drill_samples_all: Vec<crate::ops::drill_metrics::DrillSample>,
    pub(crate) drill_summaries_all: Vec<crate::ops::drill_metrics::DrillToolpathSummary>,
    pub(crate) composite_mesh: StockMesh,
    pub(crate) rapid_collisions: Vec<RapidCollision>,
    pub(crate) rapid_collision_move_indices: Vec<usize>,
    /// G-CENTRECUT: the core strikes of the entries replayed so far.
    pub(crate) non_centre_cutting_descents: Vec<crate::compute::simulate::ToolpathCoreDescent>,
    /// K5 ReachFlute: the flute overreaches of the entries replayed so far.
    pub(crate) flute_overreach: Vec<crate::compute::simulate::ToolpathFluteOverreach>,
    /// P22-0c-4: the shank, holder and shoe contacts of the entries
    /// replayed so far.
    pub(crate) body_contacts: Vec<crate::compute::simulate::ToolpathBodyContact>,
    /// Row 5d: the undecided rapids of the entries replayed so far.
    pub(crate) undecided_rapids: Vec<crate::compute::simulate::ToolpathUndecidedRapid>,
    /// Restricted to the ids of the entries actually replayed — phantom
    /// entries are re-derived from the live request, never restored.
    pub(crate) prior_stocks: HashMap<ToolpathId, Arc<TriDexelStock>>,
    /// State of the group the resume point sits inside. `None` only on the
    /// cold-start value, where the group loop allocates its own.
    pub(crate) group_stock: Option<TriDexelStock>,
    pub(crate) group_drill_ops: Vec<Arc<DrillOp>>,
    /// S0: the final stock of the last Z-axis group, which the next Z-axis
    /// group starts from. A resume needs it when the resume group is
    /// lateral: the groups before it are not replayed. The `Arc` is
    /// usually shared with that group's last checkpoint; the size estimate
    /// counts it only when it is not.
    pub(crate) carry: Option<crate::compute::stock_carry::CarrySource>,
    /// S0: the start record of every group so far.
    pub(crate) group_starts: Vec<crate::compute::stock_carry::SimGroupStart>,
    /// S0: a Z-axis group has written `composite_mesh` (see
    /// `simulate::finish_group`).
    pub(crate) composite_from_z: bool,
    /// S3: the volume of every stock change applied so far.
    pub(crate) stock_change_volumes: Vec<crate::compute::stock_change_apply::StockChangeVolume>,
    /// R1: `marks[k]` is the state before entry `k` of the group that the
    /// run carves now. The group loop clears it when a group starts and
    /// pushes one mark before each entry. A resume truncates the state to
    /// the mark of the first entry that differs ([`SimPrefixCache::take_match`]).
    pub(crate) marks: Vec<EntryMark>,
}

/// R1: the lengths of the per-entry state before one entry carves.
///
/// Each per-entry field of [`PrefixState`] only grows while an entry
/// carves, so a length is enough to remove the work of that entry and of
/// every entry after it in the same group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EntryMark {
    /// The id of the entry that carves after this mark. Its prior stock is
    /// the group stock at this mark (`simulate::record_pre_carve`).
    pub(crate) id: ToolpathId,
    pub(crate) total_moves: usize,
    pub(crate) boundary_index: usize,
    pub(crate) boundaries: usize,
    pub(crate) checkpoints: usize,
    pub(crate) cut_samples: usize,
    pub(crate) drill_samples_all: usize,
    pub(crate) drill_summaries_all: usize,
    pub(crate) rapid_collisions: usize,
    pub(crate) rapid_collision_move_indices: usize,
    pub(crate) non_centre_cutting_descents: usize,
    pub(crate) flute_overreach: usize,
    pub(crate) body_contacts: usize,
    pub(crate) undecided_rapids: usize,
    /// The drill ops of the group so far. The group loop holds them outside
    /// [`PrefixState`] while it runs, so the caller passes the length.
    pub(crate) group_drill_ops: usize,
}

impl EntryMark {
    /// The mark of `run` before entry `id` carves, with `group_drill_ops`
    /// drill ops in the group so far.
    pub(crate) fn of(run: &PrefixState, id: ToolpathId, group_drill_ops: usize) -> Self {
        Self {
            id,
            total_moves: run.total_moves,
            boundary_index: run.boundary_index,
            boundaries: run.boundaries.len(),
            checkpoints: run.checkpoints.len(),
            cut_samples: run.cut_samples.len(),
            drill_samples_all: run.drill_samples_all.len(),
            drill_summaries_all: run.drill_summaries_all.len(),
            rapid_collisions: run.rapid_collisions.len(),
            rapid_collision_move_indices: run.rapid_collision_move_indices.len(),
            non_centre_cutting_descents: run.non_centre_cutting_descents.len(),
            flute_overreach: run.flute_overreach.len(),
            body_contacts: run.body_contacts.len(),
            undecided_rapids: run.undecided_rapids.len(),
            group_drill_ops,
        }
    }
}

impl PrefixState {
    /// R1: the state before entry `entry` of the resume group, from a
    /// snapshot taken after a later entry of that group.
    ///
    /// Each per-entry field goes back to its length at `marks[entry]`. The
    /// group stock is the prior stock of that entry, which
    /// `simulate::record_pre_carve` took from the group stock just before
    /// the entry carved. `prior_stocks` keeps the entries before the resume
    /// point (`replayed_prior_stocks`). The per-group fields
    /// (`composite_mesh`, `carry`, `group_starts`, `composite_from_z`,
    /// `stock_change_volumes`) do not change: the
    /// snapshot holds them before the group-end work of the resume group.
    ///
    /// `None` when the snapshot holds no mark or no prior stock for the
    /// entry. The caller then treats the lookup as a miss.
    fn truncated_to_entry(
        self,
        entry: usize,
        request: &SimulationRequest,
        resume_group: usize,
    ) -> Option<Self> {
        // No `..`: a new field of `PrefixState` stops this build until a
        // person decides how a resume truncates it (R1.6).
        let Self {
            total_moves: _,
            boundary_index: _,
            mut boundaries,
            mut checkpoints,
            mut cut_samples,
            mut drill_samples_all,
            mut drill_summaries_all,
            composite_mesh,
            mut rapid_collisions,
            mut rapid_collision_move_indices,
            mut non_centre_cutting_descents,
            mut flute_overreach,
            mut body_contacts,
            mut undecided_rapids,
            prior_stocks,
            group_stock: _,
            mut group_drill_ops,
            carry,
            group_starts,
            composite_from_z,
            stock_change_volumes,
            mut marks,
        } = self;
        let mark = *marks.get(entry)?;
        let group_stock = Some(TriDexelStock::clone(prior_stocks.get(&mark.id)?));
        let prior_stocks = crate::compute::simulate::replayed_prior_stocks(
            &prior_stocks,
            request,
            resume_group,
            entry,
        );
        boundaries.truncate(mark.boundaries);
        checkpoints.truncate(mark.checkpoints);
        cut_samples.truncate(mark.cut_samples);
        drill_samples_all.truncate(mark.drill_samples_all);
        drill_summaries_all.truncate(mark.drill_summaries_all);
        rapid_collisions.truncate(mark.rapid_collisions);
        rapid_collision_move_indices.truncate(mark.rapid_collision_move_indices);
        non_centre_cutting_descents.truncate(mark.non_centre_cutting_descents);
        flute_overreach.truncate(mark.flute_overreach);
        body_contacts.truncate(mark.body_contacts);
        undecided_rapids.truncate(mark.undecided_rapids);
        group_drill_ops.truncate(mark.group_drill_ops);
        marks.truncate(entry);
        Some(Self {
            total_moves: mark.total_moves,
            boundary_index: mark.boundary_index,
            boundaries,
            checkpoints,
            cut_samples,
            drill_samples_all,
            drill_summaries_all,
            composite_mesh,
            rapid_collisions,
            rapid_collision_move_indices,
            non_centre_cutting_descents,
            flute_overreach,
            body_contacts,
            undecided_rapids,
            prior_stocks,
            group_stock,
            group_drill_ops,
            carry,
            group_starts,
            composite_from_z,
            stock_change_volumes,
            marks,
        })
    }

    /// The bytes the snapshot keeps alive, used only to enforce the size
    /// ceiling.
    ///
    /// R1 stage 2: an edit drops the result, and the memo then is the only
    /// owner of the grids behind its `Arc`s. So each grid behind a shared
    /// `Arc` (a held checkpoint stock, a prior stock, the carry) counts at
    /// full cost, once per allocation (`Arc::as_ptr`). A dropped checkpoint
    /// stock (kept grids, stage 2) holds no grid.
    fn estimated_bytes(&self) -> SnapshotBytes {
        self.estimated_bytes_with(None)
    }

    /// The estimate of the snapshot the loop WOULD take from this running
    /// state and the group stock it holds outside it — computed BEFORE the
    /// clone (G-SIMMEM). The loop's `run` has `group_stock: None` and the
    /// full `prior_stocks` map, a superset of the snapshot's restricted one,
    /// so this never under-estimates what [`SimPrefixCache::store`] would see.
    pub(crate) fn estimated_snapshot_bytes(&self, group_stock: &TriDexelStock) -> SnapshotBytes {
        self.estimated_bytes_with(Some(group_stock))
    }

    /// The estimate of this state with no loop group stock: a lower bound of
    /// [`Self::estimated_snapshot_bytes`] at any later point of the same
    /// group (kept grids, stage 2).
    pub(crate) fn estimated_held_bytes(&self) -> SnapshotBytes {
        self.estimated_bytes_with(None)
    }

    /// Does this state hold every grid slot before the resume point that
    /// `kept` names (kept grids, stage 2)? A slot holds the prior stock of
    /// the entry after it and the checkpoint of the entry before it. A
    /// snapshot of a run whose readers differ can lack a slot that the new
    /// request reads; the lookup is then a miss.
    fn holds_needed_slots(
        &self,
        request: &SimulationRequest,
        kept: &crate::compute::stock_retention::KeptGrids,
        resume_group: usize,
        resume_entry: usize,
    ) -> bool {
        let mut checkpoint_base = 0usize;
        for (ordinal, group) in request.groups.iter().enumerate().take(resume_group + 1) {
            let n = group.toolpaths.len();
            // The resume group re-takes the slot at the resume point from its
            // restored group stock.
            let slots = if ordinal < resume_group {
                n + 1
            } else {
                resume_entry
            };
            for (slot, &needed) in kept.group(ordinal).iter().enumerate().take(slots) {
                if !needed {
                    continue;
                }
                let prior = group
                    .toolpaths
                    .get(slot)
                    .is_none_or(|entry| self.prior_stocks.contains_key(&entry.id));
                let checkpoint = slot.checked_sub(1).is_none_or(|k| {
                    self.checkpoints
                        .get(checkpoint_base + k)
                        .is_some_and(|checkpoint| checkpoint.stock.held().is_some())
                });
                if !(prior && checkpoint) {
                    return false;
                }
            }
            checkpoint_base += n;
        }
        true
    }

    fn estimated_bytes_with(&self, loop_group_stock: Option<&TriDexelStock>) -> SnapshotBytes {
        let grid = |stock: &TriDexelStock| {
            usize::try_from(crate::budget::estimate::held_stock_bytes(stock)).unwrap_or(usize::MAX)
        };
        let owned = self.cut_samples.len() * std::mem::size_of::<SimulationCutSample>()
            + self.cut_samples.len() * 16
            + self.drill_samples_all.len()
                * std::mem::size_of::<crate::ops::drill_metrics::DrillSample>()
            + self.composite_mesh.vertices.len() * 4
            + self.composite_mesh.indices.len() * 4
            + self
                .group_stock
                .as_ref()
                .or(loop_group_stock)
                .map_or(0, grid)
            + self.checkpoints.len() * std::mem::size_of::<usize>()
            + self.prior_stocks.len() * std::mem::size_of::<usize>()
            + self.rapid_collision_move_indices.len() * std::mem::size_of::<usize>()
            + self.marks.len() * std::mem::size_of::<EntryMark>();
        // R1 stage 2: each grid behind a shared `Arc`, once per allocation.
        // S0: the carry shares its `Arc` with a checkpoint, except when its
        // group carved no entry in the run (a phantom-only group).
        let mut seen = std::collections::HashSet::new();
        let shared = self
            .checkpoints
            .iter()
            .filter_map(|checkpoint| checkpoint.stock.held())
            .chain(self.prior_stocks.values())
            .chain(self.carry.as_ref().map(|carry| &carry.stock))
            .filter(|stock| seen.insert(Arc::as_ptr(stock)))
            .map(|stock| grid(stock))
            .fold(0, usize::saturating_add);
        SnapshotBytes { owned, shared }
    }
}

/// The bytes one snapshot keeps alive (R1 stage 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotBytes {
    /// The parts that only the snapshot holds: the cut samples copy, the
    /// group stock, the composite mesh and the small vectors.
    pub(crate) owned: usize,
    /// The grids behind the `Arc`s that the snapshot shares with the
    /// result, each allocation once. When the result goes, the memo alone
    /// keeps them alive.
    pub(crate) shared: usize,
}

impl SnapshotBytes {
    /// The sum that the size ceiling reads.
    pub(crate) fn total(self) -> usize {
        self.owned.saturating_add(self.shared)
    }
}

/// One cached prefix: the keys that identify it plus the state it carries.
pub(crate) struct SimPrefixSnapshot {
    global_key: GlobalKey,
    /// P1: the reference model meshes, each keyed by content.
    model_meshes: Vec<MeshKey>,
    /// Groups `0..resume_group` keyed in full; group `resume_group` keyed over
    /// its first `resume_entry` entries.
    groups: Vec<GroupKey>,
    resume_group: usize,
    resume_entry: usize,
    state: PrefixState,
}

/// A restored prefix, ready to continue from.
pub(crate) struct ResumedPrefix {
    pub(crate) resume_group: usize,
    pub(crate) resume_entry: usize,
    pub(crate) state: PrefixState,
}

// ── Cache ───────────────────────────────────────────────────────────────

/// A single-slot memo of one simulation prefix.
///
/// See the module doc for the key closure, the phantom rule and the memory
/// bound. Not `Sync`-shared internally: the owner (the GUI's analysis lane)
/// serialises simulations, so a plain `&mut` is the whole synchronisation
/// story.
pub struct SimPrefixCache {
    snapshot: Option<SimPrefixSnapshot>,
    /// P1: the keys of the request meshes of the last lookup that the
    /// lookup knew. [`Self::store`] uses a key when its request holds the
    /// same `Arc`, so one run digests each mesh at most once.
    request_meshes: Vec<MeshKey>,
    stats: SimPrefixStats,
    /// Ceiling on one snapshot's estimated owned bytes.
    pub max_bytes: usize,
}

impl Default for SimPrefixCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SimPrefixCache {
    #[must_use]
    pub fn new() -> Self {
        Self {
            snapshot: None,
            request_meshes: Vec::new(),
            stats: SimPrefixStats::default(),
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }

    /// Drop the held snapshot. Counters are cumulative and are not reset.
    pub fn clear(&mut self) {
        self.snapshot = None;
        self.request_meshes.clear();
        self.stats.held_bytes = 0;
    }

    /// True while a snapshot is held.
    ///
    /// **Test door.** The harnesses under `crates/rs_cam_core/tests` are the
    /// only callers. No production path reads it.
    #[must_use]
    pub fn is_populated(&self) -> bool {
        self.snapshot.is_some()
    }

    #[must_use]
    pub fn stats(&self) -> SimPrefixStats {
        self.stats
    }

    /// Take the held snapshot, returning it only when it is a usable prefix of
    /// `request`.
    ///
    /// The snapshot is removed either way: a miss means it is stale, and
    /// holding a stale snapshot only costs memory.
    pub(crate) fn take_match(
        &mut self,
        request: &SimulationRequest,
        display_stride: u32,
    ) -> Option<ResumedPrefix> {
        self.stats.lookups += 1;
        self.request_meshes.clear();
        let Some(snapshot) = self.snapshot.take() else {
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                reason = "no snapshot held",
                "sim prefix cache miss"
            );
            return None;
        };
        self.stats.held_bytes = 0;

        let request_global = GlobalKey::of(request, display_stride);
        if let Some(field) = snapshot.global_key.first_difference(&request_global) {
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                reason = "global key",
                field,
                stored = ?snapshot.global_key,
                request = ?request_global,
                "sim prefix cache miss"
            );
            return None;
        }
        let (mesh_match, request_meshes) =
            match_meshes(&snapshot.model_meshes, request.reads.deviation_models());
        self.request_meshes = request_meshes;
        if let Err(miss) = mesh_match {
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                reason = "model mesh content",
                miss = ?miss,
                stored_meshes = snapshot.model_meshes.len(),
                stored_alive = snapshot
                    .model_meshes
                    .iter()
                    .filter(|key| key.source.upgrade().is_some())
                    .count(),
                request_meshes = request.reads.deviation_models().len(),
                "sim prefix cache miss"
            );
            return None;
        }
        if request.groups.len() < snapshot.groups.len() {
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                reason = "fewer groups",
                stored_groups = snapshot.groups.len(),
                request_groups = request.groups.len(),
                "sim prefix cache miss"
            );
            return None;
        }
        // R1: the groups before the resume group match in full. The resume
        // group (the last key group) matches up to its first entry that
        // differs, and the run resumes there.
        let resume_group = snapshot.resume_group;
        let mut matched = (snapshot.resume_entry, None);
        for (gi, (key, group)) in snapshot
            .groups
            .iter()
            .zip(request.groups.iter())
            .enumerate()
        {
            let checked = if gi < resume_group {
                key.is_prefix_of(group)
            } else {
                key.matched_prefix(group).map(|found| matched = found)
            };
            if let Err(miss) = checked {
                tracing::debug!(
                    target: "rs_cam_core::sim_prefix",
                    reason = "group",
                    group = gi,
                    miss = ?miss,
                    "sim prefix cache miss"
                );
                return None;
            }
        }
        let (resume_entry, first_miss) = matched;
        let exact_entries: usize = snapshot
            .groups
            .iter()
            .take(resume_group)
            .map(|group| group.entries.len())
            .sum();
        if exact_entries + resume_entry == 0 {
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                reason = "first entry differs",
                group = resume_group,
                miss = ?first_miss,
                "sim prefix cache miss"
            );
            return None;
        }
        // Every group before the resume group is replayed in full, so its
        // group-end tail phantom snapshot (`phantom_k == toolpaths.len()`) is
        // the fully carved group stock — which the run drops when it moves on.
        // Refuse rather than approximate; see the module doc.
        for (gi, group) in request
            .groups
            .iter()
            .enumerate()
            .take(snapshot.resume_group)
        {
            if let Some((phantom_k, _)) = group.phantom_prior_stock
                && phantom_k >= group.toolpaths.len()
            {
                self.stats.phantom_refusals += 1;
                tracing::debug!(
                    target: "rs_cam_core::sim_prefix",
                    reason = "tail phantom",
                    group = gi,
                    phantom_k,
                    "sim prefix cache miss"
                );
                return None;
            }
        }

        let stored_entries = snapshot.resume_entry;
        let state = if resume_entry == stored_entries {
            snapshot.state
        } else {
            let Some(state) =
                snapshot
                    .state
                    .truncated_to_entry(resume_entry, request, resume_group)
            else {
                tracing::debug!(
                    target: "rs_cam_core::sim_prefix",
                    reason = "no mark for the resume entry",
                    group = resume_group,
                    resume_entry,
                    stored_entries,
                    "sim prefix cache miss"
                );
                return None;
            };
            state
        };
        // Kept grids (stage 2): the new request can read a slot that the
        // snapshot did not keep (its readers changed).
        if !state.holds_needed_slots(
            request,
            &request.kept_grids(None),
            resume_group,
            resume_entry,
        ) {
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                reason = "a kept slot is not held",
                group = resume_group,
                resume_entry,
                "sim prefix cache miss"
            );
            return None;
        }

        self.stats.hits += 1;
        let reused = exact_entries + resume_entry;
        self.stats.entries_reused += reused as u64;
        // P0 and R1: the hit log names the resume entry, the entries the
        // snapshot holds in that group, and the first entry that differs.
        tracing::debug!(
            target: "rs_cam_core::sim_prefix",
            resume_group,
            resume_entry,
            stored_entries,
            first_miss = ?first_miss,
            entries_reused = reused,
            "sim prefix cache hit"
        );
        Some(ResumedPrefix {
            resume_group,
            resume_entry,
            state,
        })
    }

    /// Would a snapshot of `est_bytes` be kept? Counts a size refusal when
    /// not.
    ///
    /// G-SIMMEM (2026-09-30). The loop used to clone the whole running state
    /// — every cut sample so far — and only THEN offer it to [`Self::store`],
    /// which refused anything over the ceiling. A refused snapshot was
    /// therefore still built: a full second copy of the cut trace at the
    /// simulation's peak, which is exactly the project the ceiling exists to
    /// protect. The loop now asks first and clones only what will be kept.
    ///
    /// R1 stage 2: `est` counts the grids behind the shared `Arc`s at full
    /// cost. A refusal is a miss at the next run.
    pub(crate) fn admits(&mut self, est: SnapshotBytes) -> bool {
        if est.total() > self.max_bytes {
            self.stats.size_refusals += 1;
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                owned_bytes = est.owned,
                shared_bytes = est.shared,
                max_bytes = self.max_bytes,
                "sim prefix snapshot refused before capture: over size ceiling"
            );
            return false;
        }
        true
    }

    /// Would a snapshot of `est` be refused? A pure check: it counts no
    /// refusal. The group loop reads it with a lower bound of the snapshot
    /// estimate (kept grids, stage 2); [`Self::admits`] stays the one
    /// counter.
    pub(crate) fn refuses(&self, est: SnapshotBytes) -> bool {
        est.total() > self.max_bytes
    }

    /// Offer a freshly captured prefix. Rejected (and dropped) when it exceeds
    /// [`Self::max_bytes`].
    pub(crate) fn store(
        &mut self,
        request: &SimulationRequest,
        display_stride: u32,
        resume_group: usize,
        resume_entry: usize,
        state: PrefixState,
    ) {
        let est = state.estimated_bytes();
        if est.total() > self.max_bytes {
            self.stats.size_refusals += 1;
            tracing::debug!(
                target: "rs_cam_core::sim_prefix",
                owned_bytes = est.owned,
                shared_bytes = est.shared,
                max_bytes = self.max_bytes,
                "sim prefix snapshot refused: over size ceiling"
            );
            return;
        }
        let groups = request
            .groups
            .iter()
            .enumerate()
            .take(resume_group + 1)
            .map(|(gi, group)| {
                let exact = gi < resume_group;
                let count = if exact {
                    group.toolpaths.len()
                } else {
                    resume_entry
                };
                GroupKey::new(group, count, exact)
            })
            .collect();
        // P1: reuse the key of the lookup when it is of the same `Arc`;
        // else digest the mesh here.
        let mut known = std::mem::take(&mut self.request_meshes);
        let model_meshes = request
            .reads
            .deviation_models()
            .iter()
            .map(|mesh| match known.iter().position(|key| key.is_of(mesh)) {
                Some(at) => known.swap_remove(at),
                None => MeshKey::new(mesh),
            })
            .collect();
        self.stats.snapshots_stored += 1;
        self.stats.held_bytes = est.total();
        tracing::debug!(
            target: "rs_cam_core::sim_prefix",
            resume_group,
            resume_entry,
            owned_bytes = est.owned,
            shared_bytes = est.shared,
            "sim prefix snapshot stored"
        );
        self.snapshot = Some(SimPrefixSnapshot {
            global_key: GlobalKey::of(request, display_stride),
            model_meshes,
            groups,
            resume_group,
            resume_entry,
            state,
        });
    }
}

/// How a caller wants one simulation to interact with the prefix memo.
pub struct SimMemo<'a> {
    /// The cache to consult.
    pub cache: &'a mut SimPrefixCache,
    /// Whether to leave a fresh snapshot behind. `false` still *uses* a held
    /// snapshot — and, because lookup takes, frees it.
    pub store: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R1 stage 2: the estimate counts each grid that the snapshot keeps
    /// alive at full cost, once per allocation. An edit drops the result,
    /// and the memo then is the only owner of the shared grids.
    #[test]
    fn the_snapshot_counts_each_kept_grid_once_r1() {
        let bbox = crate::geo::BoundingBox3 {
            min: crate::geo::P3::new(0.0, 0.0, 0.0),
            max: crate::geo::P3::new(10.0, 10.0, 5.0),
        };
        let stock = TriDexelStock::from_bounds(&bbox, 1.0);
        let one_grid = usize::try_from(crate::budget::estimate::held_stock_bytes(&stock))
            .unwrap_or(usize::MAX);
        assert!(one_grid > 0, "the grid has cells");
        let state = PrefixState {
            total_moves: 0,
            boundary_index: 0,
            boundaries: Vec::new(),
            checkpoints: Vec::new(),
            cut_samples: Vec::new(),
            drill_samples_all: Vec::new(),
            drill_summaries_all: Vec::new(),
            composite_mesh: StockMesh::empty(),
            rapid_collisions: Vec::new(),
            rapid_collision_move_indices: Vec::new(),
            non_centre_cutting_descents: Vec::new(),
            flute_overreach: Vec::new(),
            body_contacts: Vec::new(),
            undecided_rapids: Vec::new(),
            prior_stocks: HashMap::new(),
            group_stock: Some(stock.clone()),
            group_drill_ops: Vec::new(),
            carry: None,
            group_starts: Vec::new(),
            stock_change_volumes: Vec::new(),
            composite_from_z: false,
            marks: Vec::new(),
        };
        let bare = state.estimated_bytes();
        assert_eq!(bare.shared, 0);
        assert!(bare.owned >= one_grid, "the group stock is owned");

        let kept = Arc::new(stock.clone());
        let mut with_cp = state;
        with_cp.checkpoints = vec![Arc::new(SimCheckpointMesh {
            boundary_index: 0,
            group_ordinal: 0,
            stock: crate::compute::simulate::CheckpointStock::Held(Arc::clone(&kept)),
            mesh_drill_ops: Vec::new(),
            mesh_frame: None,
            mesh_stock_min: bbox.min,
            stock_local_to_global: None,
            display_stride: 1,
        })];
        assert_eq!(
            with_cp.estimated_bytes().shared,
            one_grid,
            "a checkpoint grid counts at full cost"
        );

        // The prior stock of entry 1 is the `Arc` of checkpoint 0: one
        // allocation, one count.
        with_cp
            .prior_stocks
            .insert(ToolpathId::from_raw(2), Arc::clone(&kept));
        assert_eq!(
            with_cp.estimated_bytes().shared,
            one_grid,
            "two `Arc`s of one allocation count once"
        );

        // The prior stock of entry 0 is its own allocation.
        with_cp
            .prior_stocks
            .insert(ToolpathId::from_raw(1), Arc::new(stock));
        let both = with_cp.estimated_bytes();
        assert_eq!(both.shared, 2 * one_grid, "a second allocation counts");
        assert_eq!(both.total(), both.owned + both.shared);
    }

    /// S2: a group's stock changes are part of its key. An edit to the
    /// effect, or a new model `Arc` under a change, misses; a rename hits.
    #[test]
    fn a_stock_change_edit_moves_the_group_key() {
        use crate::compute::stock_change::{
            ResolvedStockChange, StockChange, StockChangeOp, StockGeometry,
        };
        use crate::ids::{ModelId, StockChangeId};

        let outlines = Arc::new(vec![crate::polygon::Polygon2::rectangle(
            0.0, 0.0, 10.0, 10.0,
        )]);
        let change = StockChange {
            id: StockChangeId::from_raw(4),
            name: "Fill".to_owned(),
            enabled: true,
            op: StockChangeOp::Add,
            geometry: StockGeometry::OutlineFill {
                model_ids: vec![ModelId::from_raw(1)],
                level_z: 5.0,
            },
            material: crate::material::Material::default(),
            display_colour: None,
            cut_as: Default::default(),
        };
        let group_with =
            |change: StockChange, polys: &Arc<Vec<crate::polygon::Polygon2>>| SimGroupEntry {
                toolpaths: Vec::new(),
                direction: crate::dexel_stock::StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: vec![ResolvedStockChange {
                    setup_id: crate::ids::SetupId::from_raw(0),
                    change,
                    sources: vec![StockChangeSource::Outlines(Arc::clone(polys))],
                }],
                obstacles: Ok(Default::default()),
            };
        let base = group_with(change.clone(), &outlines);
        let key = GroupKey::new(&base, 0, true);
        assert!(
            key.is_prefix_of(&base).is_ok(),
            "the key matches its own group"
        );

        let mut renamed = change.clone();
        renamed.name = "Other name".to_owned();
        assert!(
            key.is_prefix_of(&group_with(renamed, &outlines)).is_ok(),
            "the name is not an input of the simulation"
        );

        let mut raised = change.clone();
        raised.geometry = StockGeometry::OutlineFill {
            model_ids: vec![ModelId::from_raw(1)],
            level_z: 6.0,
        };
        assert!(
            key.is_prefix_of(&group_with(raised, &outlines)).is_err(),
            "a new fill level must miss"
        );

        let mut removed = change.clone();
        removed.op = StockChangeOp::Remove;
        assert!(
            key.is_prefix_of(&group_with(removed, &outlines)).is_err(),
            "a new op must miss"
        );

        let reloaded = Arc::new((*outlines).clone());
        assert!(
            key.is_prefix_of(&group_with(change.clone(), &reloaded))
                .is_err(),
            "a refreshed model Arc must miss"
        );

        let mut without = group_with(change, &outlines);
        without.stock_changes.clear();
        assert!(
            key.is_prefix_of(&without).is_err(),
            "a group that lost its stock change must miss"
        );
    }

    /// P0: each miss gives its reason through the `Result` values. The
    /// boolean meaning stays: `Ok` is the old `true`.
    #[test]
    fn each_miss_names_its_reason_p0() {
        use crate::compute::tool_config::{ToolId, ToolMaterial};
        use crate::tool::FlatEndmill;

        let bbox = crate::geo::BoundingBox3 {
            min: crate::geo::P3::new(0.0, 0.0, -5.0),
            max: crate::geo::P3::new(10.0, 10.0, 0.0),
        };
        let annotated = |x: f64| {
            let mut tp = crate::toolpath::Toolpath::new();
            tp.rapid_to(crate::geo::P3::new(0.0, 0.0, 5.0));
            tp.feed_to(crate::geo::P3::new(x, 1.0, -1.0), 900.0);
            Arc::new(AnnotatedToolpath::new(tp))
        };
        let tool = Arc::new(ToolDefinition::new(
            Box::new(FlatEndmill::new(6.0, 25.0)),
            6.0,
            45.0,
            2,
            ToolMaterial::Carbide,
        ));
        let entry = |index: usize, annotated: &Arc<AnnotatedToolpath>| SimToolpathEntry {
            head: Default::default(),
            id: ToolpathId::from_raw(index + 1),
            name: format!("Pass{index}"),
            annotated: Arc::clone(annotated),
            tool: Arc::clone(&tool),
            tool_id: ToolId::from_raw(0),
            flute_count: 2,
            tool_summary: "6mm Flat".to_owned(),
            semantic_trace: None,
            spindle_rpm: None,
            metrics_not_applicable: false,
            drill_op: None,
            operation_config_hash: index as u64,
        };
        let group = |toolpaths: Vec<SimToolpathEntry>| SimGroupEntry {
            toolpaths,
            direction: crate::dexel_stock::StockCutDirection::FromTop,
            local_stock_bbox: None,
            local_to_global: None,
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        };
        let request = |groups: Vec<SimGroupEntry>| SimulationRequest {
            groups,
            stock_bbox: bbox,
            stock_top_z: 0.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5000.0,
            reads: crate::compute::simulate::SimReads::Batch {
                readers: crate::compute::simulate::BatchReaders::none(),
            },
            kinematics: None,
        };

        // No snapshot held: the lookup counts and misses.
        let mut cache = SimPrefixCache::new();
        assert!(cache.take_match(&request(Vec::new()), 1).is_none());
        assert_eq!(cache.stats().lookups, 1);
        assert_eq!(cache.stats().hits, 0);

        let a = annotated(5.0);
        let b = annotated(8.0);
        let base = group(vec![entry(0, &a), entry(1, &b)]);
        assert_eq!(GroupKey::new(&base, 2, true).is_prefix_of(&base), Ok(()));
        assert_eq!(GroupKey::new(&base, 1, false).is_prefix_of(&base), Ok(()));

        // The entry count: an exact key needs the same count.
        let short = group(vec![entry(0, &a)]);
        assert_eq!(
            GroupKey::new(&base, 2, true).is_prefix_of(&short),
            Err(GroupMiss::Count {
                key: 2,
                request: 1,
                exact: true,
            })
        );
        assert_eq!(
            GroupKey::new(&base, 2, false).is_prefix_of(&short),
            Err(GroupMiss::Count {
                key: 2,
                request: 1,
                exact: false,
            })
        );

        // An entry scalar: a new operation config hash on entry 1.
        let mut edited = entry(1, &b);
        edited.operation_config_hash = 99;
        assert_eq!(
            GroupKey::new(&base, 2, true).is_prefix_of(&group(vec![entry(0, &a), edited])),
            Err(GroupMiss::Entry {
                entry: 1,
                miss: EntryMiss::Scalar,
            })
        );

        // An entry identity: an equal toolpath in a new `Arc`.
        let a_again = annotated(5.0);
        assert_eq!(
            GroupKey::new(&base, 2, true)
                .is_prefix_of(&group(vec![entry(0, &a_again), entry(1, &b)])),
            Err(GroupMiss::Entry {
                entry: 0,
                miss: EntryMiss::Annotated,
            })
        );

        // The group scalar: a new cut direction.
        let mut turned = group(vec![entry(0, &a), entry(1, &b)]);
        turned.direction = crate::dexel_stock::StockCutDirection::FromBottom;
        assert_eq!(
            GroupKey::new(&base, 2, true).is_prefix_of(&turned),
            Err(GroupMiss::Scalar)
        );

        // The global key names the first field that differs.
        let stored = GlobalKey::of(&request(vec![group(Vec::new())]), 1);
        assert_eq!(stored.first_difference(&stored), None);
        let mut finer = request(vec![group(Vec::new())]);
        finer.resolution = 0.25;
        assert_eq!(
            stored.first_difference(&GlobalKey::of(&finer, 1)),
            Some("resolution")
        );
        assert_eq!(
            stored.first_difference(&GlobalKey::of(&request(Vec::new()), 1)),
            Some("group_count")
        );
        // Mesh on request: the reads kind is part of the key.
        let mut viewer = request(vec![group(Vec::new())]);
        viewer.reads = crate::compute::simulate::SimReads::Viewer {
            deviation_models: Vec::new(),
        };
        assert_eq!(
            stored.first_difference(&GlobalKey::of(&viewer, 1)),
            Some("reads")
        );
    }

    /// P1: the mesh key matches by content. `None` against `None` matches,
    /// `None` against `Some` misses, the same `Arc` matches by the fast
    /// path, an equal mesh in a new `Arc` matches by the digest, and the
    /// lookup hands its request key to `store`.
    #[test]
    fn the_mesh_key_matches_by_content_p1() {
        use crate::geo::P3;
        let plate = |z: f64| {
            TriangleMesh::from_raw(
                vec![
                    P3::new(0.0, 0.0, z),
                    P3::new(10.0, 0.0, z),
                    P3::new(10.0, 10.0, z),
                    P3::new(0.0, 10.0, z),
                ],
                vec![[0, 1, 2], [0, 2, 3]],
            )
        };
        let mesh = Arc::new(plate(1.0));
        let key_of = |mesh: &Arc<TriangleMesh>| vec![MeshKey::new(mesh)];
        let live = |mesh: &Arc<TriangleMesh>| [Arc::clone(mesh)];
        let key = key_of(&mesh);

        assert_eq!(match_meshes(&[], &[]).0, Ok(()));
        assert_eq!(match_meshes(&key, &[]).0, Err(MeshMiss::StoredOnly));
        assert_eq!(
            match_meshes(&[], &live(&mesh)).0,
            Err(MeshMiss::RequestOnly)
        );

        // The fast path: the same `Arc`. The request key is known.
        let (result, known) = match_meshes(&key, &live(&mesh));
        assert_eq!(result, Ok(()));
        assert!(matches!(
            known.as_slice(),
            [k] if k.is_of(&mesh) && k.content == MeshContent::of(&mesh)
        ));

        // An equal mesh in a new `Arc`: the digest decides.
        let again = Arc::new(plate(1.0));
        let (result, known) = match_meshes(&key, &live(&again));
        assert_eq!(result, Ok(()));
        assert!(matches!(known.as_slice(), [k] if k.is_of(&again)));

        // The same counts, other bits: the digest misses.
        let other = Arc::new(plate(1.5));
        let (result, _) = match_meshes(&key, &live(&other));
        assert_eq!(result, Err(MeshMiss::Digest));

        // Other counts: a miss with no digest.
        let mut fewer = plate(1.0);
        fewer.triangles.truncate(1);
        let (result, known) = match_meshes(&key, &live(&Arc::new(fewer)));
        assert_eq!(result, Err(MeshMiss::Counts));
        assert!(known.is_empty());

        // A dropped `Arc` does not stop a content match.
        let dropped = key_of(&Arc::new(plate(1.0)));
        assert!(dropped.iter().all(|k| k.source.upgrade().is_none()));
        assert_eq!(match_meshes(&dropped, &live(&mesh)).0, Ok(()));

        // Row 48: a run that cuts one more model resumes. A run with fewer
        // models, or with the models in another order, does not.
        let two = [Arc::clone(&mesh), Arc::clone(&other)];
        let keys: Vec<MeshKey> = two.iter().map(MeshKey::new).collect();
        assert_eq!(match_meshes(&key, &two).0, Ok(()));
        assert_eq!(match_meshes(&keys, &two).0, Ok(()));
        assert_eq!(
            match_meshes(&keys, &live(&mesh)).0,
            Err(MeshMiss::StoredOnly)
        );
        assert_eq!(match_meshes(&key, &live(&other)).0, Err(MeshMiss::Digest));
    }

    /// D1 (P22-0c): the dexel stamp of a non-centre-cutting tool cuts only
    /// the blade ring (`RadialProfileLUT::for_stock_stamp`), and the core
    /// gate reads every limit. Two tools that differ only in those facts
    /// must give different keys; two equal tools must give equal keys.
    #[test]
    fn a_core_change_changes_the_prefix_key_d1() {
        use crate::compute::tool_config::{NonCentreCuttingGeometry, ToolMaterial};
        use crate::tool::FlatEndmill;

        fn key(core: Option<NonCentreCuttingGeometry>) -> u64 {
            let tool = ToolDefinition::new(
                Box::new(FlatEndmill::new(20.0, 25.0)),
                12.0,
                45.0,
                2,
                ToolMaterial::Carbide,
            )
            .with_non_centre_cutting(core);
            let mut hasher = DefaultHasher::new();
            hash_tool(&mut hasher, &tool);
            hasher.finish()
        }
        let geometry = |core: f64, protrusion: f64| {
            Some(NonCentreCuttingGeometry {
                centre_core_diameter_mm: core,
                blade_protrusion_mm: protrusion,
            })
        };

        assert_eq!(key(None), key(None), "equal tools give equal keys");
        assert_eq!(
            key(geometry(8.0, 1.0)),
            key(geometry(8.0, 1.0)),
            "equal non-centre-cutting tools give equal keys"
        );
        assert_ne!(
            key(None),
            key(geometry(8.0, 1.0)),
            "a centre-cutting and a non-centre-cutting tool give different keys"
        );
        assert_ne!(
            key(geometry(8.0, 1.0)),
            key(geometry(10.0, 1.0)),
            "two core diameters give different keys"
        );
        assert_ne!(
            key(geometry(8.0, 1.0)),
            key(geometry(8.0, 1.5)),
            "two blade protrusions give different keys"
        );
    }
}
