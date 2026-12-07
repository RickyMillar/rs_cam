//! G-FAILEDOP: an enabled operation whose generation fails is LISTED in the
//! output, never left absent, and the rows come in the run order of the
//! setup.
//!
//! Before G-FAILEDOP a failed operation gave one WARN line and nothing
//! more: `summary.json` had no key for it, and `variants.json` said
//! `"status": "ok"` with a shorter `tail`. Separately, `per_toolpath` and
//! the `tail` came in the order of the stored toolpath list, where
//! `AddToolpath` puts a new operation last, and not in the run order.
//!
//! The fixture is the G-RESTRES rest cascade: a pocket (id 0), then a rest
//! pocket (id 1).
//!
//! The failure: an operation whose `model_id` names no model (99). The
//! loader only warns (`MissingModelReference`), and the generation refuses
//! in the selection step (`RefusalCause::MissingSource`). The operation
//! cuts fresh stock, so it has no Stock edge and the walk does not read the
//! failure as a wait on prior stock. It is the last operation of the setup,
//! so no later operation reads its stock.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/rest_cascade_g_restres")
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(
        &std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())),
    )
    .unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

/// A clean work folder that holds the fixture model.
fn work_dir(tag: &str) -> PathBuf {
    let work =
        std::env::temp_dir().join(format!("rs_cam_failedop_cli_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(fixture_dir().join("square.svg"), work.join("square.svg")).unwrap();
    work
}

/// The fixture project text, and the start of its second operation.
fn fixture() -> (String, usize) {
    let text = std::fs::read_to_string(fixture_dir().join("project.toml")).unwrap();
    let second = text
        .find("[[setups.toolpaths]]\nid = 1\n")
        .expect("the fixture holds the rest pocket, id 1");
    (text, second)
}

/// A copy of the first operation (the fresh pocket) with another id, name
/// and model id.
fn pocket_copy(id: u64, name: &str, model_id: u64) -> String {
    let (text, second) = fixture();
    let first = text
        .find("[[setups.toolpaths]]\nid = 0\n")
        .expect("the fixture holds the pocket, id 0");
    let block = &text[first..second];
    let head = "[[setups.toolpaths]]\nid = 0\nname = \"Pocket\"\n";
    assert!(block.starts_with(head), "the pocket block: {block}");
    assert!(
        block.contains("model_id = 0\n"),
        "the pocket block: {block}"
    );
    assert!(
        block.contains("stock_source = \"fresh\"\n"),
        "the pocket block: {block}"
    );
    block
        .replacen(
            head,
            &format!("[[setups.toolpaths]]\nid = {id}\nname = \"{name}\"\n"),
            1,
        )
        .replacen("model_id = 0\n", &format!("model_id = {model_id}\n"), 1)
}

/// The fixture with a failing operation (id 2) after the rest pocket.
fn with_failing_tail() -> String {
    let (text, _) = fixture();
    format!("{text}\n{}", pocket_copy(2, "Broken pocket", 99))
}

/// The fixture with a new good operation (id 2) BEFORE the rest pocket.
fn with_inserted_op() -> String {
    let (text, second) = fixture();
    format!(
        "{}{}\n{}",
        &text[..second],
        pocket_copy(2, "Second pocket", 0),
        &text[second..]
    )
}

fn ids(rows: &serde_json::Value, key: &str) -> Vec<u64> {
    rows.as_array()
        .unwrap_or_else(|| panic!("a list: {rows}"))
        .iter()
        .map(|row| row[key].as_u64().unwrap_or_else(|| panic!("{key}: {row}")))
        .collect()
}

/// Assert that `errors` holds exactly one row, for the broken pocket.
fn assert_one_broken_pocket_row(errors: &serde_json::Value, context: &str) {
    let rows = errors
        .as_array()
        .unwrap_or_else(|| panic!("generation_errors is a list: {context}"));
    assert_eq!(rows.len(), 1, "one failed operation: {context}");
    assert_eq!(rows[0]["toolpath_id"], 2, "{context}");
    assert_eq!(rows[0]["name"], "Broken pocket", "{context}");
    assert!(
        rows[0]["error"]
            .as_str()
            .is_some_and(|e| !e.trim().is_empty()),
        "the row holds the core error text: {context}"
    );
}

/// `project`: a failed operation is in `summary.json` `generation_errors`,
/// and it has no `per_toolpath` row. A clean run writes an empty list.
#[test]
fn project_lists_a_failed_operation_in_the_summary() {
    let work = work_dir("project");
    let clean = work.join("clean.toml");
    std::fs::write(&clean, fixture().0).unwrap();
    let broken = work.join("broken.toml");
    std::fs::write(&broken, with_failing_tail()).unwrap();

    let run = |project: &Path, out: &Path| {
        std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
            .arg("project")
            .arg(project)
            .arg("--output-dir")
            .arg(out)
            .arg("--summary")
            .output()
            .expect("the CLI runs")
    };

    let clean_out = work.join("clean_out");
    let output = run(&clean, &clean_out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "the clean run succeeds: {stderr}");
    let summary = read_json(&clean_out.join("summary.json"));
    assert_eq!(
        summary["generation_errors"],
        serde_json::json!([]),
        "no generation failed: {summary}"
    );
    assert_eq!(ids(&summary["per_toolpath"], "id"), vec![0, 1], "{summary}");

    // A failed generation does not stop `project`; the summary names it.
    let broken_out = work.join("broken_out");
    let output = run(&broken, &broken_out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "a failed operation does not stop the run: {stderr}"
    );
    let summary = read_json(&broken_out.join("summary.json"));
    assert_one_broken_pocket_row(
        &summary["generation_errors"],
        &format!("{summary}\n{stderr}"),
    );
    assert_eq!(
        summary["awaiting_prior_stock"],
        serde_json::json!([]),
        "the failure is not a wait on prior stock: {summary}"
    );
    assert_eq!(
        ids(&summary["per_toolpath"], "id"),
        vec![0, 1],
        "the failed operation has no per_toolpath row: {summary}"
    );
    assert!(
        stderr.contains("generation FAILED"),
        "the --summary text names the failure: {stderr}"
    );

    let _ = std::fs::remove_dir_all(&work);
}

/// `variants`: a variant whose tail operation fails is `incomplete` and
/// names the operation; a good variant stays `ok`. A new operation before
/// an existing tail operation keeps the run order in `per_toolpath` and in
/// the `tail`.
#[test]
fn variants_mark_a_failed_tail_and_keep_the_run_order() {
    let work = work_dir("variants");
    let base = work.join("base.toml");
    std::fs::write(&base, fixture().0).unwrap();
    let broken = work.join("broken.toml");
    std::fs::write(&broken, with_failing_tail()).unwrap();
    let inserted = work.join("inserted.toml");
    std::fs::write(&inserted, with_inserted_op()).unwrap();

    let out = work.join("out");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("variants")
        .arg("--base")
        .arg(&base)
        .args(["--setup", "Setup 1", "--keep-through", "0"])
        .arg("--variant")
        .arg(format!("good={}", base.display()))
        .arg("--variant")
        .arg(format!("broken={}", broken.display()))
        .arg("--variant")
        .arg(format!("inserted={}", inserted.display()))
        .arg("--output-dir")
        .arg(&out)
        .output()
        .expect("the CLI runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    // `run_variants_command`: only `refused` and `failed` end the command
    // with an error. An `incomplete` variant ran to the end.
    assert!(
        output.status.success(),
        "an incomplete variant does not end the command with an error: {stderr}"
    );

    let record = read_json(&out.join("variants.json"));
    let variant = |name: &str| -> &serde_json::Value {
        record["variants"]
            .as_array()
            .expect("variants is a list")
            .iter()
            .find(|v| v["name"] == name)
            .unwrap_or_else(|| panic!("variants.json holds no variant {name}: {record}"))
    };

    // The two variants with no failure.
    for name in ["good", "inserted"] {
        assert_eq!(variant(name)["status"], "ok", "{name}: {record}\n{stderr}");
        assert_eq!(
            variant(name)["generation_errors"],
            serde_json::json!([]),
            "{name}: {record}"
        );
        assert_eq!(
            variant(name)["awaiting_prior_stock"],
            serde_json::json!([]),
            "{name}: {record}"
        );
    }
    assert_eq!(ids(&variant("good")["tail"], "id"), vec![1], "{record}");

    // The broken variant: `incomplete`, with the failed tail operation.
    assert_eq!(
        variant("broken")["status"],
        "incomplete",
        "{record}\n{stderr}"
    );
    assert_one_broken_pocket_row(
        &variant("broken")["generation_errors"],
        &format!("{record}\n{stderr}"),
    );
    assert_eq!(
        variant("broken")["awaiting_prior_stock"],
        serde_json::json!([]),
        "{record}"
    );
    assert_eq!(
        ids(&variant("broken")["tail"], "id"),
        vec![1],
        "the failed operation has no tail row: {record}"
    );
    let broken_summary = read_json(&out.join("broken").join("summary.json"));
    assert_one_broken_pocket_row(
        &broken_summary["generation_errors"],
        &broken_summary.to_string(),
    );

    // The inserted variant: the clone adds id 2 at the end of the stored
    // list and moves it before id 1 in the setup. The run order is 0, 2, 1.
    assert_eq!(
        ids(&variant("inserted")["tail"], "id"),
        vec![2, 1],
        "the tail is in the run order: {record}"
    );
    let inserted_summary = read_json(&out.join("inserted").join("summary.json"));
    assert_eq!(
        ids(&inserted_summary["per_toolpath"], "id"),
        vec![0, 2, 1],
        "per_toolpath is in the run order: {inserted_summary}"
    );

    let _ = std::fs::remove_dir_all(&work);
}
