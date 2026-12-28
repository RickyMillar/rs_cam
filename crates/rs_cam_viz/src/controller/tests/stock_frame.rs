//! F-024 and F-028 — the world stock bbox and the heights an identity
//! setup resolves in.

use super::*;
use rs_cam_core::compute::tool_config::ToolFact;

/// F-024 (third-site fix, 2026-05-25): end-to-end regression that the viz
/// worker simulation, when fed the controller-built world `stock_bbox`,
/// reports per-sample `axial_engagement_mm` matching the commanded DOC
/// rather than the full stock height.
///
/// This is the controller-path equivalent of
/// `compute::worker::tests::as001_viz_path_first_pass_axial_engagement_within_commanded_doc_f024`
/// — that test built the world `stock_bbox` by hand. This test builds the
/// bbox via `build_world_stock_bbox(&session)`, so it fails (per-sample
/// peak axial = ~12 mm) if the controller-side helper ever regresses to the
/// pre-fix zero-rooted construction even if the worker-side fix is intact.
#[test]
fn controller_built_stock_bbox_drives_axial_engagement_within_commanded_doc_f024() {
    use rs_cam_core::compute::stock_config::StockConfig;
    use rs_cam_core::material::{Material, WoodSpecies};
    use rs_cam_core::stock::simulation_cut::CutKinematics;
    use std::sync::atomic::AtomicBool;

    use rs_cam_core::compute::cutter::build_cutter;
    use rs_cam_core::compute::simulate::{SimGroupEntry, SimToolpathEntry};

    use crate::compute::SimulationRequest as VizSimulationRequest;

    let stock = StockConfig {
        x: 100.0,
        y: 100.0,
        z: Some(12.0),
        origin_x: -10.0,
        origin_y: -10.0,
        origin_z: -12.0,
        auto_from_model: false,
        material: Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        },
        ..StockConfig::default()
    };
    let session = ProjectSessionBuilder::new().stock(stock).build();

    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    tool.set_cutting_length(ToolFact::Stated(25.0));
    tool.set_shank_diameter(ToolFact::Stated(6.35));
    tool.set_stickout(ToolFact::Stated(45.0));
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "End Mill 6mm".to_owned();

    // First-pass-of-pocket-style linear cutting at world Z=-2. Same shape as
    // the worker-tests F-024 regression so the assertion threshold stays
    // comparable; the only difference is that we use the controller helper
    // to build the world `stock_bbox`.
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(10.0, 30.0, 5.0));
    tp.feed_to(P3::new(10.0, 30.0, -2.0), 385.0);
    for i in 0..40 {
        let x = 10.0 + (i as f64) * 1.5;
        tp.feed_to(P3::new(x, 30.0, -2.0), 770.0);
    }
    tp.rapid_to(P3::new(70.0, 30.0, 5.0));

    // World bbox via the controller helper. With the fix this respects the
    // stock origin (Z=[-12, 0]); pre-fix it was Z=[0, 12].
    let world_stock_bbox = crate::controller::events::simulation::build_world_stock_bbox(&session);

    let request = VizSimulationRequest {
        core: rs_cam_core::compute::simulate::SimulationRequest {
            groups: vec![SimGroupEntry {
                toolpaths: vec![SimToolpathEntry {
                    head: Default::default(),
                    id: ToolpathId::from_raw(1),
                    name: "AS001 Pocket Pass 1".to_owned(),
                    annotated: Arc::new(
                        rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp),
                    ),
                    tool: Arc::new(build_cutter(&tool).unwrap()),
                    tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
                    flute_count: tool.flute_count_planning(),
                    tool_summary: tool.summary(),
                    semantic_trace: None,
                    spindle_rpm: Some(18_000),
                    metrics_not_applicable: false,
                    drill_op: None,
                    operation_config_hash: 0,
                }],
                direction: rs_cam_core::dexel_stock::StockCutDirection::FromTop,
                // Identity-setup shape from `controller::events::simulation`:
                // no local bbox, so the simulator grids `stock_bbox`.
                local_stock_bbox: None,
                local_to_global: None,
                phantom_prior_stock: None,
                stock_changes: Vec::new(),
                obstacles: Ok(Default::default()),
            }],
            stock_bbox: world_stock_bbox,
            stock_top_z: world_stock_bbox.max.z,
            resolution: 1.0,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        },
        memoize_prefix: false,
        admission: rs_cam_core::budget::estimate::Admission::unbudgeted(),
        artifacts: crate::compute::ArtifactPolicy::none(),
    };

    let cancel = AtomicBool::new(false);
    let result = crate::compute::worker::execute::run_simulation_with_phase(
        &request,
        &cancel,
        |_phase| {},
        None,
    )
    .expect("viz simulation completes");

    let cut_trace = result.core.cut_trace.as_ref().expect("metric cut trace");

    let mut first_pass_axials: Vec<f64> = cut_trace
        .samples
        .iter()
        .filter(|s| s.is_cutting && s.cut_kinematics == CutKinematics::Linear)
        .filter(|s| (s.position[2] - (-2.0)).abs() < 0.5)
        .map(|s| s.axial_engagement_mm)
        .collect();
    first_pass_axials.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    assert!(
        !first_pass_axials.is_empty(),
        "expected at least one linear cutting sample near Z=-2; got 0"
    );

    let peak = *first_pass_axials.last().unwrap_or(&0.0);
    assert!(
        peak <= 3.0,
        "F-024 (third site): first-pass axial engagement with controller-built \
         world bbox should be <= 3.0 mm (commanded 2.0 + grid discretisation \
         margin); got peak = {peak:.4} mm across {} samples. If this is ~12 mm, \
         the controller is dropping `stock.origin_z` when constructing the \
         world bbox passed to the worker — see \
         `controller::events::simulation::build_world_stock_bbox` and the \
         F-024 finding notes.",
        first_pass_axials.len()
    );
}

/// F-028 viz-path follow-up regression test.
///
/// AS001-shape session (stock origin_z=-12, identity setup, auto_from_model
/// =false, world stock top at Z=0) with a Pocket toolpath on a 2D polygon
/// model. `submit_toolpath_compute` must build a `HeightContext` from the
/// **world** stock bbox, so `heights.top_z = 0.0` (world stock top) and the
/// downstream toolpath generator emits cuts at Z=-2, -4, -6 to match the
/// downstream sim path's world-frame dexel grid.
///
/// Pre-fix readings (commit `f00c733`): `heights.top_z = 12.0`,
/// `stock_bbox.max.z = 12.0`, cuts emitted at Z=10, 8, 6 → simulation peak
/// axial = 0, total removed = 0, air cut = 96 %.
///
/// Post-fix: both are 0.0 (world stock top for AS001), cuts emit at
/// Z=-2, -4, -6, simulation engages stock.
#[test]
fn as001_pocket_heights_resolve_in_world_frame_for_identity_setup_f028() {
    use rs_cam_core::compute::operation_configs::PocketConfig;
    use rs_cam_core::compute::operation_configs::PocketPattern;
    use rs_cam_core::compute::stock_config::StockConfig;
    use rs_cam_core::material::{Material, WoodSpecies};
    use rs_cam_core::polygon::Polygon2;

    let mut controller = AppController::with_backend(CapturingBackend::default());

    // 6 mm endmill matching the AS001 fixture.
    let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
    tool.diameter = 6.0;
    tool.set_cutting_length(ToolFact::Stated(25.0));
    tool.set_shank_diameter(ToolFact::Stated(6.35));
    tool.set_stickout(ToolFact::Stated(45.0));
    tool.set_flute_count(ToolFact::Stated(2));
    tool.name = "End Mill 6mm".to_owned();
    controller
        .state
        .replace_session(ProjectSessionBuilder::new().tool(tool).build());

    // AS001 stock: origin_z=-12, z=12 → world stock top at Z=0.
    let stock = StockConfig {
        x: 100.0,
        y: 100.0,
        z: Some(12.0),
        origin_x: -10.0,
        origin_y: -10.0,
        origin_z: -12.0,
        auto_from_model: false,
        material: Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        },
        ..StockConfig::default()
    };
    let _ = controller
        .state
        .apply(Command::SetStockConfig(SetStockConfigArgs {
            stock: Box::new(stock),
        }))
        .expect("the stock edit applies");

    // 2D polygon model (matches the SVG-driven AS001 pocket case).
    let model_id = controller
        .state
        .apply(Command::AddModel(AddModelArgs {
            model: Box::new(LoadedModel {
                id: rs_cam_core::ids::ModelId::from_raw(0),
                path: std::path::PathBuf::from("demo_pocket.svg"),
                name: "demo_pocket".to_owned(),
                kind: Some(ModelKind::Svg),
                mesh: None,
                items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
                    Polygon2::rectangle(20.0, 20.0, 80.0, 80.0),
                ])),
                enriched_mesh: None,
                units: Some(ModelUnits::Millimeters),
                winding_report: None,
                load_error: None,
                import_options: Default::default(),
                import_report: None,
                drawing: Default::default(),
            }),
        }))
        .expect("the session takes the model")
        .created
        .expect("the AddModel row reports the new model id");

    // AS001 pocket params: depth=6, dpp=2, stepover=2.4, feed=900, plunge=350.
    let pocket = PocketConfig {
        ramp_feed_rate: None,
        stepover: Some(2.4),
        floor: rs_cam_core::compute::floor::Floor::top(6.0),
        depth_per_pass: Some(2.0),
        feed_rate: Some(900.0),
        plunge_rate: Some(350.0),
        climb: true,
        pattern: PocketPattern::Contour,
        angle: 0.0,
        finishing_passes: 0,
        spindle_rpm: Some(18_000),
        region_ordering: rs_cam_core::compute::operation_configs::RegionOrdering::ByArea,
        selection: rs_cam_core::selection::Selection::drawing(),
        open_paths: rs_cam_core::compute::operation_configs::OpenPaths::Skip,
        cut_past_open_sides: false,
    };

    let tp_config = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "Pocket (AS001)".to_owned(),
        enabled: true,
        operation: OperationConfig::Pocket(pocket),
        dressups: Default::default(),
        heights: Default::default(),
        tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
        model_id: rs_cam_core::ids::ModelId::from_raw(model_id),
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
    let tp_idx = controller
        .state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(tp_config),
        }))
        .expect("add pocket to default setup")
        .created
        .expect("the AddToolpath row reports the new toolpath index");
    let tp_id = controller
        .state
        .session()
        .toolpath_configs()
        .get(tp_idx)
        .expect("toolpath_configs slot present after add_toolpath")
        .id;

    // Drive the production code path. The default setup is identity
    // (face_up=Top, z_rotation=Deg0).
    controller.submit_toolpath_compute(tp_id);

    let request = controller
        .compute
        .captured
        .as_ref()
        .expect("submit_toolpath_compute should have submitted a ComputeRequest");

    // WP11b: the request carries the handle, whose fields are private. The
    // handle publishes the same facts as a snapshot, which is what the
    // debug artifact has always recorded — so the claim is unchanged and
    // the reader is the one door.
    let snapshot = request.handle.request_snapshot();
    let number = |path: [&str; 2]| -> f64 {
        snapshot[path[0]][path[1]]
            .as_f64()
            .unwrap_or_else(|| panic!("the snapshot must carry {path:?}: {snapshot}"))
    };
    let bbox_number = |corner: &str, axis: &str| -> f64 {
        snapshot["stock_bbox"][corner][axis]
            .as_f64()
            .unwrap_or_else(|| panic!("the snapshot must carry stock_bbox: {snapshot}"))
    };

    // The world stock top for AS001 sits at Z=0 (origin_z=-12 + stock.z=12).
    let top_z = number(["heights", "top_z"]);
    assert!(
        top_z.abs() < 1e-9,
        "F-028 viz-path: heights.top_z must resolve to the world stock top \
         (Z=0 for AS001 identity setup); got {top_z:.6}. Pre-fix this read \
         12.0 (the local zero-rooted stock_top), and the toolpath generator \
         emitted cuts at Z=10, 8, 6 in setup-local frame. The downstream \
         viz simulation drops `local_to_global = None` for identity setups \
         (F-024 viz-worker follow-up `1dd1aa7`) so the dexel grid is rebuilt \
         in world frame — and the generator's local-frame cuts at Z=10 sat \
         10 mm above the world stock top at Z=0. Round-07 MCP smoke: \
         peak_axial=0, total_removed=0, air_cut=96 %."
    );

    // Bottom of first pass: top_z - depth_per_pass*N or full depth.
    // With heights.top_z = 0 and depth = 6 (full pocket depth), bottom = -6.
    let bottom_z = number(["heights", "bottom_z"]);
    assert!(
        (bottom_z - -6.0).abs() < 1e-9,
        "F-028 viz-path: heights.bottom_z must resolve to top_z - depth = -6 \
         for the AS001 pocket; got {bottom_z:.6}. Pre-fix this read 6.0 \
         (12 - 6 in local frame)."
    );

    let max_z = bbox_number("max", "z");
    assert!(
        max_z.abs() < 1e-9,
        "F-028 viz-path: the emission stock bbox max.z must equal the world \
         stock top (Z=0 for AS001 identity setup); got {max_z:.6}. Pre-fix \
         this read 12.0 — the controller built a zero-rooted local bbox \
         even for identity setups, and the worker then built boundary \
         rectangles in that frame."
    );

    let min_z = bbox_number("min", "z");
    assert!(
        (min_z - -12.0).abs() < 1e-9,
        "F-028 viz-path: the emission stock bbox min.z must equal \
         stock.origin_z (-12 for AS001 identity setup); got {min_z:.6}. \
         Pre-fix this read 0.0."
    );

    // XY frame: for identity setups the bbox must respect stock.origin_x/y too.
    let min_x = bbox_number("min", "x");
    let min_y = bbox_number("min", "y");
    assert!(
        (min_x - -10.0).abs() < 1e-9 && (min_y - -10.0).abs() < 1e-9,
        "F-028 viz-path: the emission stock bbox min.{{x,y}} must equal \
         stock.origin_{{x,y}} (-10, -10 for AS001 identity setup); got \
         ({min_x:.6}, {min_y:.6})."
    );
}

// ---------------------------------------------------------------------------
// Submit-time fail-hard must resolve a pending MCP `generate_toolpath`
// waiter, not strand it. Confirmed live: an MCP `generate_toolpath` call
// hung ~9 hours because `submit_toolpath_compute` returned early on a
// precondition rejection (e.g. the `DerivedRestRegions` self-reference
// check, or the `FromRemainingStock` no-prior-sim check) without ever
// invoking `notify_mcp_toolpath_complete` — that notify only fired from
// `drain_compute_results`, which never runs for a request that never
// reached the compute worker.
// ---------------------------------------------------------------------------

#[cfg(feature = "mcp")]
#[test]
fn submit_toolpath_compute_self_referential_boundary_resolves_mcp_waiter() {
    let mut controller = sample_controller();
    let source_id = ToolpathId::from_raw(0);
    let dependent_id = add_derived_rest_dependent(&mut controller, source_id);

    // Rewrite the dependent's boundary to reference itself — the
    // self-referential fail-hard precondition in `submit_toolpath_compute`.
    //
    // WP7: the whole-config row, not `SetBoundaryConfig`. The boundary
    // row runs `auto_enable_rest_analysis_for_source`, which would flip
    // the dependent's own `rest_analysis.enabled` — a field this test
    // does not intend to write.
    let (index, stored) = controller
        .state
        .session()
        .find_toolpath_config_by_id(dependent_id)
        .expect("dependent toolpath config must exist");
    let mut config = stored.clone();
    config.boundary.source = crate::state::toolpath::BoundarySource::DerivedRestRegions {
        source_toolpath_id: dependent_id,
    };
    let _ = controller
        .state
        .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
            index,
            config: Box::new(config),
        }))
        .expect("the dependent sits at a live index");

    // Register a pending MCP `generate_toolpath` waiter for this toolpath,
    // mirroring what `app/mcp.rs::mcp_generate_toolpath` does before pushing
    // the `GenerateToolpath` event.
    controller.pending_mcp = Some(crate::mcp_bridge::PendingMcpCompute::new());
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    controller
        .pending_mcp
        .as_mut()
        .expect("pending_mcp was just set")
        .toolpath
        .insert(dependent_id, tx);

    // Drive the production submit path directly (mirrors how
    // `AppEvent::GenerateToolpath` is dispatched in `controller/events/mod.rs`).
    controller.submit_toolpath_compute(dependent_id);

    // The MCP oneshot must already be resolved — no drain step should be
    // required, because this request never reached the compute worker.
    let response = rx.try_recv().expect(
        "submit-time fail-hard must resolve the pending MCP oneshot immediately, \
         not leave the caller waiting on a compute result that will never arrive",
    );
    let payload = response
        .result
        .expect("mcp response should carry an Ok(json) payload describing the error");
    assert!(
        payload.contains("own rest regions"),
        "mcp error payload should describe the self-referential boundary rejection, got: {payload}"
    );

    let rt = controller
        .state
        .gui
        .toolpath_rt
        .get(&dependent_id)
        .expect("dependent runtime should exist after fail-hard");
    assert!(
        matches!(
            &rt.run.status(),
            crate::state::toolpath::ComputeStatus::Error(e) if e.contains("own rest regions")
        ),
        "toolpath runtime status should be Error mentioning the self-reference, got {:?}",
        rt.run.status()
    );

    // The pending_mcp map must no longer hold this toolpath's sender —
    // `notify_mcp_toolpath_complete` removes it on resolution.
    assert!(
        !controller
            .pending_mcp
            .as_ref()
            .expect("pending_mcp still set")
            .toolpath
            .contains_key(&dependent_id),
        "resolved MCP waiter should be removed from the pending map"
    );
}

/// Row 46: the deviation colours of the GUI viewer. The button "Run
/// Simulation" submits to the REAL worker. Each program cuts its model
/// exactly, so each deviation is zero. A stock-relative composite mesh
/// against a model in another frame gives the offset between the frames.
mod the_deviation_model_is_in_the_stock_frame {
    use std::time::{Duration, Instant};

    use rs_cam_core::compute::StockConfig;
    use rs_cam_core::compute::transform::{FaceUp, Pt, ZRotation};
    use rs_cam_core::mesh::TriangleMesh;
    use rs_cam_core::ops::drill_op::OpData;
    use rs_cam_core::session::{SetSimulationResolutionArgs, SimulationResolution};
    use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

    use crate::compute::ThreadedComputeBackend;

    use super::*;

    /// The stock and the box of the model (mm).
    const SIZE: [f64; 3] = [40.0, 30.0, 20.0];
    /// The pocket of the top face: X 0 to 16, Y 0 to 12, floor at Z 14.
    const TOP: [f64; 3] = [16.0, 12.0, 14.0];
    /// The pocket of the bottom face: X 26 to 40, Y 18 to 30, floor at Z 6.
    const BOTTOM: [f64; 3] = [26.0, 18.0, 6.0];
    /// The tool radius and the simulation cell (mm).
    const RADIUS: f64 = 3.0;
    const CELL: f64 = 0.5;
    /// A vertex counts when it is this far from each wall (mm). Then it is
    /// on a floor or on a face, and not on the fillet that the round tool
    /// leaves in the corner.
    const FROM_WALL: f64 = RADIUS / 2.0;

    /// One setup of a program: it cuts the pocket of the face that is up.
    type Turn = (FaceUp, ZRotation);

    /// The model at `origin`: closed boxes that together are the stock less
    /// the pockets that `turns` cut.
    fn model(origin: [f64; 3], turns: &[Turn]) -> TriangleMesh {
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
        let [x, y, z] = SIZE;
        let cut = |face: FaceUp| turns.iter().any(|(up, _)| *up == face);
        let top = if cut(FaceUp::Top) { TOP[2] } else { z };
        let bottom = if cut(FaceUp::Bottom) { BOTTOM[2] } else { 0.0 };
        let boxes = [
            ([0.0, 0.0, 0.0], [TOP[0], TOP[1], top]),
            ([0.0, TOP[1], 0.0], [TOP[0], y, z]),
            ([TOP[0], 0.0, 0.0], [BOTTOM[0], y, z]),
            ([BOTTOM[0], 0.0, 0.0], [x, BOTTOM[1], z]),
            ([BOTTOM[0], BOTTOM[1], bottom], [x, y, z]),
        ];
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for (lo, hi) in boxes {
            let base = u32::try_from(vertices.len()).expect("a small mesh");
            for corner in 0..8 {
                let at = |axis: usize| {
                    let side = if corner >> axis & 1 == 0 { lo } else { hi };
                    side[axis] + origin[axis]
                };
                vertices.push(P3::new(at(0), at(1), at(2)));
            }
            triangles.extend(FACETS.map(|facet| facet.map(|i| base + i)));
        }
        TriangleMesh::from_raw(vertices, triangles)
    }

    /// The rows that cut the pocket of `face`, stock-relative.
    fn rows(face: FaceUp) -> Vec<P3> {
        let [x, y, z] = SIZE;
        let top = face == FaceUp::Top;
        let (out, wall, first, floor, clear) = if top {
            (-2.0 * RADIUS, TOP[0] - RADIUS, 0.0, TOP[2], z + 5.0)
        } else {
            (
                x + 2.0 * RADIUS,
                BOTTOM[0] + RADIUS,
                BOTTOM[1] + RADIUS,
                BOTTOM[2],
                -5.0,
            )
        };
        let last = if top { TOP[1] - RADIUS } else { y };
        let steps = (last - first).round() as usize;
        let mut points = vec![P3::new(out, first, clear), P3::new(out, first, floor)];
        for i in 0..=steps {
            let row = first + i as f64;
            points.extend([out, wall, out].map(|px| P3::new(px, row, floor)));
        }
        points.push(P3::new(out, last, clear));
        points
    }

    /// The largest deviation (mm) on the faces and the floors, after "Run
    /// Simulation" of the program of `turns` on a stock at `origin`.
    fn largest_deviation(origin: [f64; 3], turns: &[Turn]) -> f32 {
        largest_deviation_beside(origin, turns, None)
    }

    /// [`largest_deviation`] in a project whose first model is `unused`: no
    /// operation reads it.
    fn largest_deviation_beside(
        origin: [f64; 3],
        turns: &[Turn],
        unused: Option<TriangleMesh>,
    ) -> f32 {
        let mut stock = StockConfig {
            x: SIZE[0],
            y: SIZE[1],
            z: Some(SIZE[2]),
            origin_x: origin[0],
            origin_y: origin[1],
            origin_z: origin[2],
            auto_from_model: false,
            ..StockConfig::default()
        };
        rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
        let mut tool = ToolConfig::test_default(ToolId::from_raw(1), ToolType::EndMill);
        tool.diameter = 2.0 * RADIUS;
        let mut builder = ProjectSessionBuilder::new().stock(stock).tool(tool);
        let loaded = |name: &str, mesh: TriangleMesh| LoadedModel {
            id: rs_cam_core::ids::ModelId::from_raw(0),
            path: std::path::PathBuf::from(format!("{name}.stl")),
            name: name.to_owned(),
            kind: Some(ModelKind::Stl),
            mesh: Some(Arc::new(mesh)),
            items: Default::default(),
            enriched_mesh: None,
            units: Some(ModelUnits::Millimeters),
            winding_report: None,
            load_error: None,
            import_options: Default::default(),
            import_report: None,
            drawing: Default::default(),
        };
        if let Some(mesh) = unused {
            let _ = builder.add_model(loaded("Unused", mesh));
        }
        let model_id = builder.add_model(loaded("Part", model(origin, turns)));
        for (i, (face_up, _)) in turns.iter().enumerate() {
            let setup = if i == 0 {
                assert_eq!(*face_up, FaceUp::Top, "the first setup is a Top setup");
                0
            } else {
                builder.add_setup(format!("Setup {i}"), *face_up)
            };
            let config = ToolpathConfig {
                shoe: Default::default(),
                feeds_lock: Default::default(),
                id: ToolpathId::from_raw(i),
                name: format!("Op {i}"),
                enabled: true,
                operation: rs_cam_core::compute::fixture_values::fixture_op(
                    rs_cam_core::compute::catalog::OperationType::Adaptive3d,
                ),
                dressups: Default::default(),
                heights: Default::default(),
                tool_id: Some(ToolId::from_raw(1)),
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
            let _ = builder.add_toolpath(setup, config).expect("a new op");
        }
        let mut controller = AppController::with_backend(ThreadedComputeBackend::new());
        controller.state.replace_session(builder.build());
        for (setup_index, (_, z_rotation)) in turns.iter().enumerate() {
            let _ = controller
                .apply(Command::SetSetupRotation(SetSetupRotationArgs {
                    setup_index,
                    z_rotation: *z_rotation,
                }))
                .expect("the session takes the rotation");
        }
        let _ = controller
            .apply(Command::SetSimulationResolution(
                SetSimulationResolutionArgs {
                    resolution: SimulationResolution::Fixed(CELL),
                },
            ))
            .expect("the session takes the cell");

        for (index, (face_up, z_rotation)) in turns.iter().enumerate() {
            let info = controller
                .state
                .session()
                .setup_transform_info(*face_up, *z_rotation);
            // An identity setup emits in the world frame, and a turned
            // setup in its own frame.
            let emitted = |p: P3| {
                let world = info.stock_rel_to_world(Pt::new(p));
                if info.needs_transform() {
                    info.world_to_local(world).into_inner()
                } else {
                    world.into_inner()
                }
            };
            let mut toolpath = Toolpath::new();
            for (i, p) in rows(*face_up).into_iter().enumerate() {
                if i == 0 {
                    toolpath.rapid_to(emitted(p));
                } else {
                    toolpath.feed_to(emitted(p), 1000.0);
                }
            }
            let revision = controller.state.session().toolpath_revision_at(index);
            let _ = controller
                .apply(Command::AdoptResult(AdoptResultArgs {
                    index,
                    revision,
                    result: Box::new(ToolpathComputeResult {
                        op_data: OpData::Toolpath(Arc::new(AnnotatedToolpath::new(toolpath))),
                        ..core_result()
                    }),
                }))
                .expect("the session takes the result");
        }

        controller.handle_internal_event(AppEvent::RunSimulation);
        let start = Instant::now();
        while controller
            .state
            .simulation
            .playback
            .display_deviations
            .is_none()
        {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "the worker gives the deviations"
            );
            std::thread::sleep(Duration::from_millis(5));
            controller.drain_compute_results();
        }

        let simulation = &controller.state.simulation;
        let mesh = &simulation.results.as_ref().expect("the run landed").mesh;
        let deviations = simulation
            .playback
            .display_deviations
            .as_ref()
            .expect("read above");
        assert_eq!(mesh.vertices.len(), 3 * deviations.len());
        let clear_of = |v: f64, walls: [f64; 4]| walls.iter().all(|w| (v - w).abs() > FROM_WALL);
        let mut floors = [0_usize; 2];
        let mut largest = 0.0_f32;
        for (vertex, deviation) in mesh.vertices.as_chunks::<3>().0.iter().zip(deviations) {
            let [x, y, z] = [vertex[0], vertex[1], vertex[2]].map(f64::from);
            if clear_of(x, [0.0, TOP[0], BOTTOM[0], SIZE[0]])
                && clear_of(y, [0.0, TOP[1], BOTTOM[1], SIZE[1]])
            {
                floors[0] += usize::from((z - TOP[2]).abs() < CELL);
                floors[1] += usize::from((z - BOTTOM[2]).abs() < CELL);
                if deviation.abs() > largest.abs() {
                    largest = *deviation;
                }
            }
        }
        for (floor, face) in floors.into_iter().zip([FaceUp::Top, FaceUp::Bottom]) {
            let is_cut = turns.iter().any(|(up, _)| *up == face);
            assert_eq!(floor > 100, is_cut, "{face:?}: {floor} floor vertices");
        }
        largest
    }

    /// The simulated Z is an `f32`, so an exact cut has this error or less.
    const EXACT: f32 = 1e-3;

    /// a. An identity setup, with an origin on each axis alone and on all.
    #[test]
    fn an_exact_cut_has_no_deviation_at_any_stock_origin_g_devframe() {
        let found: Vec<([f64; 3], f32)> = [
            [0.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [0.0, -4.0, 0.0],
            [0.0, 0.0, 3.0],
            [5.0, -4.0, 3.0],
        ]
        .into_iter()
        .map(|origin| {
            let turns = [(FaceUp::Top, ZRotation::Deg0)];
            (origin, largest_deviation(origin, &turns))
        })
        .collect();
        assert!(found.iter().all(|(_, d)| d.abs() <= EXACT), "{found:?}");
    }

    /// b. A turned setup, and a second setup that is flipped (and turned).
    #[test]
    fn an_exact_cut_has_no_deviation_in_turned_and_flipped_setups_g_devframe() {
        let found: Vec<(Vec<Turn>, f32)> = [
            vec![(FaceUp::Top, ZRotation::Deg90)],
            vec![(FaceUp::Top, ZRotation::Deg180)],
            vec![
                (FaceUp::Top, ZRotation::Deg0),
                (FaceUp::Bottom, ZRotation::Deg0),
            ],
            vec![
                (FaceUp::Top, ZRotation::Deg180),
                (FaceUp::Bottom, ZRotation::Deg90),
            ],
        ]
        .into_iter()
        .map(|turns| {
            let deviation = largest_deviation([5.0, -4.0, 3.0], &turns);
            (turns, deviation)
        })
        .collect();
        assert!(found.iter().all(|(_, d)| d.abs() <= EXACT), "{found:?}");
    }

    /// Row 48: the deviation is that of the model that the operation cuts.
    /// The first model of the project is the block with no pocket, and no
    /// operation reads it. A run that compares with it reads each pocket
    /// floor as an overcut.
    #[test]
    fn the_deviation_is_against_the_model_that_the_run_cuts_row48() {
        let turns = [
            (FaceUp::Top, ZRotation::Deg0),
            (FaceUp::Bottom, ZRotation::Deg0),
        ];
        let found: Vec<([f64; 3], f32)> = [[0.0, 0.0, 0.0], [5.0, -4.0, 3.0]]
            .into_iter()
            .map(|origin| {
                let unused = model(origin, &[]);
                let deviation = largest_deviation_beside(origin, &turns, Some(unused));
                (origin, deviation)
            })
            .collect();
        assert!(found.iter().all(|(_, d)| d.abs() <= EXACT), "{found:?}");
    }
}
