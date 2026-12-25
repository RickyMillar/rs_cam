//! A 3D Rough takes no layer deeper than one pass (repair 5, stage S0 of
//! `planning/cut_safety_review_2026-12-23/design_one_pass.md`).
//!
//! Each case makes a 3D Rough through the session, with the default
//! dressups, and cuts a grid of points with the emitted moves
//! (`common::deepest_layer`). Two statements:
//!
//! 1. No point loses more than one Depth/Pass plus the stay-down clearance
//!    to one fed move, plus the cut tolerance of the operation. The entry
//!    helix and the entry ramp have their own rule.
//! 2. The wood that stands at the end is not more than the table says. With
//!    the first statement alone, a rule that only holds the tool off is
//!    green.
//!
//! [`EXPECTED`] holds the result of each case today. A red row names the
//! stage of the repair that turns it. The test fails when a row turns, to
//! green or to red, and the table does not say so: a stage changes its rows
//! in the same commit.

#![expect(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure, and each case prints its line"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::deepest_layer::{Layers, Points, replay};
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, StockSource,
};
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy,
};
use rs_cam_core::compute::stock_change::{StockChange, StockChangeOp, StockGeometry};
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
};
use rs_cam_core::geo::{P2, P3};
use rs_cam_core::ids::StockChangeId;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddStockChangeArgs, Command, ProjectSessionBuilder, SetSimulationResolutionArgs,
    SimulationOptions, SimulationResolution,
};
use rs_cam_core::toolpath::Move;

// ── The model: boxes on a plate ─────────────────────────────────────────

/// A box from `lo` to `hi`, turned `turn_deg` round the Z axis through its
/// centre.
#[derive(Clone, Copy)]
struct Block {
    lo: [f64; 3],
    hi: [f64; 3],
    turn_deg: f64,
}

const fn block(lo: [f64; 3], hi: [f64; 3]) -> Block {
    Block {
        lo,
        hi,
        turn_deg: 0.0,
    }
}

impl Block {
    fn centre(&self) -> (f64, f64) {
        (
            (self.lo[0] + self.hi[0]) / 2.0,
            (self.lo[1] + self.hi[1]) / 2.0,
        )
    }

    fn holds(&self, x: f64, y: f64) -> bool {
        let (cx, cy) = self.centre();
        let (sin, cos) = self.turn_deg.to_radians().sin_cos();
        let (dx, dy) = (x - cx, y - cy);
        let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
        2.0 * u.abs() <= self.hi[0] - self.lo[0] && 2.0 * v.abs() <= self.hi[1] - self.lo[1]
    }

    fn add_to(&self, vertices: &mut Vec<P3>, triangles: &mut Vec<[u32; 3]>) {
        let (cx, cy) = self.centre();
        let (sin, cos) = self.turn_deg.to_radians().sin_cos();
        let first = vertices.len() as u32;
        for z in [self.lo[2], self.hi[2]] {
            for (x, y) in [
                (self.lo[0], self.lo[1]),
                (self.hi[0], self.lo[1]),
                (self.hi[0], self.hi[1]),
                (self.lo[0], self.hi[1]),
            ] {
                let (dx, dy) = (x - cx, y - cy);
                vertices.push(P3::new(
                    cx + dx * cos - dy * sin,
                    cy + dx * sin + dy * cos,
                    z,
                ));
            }
        }
        // The triangles of the reference parts of `design_one_pass.md` E1.
        // The mesh contour runs one radius from a wall, and there the split
        // of the wall into triangles decides a tie of the drop cutter.
        for t in [
            [4, 7, 0],
            [1, 4, 0],
            [0, 7, 3],
            [3, 1, 0],
            [4, 6, 7],
            [5, 4, 1],
            [5, 6, 4],
            [7, 6, 3],
            [2, 1, 3],
            [3, 6, 2],
            [2, 5, 1],
            [6, 5, 2],
        ] {
            triangles.push(t.map(|i: u32| first + i));
        }
    }
}

// ── The cases ───────────────────────────────────────────────────────────

/// What removes stock before the operation: the outlines (each with its
/// holes), from `z` up to the stock top.
struct Removal {
    outlines: Vec<Polygon2>,
    z: f64,
}

struct Case {
    name: &'static str,
    /// The stock box.
    lo: [f64; 3],
    hi: [f64; 3],
    model: Model,
    tool: ToolConfig,
    stepover: f64,
    depth_per_pass: f64,
    leave: f64,
    entry: Adaptive3dEntryStyle,
    boundary: Option<BoundaryContainment>,
    /// `Some`: the operation reads the remaining stock.
    remaining: Option<Vec<Removal>>,
    strategies: &'static [ClearingStrategy],
    /// The side of one point square (mm).
    cell: f64,
}

enum Model {
    Blocks(Vec<Block>),
    /// The tops of the blocks only: level sheets with no walls.
    Sheets(Vec<Block>),
    /// A height field over the square `-half..half`.
    Field(f64, fn(f64, f64) -> f64),
}

impl Model {
    fn mesh(&self) -> TriangleMesh {
        match self {
            Self::Blocks(blocks) => {
                let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
                for b in blocks {
                    b.add_to(&mut vertices, &mut triangles);
                }
                TriangleMesh::from_raw(vertices, triangles)
            }
            Self::Sheets(sheets) => {
                let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
                for b in sheets {
                    let i = vertices.len() as u32;
                    let ([x0, y0, _], [x1, y1, z]) = (b.lo, b.hi);
                    vertices.extend([
                        P3::new(x0, y0, z),
                        P3::new(x1, y0, z),
                        P3::new(x1, y1, z),
                        P3::new(x0, y1, z),
                    ]);
                    triangles.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
                }
                TriangleMesh::from_raw(vertices, triangles)
            }
            Self::Field(half, z) => common::meshes::height_field(*half, 1.0, z),
        }
    }

    /// The top of the model at `(x, y)`, or `none` where it has none.
    fn top(&self, x: f64, y: f64, none: f64) -> f64 {
        match self {
            Self::Blocks(blocks) | Self::Sheets(blocks) => blocks
                .iter()
                .filter(|b| b.holds(x, y))
                .map(|b| b.hi[2])
                .fold(none, f64::max),
            Self::Field(half, z) if x.abs() <= *half && y.abs() <= *half => z(x, y),
            Self::Field(..) => none,
        }
    }
}

/// The 18 mm tool with a centre core: core 8, protrusion 1, as `bulk_18` of
/// `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`.
/// Every tool here states a flute longer than its case is deep.
fn flat(diameter: f64, core: Option<(f64, f64)>) -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = diameter;
    tool.set_cutting_length(ToolFact::Stated(25.0));
    tool.set_shank_diameter(ToolFact::Stated(6.0));
    tool.set_stickout(ToolFact::Stated(35.0));
    tool.set_flute_count(ToolFact::Stated(2));
    if let Some((centre_core_diameter_mm, blade_protrusion_mm)) = core {
        tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
            NonCentreCuttingGeometry {
                centre_core_diameter_mm,
                blade_protrusion_mm,
            },
        )));
    }
    tool
}

const CORE_18: Option<(f64, f64)> = Some((8.0, 1.0));
/// The core of the 6 mm tool in the runs of `design_one_pass.md` E1.
const CORE_6: Option<(f64, f64)> = Some((2.0, 0.3));

/// The plate of the parts of `findings_D.md`, in stock 70 x 70 x 25 mm.
const PLATE: Block = block([0.0, 0.0, 0.0], [60.0, 60.0, 5.0]);

/// A part of `findings_D.md` with the values of its reference job
/// (`design_one_pass.md` E1): 6 mm tool, stepover 1.5, Depth/Pass 3, leave
/// 0.5, entry plunge.
fn small_part(name: &'static str, blocks: Vec<Block>, core: Option<(f64, f64)>) -> Case {
    Case {
        name,
        lo: [-5.0, -5.0, 0.0],
        hi: [65.0, 65.0, 25.0],
        model: Model::Blocks(blocks),
        tool: flat(6.0, core),
        stepover: 1.5,
        depth_per_pass: 3.0,
        leave: 0.5,
        entry: Adaptive3dEntryStyle::Plunge,
        boundary: None,
        remaining: None,
        strategies: &[GeodesicAdaptive, ContourParallel],
        cell: 0.25,
    }
}

/// `small.stl`: walls 20 mm high round a pocket of 9 x 9 mm.
fn small_blocks() -> Vec<Block> {
    vec![
        PLATE,
        block([0.0, 0.0, 0.0], [60.0, 10.0, 20.0]),
        block([0.0, 19.0, 0.0], [60.0, 60.0, 20.0]),
        block([0.0, 0.0, 0.0], [20.0, 60.0, 20.0]),
        block([29.0, 0.0, 0.0], [60.0, 60.0, 20.0]),
    ]
}

/// A plateau that ends between two levels. Depth/Pass 4 from Z 16: the
/// levels are 12, 8, 4 and 0. The plateau is at Z 11.2, so the tool goes
/// down 3.2 mm (0.8 of one pass) from the plateau to the level at Z 8. At
/// the slope of the core (1 mm in 8 mm) that descent is 25.6 mm long.
fn plateau(name: &'static str, core: Option<(f64, f64)>) -> Case {
    Case {
        name,
        lo: [-40.0, -40.0, -5.0],
        hi: [40.0, 40.0, 16.0],
        model: Model::Blocks(vec![
            block([-40.0, -40.0, -5.0], [40.0, 40.0, 0.0]),
            block([-40.0, -40.0, -5.0], [-10.0, 40.0, 11.2]),
        ]),
        tool: flat(18.0, core),
        stepover: 5.5,
        depth_per_pass: 4.0,
        leave: 0.0,
        entry: Adaptive3dEntryStyle::Ramp,
        boundary: None,
        remaining: None,
        strategies: &[GeodesicAdaptive, ContourParallel],
        cell: 0.5,
    }
}

/// A bowl (bottom Z 2, slope 0.4) beside a flat at Z 2.
fn bowl_z(x: f64, y: f64) -> f64 {
    if x > 0.0 {
        2.0
    } else {
        (2.0 + 0.4 * (x + 20.0).hypot(y)).min(14.0)
    }
}

/// The two rooms and the throat of `sweep_wall_fixture_p43`: a throat
/// 19.5 mm wide for the 18 mm tool, in stock that stands 9 mm out of the
/// plate. `bottom` 0: level sheets, as that fixture; else closed blocks.
fn wall_part(name: &'static str, bottom: f64, (x0, x1, y1): (f64, f64, f64)) -> Case {
    let blocks = vec![
        block([x0, -y1, bottom], [x1, y1, 0.0]),
        block([10.0, 9.75, bottom], [40.0, y1, 12.0]),
        block([10.0, -y1, bottom], [40.0, -9.75, 12.0]),
    ];
    Case {
        name,
        lo: [x0 - 9.0, -y1 - 9.0, bottom],
        hi: [x1 + 9.0, y1 + 9.0, 12.0],
        model: if bottom < 0.0 {
            Model::Blocks(blocks)
        } else {
            Model::Sheets(blocks)
        },
        depth_per_pass: 3.0,
        entry: Adaptive3dEntryStyle::Plunge,
        ..plateau("", None)
    }
}

/// A boundary round the part, in stock that is wider than the boundary and
/// two tool radii.
fn boundary_part(name: &'static str, containment: BoundaryContainment) -> Case {
    Case {
        lo: [-10.0, -10.0, 0.0],
        hi: [50.0, 50.0, 17.0],
        boundary: Some(containment),
        ..small_part(
            name,
            vec![
                block([0.0, 0.0, 0.0], [40.0, 40.0, 5.0]),
                block([14.0, 14.0, 0.0], [26.0, 26.0, 12.0]),
            ],
            None,
        )
    }
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ]
}

/// A block turned by 30 degrees on a plate.
fn island(name: &'static str) -> Case {
    Case {
        hi: [49.0, 49.0, 25.0],
        ..small_part(
            name,
            vec![
                block([0.0, 0.0, 0.0], [44.0, 44.0, 5.0]),
                Block {
                    turn_deg: 30.0,
                    ..block([12.0, 12.0, 0.0], [32.0, 32.0, 20.0])
                },
            ],
            None,
        )
    }
}

/// Two blocks with a slot of the tool diameter between them.
fn slot_6mm(name: &'static str) -> Case {
    small_part(
        name,
        vec![
            PLATE,
            block([0.0, 0.0, 0.0], [27.0, 60.0, 20.0]),
            block([33.0, 0.0, 0.0], [60.0, 60.0, 20.0]),
        ],
        None,
    )
}

/// The case on remaining stock with no removal: the stock has the same shape
/// as fresh stock, and only the path through the code is different.
fn uncut_remaining(case: Case) -> Case {
    Case {
        remaining: Some(Vec::new()),
        ..case
    }
}

fn cases() -> Vec<Case> {
    vec![
        plateau("plateau, core", CORE_18),
        plateau("plateau, centre cutting", None),
        Case {
            name: "bowl, core",
            lo: [-40.0, -40.0, -5.0],
            hi: [40.0, 40.0, 14.0],
            model: Model::Field(40.0, bowl_z),
            ..plateau("", CORE_18)
        },
        small_part("small, core", small_blocks(), CORE_6),
        small_part("small, centre cutting", small_blocks(), None),
        // `sweep_wall_fixture_p43`, with its sheets and its stock.
        wall_part("sweep wall", 0.0, (-60.0, 90.0, 60.0)),
        // Two rooms and a throat in stock that stands one radius out of the
        // plate and under it: a contour goes round in the whole stock.
        wall_part("sweep wall, wide stock", -5.0, (-25.0, 75.0, 40.0)),
        // `slot_fixture_p44`: a slot 9 mm wide and a square pocket of 8 mm.
        Case {
            name: "slot, remaining stock",
            lo: [0.0, 0.0, -10.0],
            hi: [60.0, 60.0, 10.0],
            tool: flat(6.35, None),
            remaining: Some(Vec::new()),
            ..small_part(
                "",
                vec![
                    block([0.0, 0.0, -10.0], [60.0, 60.0, 0.0]),
                    block([0.0, 0.0, -10.0], [60.0, 20.0, 10.0]),
                    block([0.0, 29.0, -10.0], [60.0, 40.0, 10.0]),
                    block([0.0, 48.0, -10.0], [60.0, 60.0, 10.0]),
                    block([0.0, 0.0, -10.0], [10.0, 60.0, 10.0]),
                    block([50.0, 0.0, -10.0], [60.0, 60.0, 10.0]),
                    block([18.0, 29.0, -10.0], [60.0, 60.0, 10.0]),
                ],
                None,
            )
        },
        island("island"),
        slot_6mm("slot 6 mm"),
        boundary_part("boundary outside", BoundaryContainment::Outside),
        boundary_part("boundary center", BoundaryContainment::Center),
        boundary_part("boundary inside", BoundaryContainment::Inside),
        // `deepest_cut_on_rib_fixture_p41`: a block 40 x 24 x 3 mm on the
        // floor, and a rib 1.5 mm wide and 12 mm tall across it.
        Case {
            name: "rib, remaining stock",
            lo: [-35.0, -35.0, -10.0],
            hi: [35.0, 35.0, 12.0],
            tool: flat(6.35, None),
            remaining: Some(vec![
                Removal {
                    outlines: vec![Polygon2::with_holes(
                        rectangle(-36.0, -36.0, 36.0, 36.0),
                        vec![rectangle(-20.0, -12.0, 20.0, 12.0)],
                    )],
                    z: 0.0,
                },
                Removal {
                    outlines: vec![
                        Polygon2::new(rectangle(-21.0, -13.0, -0.5, 13.0)),
                        Polygon2::new(rectangle(1.0, -13.0, 21.0, 13.0)),
                    ],
                    z: 3.0,
                },
            ]),
            ..small_part(
                "",
                vec![block([-40.0, -40.0, -10.0], [40.0, 40.0, 0.0])],
                None,
            )
        },
        // Contour Parallel cuts over the limit in the island case. Geodesic
        // Adaptive holds the tool off: the slot case has the wood it leaves.
        Case {
            strategies: &[ContourParallel],
            ..uncut_remaining(island("island, remaining"))
        },
        Case {
            strategies: &[GeodesicAdaptive],
            ..uncut_remaining(slot_6mm("slot 6 mm, remaining"))
        },
    ]
}

// ── One run ─────────────────────────────────────────────────────────────

/// The cell of the simulation that gives the remaining stock: 0.2 mm, as
/// the P44 fixture.
const REMAINING_CELL_MM: f64 = 0.2;

struct Run {
    moves: Vec<Move>,
    points: Points,
    floor: Vec<f64>,
    radius: f64,
    tolerance: f64,
    limit: f64,
    left: String,
}

/// What the points say about a set of moves.
struct Outcome {
    layers: Layers,
    /// The wood over the reachable floor at the end (mm3).
    stands: f64,
}

fn run(case: &Case, strategy: ClearingStrategy) -> Run {
    let config = Adaptive3dConfig {
        stepover: Some(case.stepover),
        depth_per_pass: Some(case.depth_per_pass),
        stock_to_leave_axial: case.leave,
        feed_rate: Some(2000.0),
        entry_style: case.entry,
        clearing_strategy: strategy,
        ..Adaptive3dConfig::default()
    };
    let (tolerance, limit) = (
        config.tolerance,
        case.depth_per_pass + config.stay_down_clearance_mm,
    );
    let mut builder = ProjectSessionBuilder::new().stock(StockConfig {
        x: case.hi[0] - case.lo[0],
        y: case.hi[1] - case.lo[1],
        z: Some(case.hi[2] - case.lo[2]),
        origin_x: case.lo[0],
        origin_y: case.lo[1],
        origin_z: case.lo[2],
        auto_from_model: false,
        ..StockConfig::default()
    });
    let tool_index = builder.add_tool(case.tool.clone());
    let tool_id = builder
        .tools()
        .get(tool_index)
        .expect("the tool is in the session")
        .id;
    let model = builder.add_model(common::session::mesh_model(case.model.mesh(), "one_pass"));
    let removals: Vec<(StockGeometry, usize)> = case
        .remaining
        .iter()
        .flatten()
        .enumerate()
        .map(|(i, removal)| {
            let outline = builder.add_model(common::session::polygon_model(
                removal.outlines.clone(),
                "removed",
            ));
            let geometry = StockGeometry::OutlineExtrude {
                model_ids: vec![outline],
                z_bottom: removal.z,
                z_top: case.hi[2] + 1.0,
            };
            (geometry, i)
        })
        .collect();
    let mut toolpath = common::session::toolpath_config(
        case.name,
        OperationConfig::Adaptive3d(config),
        tool_id,
        model,
    );
    if let Some(containment) = case.boundary {
        toolpath.boundary_inherit = false;
        toolpath.boundary = BoundaryConfig {
            enabled: true,
            source: BoundarySource::ModelSilhouette,
            containment,
            offset: 0.0,
        };
    }
    if case.remaining.is_some() {
        toolpath.stock_source = StockSource::FromRemainingStock;
    }
    let _ = builder
        .add_toolpath(0, toolpath)
        .expect("the session takes the rough");
    let mut session = builder.build();
    if case.remaining.is_some() {
        let resolution = SimulationResolution::Fixed(REMAINING_CELL_MM);
        let _ = session
            .apply(Command::SetSimulationResolution(
                SetSimulationResolutionArgs { resolution },
            ))
            .expect("a positive cell");
        for (geometry, i) in removals {
            let _ = session
                .apply(Command::AddStockChange(AddStockChangeArgs {
                    setup_index: 0,
                    change: Box::new(StockChange {
                        id: StockChangeId::from_raw(i),
                        name: format!("removed {i}"),
                        enabled: true,
                        op: StockChangeOp::Remove,
                        geometry,
                        material: Default::default(),
                        display_colour: None,
                        cut_as: Default::default(),
                    }),
                }))
                .expect("the session takes the stock change");
        }
        let _ = session
            .run_simulation(
                &SimulationOptions {
                    resolution,
                    adaptive_feed_modulation: false,
                    ..SimulationOptions::default()
                },
                &AtomicBool::new(false),
                &rs_cam_core::budget::MemoryRoom::UNLIMITED,
            )
            .expect("the simulation gives the stock before the rough");
    }
    common::session::generate(&mut session, 0);
    let result = session.result_at(0).expect("the rough has a result");
    let left = result.stats.rough_left_stock.as_ref().map_or_else(
        || "no left stock".to_owned(),
        |l| {
            let mut why: Vec<String> = Vec::new();
            for p in &l.left.places {
                let name = format!("{:?}", p.why);
                if !why.contains(&name) {
                    why.push(name);
                }
            }
            format!(
                "left: {} places {:.0} mm2 {}, held off {:.0} mm2",
                l.left.places_total,
                l.left.places_area_mm2,
                why.join("+"),
                l.left.held_off_area_mm2
            )
        },
    );

    let radius = case.tool.diameter / 2.0;
    let [x0, y0, bottom] = case.lo;
    let [x1, y1, top] = case.hi;
    let points = Points::new([x0, y0], [x1, y1], case.cell, |x, y| {
        case.remaining
            .iter()
            .flatten()
            .filter(|r| r.outlines.iter().any(|o| o.contains_point(&P2::new(x, y))))
            .map(|r| r.z)
            .fold(top, f64::min)
    });
    // The model box, and the distance that a centre may stand outside it.
    let mesh_box = result_box(&case.model);
    let floor = points.reach_floor(
        radius,
        |x, y| case.model.top(x, y, bottom - case.leave) + case.leave,
        |x, y| {
            let out = match case.boundary {
                None => return true,
                Some(BoundaryContainment::Center) => 0.0,
                Some(BoundaryContainment::Inside) => -radius,
                Some(BoundaryContainment::Outside) => radius,
            };
            let [bx0, by0, bx1, by1] = mesh_box;
            let (dx, dy) = ((bx0 - x).max(x - bx1), (by0 - y).max(y - by1));
            if dx > 0.0 && dy > 0.0 {
                dx.hypot(dy) <= out
            } else {
                dx.max(dy) <= out
            }
        },
    );
    Run {
        moves: result.toolpath().moves.clone(),
        points,
        floor,
        radius,
        tolerance,
        limit,
        left,
    }
}

/// The XY box of the model: `[x0, y0, x1, y1]`.
fn result_box(model: &Model) -> [f64; 4] {
    match model {
        Model::Blocks(blocks) | Model::Sheets(blocks) => blocks.iter().fold(
            [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ],
            |b, block| {
                [
                    b[0].min(block.lo[0]),
                    b[1].min(block.lo[1]),
                    b[2].max(block.hi[0]),
                    b[3].max(block.hi[1]),
                ]
            },
        ),
        Model::Field(half, _) => [-half, -half, *half, *half],
    }
}

impl Run {
    /// Cut the points with the program. `hold_off`: no point takes a layer
    /// over the limit; it stays as it is.
    fn read(&self, hold_off: bool) -> Outcome {
        let mut points = self.points.clone();
        let layers = replay(
            &mut points,
            &self.moves,
            self.radius,
            self.tolerance,
            self.limit,
            hold_off,
        );
        let stands = points.standing(&self.floor, self.tolerance);
        Outcome { layers, stands }
    }
}

// ── The table ───────────────────────────────────────────────────────────

/// The stage of `design_one_pass.md` section 3 that turns a red row. S4
/// turns no row: on remaining stock Geodesic Adaptive holds the tool off, so
/// its layers are in the limit. S4 cuts the wood that this leaves, and lowers
/// the standing wood of these rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// One boundary for the planner.
    S2,
    /// `complete_level`, Geodesic Adaptive.
    S3,
    /// Contour Parallel.
    S5,
    /// Strips at an outline under 2.8 planner cells wide, which the read of
    /// `complete_level` does not find for sure.
    S5f,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// No layer is over the limit.
    Green,
    /// A layer is over the limit, and it is never wider than a third of the
    /// tool. The stage turns the row.
    Narrow(Stage),
    /// A layer over the limit is wider than a third of the tool. The stage
    /// turns the row.
    Wide(Stage),
}
use ClearingStrategy::{ContourParallel, GeodesicAdaptive};
use Stage::{S2, S3, S5, S5f};
use State::{Green, Narrow, Wide};

/// The result of one case. The numbers are upper bounds: a stage that lowers
/// one writes the new number here.
#[derive(Clone, Copy, Debug)]
struct Row {
    case: &'static str,
    strategy: ClearingStrategy,
    state: State,
    /// The deepest layer (mm).
    deepest: f64,
    /// The path length (mm) with a layer over the limit that is wider than
    /// a third of the tool.
    wide: f64,
    /// The wood that stands over the reachable floor at the end (mm3).
    stands: f64,
}

const fn row(
    case: &'static str,
    strategy: ClearingStrategy,
    state: State,
    [deepest, wide, stands]: [f64; 3],
) -> Row {
    Row {
        case,
        strategy,
        state,
        deepest,
        wide,
        stands,
    }
}

/// The Contour Parallel rows are the results on commit `8b5b613c1`. The
/// Geodesic Adaptive rows are the results with `complete_level`
/// (`adaptive3d/complete_level.rs`).
const EXPECTED: &[Row] = &[
    row(
        "plateau, core",
        GeodesicAdaptive,
        Narrow(S5f),
        [6.98, 0.0, 1411.3],
    ),
    row(
        "plateau, core",
        ContourParallel,
        Narrow(S5),
        [6.90, 0.0, 1433.6],
    ),
    row(
        "plateau, centre cutting",
        GeodesicAdaptive,
        Narrow(S5f),
        [7.20, 0.0, 1054.9],
    ),
    row(
        "plateau, centre cutting",
        ContourParallel,
        Narrow(S5),
        [7.20, 0.0, 1084.0],
    ),
    row("bowl, core", GeodesicAdaptive, Green, [4.23, 0.0, 4817.8]),
    row(
        "bowl, core",
        ContourParallel,
        Narrow(S5),
        [8.00, 0.0, 2605.3],
    ),
    row(
        "small, core",
        GeodesicAdaptive,
        Narrow(S5f),
        [12.00, 0.0, 7435.4],
    ),
    row(
        "small, core",
        ContourParallel,
        Wide(S5),
        [4.50, 7.0, 26601.9],
    ),
    row(
        "small, centre cutting",
        GeodesicAdaptive,
        Narrow(S5f),
        [16.50, 0.0, 7231.5],
    ),
    row(
        "small, centre cutting",
        ContourParallel,
        Narrow(S5),
        [13.50, 0.0, 3923.8],
    ),
    row("sweep wall", GeodesicAdaptive, Green, [3.00, 0.0, 14599.5]),
    row("sweep wall", ContourParallel, Green, [3.00, 0.0, 9949.3]),
    row(
        "sweep wall, wide stock",
        GeodesicAdaptive,
        Wide(S3),
        [12.00, 14.0, 28739.6],
    ),
    row(
        "sweep wall, wide stock",
        ContourParallel,
        Wide(S5),
        [12.00, 16.0, 20454.8],
    ),
    row(
        "slot, remaining stock",
        GeodesicAdaptive,
        Green,
        [3.00, 0.0, 722.1],
    ),
    row(
        "slot, remaining stock",
        ContourParallel,
        Green,
        [3.00, 0.0, 612.1],
    ),
    row(
        "island",
        GeodesicAdaptive,
        Narrow(S5f),
        [13.50, 0.0, 2520.5],
    ),
    row("island", ContourParallel, Narrow(S5), [13.06, 0.0, 972.6]),
    row(
        "slot 6 mm",
        GeodesicAdaptive,
        Narrow(S5f),
        [19.50, 0.0, 5937.4],
    ),
    row(
        "slot 6 mm",
        ContourParallel,
        Narrow(S5),
        [19.50, 0.0, 3513.8],
    ),
    row(
        "boundary outside",
        GeodesicAdaptive,
        Wide(S2),
        [11.50, 128.0, 3031.9],
    ),
    row(
        "boundary outside",
        ContourParallel,
        Wide(S2),
        [11.50, 128.0, 3043.7],
    ),
    row(
        "boundary center",
        GeodesicAdaptive,
        Narrow(S5f),
        [6.00, 0.0, 1088.2],
    ),
    row(
        "boundary center",
        ContourParallel,
        Narrow(S5),
        [4.50, 0.0, 1233.9],
    ),
    row(
        "boundary inside",
        GeodesicAdaptive,
        Narrow(S5f),
        [9.00, 0.0, 459.3],
    ),
    row(
        "boundary inside",
        ContourParallel,
        Narrow(S5),
        [4.50, 0.0, 1095.9],
    ),
    row(
        "rib, remaining stock",
        GeodesicAdaptive,
        Green,
        [3.00, 0.0, 5.9],
    ),
    row(
        "rib, remaining stock",
        ContourParallel,
        Green,
        [3.00, 0.0, 0.0],
    ),
    row(
        "slot 6 mm, remaining",
        GeodesicAdaptive,
        Green,
        [3.00, 0.0, 9754.7],
    ),
    row(
        "island, remaining",
        ContourParallel,
        Narrow(S5),
        [5.00, 0.0, 2046.1],
    ),
];

/// Half of the last digit of a number in the table: 0.01 mm, 1 mm and
/// 0.1 mm3.
const ROUND: [f64; 3] = [0.005, 0.5, 0.05];

impl Row {
    fn judge(&self, run: &Run, o: &Outcome) -> Result<(), String> {
        let over = o.layers.deepest_mm > run.limit + run.tolerance;
        let wide = o.layers.wide_mm > 0.0;
        let head = format!("{} / {:?}", self.case, self.strategy);
        let agrees = match self.state {
            Green => !over,
            Narrow(_) => over && !wide,
            Wide(_) => over && wide,
        };
        if !agrees {
            return Err(format!(
                "{head}: the state is {:?}; the deepest layer is {:.2} mm (limit {} mm) at {:.1?}, \
                 and {:.0} mm of the path cuts a wide one. A commit that makes a row better also \
                 changes the row",
                self.state, o.layers.deepest_mm, run.limit, o.layers.deepest_at, o.layers.wide_mm
            ));
        }
        for (what, value, bound, round) in [
            (
                "the deepest layer (mm)",
                o.layers.deepest_mm,
                self.deepest,
                ROUND[0],
            ),
            ("the wide cut (mm)", o.layers.wide_mm, self.wide, ROUND[1]),
            ("the standing wood (mm3)", o.stands, self.stands, ROUND[2]),
        ] {
            if value > bound + round + 1e-9 {
                return Err(format!("{head}: {what} goes up from {bound} to {value:.2}"));
            }
        }
        Ok(())
    }
}

/// Each case with its strategies, all at the same time, in table order.
fn run_all(cases: &[Case]) -> Vec<(&'static str, ClearingStrategy, Run)> {
    std::thread::scope(|scope| {
        let threads: Vec<_> = cases
            .iter()
            .flat_map(|case| case.strategies.iter().map(move |s| (case, *s)))
            .map(|(case, s)| (case.name, s, scope.spawn(move || run(case, s))))
            .collect();
        threads
            .into_iter()
            .map(|(name, s, t)| (name, s, t.join().expect("the case runs")))
            .collect()
    })
}

#[test]
fn a_rough_takes_one_pass_per_layer() {
    let cases = cases();
    let runs = run_all(&cases);
    let mut wrong: Vec<String> = Vec::new();
    let mut seen = 0;
    for (name, strategy, run) in &runs {
        let o = run.read(false);
        let l = &o.layers;
        eprintln!(
            "{name:<24} {:<16} limit {:.1} deepest {:5.2} at {:?} | over {:3.0} mm, wide {:3.0} mm, \
             widest {:5.2} mm | stands {:7.1} mm3 | entry {:.2} rapid {:.2} | {}",
            format!("{strategy:?}"),
            run.limit,
            l.deepest_mm,
            l.deepest_at.map(|v| (v * 10.0).round() / 10.0),
            l.over_mm,
            l.wide_mm,
            l.widest_mm,
            o.stands,
            l.entry_mm,
            l.rapid_mm,
            run.left,
        );
        let Some(row) = EXPECTED
            .iter()
            .find(|r| r.case == *name && r.strategy == *strategy)
        else {
            wrong.push(format!("{name} / {strategy:?}: the table has no row"));
            continue;
        };
        seen += 1;
        if let Err(e) = row.judge(run, &o) {
            wrong.push(e);
            continue;
        }

        // The rule of the table: a row with another state fails.
        for state in [Green, Narrow(S5), Wide(S5)] {
            let same = std::mem::discriminant(&state) == std::mem::discriminant(&row.state);
            if !same && (Row { state, ..*row }).judge(run, &o).is_ok() {
                wrong.push(format!(
                    "{name} / {strategy:?}: the state {state:?} passes too"
                ));
            }
        }
        // A rule that only holds the tool off cuts no deep layer. The
        // standing wood must show it.
        if row.state != Green {
            let held = run.read(true);
            let green = Row {
                state: Green,
                ..*row
            };
            match green.judge(run, &held) {
                Err(e) if e.contains("the standing wood") => {}
                other => wrong.push(format!(
                    "{name} / {strategy:?}: the tool is held off the deep layers, {:.1} mm3 \
                     stands, and the table says {other:?}",
                    held.stands
                )),
            }
        }
    }
    assert_eq!(
        seen,
        EXPECTED.len(),
        "a row of the table has no case, or a case has no row: {wrong:#?}"
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}
