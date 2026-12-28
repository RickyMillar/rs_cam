//! S5 sentries — fixpoint prefix memoization (`PERF_REVIEW.md` S5,
//! `rs_cam_core::compute::sim_prefix`).
//!
//! Two properties, and neither is worth anything without the other:
//!
//! 1. **Bit-identity.** A run that resumes from a cached prefix must be
//!    indistinguishable from a full replay — same mesh, same checkpoints, same
//!    cut trace, same collisions, same `prior_stocks`, same everything a caller
//!    can read off `SimulationResult`. The comparison here is a bit-pattern
//!    fingerprint over the *whole* result with no tolerance anywhere, so a
//!    forgotten accumulator shows up as a hash mismatch rather than as a
//!    plausible-looking number.
//!
//! 2. **Non-vacuity.** A memo that never hits is a silent no-op. `DELTA_sim_w2.md`
//!    §2e is the precedent: S2's first `REFRESH_VISIT_MULTIPLIER` made the
//!    whole-stamp early-out fire **zero** times across the entire suite, and
//!    every test stayed green because a stale mip is *sound*. Every test below
//!    that expects a hit asserts on `SimPrefixStats`, so an inert cache fails
//!    red instead of passing quietly.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::budget::estimate::{Admission, SimulationNeed, admit};
use rs_cam_core::budget::{MemoryBudget, MemoryRoom};
use rs_cam_core::compute::sim_prefix::{SimMemo, SimPrefixCache};
use rs_cam_core::compute::simulate::{
    SimGroupEntry, SimReads, SimToolpathEntry, SimulationRequest, SimulationResult, run_simulation,
    run_simulation_memoized,
};
use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::dexel_stock::{StampDispatch, StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::tool::{BallEndmill, FlatEndmill, ToolDefinition, VBitEndmill};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

// ── Fixture ─────────────────────────────────────────────────────────────

fn stock() -> BoundingBox3 {
    BoundingBox3 {
        min: P3::new(0.0, 0.0, -6.0),
        max: P3::new(40.0, 24.0, 0.0),
    }
}

fn tool() -> ToolDefinition {
    ToolDefinition::new(
        Box::new(FlatEndmill::new(6.0, 25.0)),
        6.0,
        45.0,
        2,
        ToolMaterial::Carbide,
    )
}

/// A raster pass at depth `-z_depth`, offset in Y so each op cuts fresh
/// material as well as re-passing its predecessor's ground.
fn pass(pass_index: usize) -> Arc<AnnotatedToolpath> {
    let y0 = 4.0 + 3.0 * pass_index as f64;
    let depth = -1.0 - 0.8 * pass_index as f64;
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(3.0, y0, 5.0));
    for lane in 0..3 {
        let y = y0 + 2.0 * lane as f64;
        let (x_a, x_b) = if lane % 2 == 0 {
            (3.0, 37.0)
        } else {
            (37.0, 3.0)
        };
        tp.feed_to(P3::new(x_a, y, depth), 900.0);
        tp.feed_to(P3::new(x_b, y, depth), 900.0);
    }
    tp.rapid_to(P3::new(37.0, y0, 5.0));
    Arc::new(AnnotatedToolpath::new(tp))
}

fn entry(index: usize, annotated: &Arc<AnnotatedToolpath>) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(index + 1),
        name: format!("Pass{index}"),
        annotated: Arc::clone(annotated),
        tool: std::sync::Arc::new(tool()),
        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
        flute_count: 2,
        tool_summary: "6mm Flat".to_owned(),
        semantic_trace: None,
        spindle_rpm: None,
        metrics_not_applicable: false,
        drill_op: None,
        operation_config_hash: index as u64,
    }
}

/// A request over the first `count` passes of `chain`.
fn request(chain: &[Arc<AnnotatedToolpath>], count: usize) -> SimulationRequest {
    SimulationRequest {
        groups: vec![SimGroupEntry {
            toolpaths: chain
                .iter()
                .take(count)
                .enumerate()
                .map(|(i, tp)| entry(i, tp))
                .collect(),
            direction: StockCutDirection::FromTop,
            local_stock_bbox: None,
            local_to_global: None,
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        }],
        stock_bbox: stock(),
        stock_top_z: 0.0,
        resolution: 0.5,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5000.0,
        // A viewer run: the S5 stride keys and the fingerprint read the
        // composite mesh.
        reads: SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    }
}

fn chain(len: usize) -> Vec<Arc<AnnotatedToolpath>> {
    (0..len).map(pass).collect()
}

fn run(req: &SimulationRequest) -> SimulationResult {
    run_at(req, Admission::unbudgeted())
}

fn run_at(req: &SimulationRequest, admission: Admission) -> SimulationResult {
    run_simulation(req, admission, &AtomicBool::new(false)).expect("simulation")
}

fn run_memo(req: &SimulationRequest, cache: &mut SimPrefixCache, store: bool) -> SimulationResult {
    run_memo_at(req, Admission::unbudgeted(), cache, store)
}

fn run_memo_at(
    req: &SimulationRequest,
    admission: Admission,
    cache: &mut SimPrefixCache,
    store: bool,
) -> SimulationResult {
    run_simulation_memoized(
        req,
        admission,
        &AtomicBool::new(false),
        |_phase| {},
        Some(SimMemo { cache, store }),
    )
    .expect("simulation")
}

/// The admission at `stride` (sim perf item C: the stride is the
/// admission's, not a request field). Stride 1: no check. Else the one
/// decision `admit` on a limit of the bytes at `stride` beside a zero
/// baseline.
fn admitted(req: &SimulationRequest, stride: u32) -> Admission {
    if stride == 1 {
        return Admission::unbudgeted();
    }
    let need = SimulationNeed::of_request(req);
    let room = MemoryRoom {
        budget: MemoryBudget::with_limit(need.bytes_at_stride(stride)),
        idle_baseline_bytes: Some(0),
        system_bytes: None,
    };
    let admission = admit(&room, &need).expect("the stride fits");
    assert_eq!(admission.display_stride(), stride, "the admitted stride");
    admission
}

// ── Fingerprint ─────────────────────────────────────────────────────────

/// FNV-1a-style bit fingerprint over **everything** a `SimulationResult`
/// exposes. Floats go in as `to_bits`, so `-0.0 != 0.0` and a last-ULP
/// divergence cannot hide — the failure mode `DELTA_gen_w1`'s G3 correction
/// was caught by and a value comparison would have missed.
fn fingerprint(result: &SimulationResult) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    result.total_moves.hash(&mut h);
    result.column_grid_cell_mm.to_bits().hash(&mut h);
    let display = result.display.as_ref();
    display.is_some().hash(&mut h);
    if let Some(display) = display {
        hash_mesh(&mut h, &display.mesh);
    }

    match display.and_then(|d| d.deviations.as_ref()) {
        Some(d) => {
            d.len().hash(&mut h);
            for v in d {
                v.to_bits().hash(&mut h);
            }
        }
        None => 0_u8.hash(&mut h),
    }

    result.boundaries.len().hash(&mut h);
    for b in &result.boundaries {
        b.id.hash(&mut h);
        b.name.hash(&mut h);
        b.tool_name.hash(&mut h);
        b.start_move.hash(&mut h);
        b.end_move.hash(&mut h);
        format!("{:?}", b.direction).hash(&mut h);
    }

    result.checkpoints.len().hash(&mut h);
    for cp in &result.checkpoints {
        cp.boundary_index.hash(&mut h);
        // M2: the checkpoint keeps its mesh inputs; the mesh is built here.
        hash_mesh(
            &mut h,
            &cp.build_mesh().expect("a viewer run keeps every stock"),
        );
        hash_stock(
            &mut h,
            cp.stock.held().expect("a viewer run keeps every stock"),
        );
        // Item A: the scrub stock comes from the checkpoint stock and the frames,
        // which the request gives; hash which frames are set.
        cp.mesh_frame.is_some().hash(&mut h);
        cp.stock_local_to_global.is_some().hash(&mut h);
    }

    result.rapid_collisions.len().hash(&mut h);
    for rc in &result.rapid_collisions {
        format!("{rc:?}").hash(&mut h);
    }
    result.rapid_collision_move_indices.hash(&mut h);

    // `prior_stocks` is a HashMap; sort by id so iteration order cannot leak
    // into the fingerprint.
    let mut ids: Vec<ToolpathId> = result.prior_stocks.keys().copied().collect();
    ids.sort_unstable();
    ids.len().hash(&mut h);
    for id in ids {
        id.hash(&mut h);
        hash_stock(&mut h, &result.prior_stocks[&id]);
    }

    match &result.cut_trace {
        Some(trace) => {
            // The trace is `Serialize` (it is written to disk as an artifact),
            // so serialising it is the most complete comparison available and
            // it cannot silently skip a field added later.
            serde_json::to_vec(trace.as_ref())
                .expect("trace serialises")
                .hash(&mut h);
        }
        None => 0_u8.hash(&mut h),
    }
    h.finish()
}

fn hash_mesh(
    h: &mut std::collections::hash_map::DefaultHasher,
    mesh: &rs_cam_core::stock::stock_mesh::StockMesh,
) {
    mesh.vertices.len().hash(h);
    for v in &mesh.vertices {
        v.to_bits().hash(h);
    }
    mesh.indices.hash(h);
    for c in &mesh.colors {
        c.to_bits().hash(h);
    }
}

fn hash_stock(h: &mut std::collections::hash_map::DefaultHasher, stock: &TriDexelStock) {
    let g = &stock.z_grid;
    g.rows.hash(h);
    g.cols.hash(h);
    g.cell_size.to_bits().hash(h);
    g.cell_count().hash(h);
    for ray in g.rays() {
        ray.len().hash(h);
        for seg in ray.iter() {
            seg.enter.to_bits().hash(h);
            seg.exit.to_bits().hash(h);
        }
    }
    for t in &g.conservative_top {
        t.to_bits().hash(h);
    }
}

// ── Sentries ────────────────────────────────────────────────────────────

/// The load-bearing one. Simulate 3 passes with the memo, then simulate 5
/// passes reusing the same three `Arc<AnnotatedToolpath>`s — the shape a
/// fixpoint round produces — and require the resumed result to be **bit-for-bit**
/// what a from-scratch replay of the same 5-pass request produces.
#[test]
fn resumed_run_is_bit_identical_to_a_full_replay() {
    let chain = chain(5);
    let mut cache = SimPrefixCache::new();

    // Round 1: seeds the memo.
    let round1 = request(&chain, 3);
    let _ = run_memo(&round1, &mut cache, true);
    assert_eq!(cache.stats().hits, 0, "nothing to hit on the first round");
    assert!(cache.is_populated(), "round 1 must leave a snapshot");

    // Round 2: resumes.
    let round2 = request(&chain, 5);
    let resumed = run_memo(&round2, &mut cache, true);
    let stats = cache.stats();
    assert_eq!(stats.hits, 1, "round 2 must resume from the snapshot");
    assert_eq!(
        stats.entries_reused, 3,
        "all three round-1 toolpaths must be skipped, not re-simulated"
    );

    // The oracle: the identical request, no memo at all.
    let fresh = run(&request(&chain, 5));

    assert_eq!(
        fingerprint(&resumed),
        fingerprint(&fresh),
        "a resumed simulation must be indistinguishable from a full replay"
    );
    // Guard the fingerprint itself: a fixture that produced nothing would make
    // the equality above vacuous.
    assert!(resumed.total_moves > 20, "fixture must actually move");
    assert_eq!(resumed.checkpoints.len(), 5);
    let trace = resumed.cut_trace.as_ref().expect("metrics on");
    assert!(
        trace.samples.len() > 500,
        "fixture must actually cut: {} samples",
        trace.samples.len()
    );
    assert!(
        trace.summary.total_removed_volume_est_mm3 > 100.0,
        "fixture must remove material: {} mm3",
        trace.summary.total_removed_volume_est_mm3
    );
}

/// Resuming twice in a row — the three-round ladder wanaka actually runs.
/// Each round must re-snapshot at its own new depth.
#[test]
fn a_three_round_ladder_resumes_at_increasing_depth() {
    let chain = chain(6);
    let mut cache = SimPrefixCache::new();

    let _ = run_memo(&request(&chain, 2), &mut cache, true);
    let _ = run_memo(&request(&chain, 4), &mut cache, true);
    let final_result = run_memo(&request(&chain, 6), &mut cache, true);

    let stats = cache.stats();
    assert_eq!(stats.hits, 2, "rounds 2 and 3 both resume");
    assert_eq!(
        stats.entries_reused,
        2 + 4,
        "round 2 reuses 2 entries and round 3 reuses 4"
    );
    assert_eq!(stats.snapshots_stored, 3);

    let fresh = run(&request(&chain, 6));
    assert_eq!(fingerprint(&final_result), fingerprint(&fresh));
}

/// A changed toolpath invalidates its own position and everything after it.
/// This is the case that makes the memo safe to leave switched on: a
/// regenerated op produces a NEW `Arc<AnnotatedToolpath>`, so the pointer key
/// misses from that entry on. R1: the entries before it stay, so the run
/// resumes at the changed entry (`tests/a_resume_at_the_first_changed_entry_is_the_cold_run_r1.rs`).
#[test]
fn a_regenerated_prefix_toolpath_resumes_at_it_and_the_result_still_matches() {
    let chain = chain(4);
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&request(&chain, 3), &mut cache, true);

    // Regenerate pass 1 (a different depth, a different Arc) and add a pass.
    // NOTE: the replacement must stay inside the stock. A stamp whose whole
    // bbox falls outside the grid panics in debug in `stamping.rs`'s S2 mip
    // block (`row_hi + 1 - row_lo` underflows when `row_lo > row_hi`) — a
    // pre-existing defect, unrelated to S5, recorded in `DELTA_sim_w3.md`.
    let mut edited = chain;
    edited[1] = pass(3);
    let req = request(&edited, 4);
    let resumed = run_memo(&req, &mut cache, true);

    assert_eq!(
        cache.stats().hits,
        1,
        "R1: a changed toolpath inside the prefix resumes at it"
    );
    assert_eq!(
        cache.stats().entries_reused,
        1,
        "R1: only pass 0, before the changed pass 1, is reused"
    );
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// Changing a *request-global* input the prefix depends on must miss too,
/// even though every toolpath `Arc` is unchanged. Resolution is the sharpest
/// case: it sets the grid the whole prefix was carved into.
#[test]
fn a_changed_resolution_or_stock_misses() {
    let chain = chain(3);

    for mutate in [
        (|r: &mut SimulationRequest| r.resolution = 0.75) as fn(&mut SimulationRequest),
        |r: &mut SimulationRequest| r.stock_bbox.max.z = 1.0,
        |r: &mut SimulationRequest| r.stock_top_z = 1.0,
        |r: &mut SimulationRequest| r.spindle_rpm = 12_000,
        |r: &mut SimulationRequest| r.rapid_feed_mm_min = 9000.0,
    ] {
        let mut cache = SimPrefixCache::new();
        let _ = run_memo(&request(&chain, 2), &mut cache, true);
        let mut req = request(&chain, 3);
        mutate(&mut req);
        let resumed = run_memo(&req, &mut cache, true);
        assert_eq!(
            cache.stats().hits,
            0,
            "a changed global input must invalidate the prefix"
        );
        assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
    }
}

/// The display stride is in the global key (memory programme 2026-10-01,
/// degrade 4b). A snapshot holds the composite mesh and the checkpoints at
/// the stride of its run. Two requests that differ only in the stride must
/// not share a key, or a resume shows a mesh at the wrong stride.
#[test]
fn a_changed_display_stride_misses() {
    let chain = chain(3);
    for (first, second) in [(1_u32, 2_u32), (2, 1)] {
        let mut cache = SimPrefixCache::new();
        let warm = request(&chain, 2);
        let _ = run_memo_at(&warm, admitted(&warm, first), &mut cache, true);
        assert_eq!(cache.stats().snapshots_stored, 1, "the warm run stores");

        let req = request(&chain, 3);
        let second_admission = admitted(&req, second);
        let resumed = run_memo_at(&req, second_admission, &mut cache, true);
        assert_eq!(
            cache.stats().hits,
            0,
            "stride {first} -> {second}: a changed display stride must invalidate the prefix"
        );
        assert_eq!(resumed.display_stride(), second.max(1));
        for checkpoint in &resumed.checkpoints {
            assert_eq!(checkpoint.display_stride, second);
        }
        assert_eq!(
            fingerprint(&resumed),
            fingerprint(&run_at(&req, second_admission))
        );
    }

    // Control: the same stride on both rounds still hits, so the miss above
    // comes from the stride and not from a cold cache.
    let mut cache = SimPrefixCache::new();
    let warm = request(&chain, 2);
    let _ = run_memo_at(&warm, admitted(&warm, 2), &mut cache, true);
    let req = request(&chain, 3);
    let _ = run_memo_at(&req, admitted(&req, 2), &mut cache, true);
    assert_eq!(cache.stats().hits, 1, "an equal stride must still resume");
}

/// The tool has no stable object identity, so its key is derived from the
/// trait's observable surface (`sim_prefix::hash_tool`). Every shipped cutter
/// shape must key differently — otherwise a tool change inside the prefix
/// would resume onto a grid carved by the wrong cutter.
#[test]
fn tool_key_separates_every_shipped_shape() {
    let chain = chain(3);
    let variants: Vec<(&str, ToolDefinition)> = vec![
        (
            "flat6",
            ToolDefinition::new(
                Box::new(FlatEndmill::new(6.0, 25.0)),
                6.0,
                45.0,
                2,
                ToolMaterial::Carbide,
            ),
        ),
        (
            "ball6",
            ToolDefinition::new(
                Box::new(BallEndmill::new(6.0, 25.0)),
                6.0,
                45.0,
                2,
                ToolMaterial::Carbide,
            ),
        ),
        (
            "vbit",
            ToolDefinition::new(
                Box::new(VBitEndmill::new(6.0, 90.0, 0.0, 25.0).unwrap()),
                6.0,
                45.0,
                2,
                ToolMaterial::Carbide,
            ),
        ),
        (
            "flat6_long_stickout",
            ToolDefinition::new(
                Box::new(FlatEndmill::new(6.0, 25.0)),
                6.0,
                60.0,
                2,
                ToolMaterial::Carbide,
            ),
        ),
        (
            "flat6_three_flute",
            ToolDefinition::new(
                Box::new(FlatEndmill::new(6.0, 25.0)),
                6.0,
                45.0,
                3,
                ToolMaterial::Carbide,
            ),
        ),
    ];

    // Baseline: identical tools must HIT (otherwise this test would pass by
    // the cache never hitting at all — the vacuity trap).
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&request(&chain, 2), &mut cache, true);
    let _ = run_memo(&request(&chain, 3), &mut cache, true);
    assert_eq!(
        cache.stats().hits,
        1,
        "identical tools must hit, or the misses below prove nothing"
    );

    for (label, replacement) in variants.iter().skip(1) {
        let mut cache = SimPrefixCache::new();
        let _ = run_memo(&request(&chain, 2), &mut cache, true);
        let mut req = request(&chain, 3);
        req.groups[0].toolpaths[0].tool = std::sync::Arc::new(clone_tool(replacement));
        let resumed = run_memo(&req, &mut cache, true);
        assert_eq!(
            cache.stats().hits,
            0,
            "{label} must not key equal to the flat end mill it replaced"
        );
        assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)), "{label}");
    }
}

/// `ToolDefinition` is not `Clone` (its cutter is a trait object), so the
/// variants above are rebuilt rather than cloned.
fn clone_tool(src: &ToolDefinition) -> ToolDefinition {
    use rs_cam_core::feeds::ToolGeometryHint;
    use rs_cam_core::tool::MillingCutter;
    let cutter: Box<dyn MillingCutter> = match src.geometry_hint() {
        ToolGeometryHint::Ball => Box::new(BallEndmill::new(src.diameter(), src.length())),
        ToolGeometryHint::VBit {
            included_angle,
            tip_diameter,
        } => Box::new(
            VBitEndmill::new(src.diameter(), included_angle, tip_diameter, src.length()).unwrap(),
        ),
        ToolGeometryHint::Flat
        | ToolGeometryHint::Bull { .. }
        | ToolGeometryHint::TaperedBall { .. } => {
            Box::new(FlatEndmill::new(src.diameter(), src.length()))
        }
    };
    ToolDefinition::new(
        cutter,
        src.shank_diameter(),
        src.stickout(),
        src.flute_count,
        src.tool_material,
    )
}

/// `store: false` still *uses* a snapshot (that is free) but must leave the
/// cache empty. This is what bounds the memo's memory for ordinary user
/// simulations: they consume and release rather than retain.
#[test]
fn a_non_storing_run_consumes_the_snapshot_and_leaves_nothing() {
    let chain = chain(3);
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&request(&chain, 2), &mut cache, true);
    assert!(cache.is_populated());

    let req = request(&chain, 3);
    let resumed = run_memo(&req, &mut cache, false);
    assert_eq!(cache.stats().hits, 1, "a non-storing run still resumes");
    assert!(
        !cache.is_populated(),
        "a non-storing run must not retain a snapshot"
    );
    assert_eq!(cache.stats().held_bytes, 0);
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// The size ceiling is a real refusal, not a comment.
#[test]
fn the_size_ceiling_refuses_rather_than_growing() {
    let chain = chain(3);
    let mut cache = SimPrefixCache::new();
    cache.max_bytes = 1;
    let _ = run_memo(&request(&chain, 2), &mut cache, true);
    assert!(!cache.is_populated());
    assert_eq!(cache.stats().size_refusals, 1);
    assert_eq!(cache.stats().snapshots_stored, 0);

    // And a refused snapshot costs correctness nothing.
    let req = request(&chain, 3);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 0);
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// The memory claim, tested rather than asserted in prose: a held snapshot
/// SHARES the result's checkpoints instead of copying them.
///
/// A checkpoint is two full dexel grids (the playback stock and the local
/// stock its mesh is built from, M2), one per toolpath — the heaviest artifact a simulation produces. `strong_count == 2`
/// while the snapshot is held (the result and the snapshot), falling to 1 when
/// it is cleared, is exactly what says the snapshot added a refcount and not a
/// second copy. The `held_bytes` bounds are the R1 stage 2 rule: the count
/// takes each kept grid once, at full cost.
#[test]
fn the_snapshot_shares_checkpoints_rather_than_copying_them() {
    let chain = chain(3);
    let mut cache = SimPrefixCache::new();
    let result = run_memo(&request(&chain, 3), &mut cache, true);
    assert!(cache.is_populated());

    for cp in &result.checkpoints {
        assert_eq!(
            Arc::strong_count(cp),
            2,
            "the snapshot must share the result's checkpoint, not clone it"
        );
    }

    let checkpoint_bytes: usize = result
        .checkpoints
        .iter()
        .map(|cp| {
            // M2: a checkpoint holds no mesh. Item A: it holds one grid, the
            // local stock its mesh and its scrub stock are built from.
            // W2.2: the cell arrays plus the overflow pools of the grid.
            let per_cell = rs_cam_core::stock::dexel::DexelGrid::column_bytes();
            let stock = cp.stock.held().expect("a viewer run keeps every stock");
            stock.z_grid.cell_count() * per_cell + stock.z_grid.overflow_bytes()
        })
        .sum();
    let held = cache.stats().held_bytes;
    // Item A: a checkpoint holds one grid, so the checkpoint grids no longer
    // outweigh the sample stream that the snapshot owns. The snapshot sits
    // after the last entry, so it owns every cut sample and the group grid.
    // The allowance per sample for its `span_path` heap mirrors
    // `PrefixState::estimated_bytes_with` (`compute/sim_prefix.rs`).
    const SPAN_PATH_ALLOWANCE: usize = 16;
    let samples = result.cut_trace.as_ref().map_or(0, |t| t.samples.len());
    let last = result
        .checkpoints
        .last()
        .expect("a checkpoint")
        .stock
        .held()
        .expect("a viewer run keeps every stock");
    let owned = samples
        * (std::mem::size_of::<rs_cam_core::stock::simulation_cut::SimulationCutSample>()
            + SPAN_PATH_ALLOWANCE)
        + last.z_grid.cell_count() * rs_cam_core::stock::dexel::DexelGrid::column_bytes()
        + last.z_grid.overflow_bytes();
    // R1 stage 2: the memo counts each grid it keeps alive at full cost,
    // because an edit drops the result and the snapshot is then the only
    // owner. So the count covers the owned part plus the checkpoint grids.
    // It also counts each grid once: a second count of the shared grids
    // goes over the upper bound. (The extra grid between the bounds is
    // `prior_stocks[0]`, the group stock after its stock changes.)
    assert!(
        held >= owned + checkpoint_bytes,
        "snapshot count {held} B must cover {owned} B owned plus the \
         {checkpoint_bytes} B of checkpoint grids it keeps alive"
    );
    assert!(
        held < owned + 2 * checkpoint_bytes,
        "snapshot count {held} B must count each checkpoint grid once \
         ({owned} B owned, {checkpoint_bytes} B of checkpoint grids)"
    );
    // Recorded rather than printed: the measured figures for this fixture are
    // in `DELTA_sim_w3.md` §4. A lower bound keeps the estimate honest in the
    // other direction — a snapshot that reported ~nothing would satisfy the
    // upper bound while measuring the wrong thing.
    assert!(
        held > 100_000,
        "the snapshot really does own the sample stream and the group grid: {held} B"
    );

    cache.clear();
    for cp in &result.checkpoints {
        assert_eq!(Arc::strong_count(cp), 1, "clear() must release the share");
    }
}

/// `clear()` drops the snapshot — the GUI's release point when the fixpoint
/// ladder settles.
#[test]
fn clear_releases_the_snapshot() {
    let chain = chain(3);
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&request(&chain, 2), &mut cache, true);
    assert!(cache.is_populated());
    assert!(cache.stats().held_bytes > 0);
    cache.clear();
    assert!(!cache.is_populated());
    assert_eq!(cache.stats().held_bytes, 0);

    let req = request(&chain, 3);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 0, "a cleared cache cannot hit");
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// `phantom_prior_stock` is the one per-group input deliberately left out of
/// the key, because it moves down the group on every fixpoint round. Its
/// effect on `prior_stocks` must be re-derived from the live request — an
/// entry the previous round produced must not survive, and one the current
/// round asks for must appear.
#[test]
fn phantom_prior_stock_is_rederived_not_restored() {
    let chain = chain(4);
    let mut cache = SimPrefixCache::new();

    // Round 1: three generated ops, with the pending rest op's phantom
    // snapshot taken before op index 1.
    let mut round1 = request(&chain, 3);
    round1.groups[0].phantom_prior_stock = Some((1, ToolpathId::from_raw(900)));
    let r1 = run_memo(&round1, &mut cache, true);
    assert!(r1.prior_stocks.contains_key(&ToolpathId::from_raw(900)));

    // Round 2: the phantom has moved to a different position AND a different
    // id — exactly what a fixpoint round does.
    let mut round2 = request(&chain, 4);
    round2.groups[0].phantom_prior_stock = Some((2, ToolpathId::from_raw(901)));
    let resumed = run_memo(&round2, &mut cache, true);
    assert_eq!(cache.stats().hits, 1, "the phantom must not block the hit");
    assert!(
        !resumed
            .prior_stocks
            .contains_key(&ToolpathId::from_raw(900)),
        "the previous round's phantom must not survive into this result"
    );
    assert!(
        resumed
            .prior_stocks
            .contains_key(&ToolpathId::from_raw(901))
    );
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&round2)));

    // And the tail position, which is where the fixpoint ladder actually puts
    // it: after every generated op in the group.
    let mut cache = SimPrefixCache::new();
    let mut round1 = request(&chain, 2);
    round1.groups[0].phantom_prior_stock = Some((2, ToolpathId::from_raw(910)));
    let _ = run_memo(&round1, &mut cache, true);
    let mut round2 = request(&chain, 3);
    round2.groups[0].phantom_prior_stock = Some((3, ToolpathId::from_raw(911)));
    let resumed = run_memo(&round2, &mut cache, true);
    assert_eq!(cache.stats().hits, 1);
    assert!(
        !resumed
            .prior_stocks
            .contains_key(&ToolpathId::from_raw(910))
    );
    assert!(
        resumed
            .prior_stocks
            .contains_key(&ToolpathId::from_raw(911))
    );
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&round2)));
}

/// Multi-group: the resume point can be inside the last group while earlier
/// groups sit entirely in the restored state, including their end-of-group
/// composite-mesh append.
#[test]
fn a_multi_group_prefix_resumes_inside_the_last_group() {
    let chain = chain(4);
    let two_groups = |counts: [usize; 2]| SimulationRequest {
        groups: (0..2)
            .map(|g| SimGroupEntry {
                toolpaths: (0..counts[g])
                    .map(|i| {
                        let index = g * 2 + i;
                        entry(index, &chain[index])
                    })
                    .collect(),
                direction: StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            })
            .collect(),
        stock_bbox: stock(),
        stock_top_z: 0.0,
        resolution: 0.5,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5000.0,
        reads: SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    };

    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&two_groups([2, 1]), &mut cache, true);
    let req = two_groups([2, 2]);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 1);
    assert_eq!(cache.stats().entries_reused, 3);
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// A group *before* the resume group carrying a tail-position phantom is the
/// one shape the cache cannot reconstruct (its snapshot is that group's fully
/// carved stock, which the run drops when it moves on). It must refuse — and
/// the refusal must be counted, not silent.
#[test]
fn a_tail_phantom_on_an_earlier_group_refuses_the_hit() {
    let chain = chain(4);
    let two_groups = |counts: [usize; 2], phantom: Option<(usize, ToolpathId)>| SimulationRequest {
        groups: (0..2)
            .map(|g| SimGroupEntry {
                toolpaths: (0..counts[g])
                    .map(|i| {
                        let index = g * 2 + i;
                        entry(index, &chain[index])
                    })
                    .collect(),
                direction: StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: if g == 0 { phantom } else { None },
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            })
            .collect(),
        stock_bbox: stock(),
        stock_top_z: 0.0,
        resolution: 0.5,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5000.0,
        reads: SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    };

    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&two_groups([2, 1], None), &mut cache, true);
    let req = two_groups([2, 2], Some((2, ToolpathId::from_raw(900))));
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 0);
    assert_eq!(cache.stats().phantom_refusals, 1);
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));

    // The recoverable interior case on the same shape must still hit, so the
    // refusal above is a rule rather than a blanket.
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&two_groups([2, 1], None), &mut cache, true);
    let req = two_groups([2, 2], Some((1, ToolpathId::from_raw(901))));
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 1);
    assert!(
        resumed
            .prior_stocks
            .contains_key(&ToolpathId::from_raw(901))
    );
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// Build a request whose groups take explicit toolpath indices out of `chain`.
fn layout_request(chain: &[Arc<AnnotatedToolpath>], layout: &[&[usize]]) -> SimulationRequest {
    SimulationRequest {
        groups: layout
            .iter()
            .map(|indices| SimGroupEntry {
                toolpaths: indices.iter().map(|&i| entry(i, &chain[i])).collect(),
                direction: StockCutDirection::FromTop,
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            })
            .collect(),
        stock_bbox: stock(),
        stock_top_z: 0.0,
        resolution: 0.5,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5000.0,
        reads: SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    }
}

/// A group the snapshot replayed **in full** has its end-of-group work
/// (composite-mesh append, column deviations) baked into the restored state.
/// If that group later GAINS a toolpath, the snapshot is unusable — resuming
/// past it would skip the new op entirely and keep a composite mesh built from
/// a stock the op never carved.
///
/// The degenerate form is the sharper one: a group that was **empty** keys as
/// zero entries, and a naive prefix test would let it match a group that has
/// since grown any number of them.
#[test]
fn a_completed_group_that_gains_a_toolpath_invalidates_the_prefix() {
    let chain = chain(5);

    // Setup 0 gains an op between rounds.
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&layout_request(&chain, &[&[0, 1], &[3]]), &mut cache, true);
    let req = layout_request(&chain, &[&[0, 1, 2], &[3]]);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(
        cache.stats().hits,
        0,
        "a completed group that grew must invalidate the prefix"
    );
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));

    // The degenerate form: an empty leading group that later grows.
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&layout_request(&chain, &[&[], &[3]]), &mut cache, true);
    let req = layout_request(&chain, &[&[0, 1], &[3]]);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(
        cache.stats().hits,
        0,
        "an empty group is not a wildcard for a populated one"
    );
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));

    // Positive control on the same shape: leave setup 0 alone, extend setup 1,
    // and it must hit — otherwise the two misses above prove nothing.
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&layout_request(&chain, &[&[0, 1], &[3]]), &mut cache, true);
    let req = layout_request(&chain, &[&[0, 1], &[3, 4]]);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 1);
    assert_eq!(cache.stats().entries_reused, 3);
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// A shorter request than the snapshot cannot resume from it. (The memo only
/// holds state at one depth, so a shallower prefix has nothing to restore.)
#[test]
fn a_shorter_request_misses_cleanly() {
    let chain = chain(4);
    let mut cache = SimPrefixCache::new();
    let _ = run_memo(&request(&chain, 4), &mut cache, true);
    let req = request(&chain, 2);
    let resumed = run_memo(&req, &mut cache, true);
    assert_eq!(cache.stats().hits, 0);
    assert_eq!(fingerprint(&resumed), fingerprint(&run(&req)));
}

/// The prefix key omits the stamp dispatch shape. That is sound only while the
/// shape is a **process constant**, and this is where that precondition is
/// pinned.
///
/// Since SIM w5b the dispatch shape changes what a carve produces — swept
/// reports different removal, air-cut and axial DOC than whole-path, and leaves
/// a slightly different grid. A prefix carved under one shape and resumed under
/// another would be the key-closure defect class this module's ledger warns
/// about. It cannot happen today because `TriDexelStock::from_bounds` — the
/// only constructor, and the one every simulation path goes through — stamps
/// `StampDispatch::default()`, which is a `OnceLock`-backed process constant,
/// and because the cache has no cross-process form.
///
/// **This test does not prove the key is closed.** It pins the one assumption
/// the closure argument rests on, so that adding a per-request or per-toolpath
/// dispatch setting lands as a red test here rather than as a plausible-looking
/// resumed metric. If it goes red, the fix is to put the dispatch shape in
/// `SimPrefixKey`, not to relax this.
#[test]
fn prefix_key_may_omit_stamp_dispatch_only_while_it_is_a_process_constant() {
    let bbox = stock();
    let built = TriDexelStock::from_bounds(&bbox, 0.5);
    assert_eq!(
        built.stamp_dispatch,
        StampDispatch::default(),
        "a freshly built stock does not carry the process default — the prefix key \
         must then carry the dispatch shape, because two carves in one process can \
         no longer be assumed to have used the same kernel"
    );

    // The restored side: a snapshot is a clone, and a clone PRESERVES the mode
    // rather than re-deriving it. Harmless while the mode is constant; the
    // moment it is not, this is the edge a resumed prefix crosses.
    let cloned = built.clone();
    assert_eq!(
        cloned.stamp_dispatch, built.stamp_dispatch,
        "clone dropped the dispatch shape; a restored prefix would silently \
         re-derive it instead of carrying it"
    );

    // And the default itself must not move under a running process.
    assert_eq!(
        StampDispatch::default(),
        StampDispatch::default(),
        "StampDispatch::default() is not idempotent — it is no longer a process \
         constant and the OnceLock argument above is void"
    );
}

// ── CMP-23: the memo reaches the session door ───────────────────────────

mod common;

/// Two ladder rounds through `ProjectSession::run_simulation_memoized` hit
/// the memo.
///
/// CMP-23: the memo used to reach exactly one production caller, the GUI
/// compute worker, because `ProjectSession::run_simulation` offered no way
/// to pass a cache. The CLI ran the same fixpoint ladder the memo was built
/// for and paid a full replay on every round. This drives the new door the
/// way the CLI drives it — one cache, carried across rounds — and asserts
/// the cache is not inert.
///
/// Non-vacuity: `lookups` must be 2 (the second round consulted the cache)
/// and `entries_reused` must be non-zero (it actually skipped work). A door
/// that silently passed `None` would show a hit count of zero.
#[test]
fn a_session_ladder_hits_the_memo_on_its_second_round() {
    use rs_cam_core::compute::catalog::OperationConfig;
    use rs_cam_core::compute::operation_configs::PocketConfig;
    use rs_cam_core::session::SimulationOptions;

    let mut session = common::session::single_op_session(
        common::session::stock_over(20.0, 6.0),
        common::tools::endmill_tool_config(6.0),
        common::session::polygon_model(vec![common::session::square_polygon(15.0)], "square"),
        "Pocket 1",
        OperationConfig::Pocket(PocketConfig {
            floor: rs_cam_core::compute::floor::Floor::top(2.0),
            depth_per_pass: Some(1.0),
            ..PocketConfig::default()
        }),
    );
    // A second op, so round two's request has round one's as a PREFIX —
    // which is the shape the memo answers.
    let tool_id = session.list_tools()[0].id.raw();
    let model_id = session.models()[0].id;
    let second = common::session::toolpath_config(
        "Pocket 2",
        OperationConfig::Pocket(PocketConfig {
            floor: rs_cam_core::compute::floor::Floor::top(3.0),
            depth_per_pass: Some(1.0),
            ..PocketConfig::default()
        }),
        rs_cam_core::ids::ToolId::from_raw(tool_id),
        model_id,
    );
    let _ = session
        .apply(rs_cam_core::session::Command::AddToolpath(
            rs_cam_core::session::AddToolpathArgs {
                setup_index: 0,
                config: Box::new(second),
            },
        ))
        .expect("add the second toolpath");

    let cancel = AtomicBool::new(false);
    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let mut cache = SimPrefixCache::new();

    // Round one: only the first toolpath is generated, so only it simulates.
    common::session::generate(&mut session, 0);
    session
        .run_simulation_memoized(
            &opts,
            &cancel,
            Some(SimMemo {
                cache: &mut cache,
                store: true,
            }),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("round one simulates");

    // Round two: the second toolpath joins, exactly as a ladder round does.
    common::session::generate(&mut session, 1);
    session
        .run_simulation_memoized(
            &opts,
            &cancel,
            Some(SimMemo {
                cache: &mut cache,
                store: true,
            }),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("round two simulates");

    let stats = cache.stats();
    assert_eq!(
        stats.lookups, 2,
        "both rounds must consult the cache; a door that drops the memo \
         shows fewer lookups. stats = {stats:?}"
    );
    assert_eq!(
        stats.hits, 1,
        "round two's request has round one's as a prefix, so it must hit. \
         stats = {stats:?}"
    );
    assert!(
        stats.entries_reused > 0,
        "a hit that reuses no entry is an inert memo. stats = {stats:?}"
    );
}

// ── P1: the model mesh is keyed by content ──────────────────────────────

/// A wavy plate over the S5 stock, in the stock-relative frame of the
/// request (`SimReads::Viewer::deviation_models`). The stock top is at `z = 6`
/// in that frame and the passes cut 1 mm to 4.2 mm deep, so the plate at
/// about `z = 4.5` is near each column and the deviation passes write rows.
fn plate_mesh() -> rs_cam_core::mesh::TriangleMesh {
    let (nx, ny) = (9_u32, 7_u32);
    let mut vertices = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let x = 40.0 * f64::from(i) / f64::from(nx - 1);
            let y = 24.0 * f64::from(j) / f64::from(ny - 1);
            vertices.push(P3::new(x, y, 4.5 + 0.1 * (x * 0.3).sin() * (y * 0.2).cos()));
        }
    }
    let mut triangles = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = j * nx + i;
            triangles.push([a, a + 1, a + nx + 1]);
            triangles.push([a, a + nx + 1, a + nx]);
        }
    }
    rs_cam_core::mesh::TriangleMesh::from_raw(vertices, triangles)
}

/// The model in world coordinates: `relative` moved by `stock().min`. The
/// request takes the stock-relative mesh; the column door takes this one.
fn world_mesh(relative: &rs_cam_core::mesh::TriangleMesh) -> rs_cam_core::mesh::TriangleMesh {
    let min = stock().min;
    rs_cam_core::mesh::TriangleMesh::from_raw(
        relative
            .vertices
            .iter()
            .map(|v| P3::new(v.x + min.x, v.y + min.y, v.z + min.z))
            .collect(),
        relative.triangles.clone(),
    )
}

/// [`fingerprint`] plus the column deviations of every group tail
/// (`common::column_deviations::tail_column_deviations`). The run stores
/// no column deviations (sim perf 2026-12), so this hash reads them from
/// the checkpoints against `world_model`.
fn fingerprint_with_columns(
    result: &SimulationResult,
    world_model: &rs_cam_core::mesh::TriangleMesh,
) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fingerprint(result).hash(&mut h);
    let columns = common::column_deviations::tail_column_deviations(result, world_model);
    columns.len().hash(&mut h);
    for c in &columns {
        c.x.to_bits().hash(&mut h);
        c.y.to_bits().hash(&mut h);
        c.dev.to_bits().hash(&mut h);
        c.top_z.to_bits().hash(&mut h);
        c.group.hash(&mut h);
        c.row.hash(&mut h);
        c.col.hash(&mut h);
    }
    h.finish()
}

/// Two memo rounds with a model mesh: round one over 3 passes with a new
/// `Arc` of `first`, then round one drops; round two over 5 passes with a
/// new `Arc` of `second`. Returns the stats, the fingerprint of round two,
/// the fingerprint of a cold run of the round-two request, and round two.
/// Both fingerprints include the column deviations of the group tails
/// against the world model of `second`.
fn mesh_rounds(
    first: &rs_cam_core::mesh::TriangleMesh,
    second: &rs_cam_core::mesh::TriangleMesh,
) -> (
    rs_cam_core::compute::sim_prefix::SimPrefixStats,
    u64,
    u64,
    SimulationResult,
) {
    let chain = chain(5);
    let mut cache = SimPrefixCache::new();
    {
        let mut round1 = request(&chain, 3);
        round1.reads = SimReads::Viewer {
            deviation_models: vec![Arc::new(first.clone())],
        };
        let _ = run_memo(&round1, &mut cache, true);
        // `round1` and the only strong `Arc` of its mesh drop here, as the
        // request of `ProjectSession::run_simulation_memoized` does.
    }
    assert!(cache.is_populated(), "round 1 must leave a snapshot");

    let mut round2 = request(&chain, 5);
    round2.reads = SimReads::Viewer {
        deviation_models: vec![Arc::new(second.clone())],
    };
    let resumed = run_memo(&round2, &mut cache, true);
    let fresh = run(&round2);
    let world = world_mesh(second);
    (
        cache.stats(),
        fingerprint_with_columns(&resumed, &world),
        fingerprint_with_columns(&fresh, &world),
        resumed,
    )
}

/// P1 (a): a new `Arc` of an equal mesh hits, and the resumed result equals
/// a cold run, bit for bit. Before P1 the key held the mesh by `Weak`
/// identity, and the session door builds a new `Arc` for each request, so
/// the memo never hit on a project with a mesh model (`P0_REPORT.md`).
#[test]
fn an_equal_mesh_in_a_new_arc_hits_p1() {
    let mesh = plate_mesh();
    let (stats, resumed, fresh, result) = mesh_rounds(&mesh, &mesh);
    assert_eq!(
        stats.hits, 1,
        "an equal mesh in a new Arc must hit. stats = {stats:?}"
    );
    assert_eq!(
        stats.entries_reused, 3,
        "the three round-1 entries must be reused. stats = {stats:?}"
    );
    assert_eq!(
        resumed, fresh,
        "a resumed simulation must be indistinguishable from a full replay"
    );
    // Non-vacuity: the simulation reads the mesh, so the equality above
    // covers both deviation passes.
    let deviations = result
        .display
        .as_ref()
        .and_then(|d| d.deviations.as_ref())
        .expect("vertex deviations");
    assert!(
        deviations.iter().any(|d| *d != 0.0),
        "the vertex deviation pass must read the mesh"
    );
    let columns = common::column_deviations::tail_column_deviations(&result, &world_mesh(&mesh));
    assert!(
        !columns.is_empty(),
        "the column deviation pass must read the mesh"
    );
}

/// P1 (b): one vertex coordinate one ulp away misses. The counts are equal,
/// so only the digest can see it.
#[test]
fn a_mesh_one_ulp_away_misses_p1() {
    let mesh = plate_mesh();
    let mut vertices = mesh.vertices.clone();
    let v = &mut vertices[10];
    v.z = f64::from_bits(v.z.to_bits() + 1);
    let moved = rs_cam_core::mesh::TriangleMesh::from_raw(vertices, mesh.triangles.clone());
    let (stats, resumed, fresh, _) = mesh_rounds(&mesh, &moved);
    assert_eq!(
        stats.hits, 0,
        "a mesh with one moved vertex must miss. stats = {stats:?}"
    );
    assert_eq!(stats.lookups, 2);
    assert_eq!(resumed, fresh);
}

/// P1 (c): two indices of one triangle swapped misses. The vertices and the
/// counts are equal, so only the index part of the digest can see it.
#[test]
fn a_mesh_with_swapped_indices_misses_p1() {
    let mesh = plate_mesh();
    let mut triangles = mesh.triangles.clone();
    triangles[5].swap(1, 2);
    let rewound = rs_cam_core::mesh::TriangleMesh::from_raw(mesh.vertices.clone(), triangles);
    let (stats, resumed, fresh, _) = mesh_rounds(&mesh, &rewound);
    assert_eq!(
        stats.hits, 0,
        "a mesh with swapped indices must miss. stats = {stats:?}"
    );
    assert_eq!(stats.lookups, 2);
    assert_eq!(resumed, fresh);
}

/// P1 (d): a session with a mesh model hits on its second round through
/// `ProjectSession::run_simulation_memoized`. Before mesh on request the
/// door built a new translated mesh `Arc` for each request, so only a
/// content key could hit. The door is `SimReads::Batch` now: it reads no
/// model, and it still hits.
#[test]
fn a_session_with_a_mesh_model_hits_on_its_second_round_p1() {
    use rs_cam_core::compute::catalog::OperationConfig;
    use rs_cam_core::compute::operation_configs::PocketConfig;
    use rs_cam_core::session::{ProjectSessionBuilder, SimulationOptions};

    let pocket = |name: &str, floor: f64, tool_id, model_id| {
        common::session::toolpath_config(
            name,
            OperationConfig::Pocket(PocketConfig {
                floor: rs_cam_core::compute::floor::Floor::top(floor),
                depth_per_pass: Some(1.0),
                ..PocketConfig::default()
            }),
            tool_id,
            model_id,
        )
    };
    let mut stock = common::session::stock_over(20.0, 6.0);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool_idx = builder.add_tool(common::tools::endmill_tool_config(6.0));
    let tool_id = rs_cam_core::ids::ToolId::from_raw(builder.tools()[tool_idx].id.raw());
    let model_id = builder.add_model(common::session::polygon_model(
        vec![common::session::square_polygon(15.0)],
        "square",
    ));
    // The mesh model: the first model with a mesh is the reference model of
    // the simulation.
    let _ = builder.add_model(common::session::mesh_model(plate_mesh(), "plate"));
    let _ = builder
        .add_toolpath(0, pocket("Pocket 1", 2.0, tool_id, model_id))
        .expect("add the first toolpath");
    let _ = builder
        .add_toolpath(0, pocket("Pocket 2", 3.0, tool_id, model_id))
        .expect("add the second toolpath");
    let mut session = builder.build();
    assert!(
        session.models().iter().any(|m| m.mesh.is_some()),
        "the fixture must hold a mesh model"
    );

    let cancel = AtomicBool::new(false);
    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let mut cache = SimPrefixCache::new();
    common::session::generate(&mut session, 0);
    let _ = session
        .run_simulation_memoized(
            &opts,
            &cancel,
            Some(SimMemo {
                cache: &mut cache,
                store: true,
            }),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("round one simulates");
    common::session::generate(&mut session, 1);
    let result = session
        .run_simulation_memoized(
            &opts,
            &cancel,
            Some(SimMemo {
                cache: &mut cache,
                store: true,
            }),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("round two simulates");
    assert!(
        result.display.is_none(),
        "the session door is a batch surface: no display mesh, no deviations"
    );

    let stats = cache.stats();
    assert_eq!(stats.lookups, 2, "stats = {stats:?}");
    assert_eq!(
        stats.hits, 1,
        "a session with a mesh model must hit on round two. stats = {stats:?}"
    );
    assert!(stats.entries_reused > 0, "stats = {stats:?}");
}
