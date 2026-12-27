//! Row 6c, S2: a project whose holder meets the model, and no simulation.
//! The core sentry (`a_mesh_holder_strike_is_in_the_header_g_holderheld`)
//! and its viz twin include this file by `#[path]`, so it reads only
//! `rs_cam_core`.
//!
//! The model is one step. The floor is at Z -40 for X below 0, and the top
//! is at Z 0 for X above 0. A 6 mm ball follows the surface. With a
//! stick-out below 40 mm the holder is below the top while the ball is on
//! the floor, so the holder meets the step beside the wall. With a longer
//! stick-out the holder stays above the top.
//!
//! Row 45: [`turned_project`] holds an asymmetric solid ([`SOLID`]) and one
//! setup for each of [`TURNS`]. Each turned view of the solid has a step of
//! more than [`SHORT_STICKOUT`], and no two views are equal.

#![allow(
    dead_code,
    reason = "each test binary that includes this file uses only part of it"
)]
#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig, StockSource};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::compute::transform::{FaceUp, ZRotation};
use rs_cam_core::gcode::CoolantMode;
use rs_cam_core::geo::P3;
use rs_cam_core::ids::{ModelId, ToolpathId};
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    Command, LoadedModel, ProjectSession, ProjectSessionBuilder, ReplaceToolsArgs,
    SetSetupRotationArgs, ToolpathConfig,
};
use rs_cam_core::trace::debug_trace::ToolpathDebugOptions;

/// The name of the one op.
pub const NAME: &str = "Deep finish";
/// The half width of the model (mm).
pub const HALF: f64 = 20.0;
/// The height of the step (mm).
pub const STEP: f64 = 40.0;
/// A stick-out below [`STEP`]: the holder meets the model.
pub const SHORT_STICKOUT: f64 = 30.0;
/// A stick-out above [`STEP`]: the holder is clear.
pub const LONG_STICKOUT: f64 = 60.0;

/// The step: two horizontal faces and the wall between them.
fn step() -> TriangleMesh {
    let ribbon = [(-HALF, -STEP), (0.0, -STEP), (0.0, 0.0), (HALF, 0.0)];
    let vertices = ribbon
        .iter()
        .flat_map(|&(x, z)| [P3::new(x, -HALF, z), P3::new(x, HALF, z)])
        .collect();
    let triangles = (0..3u32)
        .flat_map(|i| {
            let a = 2 * i;
            [[a, a + 2, a + 1], [a + 1, a + 2, a + 3]]
        })
        .collect();
    TriangleMesh::from_raw(vertices, triangles)
}

/// The 6 mm ball with this stick-out.
pub fn ball(stickout_mm: f64) -> ToolConfig {
    ToolConfig::builder(ToolId::from_raw(0), ToolType::BallNose)
        .diameter(6.0)
        .stickout_mm(stickout_mm)
        .build()
}

/// The project with this stick-out and no result.
pub fn project(stickout_mm: f64) -> ProjectSession {
    let stock = StockConfig {
        x: 2.0 * HALF,
        y: 2.0 * HALF,
        z: Some(STEP + 5.0),
        origin_x: -HALF,
        origin_y: -HALF,
        origin_z: -(STEP + 5.0),
        auto_from_model: false,
        ..StockConfig::default()
    };
    project_of(
        step(),
        stock,
        &[(FaceUp::Top, ZRotation::Deg0)],
        stickout_mm,
    )
}

/// `mesh` in `stock`, the ball with this stick-out, and one setup with one
/// drop-cutter op for each of `turns`. The index of an op is the index of
/// its setup. The first op has the name [`NAME`].
fn project_of(
    mesh: TriangleMesh,
    mut stock: StockConfig,
    turns: &[(FaceUp, ZRotation)],
    stickout_mm: f64,
) -> ProjectSession {
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool = builder.add_tool(ball(stickout_mm));
    let tool_id = builder
        .tools()
        .get(tool)
        .map(|tool| ToolId::from_raw(tool.id.raw()))
        .expect("the builder holds the tool it added");
    let model_id = builder.add_model(LoadedModel {
        id: ModelId::from_raw(0),
        name: "step".to_owned(),
        mesh: Some(Arc::new(mesh)),
        items: Default::default(),
        path: PathBuf::from("synthetic://step.stl"),
        kind: None,
        units: None,
        enriched_mesh: None,
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });
    let mut operation = OperationConfig::new_default(OperationType::DropCutter);
    rs_cam_core::compute::fixture_values::fill_unset(&mut operation);
    let mut dressups = DressupConfig::for_op(OperationType::DropCutter);
    rs_cam_core::compute::fixture_values::fill_unset_dressups(&mut dressups);
    for (i, (face_up, _)) in turns.iter().enumerate() {
        // A new project holds one Top setup.
        let setup = if i == 0 {
            assert_eq!(*face_up, FaceUp::Top, "the first setup is a Top setup");
            0
        } else {
            builder.add_setup(format!("Setup {i}"), *face_up)
        };
        let _ = builder
            .add_toolpath(
                setup,
                ToolpathConfig {
                    shoe: Default::default(),
                    feeds_lock: Default::default(),
                    id: ToolpathId::from_raw(i),
                    name: if i == 0 {
                        NAME.to_owned()
                    } else {
                        format!("{NAME} {i}")
                    },
                    enabled: true,
                    operation: operation.clone(),
                    dressups: dressups.clone(),
                    heights: HeightsConfig::default(),
                    tool_id: Some(tool_id),
                    model_id,
                    pre_gcode: None,
                    post_gcode: None,
                    boundary: BoundaryConfig::default(),
                    boundary_inherit: true,
                    stock_source: StockSource::default(),
                    coolant: CoolantMode::Off,
                    debug_options: ToolpathDebugOptions::default(),
                    feeds_provenance: rs_cam_core::feeds::FeedsProvenance::default(),
                    rest_analysis: rs_cam_core::compute::config::RestAnalysisConfig::default(),
                    planner_origin: None,
                },
            )
            .expect("a fresh session takes the op");
    }
    let mut session = builder.build();
    for (setup, (_, z_rotation)) in turns.iter().enumerate() {
        turn(&mut session, setup, *z_rotation);
    }
    session
}

/// Rotate the stock of setup `setup` about the vertical axis.
pub fn turn(session: &mut ProjectSession, setup: usize, z_rotation: ZRotation) {
    let _ = session
        .apply(Command::SetSetupRotation(SetSetupRotationArgs {
            setup_index: setup,
            z_rotation,
        }))
        .expect("the session takes the rotation");
}

/// The setups of [`turned_project`], in order.
pub const TURNS: [(FaceUp, ZRotation); 6] = [
    (FaceUp::Top, ZRotation::Deg0),
    (FaceUp::Top, ZRotation::Deg90),
    (FaceUp::Top, ZRotation::Deg180),
    (FaceUp::Top, ZRotation::Deg270),
    (FaceUp::Bottom, ZRotation::Deg0),
    (FaceUp::Left, ZRotation::Deg0),
];

/// The solid of [`turned_project`], as boxes (min, max) in the model frame:
/// a slab, a tower on the slab, and a foot below it. The tower and the foot
/// are in other corners and have other sizes.
pub const SOLID: [([f64; 3], [f64; 3]); 3] = [
    ([0.0, 0.0, 40.0], [60.0, 40.0, 50.0]),
    ([42.0, 0.0, 50.0], [60.0, 26.0, 90.0]),
    ([0.0, 12.0, 0.0], [16.0, 40.0, 40.0]),
];

/// The stock of [`turned_project`] (mm). Its minimum corner is the model
/// origin, so Top at 0 degrees and Top at 180 degrees have one stock box.
pub const TURNED_STOCK: [f64; 3] = [60.0, 40.0, 95.0];

/// [`SOLID`] as closed boxes with outward facets.
fn solid() -> TriangleMesh {
    // The corner `i` takes the maximum of x, y and z for its bits 0, 1, 2.
    const FACETS: [[u32; 3]; 12] = [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for ([x0, y0, z0], [x1, y1, z1]) in SOLID {
        let base = u32::try_from(vertices.len()).expect("a small mesh");
        for corner in 0..8 {
            let pick = |bit: u32, lo: f64, hi: f64| if corner & bit == 0 { lo } else { hi };
            vertices.push(P3::new(pick(1, x0, x1), pick(2, y0, y1), pick(4, z0, z1)));
        }
        triangles.extend(FACETS.map(|facet| facet.map(|i| base + i)));
    }
    TriangleMesh::from_raw(vertices, triangles)
}

/// The project with [`SOLID`], one setup and one op for each of [`TURNS`],
/// and no result.
pub fn turned_project(stickout_mm: f64) -> ProjectSession {
    let [x, y, z] = TURNED_STOCK;
    let stock = StockConfig {
        x,
        y,
        z: Some(z),
        origin_x: 0.0,
        origin_y: 0.0,
        origin_z: 0.0,
        auto_from_model: false,
        ..StockConfig::default()
    };
    project_of(solid(), stock, &TURNS, stickout_mm)
}

/// [`turned_project`] with each op generated, and no simulation.
pub fn turned_generated(stickout_mm: f64) -> ProjectSession {
    let mut session = turned_project(stickout_mm);
    for index in 0..TURNS.len() {
        session
            .generate_toolpath(index, &AtomicBool::new(false))
            .expect("the op generates");
    }
    session
}

/// [`project`] with the op generated, and no simulation.
pub fn generated(stickout_mm: f64) -> ProjectSession {
    let mut session = project(stickout_mm);
    session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the op generates");
    session
}

/// Give the project the ball with another stick-out through the door that
/// KEEPS the result (`Command::ReplaceTools`), so only the tool part of the
/// stamp moves.
pub fn replace_stickout(session: &mut ProjectSession, stickout_mm: f64) {
    let mut tools = session.tools().to_vec();
    for tool in &mut tools {
        tool.set_stickout(ToolFact::Stated(stickout_mm));
    }
    let _ = session
        .apply(Command::ReplaceTools(ReplaceToolsArgs { tools }))
        .expect("the session takes the tool list");
}
