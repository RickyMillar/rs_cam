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
//!
//! The second instrument (`time_one_edit_..`) times the readers of the first
//! frame after ONE edit: a rename (it keeps the simulation) and a feed edit
//! (it drops the simulation). It also times the parts of a triage build.
//! The default project of it is rivmap100.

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

/// The number of edits of each kind.
const EDITS: usize = 9;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

fn ms_of(read: impl FnOnce()) -> f64 {
    let start = Instant::now();
    read();
    start.elapsed().as_secs_f64() * 1000.0
}

/// The project of `RS_CAM_FRAMETIME_PROJECT`, else `default` (a path from
/// the root of the repository), after Generate All.
fn generated_project(default: &str) -> (AppController, f64) {
    let project = std::env::var_os("RS_CAM_FRAMETIME_PROJECT").map_or_else(
        || {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(default)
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
    (controller, start.elapsed().as_secs_f64())
}

/// The readers of the first frame after an edit: the triage and the verdict
/// findings, the export rows, and the verdict report. In ms.
fn first_frame(controller: &AppController) -> [f64; 4] {
    let state = &controller.state;
    let session = state.session();
    let findings = ms_of(|| {
        let _findings = state.simulation.cached_verdict_findings(session);
    });
    let triage = ms_of(|| {
        let _triage = state.simulation.cached_simulation_triage(session);
    });
    let rows = ms_of(|| {
        let _rows = crate::io::export::preflight_warnings(session, &state.gui, &state.simulation);
    });
    let report = ms_of(|| {
        let _report =
            crate::state::freshness::verdict_report(session, &state.gui, &state.simulation);
    });
    [findings, triage, rows, report]
}

fn edit_row(name: &str, frames: &[[f64; 4]]) -> String {
    let column = |at: usize| median(frames.iter().filter_map(|f| f.get(at).copied()).collect());
    let sums: Vec<f64> = frames.iter().map(|f| f.iter().sum()).collect();
    let lowest = sums.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = sums.iter().copied().fold(0.0, f64::max);
    format!(
        "{name:<28} {:>10.2} {:>10.2} {:>10.2} {:>10.2} | {:>10.2} ({lowest:.2} to {highest:.2})\n",
        column(0),
        column(1),
        column(2),
        column(3),
        median(sums),
    )
}

#[test]
#[ignore = "evidence: S3 of the missing warnings, generates rivmap100 (minutes on release-fast)"]
fn time_one_edit_after_generate_all_g_frametime() {
    let (mut controller, generate_s) =
        generated_project("planning/fixtures/rivmap100/rivmap100.toml");
    let _ = first_frame(&controller);

    // The parts of one triage build, on the evidence of the GUI.
    let mut table = format!("one edit: generate {generate_s:.1} s\n");
    {
        let state = &controller.state;
        let session = state.session();
        let trace = state
            .simulation
            .current_cut_trace_arc(session)
            .expect("non-vacuity: the run is current");
        let report = session.tool_load_report_for(Some(trace));
        let evidence = state.simulation.project_evidence_for(session);
        table.push_str(&format!("{} trace samples\n", trace.samples.len()));
        let mut part = |name: &str, read: &dyn Fn()| {
            let ms = median((0..EDITS).map(|_| ms_of(read)).collect());
            table.push_str(&format!("{name:<45} {ms:>10.2} ms\n"));
        };
        part("simulation_triage_with_report", &|| {
            let _triage = session.simulation_triage_with_report(&evidence, &report);
        });
        part("  diagnostics_with_evidence", &|| {
            let _diagnostics = session.diagnostics_with_evidence(&evidence);
        });
        part("  MeasurabilityReport::from_trace", &|| {
            let _measurability =
                rs_cam_core::stock::sim_measurability::MeasurabilityReport::from_trace(
                    trace,
                    evidence.resolution_mm,
                );
        });
        part("verdict_findings", &|| {
            let _findings = session.verdict_findings(&evidence, Some(trace));
        });
    }

    table.push_str(&format!(
        "{:<28} {:>10} {:>10} {:>10} {:>10} | {:>10}\n",
        "median ms of", "findings", "triage", "walk", "report", "sum"
    ));
    let count = controller.state.session().toolpath_count();
    let mut frames = Vec::new();
    for edit in 0..EDITS {
        let mut config = controller
            .state
            .session()
            .toolpath_configs()
            .get(edit % count)
            .expect("a toolpath")
            .clone();
        config.name = format!("renamed {edit}");
        let _ = controller
            .state
            .apply(Command::ReplaceToolpathConfig(
                rs_cam_core::session::ReplaceToolpathConfigArgs {
                    index: edit % count,
                    config: Box::new(config),
                },
            ))
            .expect("the rename applies");
        assert!(
            controller.state.session().simulation_run().is_some(),
            "a rename keeps the simulation"
        );
        frames.push(first_frame(&controller));
    }
    table.push_str(&edit_row("rename (keeps the run)", &frames));

    let mut frames = Vec::new();
    for edit in 0..EDITS {
        let _ = controller
            .state
            .apply(Command::SetToolpathParam(
                rs_cam_core::session::SetToolpathParamArgs {
                    index: edit % count,
                    param: "feed_rate".to_owned(),
                    value: serde_json::json!(1000.0 + 10.0 * f64::from(edit as u32)),
                },
            ))
            .expect("the feed applies");
        assert!(
            controller.state.session().simulation_run().is_none(),
            "a feed edit drops the simulation"
        );
        frames.push(first_frame(&controller));
    }
    table.push_str(&edit_row("feed edit (drops the run)", &frames));
    tracing::info!("{table}");
    #[expect(
        clippy::print_stderr,
        reason = "evidence: the instrument prints its table"
    )]
    {
        eprintln!("{table}");
    }
}

#[test]
#[ignore = "evidence: G-FRAMETIME, generates the wide block operator project (minutes on release-fast)"]
fn time_the_frame_readers_after_generate_all_g_frametime() {
    let (mut controller, generate_s) =
        generated_project("planning/rivmap_block_job/nz_wanaka_wide_r2_r1_c025.toml");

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
