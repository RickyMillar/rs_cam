//! Sim perf item D (`planning/sim_perf_2026-12-09/HANDOVER.md` 7.5,
//! operator ruling OR6): when the memory preflight refuses a simulation at
//! display stride 1 and a larger display stride makes it fit, the run takes
//! that stride and states it. A job that fits at stride 1 does not change.
//! The stock, the cut trace and the prior stocks never read the stride.
//!
//! Three claims:
//!
//! 1. The decision (`admit`, sim perf item C) gives stride 1 when today's
//!    preflight passes, the smallest stride that passes the same test when
//!    it refuses, and the refusal of today when no stride passes.
//! 2. A run at the stride the decision gives has the same cut trace, the
//!    same prior stocks and the same final stock, bit for bit, as the run at
//!    stride 1. Only the display mesh is smaller, and the result names the
//!    stride.
//! 3. At stride 1 the stride-aware estimate gives the bytes of today's
//!    formula for every grid.
//!
//! Every budget here comes from the estimate itself. No byte count is typed.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::budget::estimate::{
    Admission, PreflightRefusal, SimulationLoad, SimulationNeed, admit, dexel_cell_bytes,
    mesh_cell_bytes, move_bytes, preflight_simulation, scrub_top_list_bytes, trace_sample_bytes,
};
use rs_cam_core::budget::{MemoryBudget, MemoryRoom};
use rs_cam_core::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationRequest, SimulationResult, run_simulation,
};
use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::stock::stock_mesh::DisplayMeshDegrade;
use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

// ── Claim 1: the decision ───────────────────────────────────────────────

fn bbox(w: f64, d: f64) -> BoundingBox3 {
    BoundingBox3 {
        min: P3::new(0.0, 0.0, -10.0),
        max: P3::new(w, d, 0.0),
    }
}

fn load(e: u64, g: u64) -> SimulationLoad {
    SimulationLoad {
        simulated_toolpaths: e,
        setup_groups: g,
        // Kept grids (stage 2): a viewer run holds E + G grids.
        held_grids: e + g,
        snapshot_grids: 0,
        moves: 1_000,
        trace_samples: 2_000,
        prefix_snapshot: false,
        // The stride is a display decision: only a viewer need has one.
        display: rs_cam_core::compute::simulate::SimReadsKind::Viewer,
        model_copy_bytes: 0,
    }
}

fn need() -> SimulationNeed {
    SimulationNeed::over_largest([&bbox(100.0, 50.0)], 0.5, load(4, 1))
}

#[test]
fn the_decision_takes_the_smallest_stride_that_fits_or_refuses_as_today() {
    let need = need();
    let at_one = need.bytes();
    let at_two = need.bytes_at_stride(2);
    assert!(at_two < at_one, "stride 2 holds less: {at_two} vs {at_one}");
    let baseline = at_one / 4;

    // estimate(2) <= allowance < estimate(1): stride 2, and today refuses.
    let tight = MemoryBudget::with_limit(baseline + at_two);
    assert!(preflight_simulation(&tight, baseline, &need).is_err());
    assert_eq!(preflight_display_stride(&tight, baseline, &need), Ok(2));

    // A budget that fits at stride 1: stride 1, as today.
    let roomy = MemoryBudget::with_limit(baseline + at_one);
    assert_eq!(preflight_simulation(&roomy, baseline, &need), Ok(()));
    assert_eq!(preflight_display_stride(&roomy, baseline, &need), Ok(1));
    assert_eq!(
        preflight_display_stride(&MemoryBudget::UNLIMITED, u64::MAX, &need),
        Ok(1)
    );

    // A budget between two strides: the answer is the smallest that fits.
    let mid = MemoryBudget::with_limit(baseline + need.bytes_at_stride(5));
    let k = preflight_display_stride(&mid, baseline, &need).expect("stride 5 fits");
    assert!((2..=5).contains(&k), "k = {k}");
    assert!(baseline + need.bytes_at_stride(k) <= baseline + need.bytes_at_stride(5));
    assert!(
        baseline + need.bytes_at_stride(k - 1) > baseline + need.bytes_at_stride(5),
        "stride {} also fits, so {k} is not the smallest",
        k - 1
    );

    // A budget under the estimate at the cap: the refusal of today, same value.
    let cap = need.display_stride_cap();
    let (rows, cols) = need.grid_dims();
    assert_eq!(u64::from(cap), rows.max(cols));
    assert_eq!(
        need.bytes_at_stride(cap),
        need.bytes_at_stride(cap.saturating_add(7)),
        "a stride past the cap changes nothing"
    );
    let under_cap = MemoryBudget::with_limit(baseline + need.bytes_at_stride(cap) - 1);
    let today = preflight_simulation(&under_cap, baseline, &need).expect_err("today refuses");
    assert_eq!(
        preflight_display_stride(&under_cap, baseline, &need),
        Err(today)
    );
}

// ── Claim 3: stride 1 is the estimate of today ──────────────────────────

/// The formula of `SimulationLoad::estimate`, written out term by term.
/// At HEAD `e8b9f0d13` it was
/// `2 E dexel + G dexel + G mesh + (2 mesh + dexel) + moves + trace`. Item A
/// removed the checkpoint stock (`E dexel`) and books the scrub stock
/// beside the live stock (`dexel + top`):
/// `E dexel + G dexel + G mesh + (2 mesh + 2 dexel + top) + moves + trace`.
fn estimate_of_today(load: &SimulationLoad, cells: u64) -> u64 {
    let dexel = cells * dexel_cell_bytes();
    let mesh = cells * mesh_cell_bytes();
    let top = cells * scrub_top_list_bytes();
    let e = load.simulated_toolpaths;
    let g = load.setup_groups;
    e * dexel
        + g * dexel
        + g * mesh
        + (2 * mesh + 2 * dexel + top)
        + load.moves * move_bytes()
        + load.trace_samples * trace_sample_bytes()
}

#[test]
fn stride_one_gives_the_bytes_of_today_for_every_grid() {
    // (width, depth, cell): square, wide, deep, a cell that does not divide
    // the extent, a zero depth, and a grid of 400 M cells (the old
    // ceiling clamped it; since sim perf item A no grid has a cap).
    let grids = [
        (100.0, 100.0, 0.5),
        (300.0, 40.0, 0.25),
        (40.0, 300.0, 0.3),
        (123.4, 56.7, 0.7),
        (80.0, 0.0, 0.5),
        (2_000.0, 2_000.0, 0.1),
    ];
    for (w, d, cell) in grids {
        for (e, g) in [(1, 1), (4, 1), (9, 1), (6, 3)] {
            let load = load(e, g);
            let need = SimulationNeed::over_largest([&bbox(w, d)], cell, load);
            let (rows, cols) = need.grid_dims();
            assert_eq!(rows * cols, need.cells(), "{w} x {d} at {cell}");
            let today = estimate_of_today(&load, need.cells());
            assert_eq!(need.bytes(), today, "{w} x {d} at {cell}, E {e}, G {g}");
            assert_eq!(
                need.bytes_at_stride(1),
                today,
                "{w} x {d} at {cell}, E {e}, G {g}"
            );
            assert_eq!(need.bytes_at_stride(0), today, "stride 0 is stride 1");
        }
    }
}

// ── Claim 2: the stride reaches the display mesh only ──────────────────

fn tool() -> ToolDefinition {
    ToolDefinition::new(
        Box::new(FlatEndmill::new(6.0, 25.0)),
        6.0,
        45.0,
        2,
        ToolMaterial::Carbide,
    )
}

/// A raster pass; each pass cuts deeper and further along Y.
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

fn entry(index: usize) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(index + 1),
        name: format!("Pass{index}"),
        annotated: pass(index),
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

/// Three passes in one group, display stride 1: the request a builder
/// makes before the decision.
fn request() -> SimulationRequest {
    SimulationRequest {
        groups: vec![SimGroupEntry {
            toolpaths: (0..3).map(entry).collect(),
            direction: StockCutDirection::FromTop,
            local_stock_bbox: None,
            local_to_global: None,
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        }],
        stock_bbox: BoundingBox3 {
            min: P3::new(0.0, 0.0, -6.0),
            max: P3::new(40.0, 24.0, 0.0),
        },
        stock_top_z: 0.0,
        resolution: 0.5,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5000.0,
        // A viewer run: the stride acts on the display mesh.
        reads: rs_cam_core::compute::simulate::SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        kinematics: None,
    }
}

/// The admission of `need` under `budget` beside `baseline`: the one
/// decision (sim perf item C, `admit`) on a room with that baseline.
fn admission_of(
    budget: &MemoryBudget,
    baseline: u64,
    need: &SimulationNeed,
) -> Result<Admission, PreflightRefusal> {
    let room = MemoryRoom {
        budget: *budget,
        idle_baseline_bytes: Some(baseline),
        system_bytes: None,
    };
    admit(&room, need)
}

/// The display stride that the decision gives.
fn preflight_display_stride(
    budget: &MemoryBudget,
    baseline: u64,
    need: &SimulationNeed,
) -> Result<u32, PreflightRefusal> {
    admission_of(budget, baseline, need).map(Admission::display_stride)
}

fn run(request: &SimulationRequest) -> SimulationResult {
    run_at(request, Admission::unbudgeted())
}

/// The run at the stride of `admission`, as the viz lane runs it.
fn run_at(request: &SimulationRequest, admission: Admission) -> SimulationResult {
    run_simulation(request, admission, &AtomicBool::new(false)).expect("simulation")
}

fn stock_bits(stock: &TriDexelStock) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let g = &stock.z_grid;
    g.rows.hash(&mut h);
    g.cols.hash(&mut h);
    g.cell_size.to_bits().hash(&mut h);
    g.cell_count().hash(&mut h);
    for ray in g.rays() {
        ray.len().hash(&mut h);
        for seg in ray.iter() {
            seg.enter.to_bits().hash(&mut h);
            seg.exit.to_bits().hash(&mut h);
        }
    }
    for t in &g.conservative_top {
        t.to_bits().hash(&mut h);
    }
    h.finish()
}

fn prior_stock_bits(result: &SimulationResult) -> Vec<(ToolpathId, u64)> {
    let mut rows: Vec<(ToolpathId, u64)> = result
        .prior_stocks
        .iter()
        .map(|(id, stock)| (*id, stock_bits(stock)))
        .collect();
    rows.sort_unstable_by_key(|(id, _)| *id);
    rows
}

fn trace_bytes(result: &SimulationResult) -> Vec<u8> {
    serde_json::to_vec(result.cut_trace.as_ref().expect("a trace").as_ref())
        .expect("the trace serialises")
}

#[test]
fn a_degraded_run_cuts_as_the_full_run_and_states_its_stride() {
    let full_request = request();
    let need = SimulationNeed::of_request(&full_request);
    // Baseline 0, and a limit that holds the run at stride 2 only.
    let budget = MemoryBudget::with_limit(need.bytes_at_stride(2));
    let admission = admission_of(&budget, 0, &need).expect("stride 2 fits");
    let stride = admission.display_stride();
    assert_eq!(stride, 2);

    let full = run(&full_request);
    let strided = run_at(&request(), admission);

    // Non-vacuity: the fixture cuts.
    let trace = full.cut_trace.as_ref().expect("a trace");
    assert!(trace.samples.len() > 100, "{} samples", trace.samples.len());
    assert!(trace.summary.total_removed_volume_est_mm3 > 10.0);
    assert_eq!(full.checkpoints.len(), 3);
    assert_eq!(prior_stock_bits(&full).len(), 3);

    // The cut record and every stock: bit for bit.
    assert!(
        trace_bytes(&full) == trace_bytes(&strided),
        "the cut trace reads the stride"
    );
    assert_eq!(
        prior_stock_bits(&full),
        prior_stock_bits(&strided),
        "a prior stock reads the stride"
    );
    assert_eq!(full.checkpoints.len(), strided.checkpoints.len());
    // Item A: the scrub stock is built from the checkpoint on demand.
    let bbox = request().stock_bbox;
    for (a, b) in full.checkpoints.iter().zip(&strided.checkpoints) {
        assert_eq!(
            stock_bits(
                &a.scrub_stock(&bbox)
                    .expect("a viewer run keeps every stock")
            ),
            stock_bits(
                &b.scrub_stock(&bbox)
                    .expect("a viewer run keeps every stock")
            )
        );
        assert_eq!(
            stock_bits(a.stock.held().expect("a viewer run keeps every stock")),
            stock_bits(b.stock.held().expect("a viewer run keeps every stock"))
        );
    }
    let last = |r: &SimulationResult| {
        stock_bits(
            &r.checkpoints
                .last()
                .expect("a cp")
                .scrub_stock(&bbox)
                .expect("a viewer run keeps every stock"),
        )
    };
    assert_eq!(
        last(&full),
        last(&strided),
        "the final stock reads the stride"
    );

    // The stride is stated, and only the display mesh changes.
    assert_eq!(full.display_degrade, None);
    assert_eq!(
        strided.display_degrade,
        DisplayMeshDegrade::for_stride(stride)
    );
    assert!(strided.display_degrade.is_some());
    let vertices = |r: &SimulationResult| {
        r.display
            .as_ref()
            .expect("a viewer run builds the display mesh")
            .mesh
            .vertices
            .len()
    };
    assert!(
        vertices(&strided) < vertices(&full),
        "strided {} vs full {}",
        vertices(&strided),
        vertices(&full)
    );
}
