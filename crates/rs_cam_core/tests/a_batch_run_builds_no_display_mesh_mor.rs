//! Mesh on request, stage 1 (`planning/sim_perf_2026-12-09/MESH_ON_REQUEST_DESIGN.md`
//! section 4): the surface that asks for a run states what it reads.
//!
//! 1. A viewer run with a deviation model builds the composite display mesh
//!    of today, bit for bit (the pinned hashes), and the per-vertex
//!    deviations. On one Z group the composite is the mesh that the
//!    on-demand door (`SimCheckpointMesh::build_mesh`) gives for the last
//!    checkpoint.
//! 2. A batch run on the same fixture builds no display mesh and no
//!    deviations. Every other field of the result is the field of the
//!    viewer run, bit for bit.
//! 3. The estimate of a batch request books no composite mesh and no scrub
//!    stock; every other term is the viewer term. The difference is the
//!    display terms, from the `size_of` functions of `budget/estimate.rs`.
//!    A room where the viewer degrades the stride admits the batch run at
//!    stride 1.
//! 4. The memo keys the reads kind: a snapshot of one kind misses for a
//!    request of the other kind; the same kind hits.
//! 5. The session door is a batch surface: its run holds no display mesh,
//!    and its need books no display terms. Its need books the grids that
//!    the run holds.
//! 6. Kept grids (stage 2): a batch run holds only the grids that
//!    `SimReadsKind::kept_grids` names (a reader, a run-book segment end, a
//!    group tail); a viewer run holds every grid. The preflight difference
//!    is the dropped grids, from `dexel_cell_bytes`.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::budget::estimate::{
    Admission, SimulationNeed, admit, dexel_cell_bytes, mesh_cell_bytes, scrub_top_list_bytes,
};
use rs_cam_core::budget::{MemoryBudget, MemoryRoom};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::PocketConfig;
use rs_cam_core::compute::sim_prefix::{SimMemo, SimPrefixCache};
use rs_cam_core::compute::simulate::{
    BatchReaders, SimGroupEntry, SimReads, SimReadsKind, SimToolpathEntry, SimulationRequest,
    SimulationResult, run_simulation, run_simulation_memoized,
};
use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::compute::transform::{FaceUp, SetupTransformInfo, ZRotation};
use rs_cam_core::dexel_stock::StockCutDirection;
use rs_cam_core::dexel_stock::TriDexelStock;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::material::Material;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::ops::drill::DrillCycle;
use rs_cam_core::ops::drill_op::{DrillHole, DrillOp, HoleSource, ToolProfile};
use rs_cam_core::session::{SimulationOptions, SimulationResolution};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

/// The hash of the viewer composite mesh of fixture A (one Z group with a
/// drill op, then one lateral group), recorded at HEAD `55ec71f16` before
/// the change. Stop rule S2: the GUI picture does not change.
const FIXTURE_A_MESH_HASH: u64 = 11_602_114_493_351_461_000;

/// The hash of the viewer composite mesh of fixture L (one lateral group
/// only: the lateral group is appended), recorded at the same HEAD.
const FIXTURE_L_MESH_HASH: u64 = 264_257_508_061_231_561;

const STOCK_X: f64 = 100.0;
const STOCK_Y: f64 = 60.0;
const STOCK_Z: f64 = 40.0;
const CELL_MM: f64 = 1.0;
const TOOL_DIAMETER: f64 = 6.0;
const CUT_DEPTH: f64 = 4.0;

// ── Fixtures ────────────────────────────────────────────────────────────

fn stock_bbox() -> BoundingBox3 {
    BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(STOCK_X, STOCK_Y, STOCK_Z),
    }
}

fn endmill() -> ToolDefinition {
    ToolDefinition::new(
        Box::new(FlatEndmill::new(TOOL_DIAMETER, 25.0)),
        TOOL_DIAMETER,
        45.0,
        2,
        ToolMaterial::Carbide,
    )
}

fn entry(id: usize, name: &str, tp: Toolpath, drill_op: Option<DrillOp>) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(id),
        name: name.to_owned(),
        annotated: Arc::new(AnnotatedToolpath::new(tp)),
        tool: Arc::new(endmill()),
        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
        flute_count: 2,
        tool_summary: "6mm Flat".to_owned(),
        semantic_trace: None,
        spindle_rpm: None,
        metrics_not_applicable: drill_op.is_some(),
        drill_op: drill_op.map(Arc::new),
        operation_config_hash: id as u64,
    }
}

/// A straight groove at `y`, `CUT_DEPTH` below `top`.
fn groove(y: f64, top: f64) -> Toolpath {
    let z = top - CUT_DEPTH;
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(20.0, y, top + 5.0));
    tp.feed_to(P3::new(20.0, y, z), 400.0);
    tp.feed_to(P3::new(80.0, y, z), 800.0);
    tp.rapid_to(P3::new(80.0, y, top + 5.0));
    tp
}

/// Two drilled holes, 12 mm deep, with the drill op that gives their walls.
fn holes() -> (Toolpath, DrillOp) {
    let xy = [(30.0_f64, 15.0_f64), (70.0, 45.0)];
    let mut tp = Toolpath::new();
    for (x, y) in xy {
        tp.rapid_to(P3::new(x, y, STOCK_Z + 5.0));
        tp.feed_to(P3::new(x, y, STOCK_Z - 12.0), 300.0);
        tp.rapid_to(P3::new(x, y, STOCK_Z + 5.0));
    }
    let op = DrillOp {
        holes: xy
            .iter()
            .map(|&(x, y)| DrillHole {
                xy: [x, y],
                top_z: STOCK_Z,
                bottom_z: STOCK_Z - 12.0,
                retract_z: STOCK_Z + 5.0,
            })
            .collect(),
        holes_left_out: 0,
        hole_source: HoleSource::ModelDerived,
        tool_profile: ToolProfile::Flat,
        tool_diameter_mm: TOOL_DIAMETER,
        cycle: DrillCycle::Simple,
        feed_rate_mm_min: 300.0,
        spindle_rpm: 18_000,
        flute_count: 2,
        material: Material::default(),
    };
    (tp, op)
}

/// The Z group: one groove and one drill op, identity frame.
fn z_group() -> SimGroupEntry {
    let (drill_tp, drill_op) = holes();
    SimGroupEntry {
        toolpaths: vec![
            entry(1, "Top groove", groove(30.0, STOCK_Z), None),
            entry(2, "Holes", drill_tp, Some(drill_op)),
        ],
        direction: StockCutDirection::FromTop,
        local_stock_bbox: None,
        local_to_global: None,
        phantom_prior_stock: None,
        stock_changes: Vec::new(),
        obstacles: Ok(Default::default()),
    }
}

/// The lateral group: `FaceUp::Front`, one groove. The local work plane is
/// stock X by stock Z; the local top is stock Y.
fn lateral_group() -> SimGroupEntry {
    SimGroupEntry {
        toolpaths: vec![entry(3, "Front groove", groove(20.0, STOCK_Y), None)],
        direction: StockCutDirection::FromTop,
        local_stock_bbox: Some(BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(STOCK_X, STOCK_Z, STOCK_Y),
        }),
        local_to_global: Some(SetupTransformInfo {
            face_up: FaceUp::Front,
            z_rotation: ZRotation::Deg0,
            stock_x: STOCK_X,
            stock_y: STOCK_Y,
            stock_z: STOCK_Z,
            stock_origin_x: 0.0,
            stock_origin_y: 0.0,
            stock_origin_z: 0.0,
        }),
        phantom_prior_stock: None,
        stock_changes: Vec::new(),
        obstacles: Ok(Default::default()),
    }
}

/// A flat model plate at `z = 37` in the stock-relative frame: 1 mm under
/// the stock top and 3 mm over the groove floor.
fn plate() -> TriangleMesh {
    let z = STOCK_Z - 3.0;
    TriangleMesh::from_raw(
        vec![
            P3::new(0.0, 0.0, z),
            P3::new(STOCK_X, 0.0, z),
            P3::new(STOCK_X, STOCK_Y, z),
            P3::new(0.0, STOCK_Y, z),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
}

fn request(groups: Vec<SimGroupEntry>, reads: SimReads) -> SimulationRequest {
    SimulationRequest {
        groups,
        stock_bbox: stock_bbox(),
        stock_top_z: STOCK_Z,
        resolution: CELL_MM,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5000.0,
        reads,
        kinematics: None,
    }
}

fn viewer_request(groups: Vec<SimGroupEntry>) -> SimulationRequest {
    request(
        groups,
        SimReads::Viewer {
            deviation_models: vec![Arc::new(plate())],
        },
    )
}

/// A batch request with no reader: it keeps the group tails and the
/// run-book segment ends only.
fn batch_request(groups: Vec<SimGroupEntry>) -> SimulationRequest {
    request(
        groups,
        SimReads::Batch {
            readers: BatchReaders::none(),
        },
    )
}

/// A batch request that names every entry as a reader of both kinds: it
/// keeps every grid, as a viewer run does.
fn batch_request_reading_every_stock(groups: Vec<SimGroupEntry>) -> SimulationRequest {
    let ids: std::collections::BTreeSet<ToolpathId> = groups
        .iter()
        .flat_map(|g| g.toolpaths.iter().map(|t| t.id))
        .collect();
    request(
        groups,
        SimReads::Batch {
            readers: BatchReaders {
                prior: ids.clone(),
                checkpoint: ids,
            },
        },
    )
}

/// The display mesh of a viewer run.
fn display_mesh(result: &SimulationResult) -> &StockMesh {
    &result
        .display
        .as_ref()
        .expect("a viewer run builds the display mesh")
        .mesh
}

fn run(request: &SimulationRequest) -> SimulationResult {
    run_simulation(request, Admission::unbudgeted(), &AtomicBool::new(false)).expect("simulation")
}

/// FNV-1a over the bits of a mesh: the vertices, the indices, the colours
/// and the slot count. The hash is the same on every Rust version.
fn hash_mesh(mesh: &StockMesh) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut h = OFFSET;
    let mut eat = |word: u64| {
        for byte in word.to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(PRIME);
        }
    };
    eat(mesh.vertices.len() as u64);
    for v in &mesh.vertices {
        eat(u64::from(v.to_bits()));
    }
    eat(mesh.indices.len() as u64);
    for i in &mesh.indices {
        eat(u64::from(*i));
    }
    eat(mesh.colors.len() as u64);
    for c in &mesh.colors {
        eat(u64::from(c.to_bits()));
    }
    eat(mesh.material_slots.len() as u64);
    h
}

fn meshes_bit_equal(a: &StockMesh, b: &StockMesh) -> bool {
    a.vertices.len() == b.vertices.len()
        && a.vertices
            .iter()
            .zip(&b.vertices)
            .all(|(x, y)| x.to_bits() == y.to_bits())
        && a.indices == b.indices
        && a.colors.len() == b.colors.len()
        && a.colors
            .iter()
            .zip(&b.colors)
            .all(|(x, y)| x.to_bits() == y.to_bits())
        && a.material_slots == b.material_slots
}

// ── Check 1 ─────────────────────────────────────────────────────────────

/// Check 1: the viewer run keeps the display mesh of today and builds the
/// per-vertex deviations.
#[test]
fn a_viewer_run_builds_the_display_mesh_of_today() {
    let a = run(&viewer_request(vec![z_group(), lateral_group()]));
    assert!(
        !display_mesh(&a).indices.is_empty(),
        "fixture A has a display mesh"
    );
    assert_eq!(
        hash_mesh(display_mesh(&a)),
        FIXTURE_A_MESH_HASH,
        "the viewer composite mesh of fixture A moved"
    );
    let deviations = a
        .display
        .as_ref()
        .and_then(|display| display.deviations.as_ref())
        .expect("a viewer run with a model");
    assert!(
        deviations.iter().any(|d| *d != 0.0),
        "the deviations read the model"
    );

    let l = run(&viewer_request(vec![lateral_group()]));
    assert!(
        !display_mesh(&l).indices.is_empty(),
        "fixture L has a display mesh"
    );
    assert_eq!(
        hash_mesh(display_mesh(&l)),
        FIXTURE_L_MESH_HASH,
        "the viewer composite mesh of fixture L moved"
    );

    let b = run(&viewer_request(vec![z_group()]));
    let last = b.checkpoints.last().expect("fixture B has checkpoints");
    assert!(
        meshes_bit_equal(
            display_mesh(&b),
            &last.build_mesh().expect("a viewer run keeps every stock")
        ),
        "the on-demand door gives the composite of one Z group"
    );

    // A viewer run with no deviation model builds the same mesh and no
    // deviations.
    let none = run(&request(
        vec![z_group()],
        SimReads::Viewer {
            deviation_models: Vec::new(),
        },
    ));
    assert!(
        meshes_bit_equal(display_mesh(&none), display_mesh(&b)),
        "the deviation model does not change the display mesh"
    );
    assert!(
        none.display
            .as_ref()
            .is_some_and(|display| display.deviations.is_none()),
        "a viewer run with no model builds no deviations"
    );
}

// ── Check 2 ─────────────────────────────────────────────────────────────

fn hash_of(value: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

fn hash_debug(value: &impl std::fmt::Debug) -> u64 {
    hash_of(&format!("{value:?}"))
}

/// The bits of every ray of each grid of a stock.
fn stock_hash(stock: &TriDexelStock) -> u64 {
    let mut h = DefaultHasher::new();
    for grid in [
        Some(&stock.z_grid),
        stock.x_grid.as_ref(),
        stock.y_grid.as_ref(),
    ] {
        let Some(g) = grid else {
            0_u8.hash(&mut h);
            continue;
        };
        g.rows.hash(&mut h);
        g.cols.hash(&mut h);
        g.cell_size.to_bits().hash(&mut h);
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
    }
    h.finish()
}

/// The hashed fields of one checkpoint (the stock hash is `None` when the
/// run kept no stock there).
type CheckpointHash = (usize, usize, Option<u64>, String, usize, bool, bool);

/// One hash for each field of a result except `display`, by name. The
/// destructure names every field, so a new field does not compile here
/// until the check reads it.
fn fields_but_display(result: &SimulationResult) -> Vec<(&'static str, u64)> {
    let SimulationResult {
        display: _,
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
    let checkpoint_hashes: Vec<CheckpointHash> = checkpoints
        .iter()
        .map(|cp| {
            (
                cp.boundary_index,
                cp.group_ordinal,
                cp.stock.held().map(|stock| stock_hash(stock)),
                format!("{:?}", cp.mesh_stock_min),
                cp.mesh_drill_ops.len(),
                cp.mesh_frame.is_some(),
                cp.stock_local_to_global.is_some(),
            )
        })
        .collect();
    let mut prior: Vec<(usize, u64)> = prior_stocks
        .iter()
        .map(|(id, stock)| (id.raw(), stock_hash(stock)))
        .collect();
    prior.sort_unstable();
    let mut sources: Vec<String> = prior_stock_sources
        .iter()
        .map(|(id, source)| format!("{id:?}={source:?}"))
        .collect();
    sources.sort_unstable();
    let trace = cut_trace
        .as_ref()
        .map(|trace| serde_json::to_vec(trace.as_ref()).expect("the trace serialises"));
    vec![
        ("total_moves", hash_of(total_moves)),
        ("boundaries", hash_debug(boundaries)),
        ("checkpoints", hash_of(&checkpoint_hashes)),
        ("rapid_collisions", hash_debug(rapid_collisions)),
        (
            "rapid_collision_move_indices",
            hash_of(rapid_collision_move_indices),
        ),
        ("cut_trace", hash_of(&trace)),
        (
            "column_grid_cell_mm",
            hash_of(&column_grid_cell_mm.to_bits()),
        ),
        ("prior_stocks", hash_of(&prior)),
        ("prior_stock_sources", hash_of(&sources)),
        ("display_degrade", hash_debug(display_degrade)),
        ("group_starts", hash_debug(group_starts)),
        ("stock_change_volumes", hash_debug(stock_change_volumes)),
        ("obstacle_collisions", hash_debug(obstacle_collisions)),
        (
            "non_centre_cutting_descents",
            hash_debug(non_centre_cutting_descents),
        ),
        ("flute_overreach", hash_debug(flute_overreach)),
        ("body_contacts", hash_debug(body_contacts)),
        ("undecided_rapids", hash_debug(undecided_rapids)),
        ("thin_wood", hash_debug(thin_wood)),
    ]
}

/// Check 2: a batch run builds no display mesh and no deviations, and every
/// other field is the field of the viewer run. Kept grids (stage 2): the
/// batch run names every entry as a reader, so it keeps every grid; check 6
/// proves the grids that a batch run with fewer readers drops.
#[test]
fn a_batch_run_builds_no_display_mesh_and_keeps_every_other_field() {
    let groups = || vec![z_group(), lateral_group()];
    let viewer = run(&viewer_request(groups()));
    let batch = run(&batch_request_reading_every_stock(groups()));
    assert!(
        viewer.display.is_some(),
        "the viewer run builds the display"
    );
    assert!(batch.display.is_none(), "the batch run builds no display");
    // Non-vacuity: the fixture cuts, keeps stocks and holds a trace.
    assert!(batch.checkpoints.len() >= 3, "{}", batch.checkpoints.len());
    assert!(!batch.prior_stocks.is_empty(), "the run keeps prior stocks");
    assert!(batch.cut_trace.is_some(), "the run keeps its trace");
    let (v, b) = (fields_but_display(&viewer), fields_but_display(&batch));
    for ((name, viewer_hash), (_, batch_hash)) in v.iter().zip(&b) {
        assert_eq!(
            viewer_hash, batch_hash,
            "field `{name}` reads the reads kind"
        );
    }
}

// ── Check 3 ─────────────────────────────────────────────────────────────

/// A room with this limit and an idle baseline of 0 bytes.
fn room_with_limit(limit_bytes: u64) -> MemoryRoom {
    MemoryRoom {
        budget: MemoryBudget::with_limit(limit_bytes),
        idle_baseline_bytes: Some(0),
        system_bytes: None,
    }
}

/// Check 3: the batch estimate is the viewer estimate less the display
/// terms, and a batch run takes no display stride.
#[test]
fn the_batch_preflight_is_lower_by_the_display_terms() {
    let groups = || vec![z_group(), lateral_group()];
    let viewer = SimulationNeed::of_request(&viewer_request(groups()));
    let batch = SimulationNeed::of_request(&batch_request(groups()));
    assert_eq!(viewer.load.display, SimReadsKind::Viewer);
    assert_eq!(batch.load.display, SimReadsKind::Batch);

    let cells = 10_000_u64;
    let (v, b) = (viewer.load.estimate(cells), batch.load.estimate(cells));
    assert_eq!(b.composite_mesh, 0, "a batch run builds no composite mesh");
    assert_eq!(b.scrub, 0, "a batch run builds no scrub stock");
    // Kept grids (stage 2): the viewer holds E + G = (2 + 1) + (1 + 1) = 5
    // grids; the batch run with no reader holds the 2 group tails (the
    // fixture has one tool, so no run-book segment end is extra).
    assert_eq!(viewer.load.held_grids, 5);
    assert_eq!(batch.load.held_grids, 2);
    let dropped_grids = cells * 3 * d_cell();
    assert_eq!(b.held_stock + dropped_grids, v.held_stock);
    assert_eq!(b.moves, v.moves);
    assert_eq!(b.trace, v.trace);
    // The display terms, from the `size_of` functions of the estimate.
    let groups_count = viewer.load.setup_groups;
    assert_eq!(groups_count, 2, "fixture A has two groups");
    let (m, d) = (mesh_cell_bytes(), dexel_cell_bytes());
    let display_terms = cells * groups_count * m + cells * (2 * m + 2 * d + scrub_top_list_bytes());
    assert!(display_terms > 0);
    assert_eq!(v.composite_mesh + v.scrub, display_terms);
    assert_eq!(b.total() + display_terms + dropped_grids, v.total());

    // The stride: a room where the viewer degrades admits the batch run at
    // stride 1.
    assert_eq!(batch.display_stride_cap(), 1);
    let tight = room_with_limit(viewer.bytes_at_stride(2));
    assert!(viewer.bytes_at_stride(2) < viewer.bytes());
    assert_eq!(admit(&tight, &viewer).map(Admission::display_stride), Ok(2));
    assert_eq!(admit(&tight, &batch).map(Admission::display_stride), Ok(1));
}

// ── Check 4 ─────────────────────────────────────────────────────────────

/// The same entry: the same `Arc`s, so the memo key of the entry matches.
fn same_entry(e: &SimToolpathEntry) -> SimToolpathEntry {
    SimToolpathEntry {
        head: e.head.clone(),
        id: e.id,
        name: e.name.clone(),
        annotated: Arc::clone(&e.annotated),
        tool: Arc::clone(&e.tool),
        tool_id: e.tool_id,
        flute_count: e.flute_count,
        tool_summary: e.tool_summary.clone(),
        semantic_trace: e.semantic_trace.clone(),
        spindle_rpm: e.spindle_rpm,
        metrics_not_applicable: e.metrics_not_applicable,
        drill_op: e.drill_op.clone(),
        operation_config_hash: e.operation_config_hash,
    }
}

/// Two memo rounds on fixture B: round 1 holds the groove, round 2 adds the
/// holes. The value is the hit count of round 2.
fn round_two_hits(first: &SimReads, second: &SimReads) -> u64 {
    let mut cache = SimPrefixCache::new();
    let entries = z_group().toolpaths;
    let group_of = |count: usize| {
        let mut group = z_group();
        group.toolpaths = entries.iter().take(count).map(same_entry).collect();
        group
    };
    for (groups, reads) in [(vec![group_of(1)], first), (vec![group_of(2)], second)] {
        let _ = run_simulation_memoized(
            &request(groups, reads.clone()),
            Admission::unbudgeted(),
            &AtomicBool::new(false),
            |_| {},
            Some(SimMemo {
                cache: &mut cache,
                store: true,
            }),
        )
        .expect("simulation");
    }
    assert_eq!(cache.stats().lookups, 2);
    cache.stats().hits
}

/// Check 4: the reads kind is part of the memo key. (The miss reason
/// `"reads"` is pinned by the `sim_prefix` unit test of the global key.)
#[test]
fn the_memo_keys_the_reads_kind() {
    let viewer = SimReads::Viewer {
        deviation_models: Vec::new(),
    };
    let batch = SimReads::Batch {
        readers: BatchReaders::none(),
    };
    assert_eq!(round_two_hits(&batch, &batch), 1, "batch then batch hits");
    assert_eq!(
        round_two_hits(&viewer, &viewer),
        1,
        "viewer then viewer hits"
    );
    assert_eq!(
        round_two_hits(&batch, &viewer),
        0,
        "batch then viewer misses"
    );
    assert_eq!(
        round_two_hits(&viewer, &batch),
        0,
        "viewer then batch misses"
    );
}

// ── Check 5 ─────────────────────────────────────────────────────────────

/// Check 5: the session door is a batch surface.
#[test]
fn the_session_door_is_a_batch_surface() {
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
    common::session::generate(&mut session, 0);
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let need = session.simulation_need(&opts).expect("the need builds");
    assert_eq!(need.load.display, SimReadsKind::Batch);
    let result = session
        .run_simulation(&opts, &AtomicBool::new(false), &MemoryRoom::UNLIMITED)
        .expect("the session simulates");
    // Non-vacuity: the run cuts.
    assert!(!result.checkpoints.is_empty(), "the run has a checkpoint");
    assert!(result.display.is_none(), "the session door builds no mesh");
    // Kept grids (stage 2): one group of one op that no reader reads. The
    // run holds the group tail only, and the need books that one grid,
    // not E + G = 2.
    assert_eq!(held_grids(result), 1, "the run holds the group tail only");
    assert_eq!(need.load.held_grids, 1, "the need books the held grid");
    // The plan need of the CLI books the same grid.
    let plan_need = session.plan_simulation_need(0, SimReadsKind::Batch);
    assert_eq!(
        plan_need.load.held_grids, 1,
        "the plan need books the held grid"
    );
    let viewer_plan = session.plan_simulation_need(0, SimReadsKind::Viewer);
    assert_eq!(viewer_plan.load.held_grids, 2, "a viewer plan books E + G");
}

// ── Check 6 ─────────────────────────────────────────────────────────────

fn d_cell() -> u64 {
    dexel_cell_bytes()
}

/// The count of distinct grids that a result holds: each held checkpoint
/// stock and each prior stock, one count for each allocation.
fn held_grids(result: &SimulationResult) -> u64 {
    let mut seen = std::collections::BTreeSet::new();
    for stock in result.checkpoints.iter().filter_map(|cp| cp.stock.held()) {
        seen.insert(Arc::as_ptr(stock) as usize);
    }
    for stock in result.prior_stocks.values() {
        seen.insert(Arc::as_ptr(stock) as usize);
    }
    seen.len() as u64
}

/// Fixture R: one Z group of five grooves. Entry 1 uses tool 0, entries 2
/// to 5 use tool 1. So the slot after entry 1 is a run-book segment end.
fn reader_group() -> SimGroupEntry {
    let toolpaths = (1..=5_usize)
        .map(|id| {
            let mut e = entry(id, "Groove", groove(10.0 * id as f64, STOCK_Z), None);
            e.tool_id = rs_cam_core::compute::tool_config::ToolId::from_raw(usize::from(id > 1));
            e
        })
        .collect();
    SimGroupEntry {
        toolpaths,
        ..z_group()
    }
}

/// The readers of fixture R: entry 5 reads its prior stock (slot 4) and
/// entry 2 reads its checkpoint (slot 2).
fn reader_request(reads_kind: SimReadsKind) -> SimulationRequest {
    let reads = match reads_kind {
        SimReadsKind::Viewer => SimReads::Viewer {
            deviation_models: Vec::new(),
        },
        SimReadsKind::Batch => SimReads::Batch {
            readers: BatchReaders {
                prior: [ToolpathId::from_raw(5)].into(),
                checkpoint: [ToolpathId::from_raw(2)].into(),
            },
        },
    };
    request(vec![reader_group()], reads)
}

/// Check 6: a batch run holds only the grids that the owner names; a viewer
/// run holds every grid; the preflight books what each run holds.
///
/// Fixture R has slots 0 to 5 (slot s = the stock after s entries). The
/// batch run keeps:
/// - slot 1: the run-book segment end (tool 0 to tool 1),
/// - slot 2: the checkpoint reader (entry 2),
/// - slot 4: the prior reader (entry 5),
/// - slot 5: the group tail.
///
/// It drops slot 0 and slot 3. Checkpoint k is slot k + 1; the prior stock
/// of entry k + 1 is slot k.
#[test]
fn a_batch_run_holds_only_the_grids_its_readers_read() {
    let viewer = run(&reader_request(SimReadsKind::Viewer));
    let batch = run(&reader_request(SimReadsKind::Batch));
    assert_eq!(viewer.checkpoints.len(), 5, "one checkpoint per groove");
    assert_eq!(batch.checkpoints.len(), 5, "one checkpoint per groove");

    let held = |r: &SimulationResult| -> Vec<bool> {
        r.checkpoints
            .iter()
            .map(|cp| cp.stock.held().is_some())
            .collect()
    };
    assert_eq!(
        held(&viewer),
        vec![true; 5],
        "a viewer run keeps every stock"
    );
    assert_eq!(
        held(&batch),
        vec![true, true, false, true, true],
        "a batch run keeps slots 1, 2, 4 and 5"
    );
    let prior_ids = |r: &SimulationResult| -> Vec<usize> {
        let mut ids: Vec<usize> = r.prior_stocks.keys().map(|id| id.raw()).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(prior_ids(&viewer), vec![1, 2, 3, 4, 5]);
    assert_eq!(
        prior_ids(&batch),
        vec![2, 3, 5],
        "a prior stock stays where its slot stays"
    );

    // A kept stock is the viewer stock, bit for bit.
    for (k, (v, b)) in viewer
        .checkpoints
        .iter()
        .zip(&batch.checkpoints)
        .enumerate()
    {
        if let Some(stock) = b.stock.held() {
            let viewer_stock = v.stock.held().expect("a viewer run keeps every stock");
            assert_eq!(
                stock_hash(stock),
                stock_hash(viewer_stock),
                "checkpoint {k}"
            );
        }
    }
    for (id, stock) in &batch.prior_stocks {
        let viewer_stock = viewer
            .prior_stocks
            .get(id)
            .expect("a viewer run keeps every prior stock");
        assert_eq!(stock_hash(stock), stock_hash(viewer_stock));
    }
    // The cut is the same cut.
    let trace = |r: &SimulationResult| {
        serde_json::to_vec(r.cut_trace.as_deref().expect("a trace")).expect("the trace serialises")
    };
    assert_eq!(trace(&viewer), trace(&batch), "the trace reads no reader");

    // A dropped stock refuses with the plain sentence.
    let dropped = batch
        .checkpoints
        .get(2)
        .expect("the batch run has five checkpoints")
        .build_mesh()
        .map(|_| ())
        .expect_err("a batch run drops slot 3");
    assert!(
        dropped.to_string().contains("did not keep the stock"),
        "{dropped}"
    );

    // The held grids: the viewer holds 6 (slots 0 to 5), the batch run 4.
    assert_eq!(held_grids(&viewer), 6);
    assert_eq!(held_grids(&batch), 4);

    // The preflight books what each run holds. The difference is the two
    // dropped grids, from `dexel_cell_bytes`.
    let v_need = SimulationNeed::of_request(&reader_request(SimReadsKind::Viewer));
    let b_need = SimulationNeed::of_request(&reader_request(SimReadsKind::Batch));
    assert_eq!(v_need.load.held_grids, held_grids(&viewer));
    assert_eq!(b_need.load.held_grids, held_grids(&batch));
    let cells = 10_000_u64;
    let (v, b) = (v_need.load.estimate(cells), b_need.load.estimate(cells));
    assert_eq!(b.held_stock + 2 * cells * d_cell(), v.held_stock);
}
