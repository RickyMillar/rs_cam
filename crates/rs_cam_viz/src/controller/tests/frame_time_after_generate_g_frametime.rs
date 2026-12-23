//! G-FRAMETIME — the evidence for the idle frame cost after Generate All.
//!
//! Lead report, 2026-12-21: after Generate All on
//! `nz_wanaka_wide_r2_r1_c025.toml` (4 setups, 18 ops, several hundred
//! thousand moves) the idle GUI drew about 0.1 frames per second. The
//! profile showed the export rows (`ProjectSession::export_warnings`:
//! the envelope placement, the toolpath hash, the stated-cut check, the
//! clone of the load report) under `state::freshness::verdict_report`,
//! which the status bar and the workspace tab dots call on each frame.
//!
//! The test drives the real threaded backend through the GUI doors: open
//! the project, Generate All (the plan, simulations included), pump until
//! the controller settles. Then it times each per-frame reader, one call
//! cold and then the median of several calls. It prints a table and
//! asserts nothing about time: it is an instrument.
//!
//! Run it on an optimised build only (the debug build generates for
//! hours):
//! `cargo test -p rs_cam_viz --profile release-fast --lib frame_time_after_generate -- --ignored --nocapture`.
//! `RS_CAM_FRAMETIME_PROJECT` names another project file.

use super::*;

use std::time::{Duration, Instant};

use crate::state::Workspace;

/// The wall-clock budget of Generate All on the wide block project. The
/// release GUI took about 6 minutes (lead, 2026-12-21); 40 minutes is a
/// hang bound for a loaded machine.
const GENERATE_BUDGET: Duration = Duration::from_secs(40 * 60);

/// The number of warm calls of each reader.
const WARM_CALLS: usize = 5;

fn lanes_idle(controller: &AppController) -> bool {
    controller
        .lane_snapshots()
        .iter()
        .all(|snapshot| snapshot.state == LaneState::Idle && snapshot.queue_depth == 0)
}

fn settled(controller: &AppController) -> bool {
    !controller.plan_is_busy()
        && lanes_idle(controller)
        && !controller
            .state
            .gui
            .toolpath_rt
            .values()
            .any(|rt| matches!(rt.run, crate::state::runtime::ToolpathRun::Computing))
        && controller
            .state
            .simulation
            .submitted_simulation_epoch
            .is_none()
}

/// One pump, in the order `app.rs` runs it off the frame.
fn pump_once(controller: &mut AppController) {
    controller.drain_compute_results();
    controller.process_auto_regen();
    for event in controller.drain_events() {
        controller.handle_internal_event(event);
    }
}

fn pump_until_settled(controller: &mut AppController) {
    let deadline = Instant::now() + GENERATE_BUDGET;
    let mut quiet_since: Option<Instant> = None;
    loop {
        pump_once(controller);
        if settled(controller) {
            let since = *quiet_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_millis(500) {
                return;
            }
        } else {
            quiet_since = None;
        }
        if Instant::now() >= deadline {
            controller.compute.cancel_all();
            panic!("Generate All did not settle within {GENERATE_BUDGET:?}");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// The cold time and the median warm time of `read`, in ms.
fn time_of(mut read: impl FnMut()) -> (f64, f64) {
    let start = Instant::now();
    read();
    let cold = start.elapsed().as_secs_f64() * 1000.0;
    let mut warm: Vec<f64> = (0..WARM_CALLS)
        .map(|_| {
            let start = Instant::now();
            read();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    warm.sort_by(f64::total_cmp);
    (cold, warm.get(WARM_CALLS / 2).copied().unwrap_or(f64::NAN))
}

/// Time every per-frame reader of the idle toolpaths workspace. Returns
/// the rows (name, cold ms, warm ms).
fn frame_readers(controller: &AppController) -> Vec<(&'static str, f64, f64)> {
    let state = &controller.state;
    let session = state.session();
    let mut rows = Vec::new();
    let mut row = |name: &'static str, read: &mut dyn FnMut()| {
        let (cold, warm) = time_of(read);
        rows.push((name, cold, warm));
    };
    row("SimulationState::current_load_report", &mut || {
        let _report = state.simulation.current_load_report(session);
    });
    row("SimulationState::cached_verdict_findings", &mut || {
        let _findings = state.simulation.cached_verdict_findings(session);
    });
    row("SimulationState::cached_simulation_triage", &mut || {
        let _triage = state.simulation.cached_simulation_triage(session);
    });
    row("io::export::preflight_warnings", &mut || {
        let _rows = crate::io::export::preflight_warnings(session, &state.gui, &state.simulation);
    });
    row("state::freshness::verdict_report", &mut || {
        let _report =
            crate::state::freshness::verdict_report(session, &state.gui, &state.simulation);
    });
    row("ui::status_bar::toolpath_label", &mut || {
        let _label = crate::ui::status_bar::toolpath_label(state);
    });
    row("ui::workspace_bar::tab_dot (Toolpaths)", &mut || {
        let _dot = crate::ui::workspace_bar::tab_dot(state, Workspace::Toolpaths);
    });
    row("ui::workspace_bar::tab_dot (Readiness)", &mut || {
        let _dot = crate::ui::workspace_bar::tab_dot(state, Workspace::Readiness);
    });
    row("ui::workspace_bar::tab_dot (Simulation)", &mut || {
        let _dot = crate::ui::workspace_bar::tab_dot(state, Workspace::Simulation);
    });
    row("ui::readiness::rows", &mut || {
        let _page = crate::ui::readiness::rows(state);
    });
    rows
}

#[test]
#[ignore = "evidence: G-FRAMETIME, generates the wide block operator project (minutes on release-fast)"]
fn time_the_frame_readers_after_generate_all_g_frametime() {
    let project = std::env::var_os("RS_CAM_FRAMETIME_PROJECT").map_or_else(
        || {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../planning/rivmap_block_job/nz_wanaka_wide_r2_r1_c025.toml")
        },
        std::path::PathBuf::from,
    );
    let mut controller = AppController::new();
    controller
        .open_job_from_path(&project)
        .expect("the project opens");
    let start = Instant::now();
    controller.handle_generate_all();
    if controller.pending_plan_confirm.is_some() {
        controller.accept_plan_resolution();
    }
    pump_until_settled(&mut controller);
    let generate_s = start.elapsed().as_secs_f64();

    let session = controller.state.session();
    let moves: usize = (0..session.toolpath_count())
        .filter_map(|index| session.result_at(index))
        .map(|result| result.annotated().toolpath.moves.len())
        .sum();
    let samples = controller
        .state
        .simulation
        .cut_trace_arc()
        .map_or(0, |trace| trace.samples.len());
    assert!(
        moves > 0 && samples > 0,
        "non-vacuity: Generate All left {moves} moves and {samples} trace samples"
    );
    controller.state.workspace = Workspace::Toolpaths;

    let rows = frame_readers(&controller);
    let mut table = format!(
        "G-FRAMETIME: generate {generate_s:.1} s, {moves} moves, {samples} trace samples\n\
         {:<45} {:>12} {:>12}\n",
        "reader", "cold ms", "warm ms"
    );
    for (name, cold, warm) in &rows {
        table.push_str(&format!("{name:<45} {cold:>12.3} {warm:>12.3}\n"));
    }
    // The readers of one idle frame of the toolpaths workspace: the status
    // bar and the two verdict tab dots, and the Simulation dot.
    let frame: f64 = rows
        .iter()
        .filter(|(name, _, _)| name.starts_with("ui::status_bar") || name.contains("tab_dot"))
        .map(|(_, _, warm)| warm)
        .sum();
    table.push_str(&format!("idle frame readers (warm sum): {frame:.3} ms\n"));
    tracing::info!("{table}");
    // The instrument writes its table to stderr for `--nocapture`.
    #[expect(
        clippy::print_stderr,
        reason = "evidence: the instrument prints its table"
    )]
    {
        eprintln!("{table}");
    }
}
