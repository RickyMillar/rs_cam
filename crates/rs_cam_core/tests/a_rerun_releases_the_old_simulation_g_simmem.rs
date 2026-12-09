//! G-SIMMEM, memory finding 2026-11-23 (`planning/memory_2026-11-23/REPORT.md`):
//! a session run releases the old simulation result BEFORE the heavy run.
//!
//! `ProjectSession::run_simulation_memoized` kept the old result until the
//! store at the end. Each run then held two results at its peak, and the
//! CLI peaked at 12.6 GB on the "1 Back" setup of the wanaka job. The GUI
//! view fixed the same overlap earlier (finding M1); the core path did not.
//!
//! The check is deterministic, not a peak-RSS bound. The first run stores
//! a result. The test keeps a `Weak` to Arcs that only that result owns.
//! The second run starts with the cancel flag set, so the core simulation
//! stops at its first cancel check. The `Weak`s must then be dead: the
//! session released the old result before the core simulation started.
//! A session that releases the old result only at the store keeps it alive
//! through the failed run, and this test fails.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::PocketConfig;
use rs_cam_core::session::{SimulationOptions, SimulationResolution};

#[test]
fn a_rerun_releases_the_old_result_before_the_heavy_run() {
    let mut session = common::session::single_op_session(
        common::session::stock_over(20.0, 6.0),
        common::tools::endmill_tool_config(6.0),
        common::session::polygon_model(vec![common::session::square_polygon(15.0)], "square"),
        "Pocket 1",
        OperationConfig::Pocket(PocketConfig {
            floor: rs_cam_core::compute::floor::Floor::top(2.0),
            depth_per_pass: Some(1.0),
            ..PocketConfig::default()
        }),
    );
    common::session::generate(&mut session, 0);
    // Modulation off: no result slot shares an Arc with the trace.
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };

    // Run 1 stores the result that run 2 must release.
    session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("run 1 simulates");
    let old = session.simulation_result().expect("run 1 stored a result");
    let old_trace = old.cut_trace.as_ref().map(Arc::downgrade);
    let old_checkpoints: Vec<_> = old.checkpoints.iter().map(Arc::downgrade).collect();
    assert!(
        old_trace.is_some() || !old_checkpoints.is_empty(),
        "the fixture must give the result an Arc to watch"
    );
    if let Some(weak) = &old_trace {
        assert_eq!(
            weak.strong_count(),
            1,
            "only the stored result may own the trace, or the check is vacuous"
        );
    }

    // Run 2 stops at the first cancel check of the core simulation.
    let run_2 = session.run_simulation(
        &opts,
        &AtomicBool::new(true),
        &rs_cam_core::budget::MemoryRoom::UNLIMITED,
    );
    assert!(
        run_2.is_err(),
        "a preset cancel flag must stop run 2, or the test proves nothing"
    );

    assert!(
        old_trace.as_ref().is_none_or(|w| w.upgrade().is_none()),
        "the old cut trace outlived the start of run 2: the session held the \
         old result through the new run"
    );
    assert!(
        old_checkpoints.iter().all(|w| w.upgrade().is_none()),
        "an old checkpoint outlived the start of run 2: the session held the \
         old result through the new run"
    );
    assert!(
        session.simulation_result().is_none(),
        "a run that fails after the release leaves no simulation"
    );
}
