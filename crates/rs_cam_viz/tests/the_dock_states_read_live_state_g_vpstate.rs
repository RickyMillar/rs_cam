//! G-VPSTATE: the viewport dock reads live state (viewport redesign, phases
//! 3 and 4).
//!
//! - (a) each of the seven `RowState` arms is reachable from a state
//!   fixture: Computing from a running job, Stale from an epoch bump,
//!   Failed from a recorded error;
//! - (b) a `Compute & show` result tagged with an old target or an old mode
//!   does not take over the rendering;
//! - (c) `Compute` and `Compute & show` have two distinct outcomes;
//! - (d) every active colour encoding has a real legend line, over at least
//!   seven distinct encodings;
//! - (e) at 320 × 600 pt with six legends, the dock stack stays inside its
//!   height budget and the open Moves chip popover stays inside the
//!   viewport; in Simulation with results the dock is at most two control
//!   lines (Stage 6 ruling L10);
//! - (f) Tab walks the bar controls left to right; a click outside closes
//!   the chip popover; `Escape` closes one surface at a time (the rest
//!   confirm, then the chip popover);
//! - (g) the compact legend (operator ruling 2026-10-02): it never covers
//!   the dock or the view cube corner at any common viewport size, its
//!   caveat lines paint only in the popover that a click on a chip opens
//!   (Stage 6 P4), and folded it is one `Legend (n)` chip;
//! - (h) R5b: the projection toggle under the view cube reads the camera
//!   projection: a click on the choice not in force sends one
//!   `ToggleProjection`, a click on the choice in force sends nothing.
//!
//! Two mirrored render colours and the rest ramp top are pinned against
//! their render sources, so the legend cannot drift from the picture.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rs_cam_core::ToolpathId;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::maps::grid::GridSpec;
use rs_cam_core::maps::rest_heatmap_mesh::{rest_grid_to_heatmap_mesh, rest_ramp_color};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddToolpathArgs, AdoptResultArgs, Command, InvalidateStockArgs, LoadedModel,
    ProjectSessionBuilder, ToolpathConfig,
};
use rs_cam_core::stock::collision::{CollisionEvent, CollisionKind, CollisionReport};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_core::surface::rest_field::RestGrid;
use rs_cam_core::toolpath::Toolpath;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_viz::render::camera::ProjectionMode;
use rs_cam_viz::state::job::{ModelKind, ModelUnits};
use rs_cam_viz::state::overlays::OverlayPanelState;
use rs_cam_viz::state::runtime::{ReachStatus, ToolpathRun, ToolpathRuntime};
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::state::simulation::SimulationResults;
use rs_cam_viz::state::toolpath::ToolpathResult;
use rs_cam_viz::state::viewport::ToolpathColorMode;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::overlays::legend_rail::{self, POPOVER_AREA_ID, RailLine, mirrored};
use rs_cam_viz::ui::overlays::live::{JobLane, Recovery};
use rs_cam_viz::ui::overlays::panel::{self, ComputeOutcome, RowState, ShowSettle};
use rs_cam_viz::ui::overlays::registry::{self, OverlaySurface};
use rs_cam_viz::ui::viewport_overlay::{self, DOCK_AREA_ID};
use rs_cam_viz::ui::{AppEvent, automation, tokens};

// ── fixtures ─────────────────────────────────────────────────────────

const TOOL: usize = 1;
const MODEL: usize = 4;

fn source(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert!(
        text.len() > 500,
        "{} is too short to be the file this scan means",
        path.display()
    );
    text
}

/// The GPU upload pass as one text: `app/gpu_upload.rs` and every slot file
/// in `app/gpu_upload/` (F132 split the pass by slot).
fn upload_source() -> String {
    let mut text = source("src/app/gpu_upload.rs");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/gpu_upload");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "{} holds no slot file", dir.display());
    for file in files {
        text.push('\n');
        text.push_str(
            &std::fs::read_to_string(&file)
                .unwrap_or_else(|e| panic!("read {}: {e}", file.display())),
        );
    }
    text
}

fn row(id: &str) -> &'static registry::OverlayRow {
    registry::row(id).unwrap_or_else(|| panic!("registry row `{id}` is gone"))
}

fn state_of(state: &AppState, id: &str) -> RowState {
    RowState::of(state, row(id))
}

/// A Toolpaths state with one tool and one 2D model, and no toolpath.
fn fresh_state() -> AppState {
    let mut state = AppState::new();
    let mut tool = ToolConfig::test_default(ToolId::from_raw(TOOL), ToolType::EndMill);
    tool.diameter = 6.0;
    state.replace_session(
        ProjectSessionBuilder::new()
            .tool(tool)
            .model(LoadedModel {
                id: rs_cam_core::ids::ModelId::from_raw(MODEL),
                path: PathBuf::from("model.svg"),
                name: "2D".to_owned(),
                kind: Some(ModelKind::Svg),
                mesh: None,
                items: Arc::new(rs_cam_core::selection::ItemSet::from_polygons(vec![
                    Polygon2::rectangle(-10.0, -10.0, 10.0, 10.0),
                ])),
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
    // O4: the app starts in Setup. Through `switch_workspace`, so the
    // fixture shows the Toolpaths default column.
    registry::switch_workspace(&mut state, Workspace::Toolpaths);
    state
}

fn config(name: &str) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: name.to_owned(),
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

fn sample_path() -> Toolpath {
    let mut path = Toolpath::new();
    path.rapid_to(P3::new(0.0, 0.0, 5.0));
    path.feed_to(P3::new(10.0, 0.0, -1.0), 600.0);
    path.feed_to(P3::new(10.0, 10.0, -1.0), 600.0);
    path.rapid_to(P3::new(10.0, 10.0, 5.0));
    path
}

/// A 5 × 5 rest grid with one outlier, so its 95th percentile is well
/// under its maximum.
fn rest_grid() -> RestGrid {
    let spec = GridSpec {
        nx: 5,
        ny: 5,
        origin_x: 0.0,
        origin_y: 0.0,
        cell_mm: 1.0,
    };
    let mut rest: Vec<f32> = (0..25).map(|i| 0.2 + 0.05 * i as f32).collect();
    rest[0] = f32::NAN;
    rest[24] = 10.0;
    let mut surface_z = vec![0.0_f32; 25];
    surface_z[7] = f32::NAN;
    RestGrid {
        grid: spec,
        rest,
        surface_z,
        threshold: 0.3,
    }
}

fn annotated(with_grid: bool) -> AnnotatedToolpath {
    let mut annotated = AnnotatedToolpath::new(sample_path());
    if with_grid {
        annotated.produced.rest_grid = Some(Arc::new(rest_grid()));
    }
    annotated
}

/// Add one toolpath and select it. `generated` puts a result in the core
/// cache; the viz store always holds a drawable copy, so without the core
/// result the toolpath reads `EditedSince`.
fn add_selected(state: &mut AppState, with_grid: bool, generated: bool) -> ToolpathId {
    let index = state
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 0,
            config: Box::new(config("Finish")),
        }))
        .unwrap()
        .created
        .expect("the AddToolpath row reports the new index");
    let id = state.session().toolpath_configs()[index].id;
    let mut rt = ToolpathRuntime::new(true);
    rt.run = rs_cam_viz::state::runtime::ToolpathRun::Done(ToolpathResult {
        annotated: Arc::new(annotated(with_grid)),
        stats: Default::default(),
        debug_trace: None,
        semantic_trace: None,
        debug_trace_path: None,
        drill_op: None,
        lineage: std::sync::Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
    });
    state.gui.toolpath_rt.insert(id, rt);
    if generated {
        let revision = state.session().toolpath_revision_at(index);
        let _effects =
            state
                .apply(Command::AdoptResult(AdoptResultArgs {
                    index,
                    revision,
                    result: Box::new(rs_cam_core::session::ToolpathComputeResult {
                        op_data: rs_cam_core::ops::drill_op::OpData::Toolpath(Arc::new(annotated(
                            with_grid,
                        ))),
                        stats: Default::default(),
                        debug_trace: None,
                        semantic_trace: None,
                        provenance: rs_cam_core::session::ResultProvenance::Dressed,
                        lineage: std::sync::Arc::new(
                            rs_cam_core::trace::lineage::Lineage::unrecorded(),
                        ),
                    }),
                }))
                .expect("the index is in range");
    }
    let _ = state.set_focus(Selection::Toolpath(id));
    id
}

fn report(collisions: usize) -> CollisionReport {
    CollisionReport {
        collisions: (0..collisions)
            .map(|i| CollisionEvent {
                move_index: i,
                position: P3::new(i as f64, 0.0, 0.0),
                penetration_depth: 0.5,
                segment: rs_cam_core::tool::body::ZoneKind::Contact(
                    rs_cam_core::tool::body::ContactKind::Holder,
                ),
                kind: CollisionKind::Workpiece,
            })
            .collect(),
        min_safe_stickout: 30.0,
    }
}

/// A collision check that landed at the current epoch.
fn land_collision_check(state: &mut AppState, collisions: usize) {
    state.simulation.submitted_collision_epoch = None;
    state.simulation.checks.collision_report = Some(report(collisions));
    state.simulation.checks.checked_at_epoch = Some(state.session().simulation_epoch());
}

// ── (a) the seven arms ───────────────────────────────────────────────

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn every_row_state_arm_is_reachable_from_live_state_g_vpstate() {
    let mut seen: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut record = |state: RowState, case: &str| {
        seen.insert(state.name(), case.to_owned());
        state
    };

    // Showing and Blocked: the plain registry answers.
    let state = fresh_state();
    let grid = record(state_of(&state, "grid"), "grid, default on");
    assert_eq!(grid, RowState::Showing);
    let model = record(state_of(&state, "model"), "no 3D model");
    assert!(matches!(model, RowState::Blocked { .. }), "{model:?}");

    // Needs compute: no collision check has run.
    let needs = record(state_of(&state, "collisions"), "no check");
    assert!(
        matches!(needs, RowState::NeedsCompute { action, .. } if action == registry::OverlayAction::RunCollisionCheck),
        "{needs:?}"
    );

    // Computing from a running job: the submit stamp of the check.
    let mut state = fresh_state();
    state.simulation.submitted_collision_epoch = Some(state.session().simulation_epoch());
    let computing = record(state_of(&state, "collisions"), "check submitted");
    assert!(
        matches!(
            computing,
            RowState::Computing {
                lane: JobLane::Analysis,
                ..
            }
        ),
        "{computing:?}"
    );

    // Off: the check landed, current, flag off.
    let mut state = fresh_state();
    land_collision_check(&mut state, 0);
    state.viewport.show_collisions = false;
    let off = record(state_of(&state, "collisions"), "check landed");
    assert_eq!(off, RowState::Off);

    // Stale from an epoch bump: any stock edit drops the simulation.
    let before = state.session().simulation_epoch();
    let _effects = state
        .apply(Command::InvalidateStock(InvalidateStockArgs))
        .unwrap();
    assert!(
        state.session().simulation_epoch() > before,
        "non-vacuity: InvalidateStock no longer moves the simulation epoch"
    );
    let stale = record(state_of(&state, "collisions"), "epoch bumped");
    assert!(
        matches!(
            stale,
            RowState::Stale {
                recovery: Some(Recovery::RunCollisionCheck),
                ..
            }
        ),
        "{stale:?}"
    );

    // Reach: Computing and Failed for the selection.
    let mut state = fresh_state();
    let id = ToolpathId::from_raw(7);
    let _ = state.set_focus(Selection::Toolpath(id));
    state.gui.reach_overlay.toolpath = Some(id);
    state.gui.reach_overlay.status = ReachStatus::Computing;
    let reach_computing = state_of(&state, "reach_map");
    assert!(
        matches!(
            reach_computing,
            RowState::Computing {
                lane: JobLane::Reach,
                switchable: true
            }
        ),
        "inventory §2.3 item 1: a computing walk must not read as Ready: {reach_computing:?}"
    );

    let message = "the drop-cutter walk found no surface";
    state.gui.reach_overlay.status = ReachStatus::Failed(message.to_owned());
    let failed = record(state_of(&state, "reach_map"), "reach walk failed");
    match &failed {
        RowState::Failed {
            message: shown,
            recovery: Recovery::RetryReach,
        } => assert_eq!(shown, message, "the failure text must be verbatim"),
        other => panic!("inventory §2.3 item 2: a failed walk reads {other:?}"),
    }
    // The MCP refusal carries the same failure, not "select a finishing
    // operation".
    let reason = row("reach_map")
        .precondition(&state)
        .reason()
        .map(str::to_owned)
        .unwrap_or_default();
    assert!(
        reason.contains(message),
        "the reach precondition reason does not carry the failure: {reason}"
    );
    // Retry forgets the key; the scheduler asks again.
    let mut events = Vec::new();
    panel::run_recovery(&mut state, &mut events, Recovery::RetryReach);
    assert_eq!(state.gui.reach_overlay.toolpath, None);
    assert!(
        events.is_empty(),
        "Retry must start no compute from the draw loop"
    );

    assert_eq!(
        seen.keys().copied().collect::<Vec<_>>(),
        vec![
            "blocked",
            "computing",
            "failed",
            "needs_compute",
            "off",
            "showing",
            "stale"
        ],
        "every RowState arm must be reachable: {seen:?}"
    );
}

/// The rest row reads the one freshness answer of the selected toolpath.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn the_rest_row_reads_toolpath_freshness_g_vpstate() {
    let mut state = fresh_state();
    let id = add_selected(&mut state, true, true);
    assert_eq!(state_of(&state, "rest_heatmap"), RowState::Off);

    state.gui.toolpath_rt.get_mut(&id).unwrap().run = ToolpathRun::Computing;
    assert!(matches!(
        state_of(&state, "rest_heatmap"),
        RowState::Computing {
            lane: JobLane::Toolpath,
            ..
        }
    ));

    state.gui.toolpath_rt.get_mut(&id).unwrap().run =
        ToolpathRun::Failed("pocket found no region".to_owned());
    assert!(matches!(
        state_of(&state, "rest_heatmap"),
        RowState::Failed {
            recovery: Recovery::Generate(failed),
            ..
        } if failed == id
    ));

    // EditedSince: the viz store holds the old grid, the core holds none.
    let mut state = fresh_state();
    let id = add_selected(&mut state, true, false);
    match state_of(&state, "rest_heatmap") {
        RowState::Stale { note, recovery } => {
            assert!(
                note.contains("#1"),
                "the stale line names the toolpath: {note}"
            );
            assert_eq!(recovery, Some(Recovery::Generate(id)));
        }
        other => panic!("inventory §2.3 item 7: an edited rest grid reads {other:?}"),
    }
}

// ── (b) a late result does not take over ─────────────────────────────

#[test]
fn a_result_for_an_old_target_does_not_take_over_g_vpstate() {
    let mut state = fresh_state();
    let _ = state.set_focus(Selection::Toolpath(ToolpathId::from_raw(1)));
    assert!(!state.viewport.show_collisions, "fixture precondition");
    let mut events = Vec::new();
    assert!(panel::request_compute(
        &mut state,
        &mut events,
        row("collisions"),
        ComputeOutcome::ComputeAndShow
    ));
    let request = state
        .overlays
        .pending_show
        .clone()
        .expect("the request is tagged");
    assert_eq!(request.target, Some(ToolpathId::from_raw(1)));
    assert_eq!(request.preferred, None);

    // The operator moves on while the check runs.
    let _ = state.set_focus(Selection::Toolpath(ToolpathId::from_raw(2)));
    state.simulation.submitted_collision_epoch = Some(state.session().simulation_epoch());
    land_collision_check(&mut state, 3);
    assert_eq!(panel::settle_pending_show(&mut state), ShowSettle::Dropped);
    assert!(
        !state.viewport.show_collisions,
        "a result tagged with the old target switched the row on"
    );
    assert!(state.overlays.pending_show.is_none());

    // The mode tag: the operator chose Off for the model while the rest
    // grid computed.
    let mut state = fresh_state();
    let id = ToolpathId::from_raw(9);
    let _ = state.set_focus(Selection::Toolpath(id));
    assert!(
        state.viewport.show_reach_map,
        "fixture: Reach is the default"
    );
    let mut events = Vec::new();
    // The rest button opens the confirm and starts nothing.
    assert!(panel::request_compute(
        &mut state,
        &mut events,
        row("rest_heatmap"),
        ComputeOutcome::ComputeAndShow
    ));
    assert_eq!(state.overlays.rest_confirm, Some(id));
    assert!(events.is_empty(), "the confirm must come before the work");
    assert!(state.overlays.pending_show.is_none());

    panel::compute_rest(&mut state, &mut events, id, ComputeOutcome::ComputeAndShow);
    assert!(matches!(events.as_slice(), [AppEvent::GenerateToolpath(t)] if *t == id));
    assert_eq!(state.overlays.rest_confirm, None);
    assert_eq!(
        state
            .overlays
            .pending_show
            .as_ref()
            .and_then(|p| p.preferred),
        Some("reach_map")
    );
    registry::clear_surface(&mut state, OverlaySurface::Model);
    assert_eq!(panel::settle_pending_show(&mut state), ShowSettle::Dropped);
    assert!(!state.viewport.show_rest_heatmap && !state.viewport.show_reach_map);
}

// ── (c) two outcomes ─────────────────────────────────────────────────

#[test]
fn compute_and_compute_and_show_have_distinct_outcomes_g_vpstate() {
    // Compute: the work runs, the flag stays off.
    let mut state = fresh_state();
    let mut events = Vec::new();
    assert!(panel::request_compute(
        &mut state,
        &mut events,
        row("collisions"),
        ComputeOutcome::ComputeOnly
    ));
    assert!(matches!(events.as_slice(), [AppEvent::RunCollisionCheck]));
    assert!(state.overlays.pending_show.is_none());
    land_collision_check(&mut state, 2);
    assert_eq!(
        panel::settle_pending_show(&mut state),
        ShowSettle::NoRequest
    );
    assert!(
        !state.viewport.show_collisions,
        "Compute switched the row on"
    );

    // Compute & show: the same work, and the row goes on when it lands.
    let mut state = fresh_state();
    let mut events = Vec::new();
    assert!(panel::request_compute(
        &mut state,
        &mut events,
        row("collisions"),
        ComputeOutcome::ComputeAndShow
    ));
    assert!(matches!(events.as_slice(), [AppEvent::RunCollisionCheck]));
    assert!(
        !state.viewport.show_collisions,
        "the row must not go on at the click"
    );
    state.simulation.submitted_collision_epoch = Some(state.session().simulation_epoch());
    assert_eq!(panel::settle_pending_show(&mut state), ShowSettle::Waiting);
    assert!(state.overlays.pending_show.as_ref().unwrap().seen_computing);
    land_collision_check(&mut state, 2);
    assert_eq!(panel::settle_pending_show(&mut state), ShowSettle::Applied);
    assert!(state.viewport.show_collisions);

    // A run that ends with no data ends the request.
    let mut state = fresh_state();
    let mut events = Vec::new();
    panel::request_compute(
        &mut state,
        &mut events,
        row("collisions"),
        ComputeOutcome::ComputeAndShow,
    );
    state.simulation.submitted_collision_epoch = Some(0);
    panel::settle_pending_show(&mut state);
    state.simulation.submitted_collision_epoch = None;
    assert_eq!(panel::settle_pending_show(&mut state), ShowSettle::Dropped);
    assert!(!state.viewport.show_collisions);
}

/// Q2 of MOCKUPS §12. `AutoEnableRestAnalysis` drops the toolpath result
/// only, so it never clears the simulation; the plan that the generation
/// starts may run it again. The confirm says "may".
#[test]
fn the_rest_confirm_says_may_g_vpstate() {
    assert!(panel::REST_CONFIRM_CONSEQUENCE.contains(" may "));
    assert!(!panel::REST_CONFIRM_CONSEQUENCE.contains(" will "));
    let config = source("../rs_cam_core/src/session/mutation/config.rs");
    let start = config
        .find("fn auto_enable_rest_analysis_for_source(")
        .expect("the rest setter moved");
    let body: String = config[start..]
        .lines()
        .take(26)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        body.contains("session.drop_result(idx)") && !body.contains("drop_simulation"),
        "the rest setter now clears the simulation; the confirm must say `will`:\n{body}"
    );
}

// ── (d) every active encoding has a real legend ──────────────────────

fn legend_fixture() -> AppState {
    let mut state = fresh_state();
    add_selected(&mut state, true, true);
    registry::set_overlay(&mut state, row("rest_heatmap"), true);
    land_collision_check(&mut state, 3);
    registry::set_overlay(&mut state, row("collisions"), true);
    // Live look round 3: the height planes row is off by default; pin it.
    registry::set_overlay(&mut state, row("height_planes"), true);
    state
}

#[test]
fn every_active_encoding_has_a_real_legend_g_vpstate() {
    let mut keys = std::collections::BTreeSet::new();
    let palette = legend_fixture();
    let mut engagement = legend_fixture();
    registry::set_overlay(&mut engagement, row("move_colour_engagement"), true);
    assert_eq!(
        engagement.viewport.toolpath_color_mode,
        ToolpathColorMode::Engagement
    );

    for state in [&palette, &engagement] {
        let lines = legend_rail::active_lines(state);
        assert!(
            lines.len() >= 5,
            "the fixture draws only {} rail lines: {lines:?}",
            lines.len()
        );
        for line in &lines {
            assert!(
                line.is_encoding(),
                "a status line in a fixture that draws: {line:?}"
            );
            let name = legend_rail::line_name(state, line);
            assert!(
                name.contains('\u{00B7}'),
                "the legend `{name}` names no target"
            );
            if let RailLine::Categories(kind) = line {
                let entries = legend_rail::category_entries(state, *kind);
                assert!(
                    !entries.is_empty() && entries.iter().all(|(label, _)| !label.is_empty()),
                    "the {name} legend has no categories"
                );
            }
            keys.insert(line.key());
        }
    }
    assert!(
        keys.len() >= 7,
        "non-vacuity: only {} distinct encodings across the two fixtures: {keys:?}",
        keys.len()
    );
    for key in [
        "Toolpaths",
        "Moves",
        "Entry markers",
        "Height planes",
        "Collisions",
    ] {
        assert!(keys.contains(key), "the {key} legend is missing: {keys:?}");
    }
    let rail = source("src/ui/overlays/legend_rail.rs");
    assert!(
        !rail.contains("NameOnly"),
        "the name-only legend kind is back"
    );
}

/// G-B2: the legend names the capped-move dash only when a drawn toolpath
/// holds a capped move. With no cap, no line of the rail carries it.
#[test]
fn the_capped_move_entry_shows_only_with_a_cap_g_b2() {
    let has_entry = |state: &AppState| {
        legend_rail::active_lines(state).iter().any(|line| {
            legend_rail::key_labels(state, line)
                .iter()
                .any(|label| label == legend_rail::CAPPED_MOVE_LABEL)
        })
    };
    let mut palette = legend_fixture();
    let mut engagement = legend_fixture();
    registry::set_overlay(&mut engagement, row("move_colour_engagement"), true);
    for (mode, state) in [("palette", &mut palette), ("engagement", &mut engagement)] {
        assert!(!has_entry(state), "{mode}: no capped move, no entry");
        // Non-vacuity: the fixture draws a move legend to hold the entry.
        let lines = legend_rail::active_lines(state);
        assert!(
            lines.iter().any(|line| matches!(
                line,
                RailLine::Categories(legend_rail::Categories::Moves)
            ) || line.key() == "move_colour_engagement"),
            "{mode}: no move legend: {lines:?}"
        );
        let mut capped = annotated(true);
        let cut = capped
            .toolpath
            .moves
            .iter_mut()
            .rev()
            .find(|m| m.move_type.is_cutting())
            .expect("the sample path cuts");
        cut.feed_cap = Some(600.0);
        for rt in state.gui.toolpath_rt.values_mut() {
            rt.run = ToolpathRun::Done(ToolpathResult {
                annotated: Arc::new(capped.clone()),
                stats: Default::default(),
                debug_trace: None,
                semantic_trace: None,
                debug_trace_path: None,
                drill_op: None,
                lineage: std::sync::Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
            });
        }
        assert!(
            has_entry(state),
            "{mode}: a capped move draws, so the entry shows"
        );
    }
}

/// A data-less mode that paints a substitute colour gets a status line,
/// never a scale legend (inventory §2.3, items 3 and 4).
#[test]
fn a_substitute_colour_is_named_on_the_rail_g_vpstate() {
    let mut state = legend_fixture();
    registry::set_overlay(&mut state, row("move_colour_advance_per_tooth"), true);
    // The precondition refuses the switch without a simulation; the mode
    // can still stay after a simulation clears.
    state.viewport.toolpath_color_mode = ToolpathColorMode::AdvancePerTooth;
    let lines = legend_rail::active_lines(&state);
    assert!(
        lines
            .iter()
            .any(|line| matches!(line, RailLine::Status(s) if s.text.contains("grey"))),
        "advance per tooth without a simulation must say the moves draw grey: {lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.key() == "move_colour_advance_per_tooth"),
        "a scale legend names colours that are not on screen"
    );
}

/// The legend's red end is the value at which the mesh reaches red.
#[test]
fn the_rest_legend_top_is_the_mesh_top_g_vpstate() {
    let grid = rest_grid();
    let top = registry::rest_ramp_top(&grid);
    assert!(
        top > grid.threshold as f32 && top < 10.0,
        "non-vacuity: the top {top} must sit under the outlier"
    );
    let mesh = rest_grid_to_heatmap_mesh(&grid).expect("the grid forms a mesh");
    let threshold = grid.threshold as f32;
    for r in 0..grid.grid.ny {
        for c in 0..grid.grid.nx {
            let i = grid.grid.index_of(r, c);
            let valid = grid.rest[i].is_finite() && grid.surface_z[i].is_finite();
            let rest = if valid { grid.rest[i] } else { f32::NAN };
            let want = rest_ramp_color(rest, threshold, top);
            let k = 3 * (r * grid.grid.nx + c);
            assert_eq!(
                &mesh.colors[k..k + 3],
                &want[..],
                "cell ({r}, {c}): the legend top {top} does not reproduce the mesh colour"
            );
        }
    }
}

/// The mirrored colours read `render/colors.rs`, and the collision ramp
/// is the literal of the upload pass.
#[test]
fn the_mirrored_colours_match_the_render_literals_g_vpstate() {
    let legend = source("src/ui/overlays/legend_rail.rs");
    for needle in [
        "colors::SPAN_ENTRY.array()",
        "colors::SPAN_LEAD_OUT.array()",
        "colors::SPAN_LINK_BRIDGE.array()",
        "colors::PALETTE_RAPID_FACTOR",
        "colors::palette_dressup(base)",
        "colors::palette_rapid(base)",
    ] {
        assert!(
            legend.contains(needle),
            "legend_rail::mirrored no longer reads {needle} from render/colors.rs"
        );
    }

    let upload = upload_source();
    assert!(
        upload.contains("[0.95, 0.8 * (1.0 - t) + 0.1, 0.1 * (1.0 - t)]"),
        "the collision density ramp moved; update legend_rail::mirrored"
    );
    let isolated = mirrored::collision_density_rgb(0.0);
    let clustered = mirrored::collision_density_rgb(1.0);
    assert!(
        (isolated[1] - 0.9).abs() < 1e-5 && (clustered[1] - 0.1).abs() < 1e-5,
        "the ramp ends moved: {isolated:?} … {clustered:?}"
    );
    assert!(
        legend_rail::entry_preview_rgb().is_some(),
        "the entry preview builder drew nothing for a plain ramp"
    );
}

// ── (e) the 320 pt budget with six legends ───────────────────────────

fn ctx(width: f32, height: f32) -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(raw_input(width, height, Vec::new()), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn raw_input(width: f32, height: f32, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        events,
        ..Default::default()
    }
}

/// One frame of the dock with `events` as input. Returns the dock outcome.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
) -> viewport_overlay::DockOutcome {
    let mut app_events: Vec<AppEvent> = Vec::new();
    let mut outcome = viewport_overlay::DockOutcome::default();
    let mut output = ctx.run_ui(
        raw_input(viewport.width(), viewport.height(), events),
        |ui| {
            outcome = viewport_overlay::draw(ui, state, &mut app_events, viewport);
        },
    );
    output.textures_delta.clear();
    outcome
}

fn area(ctx: &egui::Context, id: &str) -> Option<egui::Rect> {
    ctx.memory(|m| m.area_rect(egui::Id::new(id)))
}

/// The legend fixture with the Moves chip popover open: the longest
/// popover.
fn moves_popover_fixture() -> AppState {
    let mut state = legend_fixture();
    state.overlays.legend_open = Some("moves");
    state
}

#[test]
fn the_dock_keeps_its_height_budget_at_320_by_600_g_vpstate() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 600.0));
    // The bar alone, then the bar with the Moves chip popover open.
    for open in [false, true] {
        let mut state = if open {
            moves_popover_fixture()
        } else {
            legend_fixture()
        };
        let ctx = ctx(viewport.width(), viewport.height());
        for _ in 0..3 {
            frame(&ctx, &mut state, viewport, Vec::new());
        }
        let dock = area(&ctx, DOCK_AREA_ID).expect("the dock never drew");
        let budget = viewport_overlay::DOCK_STACK_MAX_HEIGHT_FRACTION * viewport.height();
        assert!(
            dock.height() <= budget,
            "measured: the target and dock stack is {:.1} pt high at 320 × 600 with six legends on; the budget is {budget:.1} pt",
            dock.height()
        );
        assert!(
            dock.width() <= viewport.width() - 2.0 * viewport_overlay::DOCK_GUTTER + 0.5,
            "measured: the dock is {:.1} pt wide; 288 pt is available at 320 pt",
            dock.width()
        );
        if open {
            let popover = area(&ctx, POPOVER_AREA_ID)
                .unwrap_or_else(|| panic!("the Moves popover never drew"));
            assert!(
                viewport.contains_rect(popover.shrink(0.5)),
                "measured: the Moves popover {popover:?} overflows the 320 × 600 viewport"
            );
        }
    }
}

/// A Simulation state with results and the simulated stock drawn.
fn simulation_fixture() -> AppState {
    let mut state = fresh_state();
    add_selected(&mut state, false, true);
    registry::switch_workspace(&mut state, Workspace::Simulation);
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
    state
}

/// The recorded `dock.*` widgets of the last frame, grouped into lines: two
/// widgets share a line when their centres are less than half an action
/// row apart in y. Each line lists its ids, top line first.
fn dock_lines(ctx: &egui::Context) -> Vec<Vec<String>> {
    let snapshot = automation::snapshot(ctx);
    let mut widgets: Vec<(f32, String)> = snapshot
        .widgets
        .iter()
        .filter(|(id, _)| id.starts_with("dock."))
        .map(|(id, widget)| (widget.rect.center().y, id.clone()))
        .collect();
    widgets.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lines: Vec<(f32, Vec<String>)> = Vec::new();
    for (y, id) in widgets {
        match lines.last_mut() {
            Some((top, ids)) if y - *top < tokens::ROW_ACTION / 2.0 => ids.push(id),
            _ => lines.push((y, vec![id])),
        }
    }
    lines.into_iter().map(|(_, ids)| ids).collect()
}

/// Stage 6 ruling L10: in Simulation with results the dock is at most two
/// control lines. Line 1 holds Stock, Grid and Guides; line 2 holds the
/// simulation block, the opacity slider beside its check. The viewports:
/// the whole 1400 × 700 window, and the 857 × 548 pt viewport that the
/// window gives between the side panels (`s6_p6_simulation.png`, x 240 to
/// 1097, y 62 to 610).
#[test]
fn the_simulation_dock_is_two_lines_g_vpstate() {
    // The height of the stack: the target line (a caption, at most one
    // dense row), two control lines (at most one action row each), the
    // item gap after the target line and between the two lines, the frame
    // margin on each side and its stroke.
    let budget = tokens::ROW_DENSE
        + 2.0 * tokens::ROW_ACTION
        + 2.0 * tokens::SPACE_2
        + 2.0 * tokens::SPACE_2
        + 2.0;
    for (width, height) in [(1400.0, 700.0), (857.0, 548.0)] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        let mut state = simulation_fixture();
        assert!(state.simulation.has_results(), "non-vacuity: results");
        let ctx = ctx(width, height);
        for _ in 0..3 {
            let mut sent: Vec<AppEvent> = Vec::new();
            let mut out = ctx.run_ui(raw_input(width, height, Vec::new()), |ui| {
                automation::begin_frame(ui.ctx());
                let _ = viewport_overlay::draw(ui, &mut state, &mut sent, viewport);
            });
            out.textures_delta.clear();
        }
        let lines = dock_lines(&ctx);
        let line_of = |id: &str| {
            lines
                .iter()
                .position(|ids| ids.iter().any(|x| x == id))
                .unwrap_or_else(|| panic!("{width} × {height}: `{id}` is not recorded: {lines:?}"))
        };
        assert_eq!(
            lines.len(),
            2,
            "{width} × {height}: the Simulation dock is two control lines: {lines:?}"
        );
        for id in ["dock.stock_display.off", "dock.grid", "dock.guides"] {
            assert_eq!(line_of(id), 0, "{width} × {height}: `{id}` is on line 1");
        }
        for id in [
            "dock.simulated_stock",
            "dock.stock_opacity",
            "dock.stock_colour.solid",
            "dock.tool_deflection",
            "dock.generator_steps",
        ] {
            assert_eq!(line_of(id), 1, "{width} × {height}: `{id}` is on line 2");
        }
        let dock = area(&ctx, DOCK_AREA_ID).expect("the dock never drew");
        assert!(
            dock.height() <= budget,
            "measured: the Simulation dock stack is {:.1} pt high at {width} × {height}; \
             two control lines take at most {budget:.1} pt",
            dock.height()
        );
    }
}

/// The short-viewport rule: a popover that does not fit scrolls inside.
#[test]
fn a_popover_scrolls_inside_a_short_viewport_g_vpstate() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 300.0));
    let mut state = moves_popover_fixture();
    let ctx = ctx(viewport.width(), viewport.height());
    for _ in 0..3 {
        frame(&ctx, &mut state, viewport, Vec::new());
    }
    let popover =
        area(&ctx, POPOVER_AREA_ID).unwrap_or_else(|| panic!("the Moves popover never drew"));
    assert!(
        popover.top() >= viewport.top() - 0.5 && popover.bottom() <= viewport.bottom() + 0.5,
        "measured: the Moves popover {popover:?} leaves a 320 × 300 viewport"
    );
}

// ── (f) interaction ──────────────────────────────────────────────────

fn tab() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn tab_walks_the_bar_in_order_g_vpstate() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
    let mut state = fresh_state();
    let ctx = ctx(viewport.width(), viewport.height());
    for _ in 0..3 {
        frame(&ctx, &mut state, viewport, Vec::new());
    }
    let dock = area(&ctx, DOCK_AREA_ID).expect("the dock never drew");

    let mut dock_lefts = Vec::new();
    for _ in 0..30 {
        frame(&ctx, &mut state, viewport, vec![tab()]);
        let Some(id) = ctx.memory(|m| m.focused()) else {
            continue;
        };
        let Some(response) = ctx.read_response(id) else {
            continue;
        };
        let centre = response.rect.center();
        if dock.contains(centre) {
            if dock_lefts
                .last()
                .is_some_and(|left: &f32| *left >= response.rect.left())
            {
                break;
            }
            dock_lefts.push(response.rect.left());
        }
    }
    assert!(
        dock_lefts.len() >= 4,
        "Tab reached only {} bar controls",
        dock_lefts.len()
    );
    assert!(
        dock_lefts.windows(2).all(|w| w[0] < w[1]),
        "Tab must walk the bar left to right: {dock_lefts:?}"
    );
}

#[test]
fn an_outside_click_closes_the_popover_and_selects_nothing_g_vpstate() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut state = moves_popover_fixture();
    let ctx = ctx(viewport.width(), viewport.height());
    for _ in 0..3 {
        frame(&ctx, &mut state, viewport, Vec::new());
    }
    let outside = egui::pos2(20.0, 20.0);
    let dock = area(&ctx, DOCK_AREA_ID).unwrap();
    let popover = area(&ctx, POPOVER_AREA_ID).unwrap();
    let legend = area(&ctx, legend_rail::LEGEND_AREA_ID).unwrap();
    assert!(!dock.contains(outside) && !popover.contains(outside) && !legend.contains(outside));
    // The viewport receives input outside the dock: no dock layer is there.
    let layer = ctx.layer_id_at(outside).map(|layer| layer.id);
    assert!(
        layer != Some(egui::Id::new(DOCK_AREA_ID)) && layer != Some(egui::Id::new(POPOVER_AREA_ID)),
        "a dock layer covers the viewport at {outside:?}"
    );

    let press = |pressed| egui::Event::PointerButton {
        pos: outside,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        &ctx,
        &mut state,
        viewport,
        vec![egui::Event::PointerMoved(outside), press(true)],
    );
    let outcome = frame(&ctx, &mut state, viewport, vec![press(false)]);
    assert_eq!(state.overlays.legend_open, None, "the popover stayed open");
    assert!(
        outcome.closed_popover_on_click,
        "the closing click must not also select in the viewport (MOCKUPS Q1)"
    );
}

#[test]
fn escape_closes_one_surface_at_a_time_g_vpstate() {
    let mut overlays = OverlayPanelState::new();
    overlays.rest_confirm = Some(ToolpathId::from_raw(3));
    overlays.toggle_legend("rest");
    assert!(overlays.takes_escape_first());
    assert!(overlays.close_one_for_escape());
    assert_eq!(overlays.rest_confirm, None, "the confirm closes first");
    assert_eq!(overlays.legend_open, Some("rest"));
    assert!(overlays.takes_escape_first());
    assert!(overlays.close_one_for_escape());
    assert_eq!(overlays.legend_open, None, "then the chip popover");
    assert!(!overlays.takes_escape_first());
    assert!(
        !overlays.close_one_for_escape(),
        "with nothing open, Escape keeps its workspace meaning (Simulation: back to Toolpaths)"
    );
}

// ── (g) the compact legend ───────────────────────────────────────────

/// One frame of the dock and the legend. Returns every text the frame
/// painted, with its rect.
fn painted_frame(
    ctx: &egui::Context,
    state: &mut AppState,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let mut app_events: Vec<AppEvent> = Vec::new();
    let mut output = ctx.run_ui(
        raw_input(viewport.width(), viewport.height(), events),
        |ui| {
            viewport_overlay::draw(ui, state, &mut app_events, viewport);
        },
    );
    output.textures_delta.clear();
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: foreign enum egui Shape; the arm skips every shape that this test does not read"
    )]
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(text) => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                out.push((text.galley.text().to_owned(), rect));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn painted_contains(texts: &[(String, egui::Rect)], needle: &str) -> bool {
    texts.iter().any(|(text, _)| text.contains(needle))
}

fn click_at(pos: egui::Pos2) -> [Vec<egui::Event>; 2] {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    [
        vec![egui::Event::PointerMoved(pos), press(true)],
        vec![press(false)],
    ]
}

/// The view cube corner (R5b): the cube and the projection toggle under it.
fn gizmo_rect(viewport: egui::Rect) -> egui::Rect {
    rs_cam_viz::interaction::view_cube::corner_rect(viewport)
}

/// The legend never intersects the dock bar or the gizmo. The sizes cover
/// the operator's windows (1400 × 900, 1920 × 1165) as an upper bound, the
/// 3D view inside them once the side panels take their width, a 1100 pt
/// window, and the 320 pt floor of the dock sentry.
#[test]
fn the_legend_never_covers_the_dock_or_the_gizmo_g_legend() {
    let sizes = [
        (1920.0, 1165.0),
        (1400.0, 900.0),
        (1100.0, 800.0),
        (1340.0, 1000.0),
        (860.0, 760.0),
        (600.0, 700.0),
        (480.0, 600.0),
        (320.0, 600.0),
        (320.0, 300.0),
    ];
    let mut beside = 0;
    for (width, height) in sizes {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        for collapsed in [false, true] {
            let mut state = legend_fixture();
            state.overlays.legend_collapsed = collapsed;
            let ctx = ctx(width, height);
            for _ in 0..3 {
                frame(&ctx, &mut state, viewport, Vec::new());
            }
            let dock = area(&ctx, DOCK_AREA_ID).expect("the dock never drew");
            let legend = area(&ctx, legend_rail::LEGEND_AREA_ID).expect("the legend never drew");
            let case = format!("{width} × {height}, collapsed {collapsed}");
            assert!(
                !legend.intersects(dock),
                "measured at {case}: the legend {legend:?} covers the dock {dock:?}"
            );
            assert!(
                !legend.intersects(gizmo_rect(viewport)),
                "measured at {case}: the legend {legend:?} covers the gizmo"
            );
            assert!(
                viewport.contains_rect(legend.shrink(0.5)),
                "measured at {case}: the legend {legend:?} leaves the viewport"
            );
            assert!(
                legend.right() >= viewport.right() - viewport_overlay::DOCK_GUTTER - 0.5,
                "measured at {case}: the legend {legend:?} is not on the right edge"
            );
            assert!(
                legend.height() <= legend_rail::LEGEND_MAX_HEIGHT_FRACTION * height + 1.0
                    || legend.height() <= tokens::ROW_ACTION + 4.0 * tokens::SPACE_2,
                "measured at {case}: the legend is {:.1} pt high, over a quarter of the viewport",
                legend.height()
            );
            if legend.bottom() > dock.top() {
                beside += 1;
            }
            // DOCK_DECLUTTER (2026-10-29): the bar holds six one-click
            // controls and is about 665 pt wide, so a full legend sits
            // beside it from 1340 pt (it was 860 pt with the four section
            // buttons); under that it sits above the dock, never on it.
            if width >= 1340.0 && !collapsed {
                assert!(
                    legend.bottom() > dock.top(),
                    "at {case} the legend must sit beside the dock, on the viewport bottom: \
                     legend {legend:?}, dock {dock:?}"
                );
            }
        }
    }
    // DOCK_DECLUTTER: at least the three widest sizes, both legend states
    // (it was 8 with the narrower four-section bar).
    assert!(
        beside >= 6,
        "non-vacuity: the legend sat beside the dock only {beside} times"
    );
}

/// The chip text is short and the caveats paint only in the chip popover:
/// a click on the chip opens it, a second click closes it (Stage 6 P4; the
/// hover detail is gone).
#[test]
fn a_chip_click_opens_its_long_text_g_legend() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let mut state = legend_fixture();
    let lines = legend_rail::active_lines(&state);
    let mut caveat_count = 0;
    for line in &lines {
        let chip = legend_rail::chip_text(&state, line);
        for (caveat, _) in legend_rail::caveat_lines(&state, line) {
            caveat_count += 1;
            assert!(
                !chip.contains(&caveat),
                "the chip `{chip}` carries its caveat `{caveat}`"
            );
        }
    }
    assert!(
        caveat_count >= 4,
        "non-vacuity: only {caveat_count} caveat lines"
    );

    let chip = legend_rail::active_chips(&state)
        .into_iter()
        .find(|chip| {
            chip.lines.iter().any(|line| {
                matches!(
                    line,
                    RailLine::Categories(legend_rail::Categories::HeightPlanes)
                )
            })
        })
        .expect("the fixture draws height planes");
    let key = chip.key;
    let caveat = "the Heights tab of the inspector gives each Z in mm";

    let ctx = ctx(viewport.width(), viewport.height());
    let mut texts = Vec::new();
    for _ in 0..3 {
        texts = painted_frame(&ctx, &mut state, viewport, Vec::new());
    }
    assert!(
        !painted_contains(&texts, caveat),
        "a caveat painted with no popover"
    );
    assert!(area(&ctx, POPOVER_AREA_ID).is_none());

    // At the design width the height planes chip can fold into the "+n"
    // chip; then the "+n" popover lists it, and a click there opens it.
    let label = legend_rail::chip_label(&state, &chip);
    let (chip_rect, folded) = match ctx.read_response(legend_rail::chip_id(key)) {
        Some(response) => (response.rect, false),
        None => (
            ctx.read_response(legend_rail::chip_id(legend_rail::FOLDED_CHIP))
                .expect("the height planes chip is neither drawn nor folded")
                .rect,
            true,
        ),
    };
    // A hover alone opens nothing.
    for _ in 0..2 {
        texts = painted_frame(
            &ctx,
            &mut state,
            viewport,
            vec![egui::Event::PointerMoved(chip_rect.center())],
        );
    }
    assert!(
        !painted_contains(&texts, caveat),
        "a hover painted the caveat"
    );
    for events in click_at(chip_rect.center()) {
        painted_frame(&ctx, &mut state, viewport, events);
    }
    if folded {
        assert_eq!(
            state.overlays.legend_open,
            Some(legend_rail::FOLDED_CHIP),
            "the click on the \"+n\" chip opened no list"
        );
        for _ in 0..2 {
            texts = painted_frame(&ctx, &mut state, viewport, Vec::new());
        }
        let entry = texts
            .iter()
            .find(|(text, _)| *text == label)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("the \"+n\" list does not name `{label}`"));
        for events in click_at(entry.center()) {
            painted_frame(&ctx, &mut state, viewport, events);
        }
    }
    assert_eq!(
        state.overlays.legend_open,
        Some(key),
        "the click opened no popover"
    );
    for _ in 0..2 {
        texts = painted_frame(&ctx, &mut state, viewport, Vec::new());
    }
    assert!(
        painted_contains(&texts, caveat),
        "the popover of `{key}` did not paint its caveat"
    );
    let popover = area(&ctx, POPOVER_AREA_ID).expect("no popover area");
    assert!(
        viewport.contains_rect(popover.shrink(0.5)),
        "the popover {popover:?} leaves the viewport"
    );
    assert!(
        !popover.contains(chip_rect.center()),
        "the popover {popover:?} lies on its chip"
    );
    for events in click_at(chip_rect.center()) {
        painted_frame(&ctx, &mut state, viewport, events);
    }
    let after = if folded {
        // A click on the "+n" chip goes back to the list of folded chips.
        Some(legend_rail::FOLDED_CHIP)
    } else {
        None
    };
    assert_eq!(
        state.overlays.legend_open, after,
        "a second click on the chip keeps its popover open"
    );
}

/// Folded, the legend is one chip; the chip and the fold glyph switch it.
#[test]
fn a_folded_legend_is_one_chip_g_legend() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let mut state = legend_fixture();
    let chips = legend_rail::active_chips(&state);
    let names: Vec<String> = chips
        .iter()
        .map(|chip| legend_rail::chip_label(&state, chip))
        .collect();
    let folded = format!("{} ({})", legend_rail::COLLAPSED_WORD, chips.len());
    state.overlays.legend_collapsed = true;

    let ctx = ctx(viewport.width(), viewport.height());
    let mut texts = Vec::new();
    for _ in 0..3 {
        texts = painted_frame(&ctx, &mut state, viewport, Vec::new());
    }
    assert!(
        painted_contains(&texts, &folded),
        "the `{folded}` chip never painted"
    );
    for name in &names {
        assert!(
            !painted_contains(&texts, name),
            "the folded legend painted the chip `{name}`"
        );
    }
    let legend = area(&ctx, legend_rail::LEGEND_AREA_ID).expect("the legend never drew");
    assert!(
        legend.height() <= tokens::ROW_ACTION + 2.0 * tokens::SPACE_2 + 2.0,
        "the folded legend is {:.1} pt high: more than one chip",
        legend.height()
    );

    for events in click_at(legend.center()) {
        painted_frame(&ctx, &mut state, viewport, events);
    }
    assert!(
        !state.overlays.legend_collapsed,
        "a click on the chip did not unfold it"
    );
    // The area places itself from the size of the frame before, so the
    // open legend settles over a few frames.
    for _ in 0..4 {
        texts = painted_frame(&ctx, &mut state, viewport, Vec::new());
    }
    // Stage 6 P4: the open legend is one line; a chip that does not fit
    // goes to the "+n" chip, so the first chip always paints.
    let first = names.first().expect("the fixture has chips");
    assert!(
        painted_contains(&texts, first),
        "the open legend lost `{first}`"
    );
    let fold = texts
        .iter()
        .find(|(text, _)| text == legend_rail::FOLD_GLYPH)
        .map(|(_, rect)| *rect)
        .expect("the fold glyph never painted");
    for events in click_at(fold.center()) {
        painted_frame(&ctx, &mut state, viewport, events);
    }
    assert!(
        state.overlays.legend_collapsed,
        "the fold glyph did not fold the legend"
    );
}

/// The legend reaches its final rect within three frames of a growth,
/// holds it, and clips no chip. An area gives its content the rect of the frame before; a scroll
/// area inside it that reads that rect grows by a few points per frame, and
/// the old rail crept up the viewport that way.
#[test]
fn the_legend_settles_without_a_slide_g_legend() {
    for (width, height) in [(1400.0, 900.0), (480.0, 600.0)] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        // The legend GROWS here, from one folded chip to every chip: the
        // creep shows only on growth.
        let mut state = legend_fixture();
        state.overlays.legend_collapsed = true;
        let ctx = ctx(width, height);
        for _ in 0..3 {
            frame(&ctx, &mut state, viewport, Vec::new());
        }
        state.overlays.legend_collapsed = false;
        for _ in 0..3 {
            frame(&ctx, &mut state, viewport, Vec::new());
        }
        let early = area(&ctx, legend_rail::LEGEND_AREA_ID).expect("the legend never drew");
        for _ in 0..20 {
            frame(&ctx, &mut state, viewport, Vec::new());
        }
        let late = area(&ctx, legend_rail::LEGEND_AREA_ID).expect("the legend never drew");
        assert!(
            (early.min - late.min).length() < 0.5 && (early.max - late.max).length() < 0.5,
            "measured at {width} × {height}: the legend moved from {early:?} after three frames to {late:?} after 23"
        );
        // Stable is not enough: a scroll area held to the old rect is
        // stable and clips. Every chip must lie inside the legend.
        // Stage 6 P4: a chip that does not fit goes to the "+n" chip and
        // has no response; each drawn chip lies inside the legend.
        let mut drawn = 0;
        for chip in legend_rail::active_chips(&state) {
            let Some(response) = ctx.read_response(legend_rail::chip_id(chip.key)) else {
                continue;
            };
            drawn += 1;
            let rect = response.rect;
            assert!(
                late.contains_rect(rect),
                "measured at {width} × {height}: the chip `{}` {rect:?} lies outside the legend {late:?}",
                chip.key
            );
        }
        assert!(
            drawn >= 1,
            "non-vacuity: at {width} × {height} no chip drew"
        );
    }
}

/// The reach key shows the WHOLE reach colour key (operator, 2026-10-02:
/// "it does not have green on the scale which is the 'can reach' state"):
/// the reached green, the miss ramp and the unresolved grey, each from
/// `reach_color`, and the not-measured colour (the model material, round
/// 7), in the hover key and in the chip swatch.
#[test]
fn the_reach_key_shows_reached_miss_and_unresolved_g_legend() {
    use rs_cam_core::maps::reach_map::{ReachRamp, reach_color};
    let state = legend_fixture();
    let ramp = ReachRamp {
        tolerance_mm: 0.1,
        floor_mm: 0.567,
        max_gap_mm: 5.05,
    };
    let line = RailLine::Scale(registry::Legend::Reach(ramp));
    let key = legend_rail::key_colours(&state, &line);
    let swatch = legend_rail::swatch_colours(&state, &line);

    let reached = reach_color(0.05, f32::NAN, ramp);
    assert!(
        reached[1] > reached[0] && reached[1] > reached[2],
        "non-vacuity: the reached colour {reached:?} is not green"
    );
    let unresolved = reach_color(0.3, 0.3, ramp);
    // Round 7: a not-measured vertex takes the model material, so the
    // overlay reads as the plain model there (`reach_overlay_colors`).
    let not_measured = rs_cam_viz::render::colors::MODEL_SURFACE.array();
    let shallow_miss = reach_color(0.6, f32::NAN, ramp);
    let deep_miss = reach_color(5.05, f32::NAN, ramp);
    assert_ne!(unresolved, not_measured, "non-vacuity: two greys");

    let green = |c: &[f32; 3]| c[1] > c[0] && c[1] > c[2];
    assert!(key.iter().any(green), "the reach key has no green: {key:?}");
    assert!(
        key.contains(&reached),
        "the reach key lacks the reached colour {reached:?}"
    );
    for (what, colour) in [("unresolved", unresolved), ("not measured", not_measured)] {
        assert!(
            key.contains(&colour),
            "the reach key lacks the {what} colour {colour:?}: {key:?}"
        );
        assert!(
            swatch.contains(&tokens::from_linear_rgb(colour)),
            "the reach chip swatch lacks the {what} colour"
        );
    }
    assert!(
        swatch.contains(&tokens::from_linear_rgb(reached)),
        "the reach chip swatch lacks the reached green"
    );
    // The miss ramp: yellow at the bar end, dark red at the deep end.
    let near = |a: &[f32; 3], b: &[f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.08);
    assert!(
        key.iter().any(|c| near(c, &shallow_miss)) && key.iter().any(|c| near(c, &deep_miss)),
        "the reach key lacks its miss ramp ends {shallow_miss:?} … {deep_miss:?}"
    );
    // Order: green first, the greys last, so the swatch reads left to right
    // from reached to deeper misses.
    assert_eq!(key.first(), Some(&reached));
    assert_eq!(key.last(), Some(&not_measured));
}

/// Every chip swatch paints every colour its overlay draws.
#[test]
fn every_chip_swatch_shows_every_colour_of_its_key_g_legend() {
    let state = legend_fixture();
    let lines = legend_rail::active_lines(&state);
    let mut checked = 0;
    for line in &lines {
        let name = legend_rail::line_name(&state, line);
        let swatch = legend_rail::swatch_colours(&state, line);
        for colour in legend_rail::key_colours(&state, line) {
            assert!(
                swatch.contains(&tokens::from_linear_rgb(colour)),
                "the `{name}` chip swatch lacks {colour:?}"
            );
        }
        if let RailLine::Categories(kind) = line {
            let entries = legend_rail::category_entries(&state, *kind);
            for (label, colour) in entries {
                if let Some(colour) = colour {
                    assert!(
                        swatch.contains(&tokens::from_linear_rgb(colour)),
                        "the `{name}` chip swatch lacks the `{label}` colour"
                    );
                }
            }
        }
        checked += 1;
    }
    assert!(checked >= 5, "non-vacuity: only {checked} lines");
    let heights = lines
        .iter()
        .find(|line| {
            matches!(
                line,
                RailLine::Categories(legend_rail::Categories::HeightPlanes)
            )
        })
        .expect("the fixture draws height planes");
    assert_eq!(
        legend_rail::swatch_colours(&state, heights).len(),
        5,
        "the height-plane chip must show all five planes"
    );
}

/// (h) R5b: the projection toggle reads the projection in force.
#[test]
fn the_projection_toggle_reads_the_camera_g_vpstate() {
    use rs_cam_viz::ui_command::{NoArgs, UiCommand};
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let toggles = |projection: ProjectionMode, word: &str| -> usize {
        let ctx = ctx(800.0, 600.0);
        let mut events: Vec<AppEvent> = Vec::new();
        let run = |input: Vec<egui::Event>, events: &mut Vec<AppEvent>| {
            let mut out = ctx.run_ui(raw_input(800.0, 600.0, input), |ui| {
                rs_cam_viz::ui::view_cube::draw_toggle(ui.ctx(), viewport, projection, events);
            });
            out.textures_delta.clear();
        };
        // egui sizes a new area on its first frame; read it after three.
        for _ in 0..3 {
            run(Vec::new(), &mut events);
        }
        let rect = area(&ctx, rs_cam_viz::ui::view_cube::TOGGLE_AREA_ID).expect("the toggle drew");
        assert!(
            rect.intersects(rs_cam_viz::interaction::view_cube::toggle_rect(viewport)),
            "the toggle sits under the cube: {rect:?}"
        );
        // "Persp" is the left half, "Ortho" the right half.
        let x = if word == "Persp" {
            rect.left() + rect.width() * 0.25
        } else {
            rect.left() + rect.width() * 0.75
        };
        for input in click_at(egui::pos2(x, rect.center().y)) {
            run(input, &mut events);
        }
        events
            .iter()
            .filter(|e| matches!(e, AppEvent::Ui(UiCommand::ToggleProjection(NoArgs))))
            .count()
    };
    assert_eq!(
        toggles(ProjectionMode::Perspective, "Ortho"),
        1,
        "Persp in force: Ortho toggles"
    );
    assert_eq!(
        toggles(ProjectionMode::Perspective, "Persp"),
        0,
        "the choice in force sends nothing"
    );
    assert_eq!(
        toggles(ProjectionMode::Orthographic, "Persp"),
        1,
        "Ortho in force: Persp toggles"
    );
    assert_eq!(
        toggles(ProjectionMode::Orthographic, "Ortho"),
        0,
        "the choice in force sends nothing"
    );
}
