//! Item A of the simulation perf campaign
//! (`planning/sim_perf_2026-12-09/HANDOVER.md` 7.4): the scrub stock of a
//! checkpoint is its local stock, mapped to the zero-rooted global frame by
//! `compute::stock_carry::map_stock_to_global`
//! (`SimCheckpointMesh::scrub_stock`).
//!
//! STEP 1 (with the playback twin still in the tree, HEAD 1326a8d05) compared
//! the twin with the mapped local stock, ray by ray. The map added at most
//! one `f32` rounding, and one row on a flip over a fractional extent. On a
//! sloped move the two stamp routes differ: 18 cells of the ramp by up to
//! 1.103e-2 mm, and the playback route left `conservative_top` and
//! `machined` unchanged on 515 cells (`A_REPORT.md`).
//!
//! STEP 3 (the twin is gone): the test pins the digest of every scrub stock
//! to the digest of the mapped stock that step 1 recorded. The digests were
//! taken again at HEAD a438167c5 with the twin in the tree, and they are
//! equal to the step-1 table.
//!
//! STEP 4: the viewer's forward replay after a scrub reset starts on a
//! scrub stock with no replay record. A replay of the next toolpath on it,
//! as `rs_cam_viz/src/app/simulation.rs` replays it, gives the next scrub
//! stock: equal bits on every level, plunge and drill step (Top and
//! Bottom), the known route difference on the sloped move, and the nearest
//! node of the map on a flip over a fractional extent.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

#[path = "common/fingerprint.rs"]
mod fingerprint;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::simulate::{
    CheckpointStock, SimCheckpointMesh, SimGroupEntry, SimToolpathEntry, SimulationRequest,
    SimulationResult, group_drill_op_to_global, group_toolpath_to_global, run_simulation,
};
use rs_cam_core::compute::stock_carry::map_stock_to_global;
use rs_cam_core::compute::stock_change::{
    ResolvedStockChange, StockChange, StockChangeOp, StockChangeSource, StockGeometry,
};
use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::compute::transform::{FaceUp, SetupTransformInfo, ZRotation};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P2, P3};
use rs_cam_core::ids::{ModelId, StockChangeId, ToolpathId};
use rs_cam_core::material::Material;
use rs_cam_core::ops::drill::DrillCycle;
use rs_cam_core::ops::drill_op::{DrillHole, DrillOp, HoleSource, ToolProfile};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

const W: f64 = 40.0;
const D: f64 = 30.0;
const H: f64 = 20.0;
const CELL: f64 = 0.5;
const TOOL_DIAMETER: f64 = 6.0;

// ── Builders ────────────────────────────────────────────────────────────

fn tool() -> Arc<ToolDefinition> {
    Arc::new(ToolDefinition::new(
        Box::new(FlatEndmill::new(TOOL_DIAMETER, 25.0)),
        6.0,
        45.0,
        2,
        ToolMaterial::Carbide,
    ))
}

fn entry(id: usize, toolpath: Toolpath) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(id),
        name: format!("tp{id}"),
        annotated: Arc::new(AnnotatedToolpath::new(toolpath)),
        tool: tool(),
        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
        flute_count: 2,
        tool_summary: "6mm Flat".into(),
        semantic_trace: None,
        spindle_rpm: None,
        metrics_not_applicable: false,
        drill_op: None,
        operation_config_hash: 0,
    }
}

/// A raster pocket around `(cx, cy)` with its floor at `floor_z`, in the
/// frame the toolpath is emitted in.
fn pocket(cx: f64, cy: f64, floor_z: f64, top_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(cx - 3.0, cy - 1.0, top_z + 5.0));
    tp.feed_to(P3::new(cx - 3.0, cy - 1.0, floor_z), 300.0);
    for (i, y) in [cy - 1.0, cy, cy + 1.0].into_iter().enumerate() {
        let (from, to) = if i % 2 == 0 {
            (cx - 3.0, cx + 3.0)
        } else {
            (cx + 3.0, cx - 3.0)
        };
        tp.feed_to(P3::new(from, y, floor_z), 600.0);
        tp.feed_to(P3::new(to, y, floor_z), 600.0);
    }
    tp.rapid_to(P3::new(cx + 3.0, cy + 1.0, top_z + 5.0));
    tp
}

/// One sloped feed from `a` to `b`: the swept surface rule on a slope.
fn ramp(a: P3, b: P3, top_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(a.x, a.y, top_z + 5.0));
    tp.feed_to(a, 300.0);
    tp.feed_to(b, 300.0);
    tp.rapid_to(P3::new(b.x, b.y, top_z + 5.0));
    tp
}

/// A short cut, so that a group has a second entry.
fn spot(x: f64, y: f64, floor_z: f64, top_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x, y, top_z + 5.0));
    tp.feed_to(P3::new(x, y, floor_z), 300.0);
    tp.feed_to(P3::new(x + 1.0, y, floor_z), 300.0);
    tp.rapid_to(P3::new(x + 1.0, y, top_z + 5.0));
    tp
}

/// A drill entry: one hole at `(x, y)` from `top_z` to `bottom_z`, in the
/// group frame, with the analytic removal of `profile`.
fn drill(
    id: usize,
    x: f64,
    y: f64,
    top_z: f64,
    bottom_z: f64,
    profile: ToolProfile,
) -> SimToolpathEntry {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x, y, top_z + 5.0));
    tp.feed_to(P3::new(x, y, bottom_z), 300.0);
    tp.rapid_to(P3::new(x, y, top_z + 5.0));
    let mut e = entry(id, tp);
    e.metrics_not_applicable = true;
    e.drill_op = Some(Arc::new(DrillOp {
        holes: vec![DrillHole {
            xy: [x, y],
            top_z,
            bottom_z,
            retract_z: top_z + 5.0,
        }],
        holes_left_out: 0,
        hole_source: HoleSource::ModelDerived,
        tool_profile: profile,
        tool_diameter_mm: TOOL_DIAMETER,
        cycle: DrillCycle::Simple,
        feed_rate_mm_min: 300.0,
        spindle_rpm: 18_000,
        flute_count: 2,
        material: Material::default(),
    }));
    e
}

fn info(face_up: FaceUp, d: f64, min: P3) -> SetupTransformInfo {
    SetupTransformInfo {
        face_up,
        z_rotation: ZRotation::Deg0,
        stock_x: W,
        stock_y: d,
        stock_z: H,
        stock_origin_x: min.x,
        stock_origin_y: min.y,
        stock_origin_z: min.z,
    }
}

/// An identity (Top, 0°) group: no transform, the world-frame grid (F-024).
fn identity_group(
    entries: Vec<SimToolpathEntry>,
    changes: Vec<ResolvedStockChange>,
) -> SimGroupEntry {
    SimGroupEntry {
        toolpaths: entries,
        direction: StockCutDirection::FromTop,
        local_stock_bbox: None,
        local_to_global: None,
        phantom_prior_stock: None,
        stock_changes: changes,
        obstacles: Ok(Default::default()),
    }
}

/// A non-identity group over the zero-rooted effective stock of `info`.
fn setup_group(
    entries: Vec<SimToolpathEntry>,
    info: SetupTransformInfo,
    changes: Vec<ResolvedStockChange>,
) -> SimGroupEntry {
    SimGroupEntry {
        toolpaths: entries,
        direction: rs_cam_core::compute::simulate::group_stock_cut_direction(info.face_up),
        local_stock_bbox: Some(info.effective_stock_bbox()),
        local_to_global: Some(info),
        phantom_prior_stock: None,
        stock_changes: changes,
        obstacles: Ok(Default::default()),
    }
}

fn stock_box(min: P3, d: f64) -> BoundingBox3 {
    BoundingBox3 {
        min,
        max: P3::new(min.x + W, min.y + d, min.z + H),
    }
}

fn request(groups: Vec<SimGroupEntry>, stock_bbox: BoundingBox3) -> SimulationRequest {
    let readers = every_stock(&groups);
    SimulationRequest {
        groups,
        stock_bbox,
        stock_top_z: stock_bbox.max.z,
        resolution: CELL,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5_000.0,
        reads: rs_cam_core::compute::simulate::SimReads::Batch { readers },
        kinematics: None,
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon2 {
    Polygon2::new(vec![
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ])
}

fn custom(name: &str) -> Material {
    Material::Custom {
        name: name.to_owned(),
        feed_scale_factor: 1.0,
    }
}

fn outline_change(
    id: usize,
    op: StockChangeOp,
    geometry: StockGeometry,
    polygon: Polygon2,
    material: Material,
) -> ResolvedStockChange {
    ResolvedStockChange {
        setup_id: rs_cam_core::ids::SetupId::from_raw(0),
        change: StockChange {
            id: StockChangeId::from_raw(id),
            name: format!("change {id}"),
            enabled: true,
            op,
            geometry,
            material,
            display_colour: None,
            cut_as: Default::default(),
        },
        sources: vec![StockChangeSource::Outlines(Arc::new(vec![polygon]))],
    }
}

fn extrude(id: usize, op: StockChangeOp, z: (f64, f64), polygon: Polygon2) -> ResolvedStockChange {
    outline_change(
        id,
        op,
        StockGeometry::OutlineExtrude {
            model_ids: vec![ModelId::from_raw(1)],
            z_bottom: z.0,
            z_top: z.1,
        },
        polygon,
        custom("Filler"),
    )
}

fn fill(id: usize, level_z: f64, polygon: Polygon2, material: Material) -> ResolvedStockChange {
    outline_change(
        id,
        StockChangeOp::Add,
        StockGeometry::OutlineFill {
            model_ids: vec![ModelId::from_raw(1)],
            level_z,
        },
        polygon,
        material,
    )
}

// ── Fixtures ────────────────────────────────────────────────────────────

/// A stock origin that no binary fraction holds, so the frame shift rounds.
const ODD_ORIGIN: P3 = P3::new(100.3, 50.7, -20.3);

fn fixtures() -> Vec<(&'static str, SimulationRequest)> {
    let zero = P3::origin();
    let o = ODD_ORIGIN;
    let mut out = Vec::new();

    // 1. One Top setup at a zero origin.
    out.push((
        "top_zero_origin",
        request(
            vec![identity_group(
                vec![
                    entry(1, pocket(15.0, 8.0, H - 5.0, H)),
                    entry(
                        2,
                        ramp(P3::new(5.0, 5.0, H), P3::new(12.0, 25.0, H - 3.7), H),
                    ),
                ],
                Vec::new(),
            )],
            stock_box(zero, D),
        ),
    ));

    // 2. One Top setup at a non-zero origin. The identity group emits in
    // world coordinates (F-024).
    out.push((
        "top_odd_origin",
        request(
            vec![identity_group(
                vec![
                    entry(1, pocket(o.x + 15.0, o.y + 8.0, o.z + H - 3.7, o.z + H)),
                    entry(
                        2,
                        ramp(
                            P3::new(o.x + 5.0, o.y + 5.0, o.z + H),
                            P3::new(o.x + 12.0, o.y + 25.0, o.z + H - 2.3),
                            o.z + H,
                        ),
                    ),
                ],
                Vec::new(),
            )],
            stock_box(o, D),
        ),
    ));

    // 3. and 4. A Top and Bottom pair: D a whole number of cells, then not.
    for (name, d) in [("pair_whole_cells", D), ("pair_fractional_extent", 30.3)] {
        out.push((
            name,
            request(
                vec![
                    identity_group(
                        vec![
                            entry(1, pocket(15.0, 8.0, H - 5.0, H)),
                            entry(
                                2,
                                ramp(P3::new(5.0, 5.0, H), P3::new(12.0, 25.0, H - 3.7), H),
                            ),
                        ],
                        Vec::new(),
                    ),
                    setup_group(
                        vec![
                            entry(3, pocket(28.0, 12.0, H - 4.3, H)),
                            entry(4, spot(35.0, 25.0, H - 1.0, H)),
                        ],
                        info(FaceUp::Bottom, d, zero),
                        Vec::new(),
                    ),
                ],
                stock_box(zero, d),
            ),
        ));
    }

    // 5. Stock changes (S3) on both groups: a Remove on the Top group and a
    // Remove on the carried Bottom group, each cut through after.
    out.push((
        "stock_changes_s3",
        request(
            vec![
                identity_group(
                    vec![entry(1, pocket(15.0, 8.0, H - 5.0, H))],
                    vec![extrude(
                        1,
                        StockChangeOp::Remove,
                        (17.0, H),
                        rect(10.25, 5.25, 20.25, 15.25),
                    )],
                ),
                setup_group(
                    vec![
                        entry(2, pocket(28.0, 12.0, H - 4.3, H)),
                        entry(3, spot(35.0, 25.0, H - 1.0, H)),
                    ],
                    info(FaceUp::Bottom, D, zero),
                    vec![extrude(
                        2,
                        StockChangeOp::Remove,
                        (18.0, H),
                        rect(25.25, 8.25, 33.25, 18.25),
                    )],
                ),
            ],
            stock_box(zero, D),
        ),
    ));

    // 6. Drill entries on a Top group (flat) and on a carried Bottom group
    // (a twist drill: the cone points the other way in the global frame).
    out.push((
        "drill_top_and_bottom",
        request(
            vec![
                identity_group(
                    vec![
                        drill(1, 10.0, 10.0, H, H - 8.0, ToolProfile::Flat),
                        entry(2, pocket(25.0, 20.0, H - 5.0, H)),
                    ],
                    Vec::new(),
                ),
                setup_group(
                    vec![
                        drill(3, 30.0, 20.0, H, H - 6.3, ToolProfile::StandardTwist),
                        entry(4, spot(5.0, 5.0, H - 1.0, H)),
                    ],
                    info(FaceUp::Bottom, D, zero),
                    Vec::new(),
                ),
            ],
            stock_box(zero, D),
        ),
    ));

    // 7. Added material. The Top group removes a block and fills it again
    // with one material, then cuts through it. The carried Bottom group fills
    // the Top pocket (local z 0..5 after the flip) with a second material,
    // then cuts down into it.
    out.push((
        "added_material",
        request(
            vec![
                identity_group(
                    vec![
                        entry(1, pocket(15.0, 8.0, H - 5.0, H)),
                        entry(2, pocket(30.0, 20.0, H - 3.0, H)),
                    ],
                    vec![
                        extrude(
                            1,
                            StockChangeOp::Remove,
                            (15.0, H),
                            rect(25.25, 15.25, 35.25, 25.25),
                        ),
                        fill(
                            2,
                            18.0,
                            rect(25.25, 15.25, 35.25, 25.25),
                            custom("Filler A"),
                        ),
                    ],
                ),
                setup_group(
                    vec![
                        entry(3, pocket(15.0, D - 8.0, 3.0, H)),
                        entry(4, spot(35.0, 3.0, H - 1.0, H)),
                    ],
                    info(FaceUp::Bottom, D, zero),
                    vec![fill(
                        3,
                        5.0,
                        rect(10.25, 17.25, 20.25, 27.25),
                        custom("Filler B"),
                    )],
                ),
            ],
            stock_box(zero, D),
        ),
    ));

    // 8. A lateral group between two Z-axis groups. Its checkpoints carry
    // the local stock; the Z-axis group after it carries past it.
    out.push((
        "lateral_between_z_groups",
        request(
            vec![
                identity_group(vec![entry(1, pocket(15.0, 8.0, H - 5.0, H))], Vec::new()),
                setup_group(
                    vec![
                        entry(2, spot(5.0, 5.0, D - 1.0, D)),
                        entry(3, spot(20.0, 10.0, D - 2.0, D)),
                    ],
                    info(FaceUp::Front, D, zero),
                    Vec::new(),
                ),
                setup_group(
                    vec![
                        entry(4, pocket(28.0, 12.0, H - 4.3, H)),
                        entry(5, spot(35.0, 25.0, H - 1.0, H)),
                    ],
                    info(FaceUp::Bottom, D, zero),
                    Vec::new(),
                ),
            ],
            stock_box(zero, D),
        ),
    ));
    out
}

fn run(req: &SimulationRequest) -> SimulationResult {
    run_simulation(
        req,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        &AtomicBool::new(false),
    )
    .unwrap()
}

// ── The comparison ──────────────────────────────────────────────────────

#[derive(Default)]
struct Diff {
    /// The largest |enter| or |exit| difference over the cells whose segment
    /// count agrees, in mm.
    max_abs_mm: f64,
    /// Cells whose ray differs in any bit (enter, exit, slot or count).
    cells_differ: usize,
    /// Cells whose segment COUNT differs.
    count_differ: usize,
    /// Cells whose slot differs (same count).
    slot_differ: usize,
    /// The rows of the cells that differ.
    rows: BTreeSet<usize>,
    /// The largest |conservative_top| difference, in mm, and its cell count.
    top_max_abs_mm: f64,
    top_cells: usize,
    /// Cells where the mapped `conservative_top` is BELOW its own ray top.
    top_below_ray: usize,
    /// Cells where the mapped bound is below / above the twin bound.
    top_lower: usize,
    top_higher: usize,
    /// The first cells whose bound differs: (row, col, twin top, mapped top,
    /// twin machined, mapped machined, mapped ray top).
    top_samples: Vec<String>,
    /// Differing cells (same segment count) whose mapped ends lie outside
    /// the twin's rows `r - 1 ..= r + 1` of the same column (plus the
    /// rounding bound).
    outside_row_envelope: usize,
    /// Cells whose `machined` flag differs.
    machined_differ: usize,
    /// The first differing cells: (row, col, twin ray, mapped ray).
    samples: Vec<String>,
}

type RayBits = Vec<(f32, f32, u8)>;

fn ray(stock: &TriDexelStock, idx: usize) -> RayBits {
    stock
        .z_grid
        .ray_at(idx)
        .unwrap()
        .iter()
        .map(|s| (s.enter, s.exit, s.material.0))
        .collect()
}

/// `true` when each segment end of `mapped` lies between the lowest and
/// the highest value of the same end in the twin rays of rows
/// `r - 1 ..= r + 1` of the same column that have the same segment count,
/// widened by `slack`.
fn within_row_envelope(twin: &TriDexelStock, idx: usize, mapped: &RayBits, slack: f32) -> bool {
    let g = &twin.z_grid;
    let (row, col) = (idx / g.cols, idx % g.cols);
    let neighbours: Vec<RayBits> = (row.saturating_sub(1)..=(row + 1).min(g.rows - 1))
        .map(|r| ray(twin, r * g.cols + col))
        .filter(|r| r.len() == mapped.len())
        .collect();
    mapped.iter().enumerate().all(|(k, seg)| {
        [seg.0, seg.1].into_iter().enumerate().all(|(end, value)| {
            let pick = |r: &RayBits| if end == 0 { r[k].0 } else { r[k].1 };
            let lo = neighbours.iter().map(pick).fold(f32::INFINITY, f32::min);
            let hi = neighbours
                .iter()
                .map(pick)
                .fold(f32::NEG_INFINITY, f32::max);
            value >= lo - slack && value <= hi + slack
        })
    })
}

/// One `f32` rounding of a frame shift, with a factor of two for the two
/// roundings (the stamp and the map): two `f32` epsilons of the largest |z|
/// of the zero-rooted global box of `twin`.
fn rounding_bound(twin: &TriDexelStock) -> f64 {
    let b = twin.stock_bbox;
    2.0 * f64::from(f32::EPSILON) * b.min.z.abs().max(b.max.z.abs())
}

fn compare(twin: &TriDexelStock, mapped: &TriDexelStock) -> Diff {
    let (a, b) = (&twin.z_grid, &mapped.z_grid);
    assert_eq!((a.rows, a.cols), (b.rows, b.cols), "grid dimensions");
    assert_eq!(a.origin_u.to_bits(), b.origin_u.to_bits(), "origin u");
    assert_eq!(a.origin_v.to_bits(), b.origin_v.to_bits(), "origin v");
    assert_eq!(a.cell_size.to_bits(), b.cell_size.to_bits(), "cell size");
    let mut d = Diff::default();
    for idx in 0..a.cell_count() {
        let (ra, rb) = (ray(twin, idx), ray(mapped, idx));
        if ra != rb {
            d.cells_differ += 1;
            d.rows.insert(idx / a.cols);
            if ra.len() == rb.len()
                && !within_row_envelope(twin, idx, &rb, rounding_bound(twin) as f32)
            {
                d.outside_row_envelope += 1;
            }
            if ra.len() == rb.len() {
                for (sa, sb) in ra.iter().zip(&rb) {
                    d.max_abs_mm = d
                        .max_abs_mm
                        .max(f64::from(sa.0 - sb.0).abs())
                        .max(f64::from(sa.1 - sb.1).abs());
                    if sa.2 != sb.2 {
                        d.slot_differ += 1;
                    }
                }
            } else {
                d.count_differ += 1;
            }
            if d.samples.len() < 6 {
                d.samples.push(format!(
                    "    cell ({}, {}): twin {ra:?} mapped {rb:?}",
                    idx / a.cols,
                    idx % a.cols
                ));
            }
        }
        let (ta, tb) = (a.conservative_top[idx], b.conservative_top[idx]);
        if ta.to_bits() != tb.to_bits() {
            d.top_cells += 1;
            d.top_max_abs_mm = d.top_max_abs_mm.max(f64::from(ta - tb).abs());
            if tb < ta {
                d.top_lower += 1;
            } else {
                d.top_higher += 1;
            }
            if d.top_samples.len() < 3 {
                d.top_samples.push(format!(
                    "    top ({}, {}): twin {ta} mapped {tb}, machined twin {} mapped {}, mapped ray top {:?}",
                    idx / a.cols,
                    idx % a.cols,
                    a.machined[idx],
                    b.machined[idx],
                    rb.last().map(|s| s.1)
                ));
            }
        }
        if let Some(top) = rb.last()
            && tb < top.1
        {
            d.top_below_ray += 1;
        }
        if a.machined[idx] != b.machined[idx] {
            d.machined_differ += 1;
        }
    }
    d
}

/// The digest of a stock: the grid frame, every ray bit, the bound, the
/// slot table. FNV-1a over `Debug` (`common/fingerprint.rs`).
fn digest(stock: &TriDexelStock) -> u64 {
    let g = &stock.z_grid;
    let rays: Vec<Vec<(u32, u32, u8)>> = g
        .rays()
        .map(|r| {
            r.iter()
                .map(|s| (s.enter.to_bits(), s.exit.to_bits(), s.material.0))
                .collect()
        })
        .collect();
    let tops: Vec<u32> = g.conservative_top.iter().map(|t| t.to_bits()).collect();
    fingerprint::fnv1a_debug(&(
        (
            g.rows,
            g.cols,
            g.origin_u.to_bits(),
            g.origin_v.to_bits(),
            g.cell_size.to_bits(),
        ),
        rays,
        tops,
        g.has_added_material,
        &stock.materials,
    ))
}

/// The digest of the scrub stock of every checkpoint, in checkpoint order.
/// `None` marks a lateral checkpoint: its scrub stock is a clone of
/// `mesh_stock`, which the test checks ray by ray.
///
/// Each value is the `digest_mapped` of the step-1 table
/// (`map_stock_to_global(mesh_stock, ..)` with the twin in the tree). The
/// run of the step-1 test at HEAD a438167c5 gave the same 29 values.
fn pinned(name: &str) -> Vec<Option<u64>> {
    let v = |d: &[u64]| d.iter().copied().map(Some).collect::<Vec<_>>();
    match name {
        "top_zero_origin" => v(&[0x95ed_558f_150c_a943, 0xb632_3d33_9490_485a]),
        "top_odd_origin" => v(&[0x4130_8013_26f6_9a21, 0x1794_9cec_2fcf_2a93]),
        "pair_whole_cells" => v(&[
            0x95ed_558f_150c_a943,
            0xb632_3d33_9490_485a,
            0x6188_4737_4302_96fe,
            0x6df8_8c47_db1e_d928,
        ]),
        "pair_fractional_extent" => v(&[
            0xbf27_f57a_0a3d_a227,
            0x514c_af5b_7446_fc7a,
            0xe68d_a449_6ada_3438,
            0xba23_ee13_1be5_ce84,
        ]),
        "stock_changes_s3" => v(&[
            0x1183_c5bc_8158_8ffd,
            0xcd75_f95c_3653_0976,
            0x936d_40b4_261e_3d20,
        ]),
        "drill_top_and_bottom" => v(&[
            0x53ac_3d53_4cbc_0beb,
            0xa5fc_a7da_29ff_4939,
            0x19f6_447b_ee61_3e31,
            0xc45c_6bff_6f95_9dab,
        ]),
        "added_material" => v(&[
            0x931f_de08_bf4b_ddf5,
            0xedd6_6493_26e9_1185,
            0x22ca_40ba_59e9_a49e,
            0x298a_b9c3_34b6_c838,
        ]),
        "lateral_between_z_groups" => vec![
            Some(0x95ed_558f_150c_a943),
            None,
            None,
            Some(0x34a3_3970_fcf0_5339),
            Some(0x26f1_59e3_55f9_fd5f),
        ],
        other => panic!("no pinned row for {other}"),
    }
}

/// STEP 3 of item A: every scrub stock has the digest that step 1 recorded
/// for the mapped local stock. The test writes its table to
/// `CARGO_TARGET_TMPDIR/the_scrub_stock_a.txt`.
#[test]
fn the_scrub_stock_is_the_mapped_local_stock() {
    let mut table = String::new();
    let mut failures: Vec<String> = Vec::new();
    for (name, req) in fixtures() {
        let result = run(&req);
        let expect = pinned(name);
        assert_eq!(
            result.checkpoints.len(),
            expect.len(),
            "{name}: checkpoints"
        );
        writeln!(table, "== {name}: {} checkpoints", result.checkpoints.len()).unwrap();
        for ((i, cp), want) in result.checkpoints.iter().enumerate().zip(expect) {
            let mut fail = |what: String| failures.push(format!("{name} cp {i}: {what}"));
            let scrub = cp
                .scrub_stock(&req.stock_bbox)
                .expect("the request reads every stock");
            let held = cp.stock.held().expect("the request reads every stock");
            let Some(want) = want else {
                // A lateral checkpoint: the scrub stock is its local stock.
                let same = cp.stock_local_to_global.is_some()
                    && scrub.z_grid.rays_eq(&held.z_grid)
                    && digest(&scrub) == digest(held);
                writeln!(
                    table,
                    "  cp {i} (group {}) lateral: scrub stock is a clone of mesh_stock: {same}",
                    cp.group_ordinal
                )
                .unwrap();
                if !same {
                    fail("the lateral scrub stock is not a clone of mesh_stock".to_owned());
                }
                continue;
            };
            if cp.stock_local_to_global.is_some() {
                fail("a Z-axis checkpoint names a local frame".to_owned());
            }
            let got = digest(&scrub);
            // The scrub stock is the mapped stock, bit for bit.
            let mapped = map_stock_to_global(held, &cp.mesh_frame, &req.stock_bbox);
            let d = compare(&mapped, &scrub);
            writeln!(
                table,
                "  cp {i} (group {}): digest {got:#018x} (pinned {want:#018x}), against the map: cells_differ {} top_cells {} machined_differ {}, bound below ray {}",
                cp.group_ordinal, d.cells_differ, d.top_cells, d.machined_differ, d.top_below_ray
            )
            .unwrap();
            if got != want {
                fail(format!("digest {got:#018x}, pinned {want:#018x}"));
            }
            if d.cells_differ != 0 || d.top_cells != 0 || d.machined_differ != 0 {
                fail("the scrub stock is not the mapped stock".to_owned());
            }
            // The air skip of the forward replay needs the bound at or above
            // the ray top in every cell (`dexel_stock/tile_mip.rs`).
            if d.top_below_ray != 0 {
                fail(format!(
                    "{} cells have a bound below their ray top",
                    d.top_below_ray
                ));
            }
            // At a zero origin on an identity group the map is the identity.
            if cp.mesh_frame.is_none() && req.stock_bbox.min == P3::origin() {
                let identity = compare(held, &scrub);
                if identity.cells_differ != 0 || identity.top_cells != 0 {
                    fail(format!(
                        "the identity map changed {} rays and {} bounds",
                        identity.cells_differ, identity.top_cells
                    ));
                }
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("the_scrub_stock_a.txt");
    std::fs::write(&path, &table).unwrap();
    assert!(
        failures.is_empty(),
        "{failures:#?}\n(table: {})",
        path.display()
    );
}

// ── Step 4: the forward replay after a scrub reset ──────────────────────

/// What a forward replay of one toolpath from a scrub stock gives, against
/// the next scrub stock.
#[derive(Clone, Copy, Debug)]
enum Replay {
    /// Equal in every ray bit, every `conservative_top` bit and every
    /// `machined` flag. Every level, plunge or drill step of the fixtures,
    /// in a Top group and in a flipped Bottom group at a whole number of
    /// cells (measured).
    Equal,
    /// The sloped move of [`ramp`]: the replay takes the playback route,
    /// the checkpoint the metric route (step 1). The rays differ in
    /// `cells` cells, by more than the rounding bound and at most
    /// [`ROUTE_MAX_MM`]. The playback route also leaves `conservative_top`
    /// higher and `machined` false on the ramp cells; the test does not
    /// assert those.
    Route { cells: usize },
    /// The sloped move at a non-zero origin: the route difference plus the
    /// rounding of the shift, at most [`ROUTE_MAX_MM`].
    RouteShifted,
    /// A flip over a stock extent that is not a whole number of cells: the
    /// map takes the nearest node, the replay stamps the exact geometry.
    /// Each differing cell lies within one row of the next scrub stock.
    FractionalFlip,
}

/// The largest route difference that step 1 measured: 1.103e-2 mm, on
/// the cells of the [`ramp`] (rows 32 to 40). The ceiling is that value
/// rounded up in its third digit.
const ROUTE_MAX_MM: f64 = 0.0111;

/// The ramp route difference: 18 cells (step 1).
const RAMP_ROUTE_CELLS: usize = 18;

/// The class of each replay step of a fixture, in the order of
/// [`replay_steps`].
fn replay_expect(name: &str) -> Vec<Replay> {
    use Replay::{Equal, FractionalFlip, Route, RouteShifted};
    let ramp = Route {
        cells: RAMP_ROUTE_CELLS,
    };
    match name {
        "top_zero_origin" => vec![ramp],
        "top_odd_origin" => vec![RouteShifted],
        "pair_whole_cells" => vec![ramp, Equal],
        "pair_fractional_extent" => vec![ramp, FractionalFlip],
        "stock_changes_s3" => vec![Equal],
        "drill_top_and_bottom" => vec![Equal, Equal],
        "added_material" => vec![Equal, Equal],
        "lateral_between_z_groups" => vec![Equal],
        other => panic!("no replay row for {other}"),
    }
}

/// Each pair of consecutive checkpoints of one Z-axis group: the index of
/// the first checkpoint, and the group and the entry of the second.
fn replay_steps(req: &SimulationRequest) -> Vec<(usize, usize, usize)> {
    let mut steps = Vec::new();
    let mut cp = 0;
    for (g, group) in req.groups.iter().enumerate() {
        let lateral = rs_cam_core::compute::stock_carry::group_is_lateral(group);
        for k in 0..group.toolpaths.len() {
            if k > 0 && !lateral {
                steps.push((cp - 1, g, k));
            }
            cp += 1;
        }
    }
    steps
}

/// The forward replay of the viewer (`rs_cam_viz/src/app/simulation.rs`,
/// the stamp loop) for one whole toolpath of a Z-axis group: the playback
/// entry of `rs_cam_viz/src/compute/worker/execute/mod.rs`
/// (`build_playback_data`), frame-mapped by the same core helpers, then
/// `apply_drill_op` for a drill or `simulate_toolpath_range(.., 0, n)`.
fn replay_one(stock: &mut TriDexelStock, req: &SimulationRequest, g: usize, k: usize) {
    let group = &req.groups[g];
    let entry = &group.toolpaths[k];
    let direction = group
        .local_to_global
        .as_ref()
        .map_or(StockCutDirection::FromTop, |info| info.cut_direction());
    if let Some(drill_op) = entry.drill_op.as_ref() {
        let global = group_drill_op_to_global(drill_op, &group.local_to_global, req.stock_bbox.min);
        stock.apply_drill_op(&global, direction);
    } else {
        let toolpath = group_toolpath_to_global(
            &entry.annotated.toolpath,
            &group.local_to_global,
            req.stock_bbox.min,
        );
        let n = toolpath.moves.len();
        stock.simulate_toolpath_range(&toolpath, entry.tool.as_ref(), direction, 0, n);
    }
}

/// STEP 4 of item A. The viewer resets to a checkpoint and replays forward.
/// The reset stock is a scrub stock: a new grid with no replay record
/// (`toolpath_cells`, `toolpath_pools`). The replay of the next toolpath
/// starts its record at move 0 (`replay_moves` calls `begin_toolpath` when
/// the first move is at most 1 or the record length is not the cell count).
/// The test replays one toolpath from each scrub stock and compares the
/// result with the next scrub stock. It writes its table to
/// `CARGO_TARGET_TMPDIR/the_scrub_stock_a_replay.txt`.
#[test]
fn a_forward_scrub_from_a_scrub_stock_meets_the_next_checkpoint() {
    let mut table = String::new();
    let mut failures: Vec<String> = Vec::new();
    let mut equal_steps = 0;
    for (name, req) in fixtures() {
        let result = run(&req);
        let steps = replay_steps(&req);
        let expect = replay_expect(name);
        assert_eq!(steps.len(), expect.len(), "{name}: replay steps");
        writeln!(table, "== {name}").unwrap();
        for ((from, g, k), class) in steps.into_iter().zip(expect) {
            let mut fail = |what: String| {
                failures.push(format!(
                    "{name} cp {from} -> {} ({class:?}): {what}",
                    from + 1
                ));
            };
            let (a, b): (&SimCheckpointMesh, &SimCheckpointMesh) =
                (&result.checkpoints[from], &result.checkpoints[from + 1]);
            assert_eq!(a.group_ordinal, g, "{name}: the step stays in its group");
            assert_eq!(b.group_ordinal, g, "{name}: the step stays in its group");
            let mut replayed = a
                .scrub_stock(&req.stock_bbox)
                .expect("the request reads every stock");
            replay_one(&mut replayed, &req, g, k);
            let next = b
                .scrub_stock(&req.stock_bbox)
                .expect("the request reads every stock");
            let d = compare(&next, &replayed);
            // The envelope check reads its second stock against the
            // neighbours in its first. Step 1 put the playback route first
            // (`compare(&playback, &metric)`); the route classes check the
            // envelope in that order, where HEAD measured 0.
            let playback_first = compare(&replayed, &next).outside_row_envelope;
            let bound = rounding_bound(&next);
            writeln!(
                table,
                "  cp {from} -> {}: max_abs_mm {:.3e} (rounding bound {bound:.3e}), cells_differ {}, count_differ {}, slot_differ {}, outside_row_envelope {} (playback first {playback_first}), top: cells {} max {:.3e} lower {} higher {}, machined_differ {}",
                from + 1,
                d.max_abs_mm,
                d.cells_differ,
                d.count_differ,
                d.slot_differ,
                d.outside_row_envelope,
                d.top_cells,
                d.top_max_abs_mm,
                d.top_lower,
                d.top_higher,
                d.machined_differ
            )
            .unwrap();
            for s in d.samples.iter().chain(&d.top_samples) {
                writeln!(table, "{s}").unwrap();
            }
            if d.count_differ != 0 || d.slot_differ != 0 {
                fail(format!(
                    "count_differ {} slot_differ {}",
                    d.count_differ, d.slot_differ
                ));
            }
            let ok = match class {
                Replay::Equal => {
                    equal_steps += 1;
                    d.cells_differ == 0 && d.top_cells == 0 && d.machined_differ == 0
                }
                Replay::Route { cells } => {
                    d.cells_differ == cells
                        && d.max_abs_mm > bound
                        && d.max_abs_mm <= ROUTE_MAX_MM
                        && playback_first == 0
                }
                Replay::RouteShifted => {
                    d.max_abs_mm > bound && d.max_abs_mm <= ROUTE_MAX_MM && playback_first == 0
                }
                Replay::FractionalFlip => d.outside_row_envelope == 0,
            };
            if !ok {
                fail(format!(
                    "cells_differ {} max_abs_mm {:e} top_cells {} playback_first {playback_first}",
                    d.cells_differ, d.max_abs_mm, d.top_cells
                ));
            }
        }
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("the_scrub_stock_a_replay.txt");
    std::fs::write(&path, &table).unwrap();
    assert_eq!(equal_steps, 7, "the flat steps ran");
    assert!(
        failures.is_empty(),
        "{failures:#?}\n(table: {})",
        path.display()
    );
}

/// The cost of one scrub reset after item A: `scrub_stock` maps a whole
/// grid. The instrument times it on a grid of about 16 M cells, for an
/// identity checkpoint (no flip) and a Bottom checkpoint (a flip, which also
/// sets each bound from the 3 x 3 neighbourhood), against a plain `clone`
/// (the reset of today). It writes the times to
/// `CARGO_TARGET_TMPDIR/scrub_map_cost_a.txt`.
#[test]
#[ignore = "instrument: the time of one scrub map on a grid of 16 M cells (two grids, about 0.5 GB)"]
fn the_time_of_one_scrub_map_on_a_large_grid() {
    use std::time::Instant;
    // 399.8 mm at 0.1 mm gives 3999 nodes on each axis: under the ceiling.
    const SIDE: f64 = 399.8;
    const FINE: f64 = 0.1;
    let bbox = BoundingBox3 {
        min: P3::origin(),
        max: P3::new(SIDE, SIDE, H),
    };
    let bottom = SetupTransformInfo {
        face_up: FaceUp::Bottom,
        z_rotation: ZRotation::Deg0,
        stock_x: SIDE,
        stock_y: SIDE,
        stock_z: H,
        stock_origin_x: 0.0,
        stock_origin_y: 0.0,
        stock_origin_z: 0.0,
    };
    let mut lines = String::new();
    for (label, frame) in [("identity", None), ("bottom", Some(bottom))] {
        let local_bbox = frame
            .as_ref()
            .map_or(bbox, SetupTransformInfo::effective_stock_bbox);
        let local = TriDexelStock::from_bounds(&local_bbox, FINE);
        let cells = local.z_grid.cell_count();
        assert!(cells > 15_000_000, "{label}: {cells} cells");
        let cp = SimCheckpointMesh {
            boundary_index: 0,
            group_ordinal: 0,
            stock: CheckpointStock::Held(Arc::new(local)),
            mesh_drill_ops: Vec::new(),
            mesh_frame: frame,
            mesh_stock_min: bbox.min,
            stock_local_to_global: None,
            display_stride: 1,
        };
        let t = Instant::now();
        let copy = (**cp.stock.held().expect("the literal holds a stock")).clone();
        let clone_s = t.elapsed().as_secs_f64();
        drop(copy);
        let t = Instant::now();
        let scrub = cp.scrub_stock(&bbox).expect("the literal holds a stock");
        let map_s = t.elapsed().as_secs_f64();
        assert_eq!(
            scrub.z_grid.cell_count(),
            cells,
            "{label}: the map keeps the grid"
        );
        writeln!(
            lines,
            "{label}: {} x {} = {cells} cells, clone {clone_s:.3} s, scrub_stock {map_s:.3} s",
            scrub.z_grid.rows, scrub.z_grid.cols
        )
        .unwrap();
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("scrub_map_cost_a.txt");
    std::fs::write(&path, &lines).unwrap();
}

/// The route probe on a bare stock, outside `run_simulation`: the same
/// [`ramp`] on two fresh stocks, one through the playback route
/// (`simulate_toolpath`, the route of the removed twin and of the viewer's
/// forward replay) and one through the metric route
/// (`simulate_toolpath_with_metrics_with_cancel`, the route of the local
/// stock), as the `Route` harness of
/// `a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope.rs` calls them.
/// The probe pins where the route difference of the `Route` rows lives: in
/// the two `dexel_stock` routes, not in what `compute/simulate.rs` passes.
#[test]
fn the_two_stamp_routes_differ_on_a_ramp_on_a_bare_stock() {
    let tp = ramp(P3::new(5.0, 5.0, H), P3::new(12.0, 25.0, H - 3.7), H);
    let cutter = FlatEndmill::new(TOOL_DIAMETER, 25.0);
    let bbox = stock_box(P3::origin(), D);
    let mut playback = TriDexelStock::from_bounds(&bbox, CELL);
    playback.simulate_toolpath(&tp, &cutter, StockCutDirection::FromTop);
    let mut metric = TriDexelStock::from_bounds(&bbox, CELL);
    let step = rs_cam_core::budget::estimate::trace_sample_step_mm(CELL);
    let never_cancel = || false;
    let _samples = metric
        .simulate_toolpath_with_metrics_with_cancel(
            &tp,
            &cutter,
            StockCutDirection::FromTop,
            ToolpathId::from_raw(0),
            18_000,
            2,
            5_000.0,
            step,
            None,
            &[],
            &[],
            true,
            &never_cancel,
        )
        .unwrap();
    let d = compare(&playback, &metric);
    let bound = rounding_bound(&playback);
    let summary = format!(
        "bare ramp: max_abs_mm {:e}, cells_differ {}, count_differ {}, top cells {} (lower {} higher {}), machined_differ {}",
        d.max_abs_mm,
        d.cells_differ,
        d.count_differ,
        d.top_cells,
        d.top_lower,
        d.top_higher,
        d.machined_differ
    );
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("the_scrub_stock_a_bare.txt");
    std::fs::write(&path, format!("{summary}\n{}\n", d.samples.join("\n"))).unwrap();
    assert!(
        d.cells_differ == RAMP_ROUTE_CELLS && d.max_abs_mm > bound && d.max_abs_mm <= ROUTE_MAX_MM,
        "{summary}"
    );
}

/// Kept grids (stage 2): this test reads the stock of every entry, so its
/// batch request names each entry as a reader of both kinds.
fn every_stock(groups: &[SimGroupEntry]) -> rs_cam_core::compute::simulate::BatchReaders {
    let ids: std::collections::BTreeSet<_> = groups
        .iter()
        .flat_map(|g| g.toolpaths.iter().map(|t| t.id))
        .collect();
    rs_cam_core::compute::simulate::BatchReaders {
        prior: ids.clone(),
        checkpoint: ids,
    }
}
