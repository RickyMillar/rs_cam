//! Sentry (run book, `planning/runbook_2026-11-23/DESIGN.md` §2): **the
//! GUI and MCP run book door (`io::export::write_run_book`) reads the cut
//! trace and the checkpoints of the VIEW, and gives the run book the core
//! door gives for the same inputs.**
//!
//! The session copy of a GUI run keeps no checkpoints, so a door that read
//! the session would draw no simulation image on the GUI and MCP. The
//! fixture (the K6 project, generated and simulated in core) holds the
//! checkpoints in the session in both arms; only the view differs. With
//! no view checkpoints the page has no simulation image; with them, every
//! segment has one. The op times equal the one cycle-time decision over
//! the view trace.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

#[path = "../../rs_cam_core/tests/common/k6_project.rs"]
mod k6_project;

use std::collections::HashMap;
use std::sync::Arc;

use rs_cam_viz::io::export::{
    RunBookScope, export_gcode_from_session_reporting, export_per_setup_files,
    exported_of_setup_file, write_run_book,
};
use rs_cam_viz::state::runtime::GuiState;
use rs_cam_viz::state::simulation::{SimCheckpoint, SimulationResults, SimulationState};

fn view(session: &rs_cam_core::session::ProjectSession, checkpoints: bool) -> SimulationState {
    let run = session
        .simulation_result()
        .expect("the K6 project is simulated");
    let mut sim = SimulationState::new();
    sim.results = Some(SimulationResults {
        mesh: Arc::new(rs_cam_core::stock::stock_mesh::StockMesh::empty()),
        total_moves: run.total_moves,
        boundaries: run.boundaries.clone(),
        setup_boundaries: Vec::new(),
        checkpoints: if checkpoints {
            run.checkpoints
                .iter()
                .map(|c| SimCheckpoint::new(c.boundary_index, Arc::clone(c)))
                .collect()
        } else {
            Vec::new()
        },
        selected_toolpaths: None,
        playback_data: Vec::new(),
        stock_bbox: session.stock_bbox(),
        cut_trace: run.cut_trace.clone(),
        cut_trace_path: None,
        column_grid_cell_mm: run.column_grid_cell_mm,
        prior_stocks: HashMap::new(),
    });
    sim
}

#[test]
fn the_gui_run_book_reads_the_view_checkpoints_runbook() {
    let session = k6_project::generated_and_simulated();
    assert!(
        !session
            .simulation_result()
            .expect("simulated")
            .checkpoints
            .is_empty(),
        "non-vacuity: the session holds checkpoints in both arms"
    );
    let gui = GuiState::new();
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gui_run_book");
    std::fs::create_dir_all(&dir).expect("the folder");

    for (with_checkpoints, name) in [(false, "bare.nc"), (true, "full.nc")] {
        let sim = view(&session, with_checkpoints);
        let exported =
            export_gcode_from_session_reporting(&session, &gui, &sim).expect("the GUI export");
        let program = dir.join(name);
        std::fs::write(&program, &exported.gcode).expect("the program");
        let paths = write_run_book(&session, &gui, &sim, &exported, RunBookScope::All, &program)
            .expect("the run book");
        let html = std::fs::read_to_string(&paths.page).expect("the page");
        // Each image names its caption twice (the label and the caption).
        let sim_images = html.matches("the stock after").count() / 2;
        let segments = html
            .matches("<li><input type=\"checkbox\" data-id=")
            .count()
            - 1;
        assert!(segments > 0, "non-vacuity: the page has tool segments");
        if with_checkpoints {
            assert_eq!(sim_images, segments, "one simulation image per segment");
        } else {
            assert_eq!(sim_images, 0, "no view checkpoint, no simulation image");
        }
    }

    // The op times are the one decision over the view trace.
    let sim = view(&session, true);
    let trace = sim.results.as_ref().and_then(|r| r.cut_trace.clone());
    assert!(trace.is_some(), "non-vacuity: the view holds a trace");
    let exported = export_gcode_from_session_reporting(&session, &gui, &sim).expect("export");
    let emitted: Vec<usize> = (0..session.toolpath_configs().len())
        .filter(|i| session.result_at(*i).is_some())
        .collect();
    let book = rs_cam_core::export::runbook::build(
        &session,
        &rs_cam_core::export::runbook::RunBookRequest {
            exported: &exported,
            emitted: &emitted,
            sim_trace: trace.as_deref(),
            boundary_ids: &[],
            checkpoints: &[],
            program_file: "core.nc",
            date: "2026-11-23".to_owned(),
            options: rs_cam_core::export::runbook::RunBookOptions {
                images: false,
                split: false,
                image_width: 64,
            },
        },
    );
    let mut ops = 0;
    for op in book
        .data
        .setups
        .iter()
        .flat_map(|s| s.segments.iter())
        .flat_map(|g| g.ops.iter())
    {
        let tc = &session.toolpath_configs()[op.index];
        let distance = session
            .result_at(op.index)
            .map_or(0.0, |r| r.stats.cutting_distance);
        let want = rs_cam_core::session::toolpath_cycle_time(
            trace.as_deref(),
            tc.id,
            distance,
            tc.operation.feed_rate().unwrap_or(0.0),
        );
        assert_eq!(op.time, want, "{}", op.name);
        ops += 1;
    }
    assert!(ops > 0, "non-vacuity: the run book lists ops");
}

/// The per-setup door (the MCP `split_setups` default on grblHAL and the
/// wizard folder): each setup file, header included, gets the run book of
/// its own setup, and its split parts carry the same M6 lines as the file.
#[test]
fn each_setup_file_gets_the_run_book_of_its_setup_runbook() {
    let session = k6_project::generated_and_simulated();
    let gui = GuiState::new();
    let sim = view(&session, true);
    let files = export_per_setup_files(&session, &gui, &sim).expect("the per-setup export");
    assert!(!files.is_empty(), "non-vacuity: one file per setup");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gui_run_book_setup");
    std::fs::create_dir_all(&dir).expect("the folder");
    let m6 = |text: &str| {
        text.lines()
            .filter(|l| {
                l.split('(')
                    .next()
                    .unwrap_or("")
                    .trim_start()
                    .starts_with("M6")
            })
            .count()
    };
    for (i, file) in files.iter().enumerate() {
        let program = dir.join(format!("setup_{i}.nc"));
        std::fs::write(&program, &file.gcode).expect("the program");
        let paths = write_run_book(
            &session,
            &gui,
            &sim,
            &exported_of_setup_file(file),
            RunBookScope::Setup(file.setup_id),
            &program,
        )
        .expect("the run book");
        let html = std::fs::read_to_string(&paths.page).expect("the page");
        assert!(html.contains(&file.name), "the page names its setup");
        if paths.split_files.is_empty() {
            assert!(
                html.contains("split files are not written") || m6(&file.gcode) == 0,
                "no split: the page says why"
            );
        } else {
            let parts: usize = paths
                .split_files
                .iter()
                .map(|p| m6(&std::fs::read_to_string(p).expect("a part")))
                .sum();
            assert_eq!(parts, m6(&file.gcode), "the parts keep every M6");
        }
    }
}
