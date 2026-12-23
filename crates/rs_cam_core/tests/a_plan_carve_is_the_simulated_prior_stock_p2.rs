//! P2 of the simulation perf campaign (`planning/sim_perf_2026-12-09/P_DESIGN.md`
//! 2.5): the stock that a plan step carves is the prior stock of a full
//! simulation, by bits.
//!
//! `compute::plan_carve::carve_prior_stock` carves only the stock before
//! one consumer. The claim: for every slot of every fixture, its stock
//! equals `SimulationResult::prior_stocks[upto]` of `run_simulation` on the
//! same request, and its record equals `prior_stock_sources[upto]`.
//!
//! The stock compare reads every cell: the segments (`DexelGrid::rays_eq`,
//! the content, not the storage), the bits of `conservative_top`, the
//! `machined` flags, the grid frame and the material slot table.
//!
//! The carve calls the metric stamp route with no walk checks. The full
//! simulation runs the checks, and a check can flush the queued stamps
//! early. The fixture `rapid_through_stock` makes the full run flush on a
//! rapid that strikes the stock, so the claim "a flush gives the same grid"
//! is tested. No fixture holds a `MoveIntent::Retract` linear feed: both
//! routes of the claim skip it, and `retract_intent_move_type_census_w6`
//! holds that no generator emits one.
//!
//! The second half (the session) holds that the plan walk with the carve
//! gives each generated toolpath the same `carve_digest` as the walk with
//! full simulations, and that a carve leaves the simulation state of the
//! session as it found it (constraint 3).

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::plan_carve::{PlanStockCache, carve_prior_stock};
use rs_cam_core::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationRequest, SimulationResult, run_simulation,
};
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
use rs_cam_core::stock::dexel::DexelGrid;
use rs_cam_core::tool::{BallEndmill, BullNoseEndmill, FlatEndmill, MillingCutter, ToolDefinition};
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

const W: f64 = 40.0;
const D: f64 = 30.0;
const H: f64 = 20.0;
const CELL: f64 = 0.5;
/// The fine cell of the ball and bull nose fixture (P_DESIGN 2.5, item 2).
const FINE_CELL: f64 = 0.25;

// ── Builders (the shapes of `the_scrub_stock_is_the_mapped_local_stock_a.rs`) ──

fn tool_of(cutter: Box<dyn MillingCutter>) -> Arc<ToolDefinition> {
    Arc::new(ToolDefinition::new(
        cutter,
        6.0,
        45.0,
        2,
        ToolMaterial::Carbide,
    ))
}

fn flat(diameter: f64) -> Arc<ToolDefinition> {
    tool_of(Box::new(FlatEndmill::new(diameter, 25.0)))
}

fn ball() -> Arc<ToolDefinition> {
    tool_of(Box::new(BallEndmill::new(6.0, 25.0)))
}

fn bull() -> Arc<ToolDefinition> {
    tool_of(Box::new(BullNoseEndmill::new(6.0, 1.0, 25.0).unwrap()))
}

fn entry_with(id: usize, toolpath: Toolpath, tool: Arc<ToolDefinition>) -> SimToolpathEntry {
    SimToolpathEntry {
        head: Default::default(),
        id: ToolpathId::from_raw(id),
        name: format!("tp{id}"),
        annotated: Arc::new(AnnotatedToolpath::new(toolpath)),
        tool,
        tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
        flute_count: 2,
        tool_summary: "tool".into(),
        semantic_trace: None,
        spindle_rpm: None,
        metrics_not_applicable: false,
        drill_op: None,
        operation_config_hash: 0,
    }
}

fn entry(id: usize, toolpath: Toolpath) -> SimToolpathEntry {
    entry_with(id, toolpath, flat(6.0))
}

/// A raster pocket around `(cx, cy)` with its floor at `floor_z`.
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

/// One sloped feed from `a` to `b`.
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

/// G2/G3 moves: a level half circle, then a descending half circle (a
/// helix turn), around `(cx, cy)` with radius 6.
fn arcs(cx: f64, cy: f64, floor_z: f64, top_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(cx - 6.0, cy, top_z + 5.0));
    tp.feed_to(P3::new(cx - 6.0, cy, floor_z + 1.5), 300.0);
    tp.arc_cw_to(P3::new(cx + 6.0, cy, floor_z + 1.5), 6.0, 0.0, 600.0);
    tp.arc_ccw_to(P3::new(cx - 6.0, cy, floor_z), -6.0, 0.0, 600.0);
    tp.rapid_to(P3::new(cx - 6.0, cy, top_z + 5.0));
    tp
}

/// A cut, then a RAPID through uncut stock at `low_z`, then a cut. The
/// rapid strikes the stock, so the full simulation's walk checks flush the
/// queued stamps there; the carve runs no check.
fn rapid_through(x0: f64, x1: f64, y: f64, low_z: f64, top_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x0, y, top_z + 5.0));
    tp.feed_to(P3::new(x0, y, top_z - 1.0), 300.0);
    tp.feed_to(P3::new(x0 + 4.0, y, top_z - 1.0), 600.0);
    tp.rapid_to(P3::new(x0 + 4.0, y, low_z));
    tp.rapid_to(P3::new(x1, y, low_z));
    tp.feed_to(P3::new(x1, y + 4.0, low_z), 600.0);
    tp.rapid_to(P3::new(x1, y + 4.0, top_z + 5.0));
    tp
}

/// One move: nothing to stamp.
fn single_move(x: f64, y: f64, top_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x, y, top_z + 5.0));
    tp
}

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
        tool_diameter_mm: 6.0,
        cycle: DrillCycle::Simple,
        feed_rate_mm_min: 300.0,
        spindle_rpm: 18_000,
        flute_count: 2,
        material: Material::default(),
    }));
    e
}

fn info(face_up: FaceUp, z_rotation: ZRotation, d: f64, min: P3) -> SetupTransformInfo {
    SetupTransformInfo {
        face_up,
        z_rotation,
        stock_x: W,
        stock_y: d,
        stock_z: H,
        stock_origin_x: min.x,
        stock_origin_y: min.y,
        stock_origin_z: min.z,
    }
}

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

fn request_at(
    groups: Vec<SimGroupEntry>,
    stock_bbox: BoundingBox3,
    cell: f64,
) -> SimulationRequest {
    let readers = every_stock(&groups);
    SimulationRequest {
        groups,
        stock_bbox,
        stock_top_z: stock_bbox.max.z,
        resolution: cell,
        spindle_rpm: 18_000,
        rapid_feed_mm_min: 5_000.0,
        reads: rs_cam_core::compute::simulate::SimReads::Batch { readers },
        kinematics: None,
    }
}

fn request(groups: Vec<SimGroupEntry>, stock_bbox: BoundingBox3) -> SimulationRequest {
    request_at(groups, stock_bbox, CELL)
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

/// A stock origin that no binary fraction holds.
const ODD_ORIGIN: P3 = P3::new(100.3, 50.7, -20.3);

/// The Top and Bottom pair, with the Bottom setup at `z_rotation`, a Top
/// pocket whose floor is `top_floor`, and the extent `d`.
fn pair(
    d: f64,
    z_rotation: ZRotation,
    top_floor: f64,
    top_tool: Arc<ToolDefinition>,
) -> SimulationRequest {
    let zero = P3::origin();
    let mut g0 = identity_group(
        vec![
            entry_with(1, pocket(15.0, 8.0, top_floor, H), top_tool),
            entry(
                2,
                ramp(P3::new(5.0, 5.0, H), P3::new(12.0, 25.0, H - 3.7), H),
            ),
        ],
        Vec::new(),
    );
    // A phantom at the tail of the Top group.
    g0.phantom_prior_stock = Some((2, ToolpathId::from_raw(90)));
    let mut g1 = setup_group(
        vec![
            entry(3, pocket(28.0, 12.0, H - 4.3, H)),
            entry(4, spot(35.0, 25.0, H - 1.0, H)),
        ],
        info(FaceUp::Bottom, z_rotation, d, zero),
        Vec::new(),
    );
    // A phantom inside the Bottom group.
    g1.phantom_prior_stock = Some((1, ToolpathId::from_raw(91)));
    request(vec![g0, g1], stock_box(zero, d))
}

/// The S3 fixture with the Top Remove extrude over `top_rect`.
fn with_stock_changes(top_rect: Polygon2) -> SimulationRequest {
    let zero = P3::origin();
    request(
        vec![
            identity_group(
                vec![entry(1, pocket(15.0, 8.0, H - 5.0, H))],
                vec![extrude(1, StockChangeOp::Remove, (17.0, H), top_rect)],
            ),
            setup_group(
                vec![
                    entry(2, pocket(28.0, 12.0, H - 4.3, H)),
                    entry(3, spot(35.0, 25.0, H - 1.0, H)),
                ],
                info(FaceUp::Bottom, ZRotation::Deg0, D, zero),
                vec![extrude(
                    2,
                    StockChangeOp::Remove,
                    (18.0, H),
                    rect(25.25, 8.25, 33.25, 18.25),
                )],
            ),
        ],
        stock_box(zero, D),
    )
}

/// One Top group: a pocket (with `first_tool`, shifted by `shift` in X),
/// then a ramp.
fn top_zero(first_tool: Arc<ToolDefinition>, shift: f64) -> SimulationRequest {
    request(
        vec![identity_group(
            vec![
                entry_with(1, pocket(15.0 + shift, 8.0, H - 5.0, H), first_tool),
                entry(
                    2,
                    ramp(P3::new(5.0, 5.0, H), P3::new(12.0, 25.0, H - 3.7), H),
                ),
                entry(3, spot(30.0, 25.0, H - 2.0, H)),
            ],
            Vec::new(),
        )],
        stock_box(P3::origin(), D),
    )
}

fn fixtures() -> Vec<(&'static str, SimulationRequest)> {
    let zero = P3::origin();
    let o = ODD_ORIGIN;
    // Item 2 of 2.5 (slope) with a flat tool, at a zero origin.
    let mut out = vec![("top_zero_origin", top_zero(flat(6.0), 0.0))];

    // A non-zero origin: the identity group emits in world coordinates.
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

    // Item 2: a ball and a bull nose on a sloped finish, at the fine cell.
    out.push((
        "ball_and_bull_slope_fine",
        request_at(
            vec![identity_group(
                vec![
                    entry(1, pocket(15.0, 8.0, H - 4.0, H)),
                    entry_with(
                        2,
                        ramp(P3::new(5.0, 5.0, H - 0.5), P3::new(30.0, 25.0, H - 4.1), H),
                        ball(),
                    ),
                    entry_with(
                        3,
                        ramp(P3::new(35.0, 4.0, H - 0.3), P3::new(8.0, 22.0, H - 3.3), H),
                        bull(),
                    ),
                    entry_with(4, spot(20.0, 15.0, H - 2.0, H), ball()),
                ],
                Vec::new(),
            )],
            stock_box(zero, D),
            FINE_CELL,
        ),
    ));

    // Item 3: G2/G3 arcs, a level one and a descending one.
    out.push((
        "arcs",
        request(
            vec![identity_group(
                vec![
                    entry(1, pocket(15.0, 8.0, H - 3.0, H)),
                    entry_with(2, arcs(20.0, 15.0, H - 4.0, H), ball()),
                    entry(3, arcs(22.0, 16.0, H - 5.0, H)),
                    entry(4, spot(5.0, 25.0, H - 1.0, H)),
                ],
                Vec::new(),
            )],
            stock_box(zero, D),
        ),
    ));

    // Item 5: a Top and Bottom pair, a whole and a fractional extent, with
    // phantoms at the tail of the Top group and inside the Bottom group.
    out.push((
        "pair_whole_cells",
        pair(D, ZRotation::Deg0, H - 5.0, flat(6.0)),
    ));
    out.push((
        "pair_fractional_extent",
        pair(30.3, ZRotation::Deg0, H - 5.0, flat(6.0)),
    ));

    // Item 6: stock changes (S3) on both groups.
    out.push((
        "stock_changes_s3",
        with_stock_changes(rect(10.25, 5.25, 20.25, 15.25)),
    ));

    // Item 4: drill entries before the rest entries.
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
                    info(FaceUp::Bottom, ZRotation::Deg0, D, zero),
                    Vec::new(),
                ),
            ],
            stock_box(zero, D),
        ),
    ));

    // Added material: a Remove and a Fill on Top, a Fill on Bottom.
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
                    info(FaceUp::Bottom, ZRotation::Deg0, D, zero),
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

    // Item 7: a lateral group between two Z-axis groups, with a phantom at
    // the head of the lateral group.
    let mut lateral = setup_group(
        vec![
            entry(2, spot(5.0, 5.0, D - 1.0, D)),
            entry(3, spot(20.0, 10.0, D - 2.0, D)),
        ],
        info(FaceUp::Front, ZRotation::Deg0, D, zero),
        Vec::new(),
    );
    lateral.phantom_prior_stock = Some((0, ToolpathId::from_raw(92)));
    out.push((
        "lateral_between_z_groups",
        request(
            vec![
                identity_group(vec![entry(1, pocket(15.0, 8.0, H - 5.0, H))], Vec::new()),
                lateral,
                setup_group(
                    vec![
                        entry(4, pocket(28.0, 12.0, H - 4.3, H)),
                        entry(5, spot(35.0, 25.0, H - 1.0, H)),
                    ],
                    info(FaceUp::Bottom, ZRotation::Deg0, D, zero),
                    Vec::new(),
                ),
            ],
            stock_box(zero, D),
        ),
    ));

    // The walk checks flush: a rapid through uncut stock. Also an entry with
    // one move (nothing to stamp) and an empty group with only a phantom.
    let mut empty = setup_group(
        Vec::new(),
        info(FaceUp::Bottom, ZRotation::Deg0, D, zero),
        Vec::new(),
    );
    empty.phantom_prior_stock = Some((0, ToolpathId::from_raw(93)));
    out.push((
        "rapid_through_stock",
        request(
            vec![
                identity_group(
                    vec![
                        entry(1, pocket(15.0, 8.0, H - 5.0, H)),
                        entry(2, rapid_through(5.0, 30.0, 20.0, H - 2.5, H)),
                        entry(3, single_move(10.0, 10.0, H)),
                        entry(4, spot(30.0, 5.0, H - 1.0, H)),
                    ],
                    Vec::new(),
                ),
                empty,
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

/// `None` when the two grids are equal by bits; else the first difference.
fn grid_diff(a: &DexelGrid, b: &DexelGrid) -> Option<String> {
    if a.rows != b.rows
        || a.cols != b.cols
        || a.origin_u.to_bits() != b.origin_u.to_bits()
        || a.origin_v.to_bits() != b.origin_v.to_bits()
        || a.cell_size.to_bits() != b.cell_size.to_bits()
    {
        return Some(format!(
            "grid frame: {}x{} at ({}, {}) cell {} against {}x{} at ({}, {}) cell {}",
            a.rows,
            a.cols,
            a.origin_u,
            a.origin_v,
            a.cell_size,
            b.rows,
            b.cols,
            b.origin_u,
            b.origin_v,
            b.cell_size
        ));
    }
    if !a.rays_eq(b) {
        let cells: Vec<usize> = a
            .rays()
            .zip(b.rays())
            .enumerate()
            .filter(|(_, (x, y))| x != y)
            .map(|(i, _)| i)
            .collect();
        return Some(format!(
            "{} cells differ in their segments; first: {:?}",
            cells.len(),
            cells
                .iter()
                .take(5)
                .map(|&i| (i / a.cols, i % a.cols))
                .collect::<Vec<_>>()
        ));
    }
    let tops = a
        .conservative_top
        .iter()
        .zip(&b.conservative_top)
        .filter(|(x, y)| x.to_bits() != y.to_bits())
        .count();
    if tops != 0 || a.conservative_top.len() != b.conservative_top.len() {
        return Some(format!("{tops} cells differ in conservative_top"));
    }
    if a.machined != b.machined {
        let n = a
            .machined
            .iter()
            .zip(&b.machined)
            .filter(|(x, y)| x != y)
            .count();
        return Some(format!("{n} cells differ in machined"));
    }
    None
}

fn stock_diff(carved: &TriDexelStock, simulated: &TriDexelStock) -> Option<String> {
    if let Some(d) = grid_diff(&carved.z_grid, &simulated.z_grid) {
        return Some(format!("z grid: {d}"));
    }
    for (name, a, b) in [
        ("x grid", &carved.x_grid, &simulated.x_grid),
        ("y grid", &carved.y_grid, &simulated.y_grid),
    ] {
        match (a, b) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                if let Some(d) = grid_diff(a, b) {
                    return Some(format!("{name}: {d}"));
                }
            }
            (Some(_), None) | (None, Some(_)) => return Some(format!("{name}: one side only")),
        }
    }
    if carved.materials != simulated.materials {
        return Some("material slot table".into());
    }
    None
}

/// Every slot of the request, in carve order: (group, k, id).
fn slots(req: &SimulationRequest) -> Vec<ToolpathId> {
    let mut out = Vec::new();
    for group in &req.groups {
        for (k, e) in group.toolpaths.iter().enumerate() {
            if let Some((pk, pid)) = group.phantom_prior_stock
                && pk == k
            {
                out.push(pid);
            }
            out.push(e.id);
        }
        if let Some((pk, pid)) = group.phantom_prior_stock
            && pk == group.toolpaths.len()
        {
            out.push(pid);
        }
    }
    out
}

/// Carve `upto` and compare with the full simulation. Returns the carve's
/// counts `(carved, reused)`.
fn check_slot(
    name: &str,
    req: &SimulationRequest,
    sim: &SimulationResult,
    upto: ToolpathId,
    cache: &mut PlanStockCache,
) -> (usize, usize) {
    let carve = carve_prior_stock(
        req,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        upto,
        cache,
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap_or_else(|| panic!("{name}: the request holds a slot for {upto:?}"));
    let simulated = sim
        .prior_stocks
        .get(&upto)
        .unwrap_or_else(|| panic!("{name}: the simulation holds a prior stock for {upto:?}"));
    if let Some(diff) = stock_diff(&carve.stock, simulated) {
        panic!("{name}: the carve before {upto:?} differs from the simulated prior stock: {diff}");
    }
    assert_eq!(
        Some(&carve.source),
        sim.prior_stock_sources.get(&upto),
        "{name}: the record of {upto:?}"
    );
    (carve.entries_carved, carve.entries_reused)
}

// ── Items 1 to 8: every slot, cold ──────────────────────────────────────

/// Each slot of each fixture, with a new cache for each carve.
#[test]
fn every_cold_carve_is_the_simulated_prior_stock() {
    let mut checked = 0usize;
    for (name, req) in fixtures() {
        let sim = run(&req);
        let all = slots(&req);
        assert_eq!(
            sim.prior_stocks.len(),
            all.len(),
            "{name}: one simulated prior stock per slot"
        );
        for upto in all {
            let (_, reused) = check_slot(name, &req, &sim, upto, &mut PlanStockCache::new());
            assert_eq!(reused, 0, "{name}: a new cache reuses nothing");
            checked += 1;
        }
    }
    // Non-vacuity: every fixture has at least two slots.
    assert!(checked >= 2 * fixtures().len(), "checked {checked} slots");
}

/// The flush fixture is not vacuous: the full simulation reports the rapid
/// that strikes the stock, so its walk checks flushed there.
#[test]
fn the_flush_fixture_strikes_the_stock() {
    let (_, req) = fixtures()
        .into_iter()
        .find(|(name, _)| *name == "rapid_through_stock")
        .unwrap();
    let sim = run(&req);
    assert!(
        !sim.rapid_collisions.is_empty(),
        "the rapid at H - 2.5 must strike the uncut stock"
    );
}

// ── Item 9: a resume ────────────────────────────────────────────────────

/// One cache over every slot of every fixture, in carve order. Each carve
/// equals the cold one (the simulation); the cache resumes.
#[test]
fn a_resumed_carve_is_the_cold_carve() {
    let mut cache = PlanStockCache::new();
    let mut reused_total = 0usize;
    for (name, req) in fixtures() {
        let sim = run(&req);
        for upto in slots(&req) {
            let (_, reused) = check_slot(name, &req, &sim, upto, &mut cache);
            reused_total += reused;
        }
    }
    let stats = cache.stats();
    assert!(stats.hits > 0, "the cache must resume: {stats:?}");
    assert!(reused_total > 0, "a resume must reuse an entry: {stats:?}");
    assert_eq!(stats.entries_reused, reused_total as u64);
}

// ── Item 10: a changed input misses ─────────────────────────────────────

/// Carve `upto` of `first`, then `upto` of `second` with the same cache.
/// The second carve must miss and equal the simulation of `second`.
fn assert_miss(what: &str, first: &SimulationRequest, second: &SimulationRequest, upto: usize) {
    let upto = ToolpathId::from_raw(upto);
    let mut cache = PlanStockCache::new();
    let _ = check_slot(what, first, &run(first), upto, &mut cache);
    let before = cache.stats();
    let _ = check_slot(what, second, &run(second), upto, &mut cache);
    let after = cache.stats();
    assert_eq!(
        after.hits, before.hits,
        "{what}: the second carve must not resume"
    );
    assert_eq!(after.misses, before.misses + 1, "{what}: one miss");
}

#[test]
fn a_changed_tool_misses() {
    assert_miss(
        "tool",
        &top_zero(flat(6.0), 0.0),
        &top_zero(flat(8.0), 0.0),
        3,
    );
}

#[test]
fn changed_moves_miss() {
    assert_miss(
        "moves",
        &top_zero(flat(6.0), 0.0),
        &top_zero(flat(6.0), 1.5),
        3,
    );
}

#[test]
fn a_changed_frame_misses() {
    assert_miss(
        "frame",
        &pair(D, ZRotation::Deg0, H - 5.0, flat(6.0)),
        &pair(D, ZRotation::Deg180, H - 5.0, flat(6.0)),
        4,
    );
}

#[test]
fn a_changed_stock_change_misses() {
    assert_miss(
        "stock change",
        &with_stock_changes(rect(10.25, 5.25, 20.25, 15.25)),
        &with_stock_changes(rect(8.25, 3.25, 22.25, 17.25)),
        3,
    );
}

/// A request with no slot for `upto` carves nothing.
#[test]
fn no_slot_carves_nothing() {
    let req = top_zero(flat(6.0), 0.0);
    let mut cache = PlanStockCache::new();
    let carve = carve_prior_stock(
        &req,
        rs_cam_core::budget::estimate::Admission::unbudgeted(),
        ToolpathId::from_raw(77),
        &mut cache,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(carve.is_none());
    assert!(!cache.is_held());
}

/// The records of the fixture slots name each carved entry once.
#[test]
fn the_slot_list_names_each_prior_stock() {
    for (name, req) in fixtures() {
        let sim = run(&req);
        let listed: HashMap<ToolpathId, ()> = slots(&req).into_iter().map(|id| (id, ())).collect();
        for id in sim.prior_stocks.keys() {
            assert!(listed.contains_key(id), "{name}: {id:?} is a slot");
        }
    }
}

// ── The session: the plan walk with the carve (2.5, second test) ───────

mod common;
use common::session::{
    polygon_model, single_op_session, square_polygon, stock_under, toolpath_config,
};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::StockSource;
use rs_cam_core::compute::operation_configs::PocketConfig;
use rs_cam_core::compute::source_stock::carve_digest;
use rs_cam_core::session::generation_plan::{Scope, Step, plan};
use rs_cam_core::session::{
    AddToolpathArgs, AdoptPlanStockArgs, Command, ProjectSession, SessionError,
    SetSimulationResolutionArgs, SimulationOptions, SimulationResolution,
};

/// The restres chain (`rest_stock_identity_g_restres.rs`): a 40 mm square,
/// a 6 mm end mill, a 6 mm board below Z0, a pocket, then `rest_count` rest
/// pockets, each 1 mm deeper. The stored cell is 1 mm.
fn chain(rest_count: usize) -> ProjectSession {
    let pocket_to = |depth: f64| {
        OperationConfig::Pocket(PocketConfig {
            stepover: Some(2.0),
            floor: rs_cam_core::compute::floor::Floor::top(depth),
            depth_per_pass: Some(3.0),
            ..PocketConfig::default()
        })
    };
    let mut session = single_op_session(
        stock_under(20.0, 6.0),
        endmill_tool_config(6.0),
        polygon_model(vec![square_polygon(20.0)], "square"),
        "Pocket",
        pocket_to(3.0),
    );
    let tool_id = session.tools()[0].id;
    let model_id = session.models()[0].id;
    for k in 0..rest_count {
        let mut rest = toolpath_config(
            &format!("Rest {k}"),
            pocket_to(3.0 + (k + 1) as f64),
            tool_id,
            model_id,
        );
        rest.stock_source = StockSource::FromRemainingStock;
        let _ = session
            .apply(Command::AddToolpath(AddToolpathArgs {
                setup_index: 0,
                config: Box::new(rest),
            }))
            .unwrap();
    }
    let _ = session
        .apply(Command::SetSimulationResolution(
            SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(1.0),
            },
        ))
        .unwrap();
    session
}

fn plan_opts(session: &ProjectSession) -> SimulationOptions {
    SimulationOptions {
        resolution: SimulationResolution::Fixed(session.simulation_resolution_mm()),
        ..SimulationOptions::default()
    }
}

/// Walk the plan as the CLI does. `carve`: a Simulate step carves (P2);
/// else it runs a full simulation (the walk before P2). Each carve is also
/// compared with a full simulation of a clone of the session at that step.
/// Returns the carve count.
fn walk(session: &mut ProjectSession, carve: bool) -> usize {
    let cancel = AtomicBool::new(false);
    let opts = plan_opts(session);
    let mut cache = PlanStockCache::new();
    let mut carves = 0usize;
    for step in plan(session, Scope::Project) {
        match step {
            Step::Simulate { upto, .. } if carve => {
                let mut twin = session.clone();
                let _ = twin
                    .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
                    .unwrap();
                let report = session
                    .carve_plan_stock(
                        upto,
                        &opts,
                        &cancel,
                        &mut cache,
                        &rs_cam_core::budget::MemoryRoom::UNLIMITED,
                    )
                    .unwrap()
                    .expect("the plan step has a slot");
                let sim = twin.simulation_result().unwrap();
                if let Some(diff) = stock_diff(&report.stock, &sim.prior_stocks[&upto]) {
                    panic!("the plan carve before {upto:?} differs: {diff}");
                }
                assert_eq!(Some(&report.source), sim.prior_stock_sources.get(&upto));
                assert!(session.snapshot_is_current(upto).is_ok());
                carves += 1;
            }
            Step::Simulate { .. } => {
                let _ = session
                    .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
                    .unwrap();
            }
            Step::Generate { index, .. } => {
                session.generate_toolpath(index, &cancel).unwrap();
            }
        }
    }
    carves
}

/// The plan walk with the carve gives each toolpath the same moves as the
/// walk with full simulations, on the chain with 1, 2 and 3 rest pockets.
#[test]
fn the_plan_walk_with_the_carve_generates_what_the_simulation_walk_does() {
    for rest_count in 1..=3 {
        let mut simulated = chain(rest_count);
        let mut carved = chain(rest_count);
        let _ = walk(&mut simulated, false);
        let carves = walk(&mut carved, true);
        assert_eq!(carves, rest_count, "one carve per rest pocket");
        assert!(
            carved.simulation_result().is_none(),
            "a carve stores no simulation"
        );
        for index in 0..=rest_count {
            let a = simulated.result_at(index).expect("generated");
            let b = carved.result_at(index).expect("generated");
            assert!(a.toolpath().moves.len() >= 2, "rest {index} cuts");
            assert_eq!(
                carve_digest(a.toolpath()),
                carve_digest(b.toolpath()),
                "chain {rest_count}: toolpath {index}"
            );
        }
    }
}

/// Constraint 3: a carve leaves the simulation, its epoch and its run
/// counter as it found them, with and without a stored simulation.
#[test]
fn a_carve_leaves_the_simulation_state_as_it_found_it() {
    let cancel = AtomicBool::new(false);

    // With a stored simulation.
    let mut session = chain(2);
    let opts = plan_opts(&session);
    session.generate_toolpath(0, &cancel).unwrap();
    let _ = session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .unwrap();
    session.generate_toolpath(1, &cancel).unwrap();
    // The session run is `SimReads::Batch` and holds no display mesh, so
    // the identity of the simulation is the `Arc` of its last checkpoint.
    let checkpoint_before = Arc::clone(
        session
            .simulation_result()
            .unwrap()
            .checkpoints
            .last()
            .expect("the run has a checkpoint"),
    );
    let (epoch, run) = (session.simulation_epoch(), session.simulation_run());
    let rest_1 = session.toolpath_configs()[2].id;
    let report = session
        .carve_plan_stock(
            rest_1,
            &opts,
            &cancel,
            &mut PlanStockCache::new(),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .unwrap()
        .expect("rest 1 has a slot");
    assert!(report.entries_carved > 0);
    let after = session.simulation_result().expect("the simulation stays");
    assert!(
        Arc::ptr_eq(
            after.checkpoints.last().expect("the run has a checkpoint"),
            &checkpoint_before
        ),
        "the same simulation"
    );
    assert_eq!(session.simulation_epoch(), epoch);
    assert_eq!(session.simulation_run(), run);
    assert!(
        session.snapshot_is_current(rest_1).is_ok(),
        "the plan stock reads"
    );

    // With no simulation: the plan stock seeds the rest generation.
    let mut session = chain(1);
    let opts = plan_opts(&session);
    session.generate_toolpath(0, &cancel).unwrap();
    let rest_0 = session.toolpath_configs()[1].id;
    let epoch = session.simulation_epoch();
    assert!(session.snapshot_is_current(rest_0).is_err());
    let _ = session
        .carve_plan_stock(
            rest_0,
            &opts,
            &cancel,
            &mut PlanStockCache::new(),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .unwrap()
        .expect("rest 0 has a slot");
    assert!(session.simulation_result().is_none());
    assert_eq!(session.simulation_epoch(), epoch);
    assert_eq!(session.simulation_run(), None);
    assert!(session.snapshot_is_current(rest_0).is_ok());
    session.generate_toolpath(1, &cancel).unwrap();
    assert!(session.result_at(1).unwrap().toolpath().moves.len() >= 2);

    // An edit drops the plan stock with the simulation.
    let _ = session
        .apply(Command::SetSimulationResolution(
            SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(2.0),
            },
        ))
        .unwrap();
    assert!(session.snapshot_is_current(rest_0).is_err());
}

/// The store refuses a carve that lands after an edit.
#[test]
fn a_stale_plan_stock_is_refused() {
    let cancel = AtomicBool::new(false);
    let mut session = chain(1);
    let opts = plan_opts(&session);
    session.generate_toolpath(0, &cancel).unwrap();
    let rest_0 = session.toolpath_configs()[1].id;
    let report = session
        .clone()
        .carve_plan_stock(
            rest_0,
            &opts,
            &cancel,
            &mut PlanStockCache::new(),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .unwrap()
        .unwrap();
    let _ = session
        .apply(Command::SetSimulationResolution(
            SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(2.0),
            },
        ))
        .unwrap();
    let refused = session.apply(Command::AdoptPlanStock(AdoptPlanStockArgs {
        upto: rest_0,
        stock: report.stock,
        source: report.source,
    }));
    assert!(
        matches!(refused, Err(SessionError::StalePlanStock { .. })),
        "a stale record must refuse"
    );
    assert!(session.snapshot_is_current(rest_0).is_err());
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
