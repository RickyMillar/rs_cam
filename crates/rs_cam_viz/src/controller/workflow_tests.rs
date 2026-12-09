//! End-to-end workflow integration tests.
//!
//! These tests exercise user workflows through `AppController<ScriptedBackend>`
//! without GPU or UI. Each test traces a realistic workflow and asserts the
//! invariants that should hold at every step.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rs_cam_core::geometry::enriched_mesh::{EnrichedMesh, FaceGroupId, SurfaceType};
use rs_cam_core::io::step_input::load_step;

use super::*;
use crate::compute::{CollisionRequest, ComputeMessage, LaneState, SimulationRequest};
use crate::state::job::{ModelId, ToolConfig, ToolId, ToolType};
use crate::state::runtime::ToolpathRuntime;
use crate::state::selection::Selection;
use crate::state::toolpath::{HeightContext, HeightMode, HeightsConfig, OperationType, ToolpathId};
use crate::ui::AppEvent;
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::session::{
    AddToolpathArgs, Command, LoadedModel, ProjectSessionBuilder, ToolpathConfig,
};

// ── Test backend (mirrors tests.rs) ─────────────────────────────────────

struct ScriptedBackend {
    toolpath_lane: LaneSnapshot,
    analysis_lane: LaneSnapshot,
    reach_lane: LaneSnapshot,
    job_lane: LaneSnapshot,
    drained: Vec<ComputeMessage>,
}

impl ScriptedBackend {
    fn new() -> Self {
        Self {
            toolpath_lane: LaneSnapshot::idle(ComputeLane::Toolpath),
            analysis_lane: LaneSnapshot::idle(ComputeLane::Analysis),
            reach_lane: LaneSnapshot::idle(ComputeLane::Reach),
            job_lane: LaneSnapshot::idle(ComputeLane::Job),
            drained: Vec::new(),
        }
    }
}

impl ComputeBackend for ScriptedBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(
        &mut self,
        _request: crate::compute::ComputeRequest,
    ) -> crate::compute::ToolpathSubmitOutcome {
        crate::compute::ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}

    fn cancel_lane(&mut self, lane: ComputeLane) {
        match lane {
            ComputeLane::Toolpath => self.toolpath_lane.state = LaneState::Cancelling,
            ComputeLane::Analysis => self.analysis_lane.state = LaneState::Cancelling,
            ComputeLane::Reach => self.reach_lane.state = LaneState::Cancelling,
            ComputeLane::Job => self.job_lane.state = LaneState::Cancelling,
        }
    }

    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        std::mem::take(&mut self.drained)
    }

    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        match lane {
            ComputeLane::Toolpath => self.toolpath_lane.clone(),
            ComputeLane::Analysis => self.analysis_lane.clone(),
            ComputeLane::Reach => self.reach_lane.clone(),
            ComputeLane::Job => self.job_lane.clone(),
        }
    }

    fn generation_control(&self) -> crate::compute::GenerationControl {
        crate::compute::GenerationControl::detached()
    }
}

// ── Helpers ─────────────────────────────────────────────────────────────

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("crates/rs_cam_core/tests/fixtures/step")
}

fn cube_enriched_mesh() -> Arc<EnrichedMesh> {
    let path = fixtures_dir().join("occt-cube.step");
    let enriched = load_step(&path, 0.1).expect("Failed to load cube STEP");
    Arc::new(enriched)
}

fn step_model() -> LoadedModel {
    let enriched = cube_enriched_mesh();
    let mesh_arc = enriched.mesh_arc();
    // The STEP door gives one Face item per flat face (P2.1); a face pick
    // names that item by its key (P2.6).
    let items = Arc::new(rs_cam_core::io::brep_face_items(&enriched));
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        path: fixtures_dir().join("occt-cube.step"),
        name: "occt-cube.step".to_owned(),
        kind: Some(ModelKind::Step),
        mesh: Some(mesh_arc),
        items,
        enriched_mesh: Some(enriched),
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    }
}

fn stl_model() -> LoadedModel {
    LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        path: PathBuf::from("test.stl"),
        name: "test.stl".to_owned(),
        kind: Some(ModelKind::Stl),
        mesh: Some(Arc::new(rs_cam_core::mesh::make_test_flat(40.0))),
        items: Default::default(),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    }
}

/// Build a controller with a STEP model and one tool, ready for toolpath creation.
fn step_controller() -> AppController<ScriptedBackend> {
    let mut c = AppController::with_backend(ScriptedBackend::new());
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut builder = ProjectSessionBuilder::new().tool(tool);
    let model_id = builder.add_model(step_model());
    // model_id is the raw usize assigned by session
    let _ = model_id;
    c.state.replace_session(builder.build());
    c
}

/// Build a controller with an STL model and one tool.
fn stl_controller() -> AppController<ScriptedBackend> {
    let mut c = AppController::with_backend(ScriptedBackend::new());
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut builder = ProjectSessionBuilder::new().tool(tool);
    let _ = builder.add_model(stl_model());
    c.state.replace_session(builder.build());
    c
}

/// Find a horizontal (top/bottom) face on the enriched mesh.
fn find_horizontal_face(enriched: &EnrichedMesh) -> FaceGroupId {
    enriched
        .face_groups
        .iter()
        .find(|g| {
            g.surface_type == SurfaceType::Plane
                && enriched.face_boundary_as_polygon(g.id).is_some()
        })
        .expect("cube should have at least one horizontal face")
        .id
}

/// The face click of the viewport (P2.6): the key of the Face item of
/// `face`, sent as `TogglePick` to the selection a face click edits
/// (P4.1: `SelectionTarget::for_face_pick`, as `app/viewport.rs` does).
fn click_face(
    c: &mut AppController<ScriptedBackend>,
    tp_id: ToolpathId,
    model_id: ModelId,
    face: FaceGroupId,
) {
    let (target, key) = {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        (
            rs_cam_core::session::SelectionTarget::for_face_pick(tc),
            c.state
                .session()
                .face_pick_key(tc, model_id, face)
                .expect("a flat face has a Face item"),
        )
    };
    c.handle_internal_event(AppEvent::TogglePick {
        toolpath_id: tp_id,
        target,
        key,
    });
}

/// The BREP ids of the face picks of toolpath `tp_id`, in pick order.
fn face_picks(c: &AppController<ScriptedBackend>, tp_id: ToolpathId) -> Vec<u16> {
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    tc.operation
        .selection()
        .expect("the op holds a selection")
        .face_picks()
        .filter_map(|k| k.brep)
        .collect()
}

/// Find a vertical (non-horizontal) face on the enriched mesh.
fn find_vertical_face(enriched: &EnrichedMesh) -> FaceGroupId {
    enriched
        .face_groups
        .iter()
        .find(|g| enriched.face_boundary_as_polygon(g.id).is_none())
        .expect("cube should have at least one vertical face")
        .id
}

/// Add a pocket toolpath to the first setup and return its ID.
fn add_pocket(controller: &mut AppController<ScriptedBackend>) -> ToolpathId {
    add_op(controller, OperationType::Pocket)
}

/// W3h: put the op selection of `tp_id` at its new-op default (no item;
/// `Reset` writes `default_selection`), as the draft door gives a new op.
fn reset_to_new_op(controller: &mut AppController<ScriptedBackend>, tp_id: ToolpathId) {
    let (index, _) = controller
        .state
        .session()
        .find_toolpath_config_by_id(tp_id)
        .unwrap();
    let _ = controller
        .state
        .apply(Command::EditSelection(
            rs_cam_core::session::EditSelectionArgs {
                index,
                target: rs_cam_core::session::SelectionTarget::Op,
                edit: rs_cam_core::selection::SelectionEdit::Reset,
            },
        ))
        .unwrap();
}

/// Add a default toolpath of `op_type` to the first setup and return its
/// ID.
fn add_op(controller: &mut AppController<ScriptedBackend>, op_type: OperationType) -> ToolpathId {
    use rs_cam_core::compute::catalog::OperationConfig;
    let tp_config = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: op_type.label().to_owned(),
        enabled: true,
        operation: OperationConfig::new_default(op_type),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
        model_id: rs_cam_core::ids::ModelId::from_raw(0),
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
    };
    let _ = controller
        .state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(tp_config),
        }))
        .unwrap();
    let tp_id_raw = controller
        .state
        .session()
        .toolpath_configs()
        .last()
        .unwrap()
        .id;
    let tp_id = tp_id_raw;
    controller
        .state
        .gui
        .toolpath_rt
        .insert(tp_id_raw, ToolpathRuntime::new(true));
    let _ = controller.state.set_focus(Selection::Toolpath(tp_id));
    tp_id
}

// ═══════════════════════════════════════════════════════════════════════
// W3: STEP Import → Face Selection → Pocket at Face Z
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn w3_step_import_populates_enriched_mesh() {
    let model = step_model();

    assert!(
        model.enriched_mesh.is_some(),
        "enriched_mesh should be populated"
    );
    assert!(model.mesh.is_some(), "mesh should be populated");
    assert_eq!(model.kind, Some(ModelKind::Step));

    let enriched = model.enriched_mesh.as_ref().unwrap();
    let mesh = model.mesh.as_ref().unwrap();

    // Enriched mesh and model mesh share the same Arc<TriangleMesh>
    assert!(Arc::ptr_eq(&enriched.mesh_arc(), mesh));

    // Cube has 6 faces
    assert_eq!(enriched.face_count(), 6, "Cube should have 6 faces");

    // triangle_to_face covers all triangles
    assert_eq!(
        enriched.triangle_to_face.len(),
        mesh.triangles.len(),
        "triangle_to_face should map every triangle"
    );
}

#[test]
fn w3_face_toggle_adds_and_removes() {
    let mut c = step_controller();
    let tp_id = add_pocket(&mut c);
    reset_to_new_op(&mut c, tp_id);
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    let face_a = find_horizontal_face(enriched);

    // Toggle face ON
    click_face(&mut c, tp_id, model_id, face_a);

    assert_eq!(face_picks(&c, tp_id), vec![face_a.0], "one face pick");
    let rt = c.state.gui.toolpath_rt.get(&tp_id).unwrap();
    assert!(rt.stale_since.is_some(), "Toolpath should be marked stale");

    // Selection should stay on toolpath (not switch to Face panel)
    assert!(
        matches!(*c.state.focus(), Selection::Toolpath(id) if id == tp_id),
        "Selection should stay on Toolpath, got {:?}",
        *c.state.focus()
    );

    // Toggle same face OFF: the pick leaves, and no exclude is stored.
    // W3h: a new op holds no item, so the selection is empty after the
    // toggle off.
    click_face(&mut c, tp_id, model_id, face_a);

    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    assert_eq!(
        tc.operation.selection(),
        Some(&rs_cam_core::selection::Selection::empty()),
        "the selection is empty after toggle off"
    );
}

#[test]
fn w3_face_selection_derives_polygon() {
    let enriched = cube_enriched_mesh();
    let face_id = find_horizontal_face(&enriched);

    let polygon = enriched.face_boundary_as_polygon(face_id);
    assert!(
        polygon.is_some(),
        "Horizontal face should produce a polygon"
    );

    let poly = polygon.unwrap();
    assert!(
        poly.exterior.len() >= 3,
        "Polygon should have at least 3 exterior points, got {}",
        poly.exterior.len()
    );
}

#[test]
fn w3_face_z_propagates_to_height_resolution() {
    let enriched = cube_enriched_mesh();
    let face_id = find_horizontal_face(&enriched);
    let face_z = enriched.face_group(face_id).unwrap().bbox.max.z;

    // Resolve heights with auto defaults
    let heights_config = HeightsConfig::default();
    let op_depth = 3.0;
    let mut heights = rs_cam_core::session::ToolpathHeights::from_context(
        &heights_config,
        HeightContext::simple(10.0, op_depth),
    )
    .heights;

    // Without face Z, auto top_z resolves to 0 (HeightContext::simple stock
    // spans 0 → -op_depth; resolve() uses 0 as the auto top default — see
    // commit c604e8b which locked in this behavior).
    assert!(
        heights.top_z.abs() < 1e-9,
        "Auto top_z should be 0.0, got {}",
        heights.top_z
    );

    // Apply face Z override (same logic as events.rs)
    if heights_config.top_z.is_auto() {
        heights.top_z = face_z;
        if heights_config.bottom_z.is_auto() {
            heights.bottom_z = face_z - op_depth;
        }
    }

    assert!(
        (heights.top_z - face_z).abs() < 1e-9,
        "top_z should match face Z ({face_z}), got {}",
        heights.top_z
    );
    assert!(
        (heights.bottom_z - (face_z - op_depth)).abs() < 1e-9,
        "bottom_z should be face_z - op_depth ({} - {op_depth}), got {}",
        face_z,
        heights.bottom_z
    );
}

#[test]
fn w3_non_horizontal_face_produces_no_polygon() {
    let enriched = cube_enriched_mesh();
    let face_id = find_vertical_face(&enriched);

    let polygon = enriched.face_boundary_as_polygon(face_id);
    assert!(
        polygon.is_none(),
        "Vertical face should not produce a polygon"
    );
}

#[test]
fn w3_multi_face_toggle() {
    let mut c = step_controller();
    let tp_id = add_pocket(&mut c);
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();

    // Find two distinct horizontal faces
    let horizontal_faces: Vec<FaceGroupId> = enriched
        .face_groups
        .iter()
        .filter(|g| enriched.face_boundary_as_polygon(g.id).is_some())
        .map(|g| g.id)
        .take(2)
        .collect();

    if horizontal_faces.len() < 2 {
        // Cube may only have 2 horizontal faces (top + bottom); skip if not enough
        return;
    }

    let face_a = horizontal_faces[0];
    let face_b = horizontal_faces[1];

    // Toggle both on
    click_face(&mut c, tp_id, model_id, face_a);
    click_face(&mut c, tp_id, model_id, face_b);

    assert_eq!(
        face_picks(&c, tp_id),
        vec![face_a.0, face_b.0],
        "Should have 2 faces selected"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// W4: Face Selection Undo/Redo
// ═══════════════════════════════════════════════════════════════════════

/// Take the inspector undo snapshot of `tp_id`, as the properties panel
/// does on its first frame of the toolpath.
fn take_snapshot(c: &mut AppController<ScriptedBackend>, tp_id: ToolpathId) {
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    c.state.history.toolpath_snapshot = Some((
        tp_id,
        tc.operation.clone(),
        tc.dressups.clone(),
        tc.boundary.clone(),
        tc.feeds_provenance.clone(),
    ));
}

/// Flush the snapshot into one undo step, as the panel does when the
/// operator navigates away from the toolpath
/// (`ui::properties::panel_apply::flush_toolpath_snapshot`). A snapshot
/// whose parts did not move pushes no step (`toolpath_parts_moved`, E4):
/// a click is its own step and moves the snapshot past it.
fn flush_snapshot(c: &mut AppController<ScriptedBackend>) {
    let (snap_id, old_op, old_dressups, old_boundary, old_provenance) =
        c.state.history.toolpath_snapshot.take().unwrap();
    let (_, tc) = c
        .state
        .session()
        .find_toolpath_config_by_id(snap_id)
        .unwrap();
    let old = (old_op, old_dressups, old_boundary, old_provenance);
    let now = (
        tc.operation.clone(),
        tc.dressups.clone(),
        tc.boundary.clone(),
        tc.feeds_provenance.clone(),
    );
    if !crate::state::history::toolpath_parts_moved(&old, &now) {
        return;
    }
    let action = crate::state::history::UndoAction::ToolpathParamChange {
        tp_id: snap_id,
        old_op: old.0,
        new_op: now.0,
        old_dressups: old.1,
        new_dressups: now.1,
        old_boundary: old.2,
        new_boundary: now.2,
        old_feeds_provenance: old.3,
        new_feeds_provenance: now.3,
    };
    c.state.history.push(action);
}

/// Geometry selection P2.6: a face pick lives in the op selection, so the
/// undo snapshot of `operation` covers it. A pick, then an undo, gives the
/// selection back, and the undo stales the result as every toolpath undo
/// does (`RestoreToolpathSnapshot` is unconditional, F2.5). A redo puts the
/// pick back.
#[test]
fn w4_a_face_pick_undoes_through_the_op_snapshot_p2_6() {
    let mut c = step_controller();
    let tp_id = add_pocket(&mut c);
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    let face_a = find_horizontal_face(enriched);
    let before = {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        tc.operation.selection().cloned()
    };

    take_snapshot(&mut c, tp_id);
    click_face(&mut c, tp_id, model_id, face_a);
    assert_eq!(face_picks(&c, tp_id), vec![face_a.0], "the pick landed");
    flush_snapshot(&mut c);

    // The undo restores the selection and stales the toolpath.
    c.state.gui.toolpath_rt.get_mut(&tp_id).unwrap().stale_since = None;
    c.handle_internal_event(AppEvent::Undo);
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    assert_eq!(
        tc.operation.selection().cloned(),
        before,
        "the undo must restore the selection before the pick"
    );
    assert!(
        c.state
            .gui
            .toolpath_rt
            .get(&tp_id)
            .unwrap()
            .stale_since
            .is_some(),
        "the undo stales the toolpath, as every toolpath undo does"
    );

    // The redo puts the pick back.
    c.handle_internal_event(AppEvent::Redo);
    assert_eq!(
        face_picks(&c, tp_id),
        vec![face_a.0],
        "the redo restores the pick"
    );
}

/// Decision D11 (P2.6): the boundary is in the toolpath undo snapshot. A
/// boundary selection edit, then an undo, gives the old boundary back.
#[test]
fn w4_a_boundary_selection_edit_undoes_d11() {
    use rs_cam_core::compute::config::{BoundaryConfig, BoundaryContainment, BoundarySource};
    use rs_cam_core::session::SetBoundaryConfigArgs;

    let mut c = step_controller();
    let tp_id = add_pocket(&mut c);
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    let face_a = find_horizontal_face(enriched);
    let (index, before) = {
        let (index, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        (index, tc.boundary.clone())
    };
    let key = {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        c.state
            .session()
            .face_pick_key(tc, model_id, face_a)
            .unwrap()
    };
    let picked = BoundaryConfig {
        enabled: true,
        source: BoundarySource::Selection {
            selection: rs_cam_core::selection::Selection::from_picks(vec![key]),
            holes: false,
        },
        containment: BoundaryContainment::Center,
        offset: 0.0,
    };
    assert_ne!(picked, before, "fixture: the edit moves the boundary");

    take_snapshot(&mut c, tp_id);
    let _ = c
        .state
        .apply(Command::SetBoundaryConfig(SetBoundaryConfigArgs {
            index,
            boundary: picked.clone(),
        }))
        .unwrap();
    flush_snapshot(&mut c);

    c.handle_internal_event(AppEvent::Undo);
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    assert_eq!(tc.boundary, before, "the undo must restore the boundary");

    c.handle_internal_event(AppEvent::Redo);
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    assert_eq!(
        tc.boundary, picked,
        "the redo must restore the boundary pick"
    );
}

/// A 3D rough on the STEP cube with `boundary`, made the selected
/// toolpath. Its op holds no selection (DESIGN 6).
fn add_3d_rough(
    c: &mut AppController<ScriptedBackend>,
    boundary: rs_cam_core::compute::config::BoundaryConfig,
) -> ToolpathId {
    let tp_id = add_pocket(c);
    let index = c
        .state
        .session()
        .find_toolpath_config_by_id(tp_id)
        .unwrap()
        .0;
    let _ = c
        .state
        .apply(Command::SetToolpathOperation(
            rs_cam_core::session::SetToolpathOperationArgs {
                index,
                operation: Box::new(rs_cam_core::compute::catalog::OperationConfig::new_default(
                    OperationType::Adaptive3d,
                )),
            },
        ))
        .unwrap();
    let _ = c
        .state
        .apply(Command::SetBoundaryConfig(
            rs_cam_core::session::SetBoundaryConfigArgs { index, boundary },
        ))
        .unwrap();
    tp_id
}

/// The BREP ids of the face picks in the boundary selection of `tp_id`.
fn boundary_face_picks(c: &AppController<ScriptedBackend>, tp_id: ToolpathId) -> Vec<u16> {
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    tc.selection_of(rs_cam_core::session::SelectionTarget::Boundary)
        .expect("the boundary is a selection")
        .expect("a boundary selection exists")
        .face_picks()
        .filter_map(|k| k.brep)
        .collect()
}

/// Geometry selection P4.1 (ruling O-1 A): a face click on a 3D op adds
/// one face pick to its boundary selection, stales the toolpath, leaves
/// the op alone, and undoes in one step (D11: the snapshot holds the
/// boundary). A second click removes the pick.
#[test]
fn w4_a_3d_op_face_click_writes_its_boundary_p4_1() {
    use rs_cam_core::compute::config::{BoundaryConfig, BoundaryContainment, BoundarySource};

    let mut c = step_controller();
    let empty = BoundaryConfig {
        enabled: true,
        source: BoundarySource::Selection {
            selection: rs_cam_core::selection::Selection::empty(),
            holes: false,
        },
        containment: BoundaryContainment::Center,
        offset: 0.0,
    };
    let tp_id = add_3d_rough(&mut c, empty.clone());
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    let face_a = find_horizontal_face(enriched);
    let op_before = {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        serde_json::to_value(&tc.operation).unwrap()
    };

    take_snapshot(&mut c, tp_id);
    c.state.gui.toolpath_rt.get_mut(&tp_id).unwrap().stale_since = None;
    click_face(&mut c, tp_id, model_id, face_a);
    assert_eq!(
        boundary_face_picks(&c, tp_id),
        vec![face_a.0],
        "the click writes one boundary pick"
    );
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    assert_eq!(
        serde_json::to_value(&tc.operation).unwrap(),
        op_before,
        "the click does not touch the op"
    );
    assert!(
        c.state
            .gui
            .toolpath_rt
            .get(&tp_id)
            .unwrap()
            .stale_since
            .is_some(),
        "the boundary pick stales the toolpath"
    );
    flush_snapshot(&mut c);

    c.handle_internal_event(AppEvent::Undo);
    let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
    assert_eq!(tc.boundary, empty, "one undo removes the pick");
    c.handle_internal_event(AppEvent::Redo);
    assert_eq!(boundary_face_picks(&c, tp_id), vec![face_a.0], "the redo");

    // The second click on the same face removes it (`pick_edit` reads the
    // boundary report).
    click_face(&mut c, tp_id, model_id, face_a);
    assert!(boundary_face_picks(&c, tp_id).is_empty(), "the toggle off");
}

/// Geometry selection P4.2 (ruling L-6): a face click on a Face op that
/// still holds the stock default replaces the stock rule with that one
/// pick, so one click gives one region. One undo restores the stock
/// default; the redo gives the pick back.
#[test]
fn w4_a_face_click_on_a_face_op_replaces_the_stock_rule_p4_2() {
    use rs_cam_core::selection::Selection as OpSelection;

    let mut c = step_controller();
    let tp_id = add_op(&mut c, OperationType::Face);
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    let face_a = find_horizontal_face(enriched);
    let op_selection = |c: &AppController<ScriptedBackend>| {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        tc.operation
            .selection()
            .cloned()
            .expect("the Face op holds a selection (P4.2)")
    };
    assert!(
        op_selection(&c).is_stock(),
        "the Face default is the stock rule"
    );
    let key = {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        assert_eq!(
            rs_cam_core::session::SelectionTarget::for_face_pick(tc),
            rs_cam_core::session::SelectionTarget::Op,
            "a face click on a Face op edits its op selection"
        );
        c.state
            .session()
            .face_pick_key(tc, model_id, face_a)
            .expect("a flat face has a Face item")
    };

    take_snapshot(&mut c, tp_id);
    click_face(&mut c, tp_id, model_id, face_a);
    assert_eq!(
        op_selection(&c),
        OpSelection::from_picks(vec![key]),
        "one click gives one pick and no stock rule"
    );
    assert_eq!(face_picks(&c, tp_id), vec![face_a.0]);
    flush_snapshot(&mut c);

    c.handle_internal_event(AppEvent::Undo);
    assert!(
        op_selection(&c).is_stock(),
        "one undo restores the stock default"
    );
    c.handle_internal_event(AppEvent::Redo);
    assert_eq!(face_picks(&c, tp_id), vec![face_a.0], "the redo");
}

/// Operator rulings O-PICK and Q2 (2026-10-22), the GUI arm. A face click
/// on a new Pocket (W3h: no item) at its default floor:
///
/// - the click is that one pick;
/// - Q2: the floor becomes "Each picked face", depth 0, and a notice
///   gives `Effects::FLOOR_SET_NOTE`;
/// - one undo restores both the empty selection and the default floor; the
///   redo gives both back.
///
/// A Pocket whose floor the operator set keeps that floor and shows no
/// notice. The core sentry `the_first_face_pick_sets_each_face_floor_q2`
/// holds the MCP arm.
///
/// Red proof (run, red, reverted): the Q2 block of
/// `edit_toolpath_selection` off: the floor stayed `Top Z` 3.
#[test]
fn w4_the_first_face_pick_sets_each_face_floor_o_pick_q2() {
    use rs_cam_core::compute::catalog::OperationConfig;
    use rs_cam_core::compute::floor::Floor;
    use rs_cam_core::selection::Selection as OpSelection;

    let mut c = step_controller();
    // Lead decision on Q2: only a face below the stock top sets the face
    // floor. The cube top is the stock top of the auto stock, so the stock
    // here stands 5 mm above the cube.
    let mut stock = c.state.session().stock_config().clone();
    stock.auto_from_model = false;
    // S11: the edit adds 5 mm to the thickness the fixture states.
    stock.z = Some(stock.box_height() + 5.0);
    let _ = c
        .state
        .apply(Command::SetStockConfig(
            rs_cam_core::session::SetStockConfigArgs {
                stock: Box::new(stock),
            },
        ))
        .unwrap();
    let tp_id = add_pocket(&mut c);
    reset_to_new_op(&mut c, tp_id);
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    // The top face of the cube: the flat face at the top of the mesh box
    // (the first plane in the list can be the bottom, which faces down).
    let top_z = enriched.mesh.bbox.max.z;
    let face_a = enriched
        .face_groups
        .iter()
        .find(|g| {
            enriched.face_boundary_as_polygon(g.id).is_some() && (g.bbox.min.z - top_z).abs() < 1e-6
        })
        .expect("the cube has a top face")
        .id;
    let op = |c: &AppController<ScriptedBackend>| {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        tc.operation.clone()
    };
    let default_floor = OperationConfig::new_default(OperationType::Pocket)
        .floor()
        .unwrap();
    assert_eq!(
        op(&c).floor(),
        Some(default_floor.clone()),
        "the default floor"
    );
    assert!(
        op(&c).selection().unwrap().is_empty(),
        "W3h: a new op holds no item"
    );
    let key = {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        c.state
            .session()
            .face_pick_key(tc, model_id, face_a)
            .unwrap()
    };

    let notes_before = c.notifications().len();
    take_snapshot(&mut c, tp_id);
    click_face(&mut c, tp_id, model_id, face_a);
    assert_eq!(
        op(&c).selection().cloned(),
        Some(OpSelection::from_picks(vec![key])),
        "the click is the one pick"
    );
    assert_eq!(
        op(&c).floor(),
        Some(Floor::EachFace { depth: 0.0 }),
        "Q2: the first face pick sets the face floor"
    );
    assert!(
        c.notifications()[notes_before..]
            .iter()
            .any(|n| n.message == rs_cam_core::session::Effects::FLOOR_SET_NOTE),
        "Q2: a notice says that the floor moved"
    );
    flush_snapshot(&mut c);

    c.handle_internal_event(AppEvent::Undo);
    assert_eq!(op(&c).floor(), Some(default_floor), "one undo: the floor");
    assert!(
        op(&c).selection().unwrap().is_empty(),
        "one undo: the new-op default"
    );
    c.handle_internal_event(AppEvent::Redo);
    assert_eq!(op(&c).floor(), Some(Floor::EachFace { depth: 0.0 }));
    assert_eq!(face_picks(&c, tp_id), vec![face_a.0]);

    // A floor that the operator set stays.
    let hand = add_pocket(&mut c);
    let hand_floor = Floor::StockTop { depth: 3.0 };
    let index = c
        .state
        .session()
        .find_toolpath_config_by_id(hand)
        .unwrap()
        .0;
    let _ = c
        .state
        .apply(Command::SetToolpathFloor(
            rs_cam_core::session::SetToolpathFloorArgs {
                index,
                floor: hand_floor.clone(),
            },
        ))
        .unwrap();
    let notes_before = c.notifications().len();
    click_face(&mut c, hand, model_id, face_a);
    let (_, tc) = c.state.session().find_toolpath_config_by_id(hand).unwrap();
    assert_eq!(face_picks(&c, hand), vec![face_a.0], "the pick landed");
    assert_eq!(
        tc.operation.floor(),
        Some(hand_floor),
        "the hand floor stays"
    );
    assert!(
        !c.notifications()[notes_before..]
            .iter()
            .any(|n| n.message == rs_cam_core::session::Effects::FLOOR_SET_NOTE),
        "no notice when the floor stays"
    );
}

/// Ruling L-8 revised (geometry selection P4.D): a face click on a 3D op
/// whose boundary is not a selection sets the source to `Selection` with
/// that one face, gives the notice "Boundary set to Selection: 1 face.",
/// and undoes in one step (the snapshot holds `boundary`, D11).
#[test]
fn w4_a_3d_op_face_click_switches_the_boundary_to_selection_p4_d() {
    use rs_cam_core::compute::config::{BoundaryConfig, BoundarySource};

    let mut c = step_controller();
    let stock_boundary = BoundaryConfig {
        enabled: true,
        source: BoundarySource::Stock,
        ..BoundaryConfig::default()
    };
    let tp_id = add_3d_rough(&mut c, stock_boundary.clone());
    let model_id = c.state.session().models()[0].id;
    let enriched = c.state.session().models()[0]
        .enriched_mesh
        .as_ref()
        .unwrap();
    let face_a = find_horizontal_face(enriched);
    let notes_before = c.notifications().len();

    take_snapshot(&mut c, tp_id);
    click_face(&mut c, tp_id, model_id, face_a);

    let boundary = |c: &AppController<ScriptedBackend>| {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        tc.boundary.clone()
    };
    assert!(
        matches!(boundary(&c).source, BoundarySource::Selection { .. }),
        "the click sets the source to Selection: {:?}",
        boundary(&c).source
    );
    assert!(boundary(&c).enabled, "the boundary stays on");
    assert_eq!(
        boundary_face_picks(&c, tp_id),
        vec![face_a.0],
        "the selection holds the one face"
    );
    let notes = c.notifications();
    assert_eq!(notes.len(), notes_before + 1, "one notice");
    assert_eq!(
        notes.last().unwrap().message,
        "Boundary set to Selection: 1 face.",
        "the notice says what the click did"
    );
    flush_snapshot(&mut c);

    c.handle_internal_event(AppEvent::Undo);
    assert_eq!(boundary(&c), stock_boundary, "one undo restores the source");
    c.handle_internal_event(AppEvent::Redo);
    assert_eq!(boundary_face_picks(&c, tp_id), vec![face_a.0], "the redo");

    // The second click is a plain selection edit: it removes the pick and
    // keeps the Selection source.
    click_face(&mut c, tp_id, model_id, face_a);
    assert!(boundary_face_picks(&c, tp_id).is_empty(), "the toggle off");
    assert!(matches!(
        boundary(&c).source,
        BoundarySource::Selection { .. }
    ));
}

/// Operator ruling R7b (2026-10-30), the GUI arm. A 3D op on the STEP
/// cube holds a boundary of one STEP face pick. The Input combo of the
/// panel changes the model to an STL of the same mesh (its flat faces
/// computed, so the resolution judges the pick): the panel write
/// (`write_entry_config_to_session`, one `ReplaceToolpathConfig`) drops
/// the pick, the boundary returns to the boundary of a fresh 3D op, and
/// the frame loop shows `Effects::picks_dropped_note` as a notice.
///
/// The combo path re-reads: the next frame rebuilds the entry from the
/// session (`toolpath_panel_snapshot`), so a later edit does not send the
/// dropped pick back.
///
/// Red proof: with the `picks_dropped_note` push of
/// `write_entry_config_to_session` removed, no notice shows.
#[test]
fn a_model_change_in_the_panel_drops_the_lost_picks_r7b() {
    use rs_cam_core::compute::config::{BoundaryConfig, BoundaryContainment, BoundarySource};
    use rs_cam_core::session::{BuildModelFacesArgs, Job, JobHandle, execute_build_model_faces};
    use std::sync::atomic::AtomicBool;

    let mut c = AppController::with_backend(ScriptedBackend::new());
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let diameter = tool.diameter;
    let mut builder = ProjectSessionBuilder::new().tool(tool);
    let step = step_model();
    let stl = LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(1),
        path: PathBuf::from("cube.stl"),
        name: "cube.stl".to_owned(),
        kind: Some(ModelKind::Stl),
        mesh: step.mesh.clone(),
        items: Default::default(),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    };
    let _ = builder.add_model(step);
    let stl_id = builder.add_model(stl);
    let mut session = builder.build();
    // The flat faces of the STL, as the GUI job computes them off the
    // frame. A cold face cache keeps the pick (R7b).
    let handle = match session
        .start(
            Job::BuildModelFaces(BuildModelFacesArgs { model_id: stl_id }),
            &AtomicBool::new(false),
        )
        .unwrap()
    {
        JobHandle::BuildModelFaces(handle) => Some(handle),
        JobHandle::GenerateToolpath(_)
        | JobHandle::RecommendClearingStrategy(_)
        | JobHandle::PreviewTierMap(_)
        | JobHandle::BuildModelPickIndex(_)
        | JobHandle::WriteRunBook(_) => None,
    }
    .expect("the build_model_faces row answers its own handle");
    let _ = execute_build_model_faces(&handle, &AtomicBool::new(false)).unwrap();
    c.state.replace_session(session);

    let tp_id = add_3d_rough(
        &mut c,
        BoundaryConfig {
            enabled: true,
            source: BoundarySource::Selection {
                selection: rs_cam_core::selection::Selection::empty(),
                holes: false,
            },
            containment: BoundaryContainment::Center,
            offset: 0.0,
        },
    );
    let step_id = c.state.session().models()[0].id;
    let face_a = find_horizontal_face(
        c.state.session().models()[0]
            .enriched_mesh
            .as_ref()
            .unwrap(),
    );
    click_face(&mut c, tp_id, step_id, face_a);
    assert_eq!(
        boundary_face_picks(&c, tp_id),
        vec![face_a.0],
        "non-vacuity: the boundary holds the STEP face pick"
    );

    // The Input combo writes the entry's model; the panel writes the
    // entry back.
    let notes_before = c.notifications().len();
    let mut snapshot =
        crate::ui::properties::toolpath_panel_snapshot(tp_id, c.state.session(), &c.state.gui)
            .unwrap();
    snapshot.entry.model_id = stl_id;
    let effects =
        crate::ui::properties::write_entry_config_to_session(&snapshot.entry, &mut c.state)
            .expect("the model change applies");
    assert_eq!(
        effects.picks_dropped.as_ref().map(|d| d.count),
        Some(1),
        "the model change drops the STEP face pick"
    );
    c.discharge_panel_side_effects();
    let note = "The model change dropped 1 pick that names no item on the new model. \
                The boundary is back to its default.";
    assert!(
        c.notifications()[notes_before..]
            .iter()
            .any(|n| n.message == note),
        "the notice gives the core note: {:?}",
        c.notifications()[notes_before..]
            .iter()
            .map(|n| n.message.as_str())
            .collect::<Vec<_>>()
    );
    let stored = |c: &AppController<ScriptedBackend>| {
        let (_, tc) = c.state.session().find_toolpath_config_by_id(tp_id).unwrap();
        (tc.model_id, tc.boundary.clone(), tc.name.clone())
    };
    let fresh = BoundaryConfig::for_3d_op(diameter);
    assert_eq!(stored(&c).0, stl_id, "the model changed");
    assert_eq!(stored(&c).1, fresh, "the boundary of a fresh 3D op");

    // The next frame: a fresh entry, another edit.
    let mut snapshot =
        crate::ui::properties::toolpath_panel_snapshot(tp_id, c.state.session(), &c.state.gui)
            .unwrap();
    snapshot.entry.name = "Renamed".to_owned();
    let _ = crate::ui::properties::write_entry_config_to_session(&snapshot.entry, &mut c.state)
        .expect("the rename applies");
    assert_eq!(
        stored(&c),
        (stl_id, fresh, "Renamed".to_owned()),
        "the dropped pick stays dropped after the next edit"
    );
}

/// Geometry selection P4.D, fix 3: a DXF draws on import, with no
/// toolpath, as a neutral drawing; the eye of its model row hides it and
/// shows it again, with an upload on a change only; a selected op that
/// reads it takes it over (its state colours). Red proof: `drawing_draws`
/// with the old rule (the vector-source toolpath's model only): the import
/// arm drew nothing.
#[test]
fn a_dxf_draws_on_import_and_its_eye_hides_it_p4_d() {
    use crate::state::viewport::{DrawingDraw, drawing_draws};
    use crate::ui_command::{SetModelVisibilityArgs, UiCommand};

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/selection_p2_7/layers.dxf");
    let model = rs_cam_core::io::load_model_file(
        &path,
        rs_cam_core::ids::ModelId::from_raw(0),
        ModelKind::Dxf,
        ModelUnits::Millimeters,
        Default::default(),
    )
    .expect("the DXF fixture loads");
    assert!(model.items.has_drawing(), "the case is a drawing");
    let mut c = AppController::with_backend(ScriptedBackend::new());
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut builder = ProjectSessionBuilder::new().tool(tool);
    let model_id = builder.add_model(model);
    c.state.replace_session(builder.build());
    c.state.workspace = crate::state::Workspace::Toolpaths;

    assert_eq!(
        drawing_draws(&c.state),
        vec![DrawingDraw::Neutral { model_id }],
        "the drawing draws on import, before any op reads it"
    );

    let eye = |c: &mut AppController<ScriptedBackend>, visible: bool| {
        let _ = c.take_pending_upload();
        c.handle_internal_event(AppEvent::Ui(UiCommand::SetModelVisibility(
            SetModelVisibilityArgs { model_id, visible },
        )));
        c.take_pending_upload()
    };
    assert!(eye(&mut c, false), "a hide asks for one upload");
    assert!(
        drawing_draws(&c.state).is_empty(),
        "a hidden model draws nothing"
    );
    assert!(!eye(&mut c, false), "no change, no upload");
    assert!(eye(&mut c, true), "a show asks for one upload");
    assert_eq!(
        drawing_draws(&c.state),
        vec![DrawingDraw::Neutral { model_id }]
    );

    // A selected Pocket that reads the drawing takes it over.
    let tp_id = add_pocket(&mut c);
    let _ = c.state.set_focus(Selection::Toolpath(tp_id));
    assert_eq!(
        drawing_draws(&c.state),
        vec![DrawingDraw::Toolpath {
            model_id,
            toolpath: tp_id
        }],
        "the drawing of the selected op keeps its state colours"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// W5: Project Save/Load Round-Trip
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn w5_project_round_trip_preserves_step_face_selection() {
    use rs_cam_core::compute::catalog::OperationConfig;
    use rs_cam_core::session::ProjectSession;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_dir =
        std::env::temp_dir().join(format!("rs_cam_wf_test_{nanos}_{}", std::process::id()));
    fs::create_dir_all(&temp_dir).unwrap();

    // Build a session with STEP model + face selection
    let model = step_model();
    let enriched = model.enriched_mesh.as_ref().unwrap().clone();
    let tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    let mut builder = ProjectSessionBuilder::new().tool(tool);
    let model_id = builder.add_model(model);

    let face_id = find_horizontal_face(&enriched);
    let tp_config = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Pocket".to_owned(),
        enabled: true,
        operation: OperationConfig::new_default(OperationType::Pocket),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
        model_id,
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
    };
    let _ = builder.add_toolpath(0, tp_config).unwrap();
    let mut session = builder.build();
    // P2.6: the face pick is a key in the op selection.
    let key = {
        let tc = &session.toolpath_configs()[0];
        session.face_pick_key(tc, model_id, face_id).unwrap()
    };
    let _ = session
        .apply(Command::EditSelection(
            rs_cam_core::session::EditSelectionArgs {
                index: 0,
                target: rs_cam_core::session::SelectionTarget::Op,
                edit: rs_cam_core::selection::SelectionEdit::AddPick(key.clone()),
            },
        ))
        .unwrap();

    // Save
    let project_path = temp_dir.join("test_project.toml");
    session.save(&project_path).unwrap();
    assert!(project_path.exists());

    // Load
    let loaded = ProjectSession::load(&project_path).unwrap();

    // Model re-imported
    assert_eq!(loaded.models().len(), 1);
    // Note: session load does not re-populate enriched_mesh for STEP models;
    // the viz layer handles that as a post-load step.

    // Face pick preserved
    let loaded_tc = &loaded.toolpath_configs()[0];
    let picks: Vec<_> = loaded_tc
        .operation
        .selection()
        .unwrap()
        .face_picks()
        .cloned()
        .collect();
    assert_eq!(picks, vec![key], "the face pick must survive a round trip");

    fs::remove_dir_all(temp_dir).unwrap();
}

// ═══════════════════════════════════════════════════════════════════════
// W6: Height System Invariants
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn w6_auto_height_defaults() {
    let config = HeightsConfig::default();
    let h = rs_cam_core::session::ToolpathHeights::from_context(
        &config,
        HeightContext::simple(10.0, 5.0),
    )
    .heights;

    // HeightContext::simple(10.0, 5.0) → stock_top=0, stock_bottom=-5, safe_z=10
    // retract = safe_z (auto) = 10
    assert!(
        (h.retract_z - 10.0).abs() < 1e-9,
        "retract_z should be 10.0, got {}",
        h.retract_z
    );
    // clearance = retract + 10 = 20
    assert!(
        (h.clearance_z - 20.0).abs() < 1e-9,
        "clearance_z should be 20.0, got {}",
        h.clearance_z
    );
    // feed = retract - 2 = 8
    assert!(
        (h.feed_z - 8.0).abs() < 1e-9,
        "feed_z should be 8.0, got {}",
        h.feed_z
    );
    // top = 0 (auto)
    assert!(
        (h.top_z - 0.0).abs() < 1e-9,
        "top_z should be 0.0, got {}",
        h.top_z
    );
    // bottom = -op_depth = -5
    assert!(
        (h.bottom_z - (-5.0)).abs() < 1e-9,
        "bottom_z should be -5.0, got {}",
        h.bottom_z
    );

    // Ordering invariant
    assert!(h.clearance_z > h.retract_z, "clearance > retract");
    assert!(h.retract_z > h.feed_z, "retract > feed");
    assert!(h.feed_z > h.top_z, "feed > top");
    assert!(h.top_z > h.bottom_z, "top > bottom");
}

#[test]
fn w6_face_top_z_overrides_auto() {
    let config = HeightsConfig::default();
    let op_depth = 5.0;
    let mut h = rs_cam_core::session::ToolpathHeights::from_context(
        &config,
        HeightContext::simple(10.0, op_depth),
    )
    .heights;

    let face_z = 15.0;
    if config.top_z.is_auto() {
        h.top_z = face_z;
        if config.bottom_z.is_auto() {
            h.bottom_z = face_z - op_depth;
        }
    }

    assert!((h.top_z - 15.0).abs() < 1e-9, "top_z should be 15.0");
    assert!((h.bottom_z - 10.0).abs() < 1e-9, "bottom_z should be 10.0");
}

#[test]
fn w6_manual_heights_override_face_z() {
    let mut config = HeightsConfig::default();
    config.top_z = HeightMode::Manual(3.0);

    let op_depth = 5.0;
    let mut h = rs_cam_core::session::ToolpathHeights::from_context(
        &config,
        HeightContext::simple(10.0, op_depth),
    )
    .heights;

    let face_z = 15.0;
    // Same logic as events.rs — only override when auto
    if config.top_z.is_auto() {
        h.top_z = face_z;
    }

    assert!(
        (h.top_z - 3.0).abs() < 1e-9,
        "Manual top_z should be 3.0 (not face_z), got {}",
        h.top_z
    );
}

#[test]
fn w6_height_ordering_with_various_depths() {
    for &(safe_z, op_depth) in &[(5.0, 2.0), (20.0, 10.0), (0.5, 0.1), (100.0, 50.0)] {
        let h = rs_cam_core::session::ToolpathHeights::from_context(
            &HeightsConfig::default(),
            HeightContext::simple(safe_z, op_depth),
        )
        .heights;
        assert!(
            h.clearance_z > h.retract_z && h.retract_z > h.feed_z && h.top_z > h.bottom_z,
            "Height ordering violated for safe_z={safe_z}, op_depth={op_depth}: \
             clearance={}, retract={}, feed={}, top={}, bottom={}",
            h.clearance_z,
            h.retract_z,
            h.feed_z,
            h.top_z,
            h.bottom_z
        );
    }
}

// ── G-OPENGUARD — unsaved edits are named before anything discards them ──
//
// F1.12. Quitting asked; File > Open / Ctrl+O and MCP `load_project`
// replaced the project just as completely and asked nothing. The GUI arm
// now routes through the SAME dialog quitting uses (that arm needs an
// `eframe::CreationContext`, so it is pinned by source in
// `tests/open_guard_asks_before_discarding_g_openguard.rs`); this is the
// decision underneath both, driven through a real controller.

/// A clean project has nothing to warn about; an edited one names what
/// would be lost, and says which of the two shapes it is.
#[test]
fn unsaved_project_summary_names_what_would_be_lost() {
    let mut c = stl_controller();
    assert_eq!(
        crate::state::unsaved_project_summary(&c.state),
        None,
        "a project with no edits has nothing to lose"
    );

    // An edit through the controller — the same call every mutation makes.
    c.state.gui.mark_edited();

    let never_saved = crate::state::unsaved_project_summary(&c.state)
        .expect("an edited project must be reported");
    assert!(
        never_saved.contains("never been saved"),
        "a project with no file on disk loses EVERYTHING, and the sentence \
         must say so; got: {never_saved}"
    );
    assert!(
        never_saved.contains("setups") && never_saved.contains("toolpaths"),
        "for that case the counts ARE what would be lost; got: {never_saved}"
    );

    // Once it has a file, what is at risk is the changes since, not the
    // whole project — and the sentence names the file they are missing
    // from instead of counting anything.
    c.state.gui.file_path = Some(std::path::PathBuf::from("/tmp/some_job.toml"));
    let saved_before = crate::state::unsaved_project_summary(&c.state)
        .expect("an edited project must be reported");
    assert!(
        saved_before.contains("/tmp/some_job.toml"),
        "the sentence must name the file the changes are missing from; got: {saved_before}"
    );
    assert!(
        !saved_before.contains("never been saved"),
        "a project WITH a file has not lost everything; got: {saved_before}"
    );

    // Saving clears it — the guard must not survive the thing that fixes it.
    c.state.gui.dirty = false;
    assert_eq!(crate::state::unsaved_project_summary(&c.state), None);
}
