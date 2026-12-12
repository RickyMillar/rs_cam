//! S1C S4 (`planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` §2.3):
//! the CLI `project` command prints THE verdict of core
//! `session::verdict`, the report that the GUI and MCP read.
//!
//! The run gives:
//! - `summary.json`: `verdict` (the `OpVerdict` in snake case),
//!   `verdict_line` (`VerdictReport::headline`) and `counts`
//!   (`VerdictCounts`);
//! - stderr: `Verdict: {verdict_line}`, then `VerdictCounts::ops_line`,
//!   then `VerdictCounts::act_line`.
//!
//! The test holds the stderr lines equal to the lines that the core
//! methods make from the `summary.json` values. That part checks the print
//! against the file, not the file against the GUI: the viz sentry
//! `one_verdict_on_every_surface_s1c` and the core sentry
//! `the_batch_verdict_holds_each_export_row_s1c` hold the report itself.
//! The anchors (two enabled ops, a verdict word at the start of the line)
//! keep the test from a pass on an empty report.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};

use rs_cam_core::session::{OpVerdict, VerdictCounts};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_viz/tests/fixtures/stale_cards/face_and_rest_rough.toml")
}

fn count(counts: &serde_json::Value, key: &str) -> usize {
    counts[key]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or_else(|| panic!("`counts.{key}` is a count: {counts}"))
}

/// Every verdict, so that the JSON string maps back to one variant.
const VERDICTS: [OpVerdict; 8] = [
    OpVerdict::ActOn,
    OpVerdict::Blocked,
    OpVerdict::Stale,
    OpVerdict::NotGenerated,
    OpVerdict::Working,
    OpVerdict::Notes,
    OpVerdict::Clear,
    OpVerdict::Off,
];

#[test]
fn the_cli_prints_the_one_verdict_s1c() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("rs_cam_verdict_s1c_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("project")
        .arg(project())
        .arg("--summary")
        .arg("--output-dir")
        .arg(&out)
        .output()
        .expect("the CLI runs");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "the project run succeeds: {stderr}");
    let summary: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(out.join("summary.json")).expect("summary.json"),
    )
    .expect("summary.json parses");
    let _ = std::fs::remove_dir_all(&out);

    let c = &summary["counts"];
    let by_danger = c["by_danger"]
        .as_array()
        .expect("`counts.by_danger` is a list")
        .iter()
        .map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()))
        .collect::<Option<Vec<_>>>()
        .and_then(|v| <[usize; 3]>::try_from(v).ok())
        .expect("three danger counts");
    let counts = VerdictCounts {
        ops_enabled: count(c, "ops_enabled"),
        ops_current: count(c, "ops_current"),
        ops_blocked: count(c, "ops_blocked"),
        ops_stale: count(c, "ops_stale"),
        ops_not_generated: count(c, "ops_not_generated"),
        to_act_on: count(c, "to_act_on"),
        notes: count(c, "notes"),
        by_danger,
    };
    // Anchor: the fixture has two enabled ops, and the run generates both.
    assert_eq!(counts.ops_enabled, 2, "{c}");
    assert_eq!(
        serde_json::to_value(counts).expect("the counts serialise"),
        *c,
        "`counts` holds no other key"
    );

    let verdict = VERDICTS
        .into_iter()
        .find(|v| serde_json::to_value(v).expect("a verdict serialises") == summary["verdict"])
        .unwrap_or_else(|| panic!("`verdict` names no verdict: {}", summary["verdict"]));
    let line = summary["verdict_line"]
        .as_str()
        .expect("`verdict_line` is a string");
    assert!(
        line.starts_with(verdict.word()),
        "the line starts with the verdict word {:?}: {line}",
        verdict.word()
    );

    let lines: Vec<&str> = stderr.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("Verdict: "))
        .unwrap_or_else(|| panic!("no `Verdict:` line: {stderr}"));
    let printed: Vec<&str> = lines.iter().skip(at).take(3).copied().collect();
    assert_eq!(
        printed,
        [
            format!("Verdict: {line}").as_str(),
            counts.ops_line().as_str(),
            counts.act_line().as_str(),
        ],
        "the stderr lines are the lines of the one report"
    );
}
