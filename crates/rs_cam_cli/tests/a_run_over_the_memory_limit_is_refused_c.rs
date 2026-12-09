//! Sim perf item C (`planning/sim_perf_2026-12-09/CEILING_W3_W6_DESIGN.md`
//! 5.3, 7.3 tests 8 and 9): the CLI meets the one core memory preflight.
//!
//! - A run whose simulation cannot fit the memory limit stops before it
//!   generates. The error is the core sentence of the preflight
//!   (`PreflightRefusal::describe`), not the guard sentence of a stopped
//!   job, and no G-code file exists.
//! - A run with no limit is admitted at stride 1: `summary.json` holds no
//!   `display_degrade` key.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/rest_cascade_g_restres/project.toml")
}

/// Run `project --memory-limit <limit> --emit-gcode`; answer the exit
/// status, the stderr text and the output folder.
fn run(tag: &str, limit: &str) -> (bool, String, PathBuf) {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("rs_cam_preflight_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("--memory-limit")
        .arg(limit)
        .arg("project")
        .arg(project())
        .arg("--output-dir")
        .arg(&out)
        .arg("--emit-gcode")
        .arg(out.join("job.nc"))
        .output()
        .expect("the CLI runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        out,
    )
}

#[test]
fn a_run_over_the_memory_limit_is_refused_with_the_core_sentence() {
    assert!(project().is_file(), "the fixture exists");
    let (ok, stderr, out) = run("tight", "1MiB");
    assert!(!ok, "a 1 MiB limit cannot hold the run: {stderr}");
    assert!(
        stderr.contains("Generate All refused before it started: it needs about"),
        "the error is the core preflight sentence: {stderr}"
    );
    assert!(
        stderr.contains("The cell was not changed."),
        "the whole core sentence: {stderr}"
    );
    assert!(
        !stderr.contains("stopped: the job needs about"),
        "the guard did not stop the run; the preflight refused it: {stderr}"
    );
    assert!(
        !out.join("job.nc").exists(),
        "a refused run writes no G-code"
    );
    let _ = std::fs::remove_dir_all(out);
}

#[test]
fn an_unlimited_run_states_no_degrade() {
    let (ok, stderr, out) = run("unlimited", "unlimited");
    assert!(ok, "the run with no limit succeeds: {stderr}");
    assert!(out.join("job.nc").is_file(), "the run writes its G-code");
    let summary: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(out.join("summary.json")).expect("summary.json"),
    )
    .expect("summary.json parses");
    // Non-vacuity: the summary holds the keys of a simulated run.
    assert!(summary.get("simulation_resolution").is_some(), "{summary}");
    assert!(
        summary.get("display_degrade").is_none(),
        "stride 1 states no degrade: {summary}"
    );
    let _ = std::fs::remove_dir_all(out);
}
