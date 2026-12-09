use super::helpers::{build_simulation_cut_artifact, build_trace_artifact};
#[cfg(test)]
use super::test_fixture::{RequestSpec, board, no_dressups, request, retract_z, stock_bbox};
use super::{
    Arc, AtomicBool, ComputeError, ComputeRequest, SimulationRequest, SimulationResult,
    ToolpathPhaseTracker, ToolpathResult,
};
#[cfg(test)]
use crate::state::job::{ToolConfig, ToolId, ToolType};
#[cfg(test)]
use crate::state::toolpath::{
    FaceConfig, FaceDirection, InlayConfig, InlayPlugConfig, OperationConfig, ProfileConfig,
    ZigzagConfig,
};
#[cfg(test)]
use rs_cam_core::polygon::Polygon2;
#[cfg(test)]
use rs_cam_core::toolpath::MoveType;

pub(crate) struct ComputeExecutionOutcome {
    pub result: Result<ToolpathResult, ComputeError>,
    pub debug_trace: Option<Arc<rs_cam_core::trace::debug_trace::ToolpathDebugTrace>>,
    pub semantic_trace: Option<Arc<rs_cam_core::trace::semantic_trace::ToolpathSemanticTrace>>,
    pub debug_trace_path: Option<std::path::PathBuf>,
}

/// Build viz playback data from the core request (global-frame toolpaths +
/// tool + cut direction + optional global-frame drill_op). Core does not
/// produce this because it is a viz-only concern (incremental playback in the
/// 3D viewport). The `drill_op`, when present, lets `update_live_sim` apply
/// analytical removal during forward scrub rather than relying on
/// `simulate_toolpath_range`'s degenerate-Z dexel stamping for plunge moves.
fn build_playback_data(
    req: &rs_cam_core::compute::simulate::SimulationRequest,
) -> Vec<super::PlaybackToolpath> {
    use super::PlaybackToolpath;
    use rs_cam_core::compute::simulate::{group_drill_op_to_global, group_toolpath_to_global};

    use rs_cam_core::dexel_stock::StockCutDirection;

    // The zero-rooted stock-relative frame the global playback stock lives in.
    let global_bbox = rs_cam_core::geo::BoundingBox3 {
        min: rs_cam_core::geo::P3::new(0.0, 0.0, 0.0),
        max: rs_cam_core::geo::P3::new(
            req.stock_bbox.max.x - req.stock_bbox.min.x,
            req.stock_bbox.max.y - req.stock_bbox.min.y,
            req.stock_bbox.max.z - req.stock_bbox.min.z,
        ),
    };

    let mut playback = Vec::new();
    for (group_ordinal, group) in req.groups.iter().enumerate() {
        let playback_direction = group
            .local_to_global
            .as_ref()
            .map_or(StockCutDirection::FromTop, |info| info.cut_direction());
        // G-LATERALSCRUB. A group whose tool axis is a global X or Y dexel
        // axis is replayed in its OWN frame instead: the global stock turns
        // only its Z grid into a closed solid, so a lateral stamp there
        // removes nothing an operator can see. The core simulator makes the
        // matching call — same predicate, same consequence — and publishes
        // that group's checkpoints with the local stock.
        let lateral = rs_cam_core::compute::stock_carry::group_is_lateral(group);

        for tp in &group.toolpaths {
            let entry = if lateral {
                PlaybackToolpath {
                    // Setup-local coordinates verbatim — which is what the
                    // group's toolpaths already are — stamped down local Z,
                    // exactly as `compute/simulate.rs` stamps `group_stock`.
                    toolpath: Arc::new(tp.annotated.toolpath.clone()),
                    tool: Arc::clone(&tp.tool),
                    direction: StockCutDirection::FromTop,
                    drill_op: tp.drill_op.clone(),
                    group: group_ordinal,
                    frame: group.local_to_global.clone(),
                    // A lateral group always carries its own bbox — it is
                    // non-identity by construction, so `local_to_global` and
                    // `local_stock_bbox` are `Some` together (F-024).
                    stock_bbox: group.local_stock_bbox.unwrap_or(global_bbox),
                }
            } else {
                // Frame-map through the SAME core helpers the global stock is
                // stamped with, so live playback and the checkpoint stocks
                // can't drift apart. Identity groups emit in world frame and
                // are shifted by `-stock_bbox.min`; carrying a private copy
                // of this mapping is how G-SIM-IDENTITY-FRAME got a second
                // home.
                PlaybackToolpath {
                    toolpath: Arc::new(group_toolpath_to_global(
                        &tp.annotated.toolpath,
                        &group.local_to_global,
                        req.stock_bbox.min,
                    )),
                    tool: Arc::clone(&tp.tool),
                    direction: playback_direction,
                    drill_op: tp.drill_op.as_ref().map(|drill_op_arc| {
                        Arc::new(group_drill_op_to_global(
                            drill_op_arc,
                            &group.local_to_global,
                            req.stock_bbox.min,
                        ))
                    }),
                    group: group_ordinal,
                    frame: None,
                    stock_bbox: global_bbox,
                }
            };
            playback.push(entry);
        }
    }
    playback
}

pub(crate) fn run_simulation_with_phase<F>(
    req: &SimulationRequest,
    cancel: &AtomicBool,
    set_phase: F,
    memo: Option<rs_cam_core::compute::sim_prefix::SimMemo<'_>>,
) -> Result<SimulationResult, ComputeError>
where
    F: FnMut(&str),
{
    use rs_cam_core::compute::simulate;

    // `memo` carries the analysis lane's S5 prefix cache; `None` is the
    // pre-S5 behaviour.
    // `From<SimulationError>` keeps an `OverBudget` from core; the lane
    // also reads its guard after the run (B3).
    let core_result =
        simulate::run_simulation_memoized(&req.core, req.admission, cancel, set_phase, memo)
            .map_err(ComputeError::from)?;

    // Build viz-only playback data (global-frame toolpaths for viewport replay).
    let playback_data = build_playback_data(&req.core);

    // Write the cut-trace file to disk (a viz-only file system concern),
    // only when `[diagnostics] save_cut_trace` is on (default off: operator
    // ruling 2026-10-02). Nothing in the product reads the file back; the
    // in-memory trace in `core_result` does not depend on it.
    let cut_trace_path = match (
        core_result.cut_trace.as_ref(),
        req.artifacts.cut_trace_dir(),
    ) {
        (Some(trace), Some(dir)) => {
            write_cut_trace_file(&req.core, trace, &dir, req.artifacts.cut_trace_retain)
        }
        _ => None,
    };

    Ok(SimulationResult {
        core: core_result,
        playback_data,
        cut_trace_path,
    })
}

/// Run one generation job — the worker thread's whole generation step.
///
/// WP11b: this used to be the second assembly of every generation input
/// (tracker row N12). It is now a thin adapter: the request carries the
/// handle `ProjectSession::start` produced, and this hands that to
/// `rs_cam_core::session::execute_job`. Everything between — the dressups,
/// the boundary clip, the entry-descent split, the empty-generation gate,
/// the stats join and the drill-op view — lives in core and is shared with
/// the CLI.
///
/// What stays viz's: the phase string the lane shows, the trace `Arc`s the
/// drain parks on `toolpath_rt`, and the debug artifact file.
#[cfg(test)]
pub(super) fn run_compute(req: &ComputeRequest) -> ComputeExecutionOutcome {
    run_compute_with_phase_tracker(req, None)
}

pub(super) fn run_compute_with_phase(
    req: &ComputeRequest,
    phase_tracker: &ToolpathPhaseTracker,
) -> ComputeExecutionOutcome {
    run_compute_with_phase_tracker(req, Some(phase_tracker))
}

/// `pub(super)` so the worker's tests can drive it with no phase tracker.
/// The toolpath lane's work with no phase tracker, for a controller test
/// that drives the real worker code inline (G-RESTRES parity).
#[cfg(test)]
pub(crate) fn run_compute_inline(req: &ComputeRequest) -> ComputeExecutionOutcome {
    run_compute_with_phase_tracker(req, None)
}

pub(super) fn run_compute_with_phase_tracker(
    req: &ComputeRequest,
    phase_tracker: Option<&ToolpathPhaseTracker>,
) -> ComputeExecutionOutcome {
    let debug_options = req.handle.debug_options();
    let mut observer = rs_cam_core::session::GenObserver::none().with_debug_options(debug_options);
    if let Some(tracker) = phase_tracker {
        observer = observer.with_phase_sink(Arc::new(tracker.clone()));
    }

    let cancel: &AtomicBool = &req.viz.cancel;
    let outcome = rs_cam_core::session::execute_job(&req.handle, &observer, cancel);

    match outcome {
        Ok(computed) => {
            let rs_cam_core::session::ToolpathComputeResult {
                op_data,
                stats,
                debug_trace,
                semantic_trace,
                provenance: _,
                lineage,
            } = computed;
            let debug_trace = debug_trace.map(Arc::new);
            // CMP-23: core already hands this back as an `Arc` so the S5
            // prefix memo can key it by pointer identity.
            // The artifact file, written only when the operator asked for a
            // trace. Core returns both traces on every generation, so the
            // gate is here and not on the recorders.
            let debug_trace_path = debug_options
                .enabled
                .then(|| {
                    write_trace_artifact(req, debug_trace.as_deref(), semantic_trace.as_deref())
                })
                .flatten();
            let annotated = Arc::clone(op_data.annotated());
            let drill_op = op_data.drill_op().map(Arc::clone);
            let result = ToolpathResult {
                annotated,
                stats,
                debug_trace: debug_trace.clone(),
                semantic_trace: semantic_trace.clone(),
                debug_trace_path: debug_trace_path.clone(),
                drill_op,
                lineage,
            };
            ComputeExecutionOutcome {
                result: Ok(result),
                debug_trace,
                semantic_trace,
                debug_trace_path,
            }
        }
        Err(error) => ComputeExecutionOutcome {
            result: Err(map_session_error(&error, cancel)),
            debug_trace: None,
            semantic_trace: None,
            debug_trace_path: None,
        },
    }
}

/// Turn a core refusal into the lane's error.
///
/// F054: the cancel and the budget stop are variants
/// (`SessionError::Operation(OperationError::Cancelled)` and
/// `OperationError::OverBudget`), and this function matches them, never
/// the message. The flag stays a second piece of evidence: a stop that
/// comes after the generator's last flag read can return another error,
/// and G-REGEN-RACE needs `Cancelled` for that job too, not `Error`.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "dispatch: the rest go to one handler or message"
)]
fn map_session_error(
    error: &rs_cam_core::session::SessionError,
    cancel: &AtomicBool,
) -> ComputeError {
    use rs_cam_core::compute::OperationError;
    use rs_cam_core::session::SessionError;
    match error {
        SessionError::Operation(OperationError::Cancelled) => ComputeError::Cancelled,
        SessionError::Operation(OperationError::OverBudget {
            need_bytes,
            limit_bytes,
        }) => ComputeError::OverBudget {
            need_bytes: *need_bytes,
            limit_bytes: *limit_bytes,
        },
        _ if cancel.load(std::sync::atomic::Ordering::SeqCst) => ComputeError::Cancelled,
        _ => ComputeError::Message(error.to_string()),
    }
}

/// Write one simulation cut-trace file into `dir` and keep the newest
/// `retain` files. `None` means NOT WRITTEN; the warning says why.
fn write_cut_trace_file(
    core: &rs_cam_core::compute::simulate::SimulationRequest,
    trace: &Arc<rs_cam_core::stock::simulation_cut::SimulationCutTrace>,
    dir: &std::path::Path,
    retain: usize,
) -> Option<std::path::PathBuf> {
    // G-SIMMEM: share the trace, never deep-copy it (the artifact only
    // reads it); the writer streams, so no in-memory JSON either.
    let artifact = build_simulation_cut_artifact(core, Arc::clone(trace));
    match rs_cam_core::stock::simulation_cut::write_simulation_cut_artifact(
        dir,
        "simulation_metrics",
        &artifact,
    ) {
        Ok(path) => {
            // G-SIMDUMP: unbounded dumps filled the disk (96 GB observed);
            // keep only the newest few — each can be multiple GB.
            let pruned =
                rs_cam_core::stock::simulation_cut::prune_simulation_cut_artifacts(dir, retain);
            if pruned > 0 {
                tracing::info!("Pruned {pruned} old simulation cut artifact(s)");
            }
            Some(path)
        }
        Err(error) => {
            tracing::warn!("Failed to write simulation cut artifact: {error}");
            None
        }
    }
}

/// Write this generation's trace artifact and answer its path.
///
/// `None` means NOT WRITTEN — the write failed, and the warning says why.
fn write_trace_artifact(
    req: &ComputeRequest,
    debug_trace: Option<&rs_cam_core::trace::debug_trace::ToolpathDebugTrace>,
    semantic_trace: Option<&rs_cam_core::trace::semantic_trace::ToolpathSemanticTrace>,
) -> Option<std::path::PathBuf> {
    // `[diagnostics] artifact_dir`, else the per-user cache folder. No
    // folder resolves: no file.
    let Some(dir) = req.viz.artifacts.toolpath_debug_dir() else {
        tracing::warn!(
            "No artifact folder resolves for the toolpath debug trace of {}; \
             set one in File > Preferences > Diagnostics",
            req.viz.toolpath_id.raw()
        );
        return None;
    };
    let artifact = build_trace_artifact(req, debug_trace.cloned(), semantic_trace.cloned());
    let file_stem = format!(
        "{}-{}",
        req.viz.toolpath_id.raw(),
        req.handle.toolpath_name()
    );
    match rs_cam_core::trace::semantic_trace::write_toolpath_trace_artifact(
        &dir, &file_stem, &artifact,
    ) {
        Ok(path) => Some(path),
        Err(error) => {
            tracing::warn!(
                "Failed to write toolpath debug artifact for {}: {error}",
                req.viz.toolpath_id.raw()
            );
            None
        }
    }
}

// Annotation helpers (annotate_operation_scope, annotate_adaptive3d_runtime_semantics,
// etc.) were removed along with their only callers — the SemanticToolpathOp impls.
// Dispatch now goes through rs_cam_core::session::execute_job.

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    //! These tests used to drive `generate_via_core`, a viz-side assembly
    //! of the generation inputs (tracker row N12). WP11b deleted it, so
    //! each one now describes a fixture and runs the production door. Two
    //! consequences to know when reading an assertion:
    //!
    //! * the DRESSUPS run. `RequestSpec::new` turns every one of them off,
    //!   which is the configuration `generate_via_core` gave these tests;
    //!   `DressupConfig::default()` would modulate the feeds and reorder
    //!   the rapids under them.
    //! * the board's TOP face is at `z = 0`, matching the
    //!   `HeightContext::simple` these fixtures used to pass.

    use super::*;
    use crate::compute::worker::Toolpath;

    /// One 40 x 40 mm rectangle, one tool, no dressups.
    fn polygon_spec(operation: OperationConfig, tool_type: ToolType) -> RequestSpec {
        RequestSpec::new(
            1,
            "Test",
            operation,
            ToolConfig::test_default(ToolId::from_raw(1), tool_type),
        )
    }

    /// Run one fixture through the production door and answer its motion.
    fn generated(spec: RequestSpec) -> (Toolpath, f64) {
        let req = request(spec);
        let retract = retract_z(&req);
        let toolpath = run_compute(&req)
            .result
            .expect("the fixture generates a toolpath")
            .annotated
            .toolpath
            .clone();
        (toolpath, retract)
    }

    fn dominant_cut_axis(tp: &Toolpath, feed_rate: f64) -> Option<char> {
        let mut x_travel = 0.0;
        let mut y_travel = 0.0;

        for idx in 1..tp.moves.len() {
            if let MoveType::Linear {
                feed_rate: move_feed,
            } = tp.moves[idx].move_type
                && (move_feed - feed_rate).abs() < 1e-6
            {
                let dx = tp.moves[idx].target.x - tp.moves[idx - 1].target.x;
                let dy = tp.moves[idx].target.y - tp.moves[idx - 1].target.y;
                if dx.abs().max(dy.abs()) > 1e-3 {
                    x_travel += dx.abs();
                    y_travel += dy.abs();
                }
            }
        }

        if x_travel <= 1e-6 && y_travel <= 1e-6 {
            None
        } else if y_travel > x_travel {
            Some('y')
        } else {
            Some('x')
        }
    }

    // --- Task A3 (P5b): tabs on every level below the tab top ---

    #[test]
    fn profile_multi_pass_tabs_on_every_level_below_the_tab_top() {
        // Levels -2, -4, -6; the tab top is -6 + 3 = -3. The level at -4
        // is below the tab top, so it lifts over each tab too (P5b); the
        // level at -2 is above it and cuts through.
        const DEPTH: f64 = 6.0;
        let cfg = ProfileConfig {
            floor: rs_cam_core::compute::floor::Floor::top(DEPTH),
            depth_per_pass: Some(2.0),
            tab_count: 4,
            tab_width: 6.0,
            tab_height: 3.0,
            finishing_passes: 0,
            ..ProfileConfig::default()
        };
        let (tp, safe_z) = generated(polygon_spec(
            OperationConfig::Profile(cfg.clone()),
            ToolType::EndMill,
        ));

        let final_z = -DEPTH;
        let tab_z = final_z + cfg.tab_height;

        // A vertical fed rise from `from_z` to the tab top.
        let rises_from = |from_z: f64| {
            tp.moves
                .windows(2)
                .filter(|w| {
                    matches!(w[1].move_type, MoveType::Linear { .. })
                        && (w[0].target.x - w[1].target.x).abs() < 1e-9
                        && (w[0].target.y - w[1].target.y).abs() < 1e-9
                        && (w[0].target.z - from_z).abs() < 0.01
                        && (w[1].target.z - tab_z).abs() < 0.01
                })
                .count()
        };
        assert!(
            rises_from(final_z) > 0,
            "the final level lifts over its tabs"
        );
        assert_eq!(
            rises_from(-4.0),
            rises_from(final_z),
            "the level at -4 lifts over the same tabs as the final level"
        );

        let depth_stepping = rs_cam_core::ops::depth::DepthStepping {
            start_z: 0.0,
            final_z,
            max_step_down: cfg
                .depth_per_pass
                .expect("the fixture states the depth per pass"),
            finishing_passes: cfg.finishing_passes,
        };
        let levels = depth_stepping.all_levels();
        for m in &tp.moves {
            if let MoveType::Linear { .. } = m.move_type {
                let z = m.target.z;
                // Any linear move is at a level, at the tab top, or a
                // plunge between levels.
                let at_known_level = levels.iter().any(|&lv| (z - lv).abs() < 0.01);
                let at_tab_z = (z - tab_z).abs() < 0.01;
                let is_plunge_or_retract = z > final_z + 0.01 && z < safe_z - 0.01;
                assert!(
                    at_known_level || at_tab_z || is_plunge_or_retract,
                    "unexpected linear move z={z}, expected one of levels {levels:?}, tab_z={tab_z}, or plunge"
                );
            }
        }
    }

    // --- Task A4: Face OneWay produces unidirectional cuts ---

    #[test]
    fn face_oneway_produces_nonempty_toolpath() {
        // OneWay face direction correctness is validated by core's own tests
        // (face::tests::face_oneway_all_passes_same_x_direction).
        // This test verifies that the viz -> core dispatch produces a non-empty result.
        let cfg = FaceConfig {
            direction: FaceDirection::OneWay,
            stepover: Some(10.0),
            ..FaceConfig::default()
        };
        let (tp, _) = generated(polygon_spec(OperationConfig::Face(cfg), ToolType::EndMill));

        // Verify the operation produces cutting moves
        let cutting_moves: Vec<_> = tp
            .moves
            .iter()
            .filter(|m| matches!(m.move_type, MoveType::Linear { .. }))
            .collect();
        assert!(
            !cutting_moves.is_empty(),
            "Face OneWay operation should produce cutting moves"
        );
    }

    #[test]
    fn face_zigzag_alternates_direction() {
        // S11: the fixture states its feed (the value before S11), so the
        // rows below read it.
        let cfg = FaceConfig {
            direction: FaceDirection::Zigzag,
            stepover: Some(10.0),
            feed_rate: Some(1500.0),
            ..FaceConfig::default()
        };
        let (tp, _) = generated(polygon_spec(
            OperationConfig::Face(cfg.clone()),
            ToolType::EndMill,
        ));

        let mut cut_directions = Vec::new();
        for i in 1..tp.moves.len() {
            if let MoveType::Linear { feed_rate } = tp.moves[i].move_type
                && Some(feed_rate) == cfg.feed_rate
            {
                let dx = tp.moves[i].target.x - tp.moves[i - 1].target.x;
                if dx.abs() > 1.0 {
                    cut_directions.push(dx > 0.0);
                }
            }
        }

        assert!(
            cut_directions.len() >= 2,
            "Zigzag face should have multiple cutting rows"
        );
        // Should have at least one direction change
        let has_alternation = cut_directions.windows(2).any(|w| w[0] != w[1]);
        assert!(
            has_alternation,
            "Zigzag face should alternate cut directions"
        );
    }

    #[test]
    fn zigzag_angle_uses_degrees_for_runtime_path() {
        let cfg = ZigzagConfig {
            angle: 90.0,
            stepover: Some(6.0),
            floor: rs_cam_core::compute::floor::Floor::top(2.0),
            depth_per_pass: Some(2.0),
            // S11: the fixture states its feed (the value before S11).
            feed_rate: Some(1000.0),
            ..ZigzagConfig::default()
        };
        let (tp, _) = generated(polygon_spec(
            OperationConfig::Zigzag(cfg.clone()),
            ToolType::EndMill,
        ));

        assert_eq!(
            dominant_cut_axis(&tp, cfg.feed_rate.expect("S11: the fixture sets it")),
            Some('y'),
            "90 degree zigzag should cut along Y, not a radian-converted skew"
        );
    }

    // --- Ruling R2 (W1.4): Inlay cuts the pocket walls only; the plug is
    // its own op. This replaces Task A10, which pinned the plug section
    // inside the Inlay output. ---

    #[test]
    fn inlay_output_is_the_pocket_walls_only() {
        let cfg = InlayConfig::default();
        let mut spec = polygon_spec(OperationConfig::Inlay(cfg), ToolType::VBit);
        let square = Polygon2::rectangle(-10.0, -10.0, 10.0, 10.0);
        spec.polygons = Some(vec![square.clone()]);
        let (tp, _) = generated(spec);

        let cutting: Vec<_> = tp
            .moves
            .iter()
            .filter(|m| matches!(m.move_type, MoveType::Linear { .. }) && m.target.z < -0.01)
            .collect();
        assert!(!cutting.is_empty(), "Inlay should cut below the stock top");
        for m in cutting {
            let p = rs_cam_core::geo::P2::new(m.target.x, m.target.y);
            assert!(
                square.contains_point(&p) || square.distance_to_boundary(&p) < 1e-6,
                "the Inlay cut at {p:?} lies outside the design: the plug is back in the pocket op"
            );
        }
    }

    #[test]
    fn inlay_plug_cuts_the_background_around_the_design() {
        let cfg = InlayPlugConfig::default();
        let mut spec = polygon_spec(OperationConfig::InlayPlug(cfg), ToolType::VBit);
        let square = Polygon2::rectangle(-10.0, -10.0, 10.0, 10.0);
        spec.polygons = Some(vec![square.clone()]);
        let (tp, _) = generated(spec);

        let outside = tp.moves.iter().any(|m| {
            matches!(m.move_type, MoveType::Linear { .. })
                && m.target.z < -0.01
                && !square.contains_point(&rs_cam_core::geo::P2::new(m.target.x, m.target.y))
        });
        assert!(
            outside,
            "the plug op should cut the background outside the design"
        );
    }

    // --- Task C14: Scallop takes a ball nose; K6 (decision E1): another
    // kind is a warning, and the generator computes with it ---

    #[test]
    fn scallop_with_a_non_ballnose_tool_generates_k6() {
        let OperationConfig::Scallop(cfg) =
            OperationConfig::new_default(crate::state::toolpath::OperationType::Scallop)
        else {
            unreachable!();
        };
        let spec = polygon_spec(OperationConfig::Scallop(cfg), ToolType::EndMill)
            .with_mesh(rs_cam_core::mesh::make_test_flat(40.0));
        let req = request(spec);
        let result = run_compute(&req).result;
        assert!(
            result.is_ok(),
            "K6: a flat end mill on a scallop pass is a warning \
             (`compat.tool_kind_refused`), not a refusal: {:?}",
            result.err()
        );
    }

    /// The fixture builder is used, and the dressup-free default is what
    /// these tests read.
    #[test]
    fn the_fixture_turns_every_dressup_off() {
        let dressups = no_dressups();
        assert!(!dressups.feed_optimization);
        assert!(dressups.link_moves.is_none());
        assert!(!dressups.optimize_rapid_order);
    }

    /// The board the fixtures cut is topped at `z = 0`.
    #[test]
    fn the_fixture_board_is_topped_at_zero() {
        let bbox = stock_bbox(&board(25.0, 15.0));
        assert!((bbox.max.z).abs() < 1e-9, "stock top is {}", bbox.max.z);
    }
}
