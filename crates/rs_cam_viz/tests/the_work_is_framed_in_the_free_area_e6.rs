//! F20 (GUI fix plan stage 6, P7b): the camera frames the work inside the
//! free area of the viewport.
//!
//! 1. Reset View (`state::camera::frame_work`) puts every corner of the work
//!    box (`work_box`: the stock box and the visible model boxes) inside the
//!    free rect. The free rect is the viewport above the dock band, read
//!    here from the dock and legend area rects on their own. The test runs
//!    Setup, Toolpaths and Simulation, perspective and orthographic, at
//!    1400 × 700 and at the narrow 480 × 700.
//! 2. The first-result rule: the first result after a load frames once; a
//!    second result never moves the camera; `frame_new_work` arms it again.
//! 3. An import frames the work box: the target is the box centre, and the
//!    MCP `AddModel` arm calls `frame_new_work`.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rs_cam_core::ToolpathId;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    AddToolpathArgs, AdoptResultArgs, Command, LoadedModel, ProjectSessionBuilder, ToolpathConfig,
};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_viz::render::camera::{FitFrame, ProjectionMode};
use rs_cam_viz::state::camera::{
    CameraWrite, frame_first_result, frame_new_work, frame_work, free_frame, work_box,
};
use rs_cam_viz::state::job::{ModelKind, ModelUnits};
use rs_cam_viz::state::simulation::SimulationResults;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::overlays::legend_rail::LEGEND_AREA_ID;
use rs_cam_viz::ui::overlays::registry;
use rs_cam_viz::ui::viewport_overlay::{self, DOCK_AREA_ID};
use rs_cam_viz::ui::{AppEvent, tokens};

const TOOL: usize = 1;
const MODEL: usize = 4;

fn raw_input(width: f32, height: f32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        ..Default::default()
    }
}

fn ctx(width: f32, height: f32) -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(raw_input(width, height), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

/// A closed box mesh `min`..`max` (12 triangles).
fn box_mesh(min: [f64; 3], max: [f64; 3]) -> TriangleMesh {
    let p = |i: usize| {
        P3::new(
            if i & 1 == 0 { min[0] } else { max[0] },
            if i & 2 == 0 { min[1] } else { max[1] },
            if i & 4 == 0 { min[2] } else { max[2] },
        )
    };
    TriangleMesh::from_raw(
        (0..8).map(p).collect(),
        vec![
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ],
    )
}

/// A state with one tool and one box model `min`..`max`, in `workspace`.
fn state_with_box(workspace: Workspace, min: [f64; 3], max: [f64; 3]) -> AppState {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(TOOL), ToolType::EndMill);
    tool.diameter = 6.0;
    let mut state = AppState::new();
    state.replace_session(
        ProjectSessionBuilder::new()
            .tool(tool)
            .model(LoadedModel {
                id: rs_cam_core::ids::ModelId::from_raw(MODEL),
                path: PathBuf::from("box.stl"),
                name: "Box".to_owned(),
                kind: Some(ModelKind::Stl),
                mesh: Some(Arc::new(box_mesh(min, max))),
                items: Default::default(),
                enriched_mesh: None,
                units: Some(ModelUnits::Millimeters),
                winding_report: None,
                load_error: None,
                import_options: Default::default(),
                import_report: None,
                drawing: Default::default(),
            })
            .build(),
    );
    registry::switch_workspace(&mut state, workspace);
    if workspace == Workspace::Simulation {
        state.simulation.results = Some(SimulationResults {
            mesh: Arc::new(StockMesh::empty()),
            total_moves: 0,
            boundaries: Vec::new(),
            setup_boundaries: Vec::new(),
            checkpoints: Vec::new(),
            selected_toolpaths: None,
            playback_data: Vec::new(),
            stock_bbox: BoundingBox3::empty(),
            cut_trace: None,
            cut_trace_path: None,
            column_grid_cell_mm: 1.0,
            prior_stocks: std::collections::HashMap::new(),
        });
        state.viewport.show_sim_stock = true;
    }
    state
}

fn config() -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Finish".to_owned(),
        enabled: true,
        operation: OperationConfig::Pocket(Default::default()),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(TOOL)),
        model_id: rs_cam_core::ids::ModelId::from_raw(MODEL),
        pre_gcode: None,
        post_gcode: None,
        boundary: Default::default(),
        boundary_inherit: true,
        stock_source: Default::default(),
        coolant: Default::default(),
        debug_options: Default::default(),
        feeds_provenance: Default::default(),
        rest_analysis: Default::default(),
        planner_origin: None,
    }
}

/// Add one toolpath with a generated result that runs from `a` to `b`.
fn add_result(state: &mut AppState, a: P3, b: P3) {
    let index = state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config()),
        }))
        .expect("the toolpath adds")
        .created
        .expect("the AddToolpath row reports the new index");
    let mut path = Toolpath::new();
    path.rapid_to(a);
    path.feed_to(b, 600.0);
    let revision = state.session().toolpath_revision_at(index);
    let _effects = state
        .apply(Command::AdoptResult(AdoptResultArgs {
            index,
            revision,
            result: Box::new(rs_cam_core::session::ToolpathComputeResult {
                op_data: rs_cam_core::ops::drill_op::OpData::Toolpath(Arc::new(
                    AnnotatedToolpath::new(path),
                )),
                stats: Default::default(),
                debug_trace: None,
                semantic_trace: None,
                provenance: rs_cam_core::session::ResultProvenance::Dressed,
                lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
            }),
        }))
        .expect("the index is in range");
}

/// Draw the dock over a `width` × `height` viewport for three frames. Give
/// back the free frame of the code under test and the band top that this
/// test reads from the area rects on its own.
fn dock_frame(state: &mut AppState, width: f32, height: f32) -> (FitFrame, f32) {
    let ctx = ctx(width, height);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
    let mut free = FitFrame::FULL;
    for _ in 0..3 {
        let mut sent: Vec<AppEvent> = Vec::new();
        let mut out = ctx.run_ui(raw_input(width, height), |ui| {
            let _ = viewport_overlay::draw(ui, state, &mut sent, viewport);
            free = free_frame(ui.ctx(), viewport);
        });
        out.textures_delta.clear();
    }
    let dock = ctx
        .memory(|m| m.area_rect(egui::Id::new(DOCK_AREA_ID)))
        .expect("the dock area is drawn");
    let mut band_top = dock.min.y;
    if ctx.memory(|m| {
        m.areas().is_visible(&egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new(LEGEND_AREA_ID),
        ))
    }) && let Some(legend) = ctx.memory(|m| m.area_rect(egui::Id::new(LEGEND_AREA_ID)))
    {
        band_top = band_top.min(legend.min.y);
    }
    (free, band_top)
}

/// The eight corners of `bbox` as camera points.
fn corners(bbox: &BoundingBox3) -> Vec<[f32; 3]> {
    (0..8)
        .map(|i| {
            [
                (if i & 1 == 0 { bbox.min.x } else { bbox.max.x }) as f32,
                (if i & 2 == 0 { bbox.min.y } else { bbox.max.y }) as f32,
                (if i & 4 == 0 { bbox.min.z } else { bbox.max.z }) as f32,
            ]
        })
        .collect()
}

/// §4 E6: the projected corners of the work box lie inside the free rect,
/// in each workspace, each projection and at a wide and a narrow size.
#[test]
fn the_work_is_framed_in_the_free_area_e6() {
    let mut checked = 0;
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
    ] {
        for projection in [ProjectionMode::Perspective, ProjectionMode::Orthographic] {
            for (width, height) in [(1400.0_f32, 700.0_f32), (480.0, 700.0)] {
                let label = format!("{workspace:?} {projection:?} {width}x{height}");
                let mut state = state_with_box(workspace, [10.0, 10.0, 0.0], [50.0, 50.0, 20.0]);
                let (free, band_top) = dock_frame(&mut state, width, height);
                // Non-vacuity: the dock takes a band, and the code under
                // test removes the same band that this test reads.
                assert!(band_top < height - 10.0, "{label}: the dock band is empty");
                assert!(
                    (free.free.max.y * height - band_top).abs() < 0.5,
                    "{label}: the free rect ends at {} px, the band starts at {band_top} px",
                    free.free.max.y * height
                );
                assert!((free.aspect - width / height).abs() < 1e-5, "{label}");

                state.camera.set_free_frame(free);
                state.camera.set_projection(projection);
                frame_work(&mut state, CameraWrite::Instant);

                let work = work_box(&state);
                let model = state.session().models()[0]
                    .bbox()
                    .expect("the box model has a box");
                assert!(
                    work.min.x <= model.min.x + 1e-9 && work.max.z >= model.max.z - 1e-9,
                    "{label}: the work box holds the model box: {work:?}"
                );
                let pose = state.camera.pose();
                for p in corners(&work) {
                    let [x, y] = pose
                        .project_to_screen(p, width / height, width, height)
                        .unwrap_or_else(|| panic!("{label}: {p:?} is behind the eye"));
                    assert!(
                        (-0.01..=width + 0.01).contains(&x)
                            && (-0.01..=band_top + 0.01).contains(&y),
                        "{label}: the corner {p:?} projects to ({x}, {y}), outside \
                         0..{width} x 0..{band_top}"
                    );
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 12);
}

/// The operator pans the camera 5 m to the side: no work is in view.
fn look_away(state: &mut AppState) {
    let mut pose = state.camera.pose().pose();
    pose.target.x += 5000.0;
    state.camera.set_pose(pose, CameraWrite::Instant);
}

/// The first-result rule (O3): one frame after a load, then never again
/// while the operator works.
#[test]
fn a_second_result_does_not_move_the_camera_e6() {
    let mut state = state_with_box(Workspace::Toolpaths, [10.0, 10.0, 0.0], [50.0, 50.0, 20.0]);
    state.camera.set_free_frame(FitFrame {
        aspect: 2.0,
        free: egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 0.8)),
    });
    frame_new_work(&mut state, CameraWrite::Instant);
    assert!(!state.camera.first_result_framed(), "a load arms the rule");

    // No result yet: the rule waits.
    assert!(!frame_first_result(&mut state, CameraWrite::Instant));
    assert!(
        !state.camera.first_result_framed(),
        "the rule waits for a result"
    );

    // The operator moves the camera far away; the first result is then out
    // of the free rect, so the rule frames the work once.
    look_away(&mut state);
    let moved = *state.camera.pose();
    add_result(
        &mut state,
        P3::new(15.0, 15.0, 5.0),
        P3::new(45.0, 45.0, -1.0),
    );
    assert!(frame_first_result(&mut state, CameraWrite::Instant));
    assert!(state.camera.first_result_framed());
    assert_ne!(*state.camera.pose(), moved, "the first result frames");

    // The operator moves the camera again; a second result lands. The
    // camera does not move.
    look_away(&mut state);
    let held = *state.camera.pose();
    add_result(
        &mut state,
        P3::new(0.0, 0.0, 5.0),
        P3::new(400.0, 400.0, 5.0),
    );
    for _ in 0..3 {
        assert!(!frame_first_result(&mut state, CameraWrite::Instant));
    }
    assert_eq!(
        *state.camera.pose(),
        held,
        "a second result never moves the camera"
    );

    // A new load arms the rule again.
    frame_new_work(&mut state, CameraWrite::Instant);
    assert!(!state.camera.first_result_framed());
}

/// §4: an import frames the work box. The target is the box centre, not
/// 0,0,0, and the MCP `import_model` arm takes the same door.
#[test]
fn an_import_frames_the_work_box_e6() {
    let mut state = state_with_box(Workspace::Setup, [200.0, 300.0, 0.0], [260.0, 340.0, 30.0]);
    frame_new_work(&mut state, CameraWrite::Instant);
    let work = work_box(&state);
    let centre = [
        ((work.min.x + work.max.x) * 0.5) as f32,
        ((work.min.y + work.max.y) * 0.5) as f32,
        ((work.min.z + work.max.z) * 0.5) as f32,
    ];
    let target = state.camera.pose().target;
    // `FitFrame::FULL` (no viewport yet): the free centre is the viewport
    // centre, so the target is the box centre.
    for (axis, (got, want)) in [target.x, target.y, target.z]
        .into_iter()
        .zip(centre)
        .enumerate()
    {
        assert!(
            (got - want).abs() < 1e-3,
            "axis {axis}: the target {got} is not the box centre {want}"
        );
    }
    assert!(target.x > 100.0, "the target is not 0,0,0: {target:?}");

    let commands = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/mcp/commands.rs"),
    )
    .expect("read commands.rs");
    let at = commands
        .find("CommandId::AddModel =>")
        .expect("the AddModel arm exists");
    let arm = &commands[at..commands.len().min(at + 1600)];
    let call = arm
        .lines()
        .find(|line| line.contains("frame_new_work("))
        .expect("the MCP import arm frames the new work");
    assert!(
        !call.trim_start().starts_with("//"),
        "not a comment: {call}"
    );
}
