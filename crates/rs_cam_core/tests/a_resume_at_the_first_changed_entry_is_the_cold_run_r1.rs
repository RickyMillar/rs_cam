//! R1-lite sentry (`planning/sim_perf_2026-12-09/R1_R2_DESIGN.md`, R1.3 and
//! R1.6): after an edit of one entry, the next simulation resumes at the
//! first entry that differs, inside the last group of the snapshot.
//!
//! Two claims, and each needs the other:
//!
//! 1. **The cold run.** The resumed result is bit-equal to a run with no
//!    memo. The fingerprint destructures `SimulationResult` with no `..`, so
//!    a new result field stops this build until it is hashed.
//! 2. **The resume.** The run carves only the entries from the first
//!    changed entry on. The phase callback names each carved entry, the
//!    first checkpoints are the `Arc`s of the round-1 result, and the
//!    counter `entries_reused` grows by the matched entries.
//!
//! R1 stage 2 adds two claims: the memo counts each grid it keeps alive at
//! full cost, so the size ceiling refuses a snapshot whose shared grids pass
//! it; and a resume at entry 0 of the last group applies the stock changes
//! of that group once.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::budget::estimate::{Admission, held_stock_bytes};
use rs_cam_core::compute::sim_prefix::{SimMemo, SimPrefixCache};
use rs_cam_core::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationRequest, SimulationResult, run_simulation,
    run_simulation_memoized,
};
use rs_cam_core::compute::stock_change::{
    ResolvedStockChange, StockChange, StockChangeOp, StockChangeSource, StockGeometry,
};
use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P2, P3};
use rs_cam_core::ids::{ModelId, SetupId, StockChangeId, ToolpathId};
use rs_cam_core::material::Material;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::stock::simulation_cut::SimulationCutSample;
use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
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

/// A raster of three lanes from `y0` at `depth`. With `dip`, the path ends
/// with a rapid down into stock that no pass of this file cuts (Y 21,
/// Z -0.5), so the walk records a rapid collision for the entry.
fn raster(y0: f64, depth: f64, dip: bool) -> Arc<AnnotatedToolpath> {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(3.0, y0, 5.0));
    for lane in 0..3 {
        let y = y0 + 2.0 * f64::from(lane);
        let (x_a, x_b) = if lane % 2 == 0 {
            (3.0, 37.0)
        } else {
            (37.0, 3.0)
        };
        tp.feed_to(P3::new(x_a, y, depth), 900.0);
        tp.feed_to(P3::new(x_b, y, depth), 900.0);
    }
    tp.rapid_to(P3::new(37.0, y0, 5.0));
    if dip {
        tp.rapid_to(P3::new(37.0, 21.0, 5.0));
        tp.rapid_to(P3::new(37.0, 21.0, -0.5));
        tp.rapid_to(P3::new(37.0, 21.0, 5.0));
    }
    Arc::new(AnnotatedToolpath::new(tp))
}

/// Pass `index` of the base chain: lanes at Y `2 + 3 index`, deeper for each
/// pass. Passes 2 and 3 end with the rapid dip, so the entries at and after
/// the edit carry rapid collisions.
fn pass(index: usize) -> Arc<AnnotatedToolpath> {
    let i = index as f64;
    raster(2.0 + 3.0 * i, -1.0 - 0.8 * i, index >= 2)
}

/// The edited form of pass `index`: the same lanes, 0.9 mm deeper.
fn edited(index: usize) -> Arc<AnnotatedToolpath> {
    let i = index as f64;
    raster(2.0 + 3.0 * i, -1.9 - 0.8 * i, index >= 2)
}

fn entry(index: usize, annotated: &Arc<AnnotatedToolpath>) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(index + 1),
        name: format!("Pass{index}"),
        annotated: Arc::clone(annotated),
        tool: Arc::new(tool()),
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

/// A request whose groups take the entries of `chain` named by `layout`.
fn request(chain: &[Arc<AnnotatedToolpath>], layout: &[&[usize]]) -> SimulationRequest {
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
        // A viewer run: the fingerprint covers the composite mesh too.
        reads: rs_cam_core::compute::simulate::SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    }
}

fn cold(req: &SimulationRequest) -> SimulationResult {
    run_simulation(req, Admission::unbudgeted(), &AtomicBool::new(false)).expect("simulation")
}

/// One memoized run. The second value names each entry the run carved, in
/// order, from the phase text "Simulate <name>" (`run_simulation_memoized`).
fn memo_run(
    req: &SimulationRequest,
    cache: &mut SimPrefixCache,
) -> (SimulationResult, Vec<String>) {
    let mut carved = Vec::new();
    let result = run_simulation_memoized(
        req,
        Admission::unbudgeted(),
        &AtomicBool::new(false),
        |phase| {
            if let Some(name) = phase.strip_prefix("Simulate ") {
                carved.push(name.to_owned());
            }
        },
        Some(SimMemo { cache, store: true }),
    )
    .expect("simulation");
    (result, carved)
}

// ── Fingerprint ─────────────────────────────────────────────────────────

/// A bit fingerprint over every field of a `SimulationResult`. Floats go in
/// by `to_bits`, or by `Debug` and JSON text, which print the shortest text
/// that reads back to the same bits.
fn fingerprint(result: &SimulationResult) -> u64 {
    let SimulationResult {
        display,
        total_moves,
        boundaries,
        checkpoints,
        rapid_collisions,
        rapid_collision_move_indices,
        cut_trace,
        column_grid_cell_mm,
        prior_stocks,
        prior_stock_sources,
        display_degrade,
        group_starts,
        stock_change_volumes,
        obstacle_collisions,
        non_centre_cutting_descents,
        flute_overreach,
        body_contacts,
        undecided_rapids,
        thin_wood,
    } = result;
    let display = display.as_ref().expect("an R1 run is a viewer run");
    let (mesh, deviations) = (&display.mesh, &display.deviations);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    total_moves.hash(&mut h);
    column_grid_cell_mm.to_bits().hash(&mut h);
    mesh.vertices.len().hash(&mut h);
    for v in &mesh.vertices {
        v.to_bits().hash(&mut h);
    }
    mesh.indices.hash(&mut h);
    for c in &mesh.colors {
        c.to_bits().hash(&mut h);
    }
    format!("{deviations:?}").hash(&mut h);
    format!("{boundaries:?}").hash(&mut h);
    checkpoints.len().hash(&mut h);
    for cp in checkpoints {
        cp.boundary_index.hash(&mut h);
        cp.group_ordinal.hash(&mut h);
        hash_stock(
            &mut h,
            cp.stock.held().expect("a viewer run keeps every stock"),
        );
        let cp_mesh = cp.build_mesh().expect("a viewer run keeps every stock");
        for v in &cp_mesh.vertices {
            v.to_bits().hash(&mut h);
        }
        cp_mesh.indices.hash(&mut h);
        format!("{:?}", cp.mesh_stock_min).hash(&mut h);
        cp.mesh_drill_ops.len().hash(&mut h);
        cp.mesh_frame.is_some().hash(&mut h);
        cp.stock_local_to_global.is_some().hash(&mut h);
    }
    format!("{rapid_collisions:?}").hash(&mut h);
    rapid_collision_move_indices.hash(&mut h);
    match cut_trace {
        Some(trace) => serde_json::to_vec(trace.as_ref())
            .expect("trace serialises")
            .hash(&mut h),
        None => 0_u8.hash(&mut h),
    }
    let mut ids: Vec<ToolpathId> = prior_stocks.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        id.hash(&mut h);
        hash_stock(&mut h, &prior_stocks[&id]);
    }
    let mut sources: Vec<String> = prior_stock_sources
        .iter()
        .map(|(id, source)| format!("{id:?}={source:?}"))
        .collect();
    sources.sort_unstable();
    sources.hash(&mut h);
    format!("{display_degrade:?}").hash(&mut h);
    format!("{group_starts:?}").hash(&mut h);
    format!("{stock_change_volumes:?}").hash(&mut h);
    format!("{obstacle_collisions:?}").hash(&mut h);
    format!("{non_centre_cutting_descents:?}").hash(&mut h);
    format!("{flute_overreach:?}").hash(&mut h);
    format!("{body_contacts:?}").hash(&mut h);
    format!("{undecided_rapids:?}").hash(&mut h);
    format!("{thin_wood:?}").hash(&mut h);
    h.finish()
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

/// R1.6: four entries in one group. Entry 2 changes (a new `Arc`, a deeper
/// cut). The memo run resumes at entry 2 and equals the cold run.
#[test]
fn an_edit_of_entry_2_resumes_at_entry_2() {
    let chain: Vec<_> = (0..4).map(pass).collect();
    let mut cache = SimPrefixCache::new();
    let (round1, carved1) = memo_run(&request(&chain, &[&[0, 1, 2, 3]]), &mut cache);
    assert_eq!(carved1, ["Pass0", "Pass1", "Pass2", "Pass3"]);
    assert!(cache.is_populated(), "round 1 must leave a snapshot");
    // Non-vacuity of the rapid check: the entries from the edit on carry
    // rapid collisions, so a resume that keeps them gives a second copy.
    let edit_start = round1.boundaries[2].start_move;
    assert!(
        round1
            .rapid_collision_move_indices
            .iter()
            .any(|&index| index >= edit_start),
        "the fixture must give a rapid collision at or after entry 2"
    );

    let mut chain2 = chain;
    chain2[2] = edited(2);
    let req = request(&chain2, &[&[0, 1, 2, 3]]);
    let before = cache.stats();
    let (resumed, carved) = memo_run(&req, &mut cache);
    let after = cache.stats();

    assert_eq!(
        after.hits - before.hits,
        1,
        "the edit must resume, not miss"
    );
    assert_eq!(
        after.entries_reused - before.entries_reused,
        2,
        "entries 0 and 1 are reused"
    );
    assert_eq!(carved, ["Pass2", "Pass3"], "only entries 2 and 3 carve");
    for k in 0..2 {
        assert!(
            Arc::ptr_eq(&resumed.checkpoints[k], &round1.checkpoints[k]),
            "checkpoint {k} is the round-1 Arc"
        );
    }

    let fresh = cold(&req);
    assert_eq!(
        fingerprint(&resumed),
        fingerprint(&fresh),
        "a resume at entry 2 must be the cold run"
    );
    // Non-vacuity of the fingerprint.
    assert_eq!(resumed.checkpoints.len(), 4);
    let trace = resumed.cut_trace.as_ref().expect("trace");
    assert!(trace.samples.len() > 500, "{} samples", trace.samples.len());
    assert_ne!(
        fingerprint(&round1),
        fingerprint(&fresh),
        "the edit must change the result"
    );
}

/// R1.3: an edit in the last group of two resumes inside that group. The
/// per-group state of group 0 stays as the snapshot holds it.
#[test]
fn an_edit_in_the_last_group_resumes_inside_it() {
    let chain: Vec<_> = (0..4).map(pass).collect();
    let layout: &[&[usize]] = &[&[0, 1], &[2, 3]];
    let mut cache = SimPrefixCache::new();
    let (_round1, _) = memo_run(&request(&chain, layout), &mut cache);

    let mut chain2 = chain;
    chain2[3] = edited(3);
    let req = request(&chain2, layout);
    let before = cache.stats();
    let (resumed, carved) = memo_run(&req, &mut cache);
    let after = cache.stats();
    assert_eq!(after.hits - before.hits, 1);
    assert_eq!(
        after.entries_reused - before.entries_reused,
        3,
        "group 0 in full and entry 0 of group 1 are reused"
    );
    assert_eq!(carved, ["Pass3"]);
    assert_eq!(fingerprint(&resumed), fingerprint(&cold(&req)));
}

/// R1.3: the resume stays inside the last group of the snapshot. An edit in
/// an earlier group replays from the start, and the result is the cold run.
#[test]
fn an_edit_in_an_earlier_group_replays_from_the_start() {
    let chain: Vec<_> = (0..4).map(pass).collect();
    let layout: &[&[usize]] = &[&[0, 1], &[2, 3]];
    let mut cache = SimPrefixCache::new();
    let (_round1, _) = memo_run(&request(&chain, layout), &mut cache);

    let mut chain2 = chain;
    chain2[1] = edited(1);
    let req = request(&chain2, layout);
    let before = cache.stats();
    let (resumed, carved) = memo_run(&req, &mut cache);
    let after = cache.stats();
    assert_eq!(after.hits - before.hits, 0, "an earlier group must miss");
    assert_eq!(carved, ["Pass0", "Pass1", "Pass2", "Pass3"]);
    assert_eq!(fingerprint(&resumed), fingerprint(&cold(&req)));
}

/// An edit of the first entry of the only group reuses nothing: a miss,
/// and the full run is the cold run.
#[test]
fn an_edit_of_the_first_entry_misses() {
    let chain: Vec<_> = (0..3).map(pass).collect();
    let mut cache = SimPrefixCache::new();
    let _ = memo_run(&request(&chain, &[&[0, 1, 2]]), &mut cache);

    let mut chain2 = chain;
    chain2[0] = edited(0);
    let req = request(&chain2, &[&[0, 1, 2]]);
    let before = cache.stats();
    let (resumed, carved) = memo_run(&req, &mut cache);
    assert_eq!(cache.stats().hits - before.hits, 0);
    assert_eq!(carved, ["Pass0", "Pass1", "Pass2"]);
    assert_eq!(fingerprint(&resumed), fingerprint(&cold(&req)));
}

/// R1 stage 2: the memo counts what it keeps alive at full cost. The held
/// count covers each distinct checkpoint grid and the owned cut samples, so
/// a ceiling below that sum refuses the snapshot, and the next run misses.
/// A ceiling over the held count keeps it.
#[test]
fn the_size_ceiling_counts_the_shared_grids_r1() {
    let chain: Vec<_> = (0..4).map(pass).collect();
    let req = request(&chain, &[&[0, 1, 2, 3]]);
    let mut cache = SimPrefixCache::new();
    let (round1, _) = memo_run(&req, &mut cache);
    assert!(
        cache.is_populated(),
        "the default ceiling keeps the snapshot"
    );
    let held = cache.stats().held_bytes;

    let mut seen = HashSet::new();
    let shared: u64 = round1
        .checkpoints
        .iter()
        .filter_map(|checkpoint| checkpoint.stock.held())
        .filter(|stock| seen.insert(Arc::as_ptr(stock)))
        .map(|stock| held_stock_bytes(stock))
        .sum();
    assert_eq!(seen.len(), 4, "four distinct checkpoint grids");
    let shared = usize::try_from(shared).expect("fits usize");
    let samples = round1.cut_trace.as_ref().expect("trace").samples.len()
        * std::mem::size_of::<SimulationCutSample>();
    let floor = shared + samples;
    assert!(
        held >= floor,
        "the held count {held} must cover the shared grids {shared} and the samples {samples}"
    );

    // Under the floor: refused before capture, and the next run misses.
    let mut refused = SimPrefixCache::new();
    refused.max_bytes = floor - 1;
    let _ = memo_run(&req, &mut refused);
    assert!(
        !refused.is_populated(),
        "a snapshot over the ceiling is not kept"
    );
    assert_eq!(refused.stats().size_refusals, 1);
    let (_, carved) = memo_run(&req, &mut refused);
    assert_eq!(refused.stats().hits, 0, "a refused snapshot is a miss");
    assert_eq!(carved, ["Pass0", "Pass1", "Pass2", "Pass3"]);

    // Over the held count: kept.
    let mut kept = SimPrefixCache::new();
    kept.max_bytes = 2 * held;
    let _ = memo_run(&req, &mut kept);
    assert!(kept.is_populated(), "a snapshot under the ceiling is kept");
    assert_eq!(kept.stats().size_refusals, 0);
}

/// An outline fill over the lanes of pass 0, at the stock top.
fn fill_over_pass_0() -> ResolvedStockChange {
    ResolvedStockChange {
        setup_id: SetupId::from_raw(0),
        change: StockChange {
            id: StockChangeId::from_raw(1),
            name: "Fill".to_owned(),
            enabled: true,
            op: StockChangeOp::Add,
            geometry: StockGeometry::OutlineFill {
                model_ids: vec![ModelId::from_raw(1)],
                level_z: 0.0,
            },
            material: Material::Custom {
                name: "Filler".to_owned(),
                feed_scale_factor: 1.0,
            },
            display_colour: None,
            cut_as: Default::default(),
        },
        sources: vec![StockChangeSource::Outlines(Arc::new(vec![Polygon2::new(
            vec![
                P2::new(1.25, 0.25),
                P2::new(38.75, 0.25),
                P2::new(38.75, 7.75),
                P2::new(1.25, 7.75),
            ],
        )]))],
    }
}

/// R1 stage 2 (open point 5): two groups, the first exact, and an edit of
/// entry 0 of the last group. The last group has a stock change. The resume
/// restores the group stock from the prior stock of entry 0, which holds
/// the change, so the change applies once: one volume record, and the
/// result is the cold run.
#[test]
fn an_edit_of_entry_0_of_the_last_group_applies_its_stock_change_once() {
    let chain: Vec<_> = (0..4).map(pass).collect();
    let layout: &[&[usize]] = &[&[0, 1], &[2, 3]];
    // The source key is an identity key: the session holds one source
    // `Arc` between runs, so each request clones the one change.
    let fill = fill_over_pass_0();
    let with_change = |chain: &[Arc<AnnotatedToolpath>]| {
        let mut req = request(chain, layout);
        req.groups[1].stock_changes = vec![fill.clone()];
        req
    };
    let mut cache = SimPrefixCache::new();
    let (round1, _) = memo_run(&with_change(&chain), &mut cache);
    assert_eq!(
        round1.stock_change_volumes.len(),
        1,
        "one change, one record"
    );
    assert!(
        round1.stock_change_volumes[0].added_mm3 > 0.0,
        "the fill must add material (the cuts of pass 0 lie under it)"
    );

    let mut chain2 = chain;
    chain2[2] = edited(2);
    let req = with_change(&chain2);
    let before = cache.stats();
    let (resumed, carved) = memo_run(&req, &mut cache);
    let after = cache.stats();
    assert_eq!(
        after.hits - before.hits,
        1,
        "the edit must resume, not miss"
    );
    assert_eq!(
        after.entries_reused - before.entries_reused,
        2,
        "group 0 in full is reused"
    );
    assert_eq!(carved, ["Pass2", "Pass3"]);
    let fresh = cold(&req);
    assert_eq!(
        resumed.stock_change_volumes.len(),
        1,
        "the stock change of the group applies once"
    );
    assert_eq!(
        format!("{:?}", resumed.stock_change_volumes),
        format!("{:?}", fresh.stock_change_volumes)
    );
    assert_eq!(
        fingerprint(&resumed),
        fingerprint(&fresh),
        "a resume at entry 0 of the last group must be the cold run"
    );
}
