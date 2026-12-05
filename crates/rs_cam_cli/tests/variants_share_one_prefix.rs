//! `rs_cam_cli variants`: the prefix runs one time, each variant runs on a
//! clone of the session, and the clone path gives the numbers of a plain
//! `project` run.
//!
//! The fixture is the G-RESTRES rest cascade: a pocket (the prefix), then
//! a rest pocket (the tail). Variant `a` is the base file. Variant `b` has
//! another stepover in the tail. Variant `c` has another stepover in the
//! PREFIX, so the command refuses it and names the operation.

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

/// The `per_toolpath` row of toolpath `id` in a `summary.json`.
fn summary_row(summary: &serde_json::Value, id: u64) -> &serde_json::Value {
    summary["per_toolpath"]
        .as_array()
        .expect("per_toolpath is a list")
        .iter()
        .find(|row| row["id"].as_u64() == Some(id))
        .unwrap_or_else(|| panic!("summary.json holds no toolpath {id}: {summary}"))
}

#[test]
fn each_variant_runs_on_a_clone_of_the_prefix_and_matches_project() {
    let work = std::env::temp_dir().join(format!("rs_cam_variants_cli_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();

    // The project files sit beside a copy of the model, so each relative
    // model path resolves.
    let base_text = std::fs::read_to_string(fixture_dir().join("project.toml")).unwrap();
    std::fs::copy(fixture_dir().join("square.svg"), work.join("square.svg")).unwrap();
    let base = work.join("base.toml");
    std::fs::write(&base, &base_text).unwrap();
    let variant_a = work.join("a.toml");
    std::fs::write(&variant_a, &base_text).unwrap();
    let variant_b = work.join("b.toml");
    assert!(
        base_text.contains("stepover = 1.5"),
        "the tail states its stepover"
    );
    std::fs::write(
        &variant_b,
        base_text.replace("stepover = 1.5", "stepover = 1.0"),
    )
    .unwrap();
    let variant_c = work.join("c.toml");
    assert!(
        base_text.contains("stepover = 2.0"),
        "the prefix states its stepover"
    );
    std::fs::write(
        &variant_c,
        base_text.replace("stepover = 2.0", "stepover = 2.5"),
    )
    .unwrap();

    // The plain run of the base file.
    let plain = work.join("plain");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("project")
        .arg(&base)
        .arg("--output-dir")
        .arg(&plain)
        .status()
        .expect("the CLI runs");
    assert!(status.success(), "the plain project run succeeds");
    let plain_summary = read_json(&plain.join("summary.json"));

    // Variant `b` comes from a variants file.
    let variants_file = work.join("variants.json");
    std::fs::write(
        &variants_file,
        serde_json::json!([{ "name": "b", "project": variant_b }]).to_string(),
    )
    .unwrap();
    let out = work.join("out");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("variants")
        .arg("--base")
        .arg(&base)
        .args(["--setup", "Setup 1", "--keep-through", "0"])
        .arg("--variant")
        .arg(format!("a={}", variant_a.display()))
        .arg("--variants-file")
        .arg(&variants_file)
        .arg("--variant")
        .arg(format!("c={}", variant_c.display()))
        .arg("--output-dir")
        .arg(&out)
        .args(["--jobs", "2", "--deviations", "--emit-gcode"])
        .output()
        .expect("the CLI runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "a refused variant ends the command with an error: {stderr}"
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

    // Both good variants ran to the report.
    for name in ["a", "b"] {
        assert_eq!(variant(name)["status"], "ok", "{name}: {record}\n{stderr}");
        assert!(
            out.join(name).join("summary.json").exists(),
            "{name}/summary.json"
        );
        assert!(
            out.join(name).join(format!("{name}.nc")).exists(),
            "{name}.nc"
        );
        // The clone path: the walk generated the tail and no prefix
        // operation. A walk that generates the prefix again gives the same
        // moves, so the move count alone does not show this.
        assert_eq!(
            variant(name)["generated"],
            1,
            "{name} generates the tail only"
        );
        assert_eq!(
            variant(name)["already_current"],
            1,
            "{name} keeps the prefix result"
        );
        assert_eq!(variant(name)["tail"].as_array().map(Vec::len), Some(1));
    }

    // Parity: the clone path of the base file gives the plain numbers.
    let a_summary = read_json(&out.join("a").join("summary.json"));
    for id in [0, 1] {
        assert_eq!(
            summary_row(&a_summary, id)["move_count"],
            summary_row(&plain_summary, id)["move_count"],
            "toolpath {id}: the variant of the base file has the moves of `project`"
        );
        assert_eq!(
            summary_row(&a_summary, id)["runtime_s"],
            summary_row(&plain_summary, id)["runtime_s"],
            "toolpath {id}: and its cycle time"
        );
    }
    assert_eq!(
        a_summary["total_runtime_s"],
        plain_summary["total_runtime_s"]
    );
    assert_eq!(
        variant("a")["tail"][0]["move_count"],
        summary_row(&plain_summary, 1)["move_count"],
        "variants.json states the tail row of summary.json"
    );
    // The other stepover reached the tail of `b`, and not its prefix.
    let b_summary = read_json(&out.join("b").join("summary.json"));
    assert_eq!(
        summary_row(&b_summary, 0)["move_count"],
        summary_row(&plain_summary, 0)["move_count"]
    );
    assert_ne!(
        summary_row(&b_summary, 1)["move_count"],
        summary_row(&plain_summary, 1)["move_count"],
        "the stepover of variant b changes its tail"
    );

    // A prefix that differs is refused, and the reason names the operation.
    assert_eq!(variant("c")["status"], "refused", "{record}");
    let reason = variant("c")["reason"].as_str().expect("a reason");
    assert!(
        reason.contains("#0 'Pocket'") && reason.contains("stepover"),
        "the refusal names the first prefix operation that differs: {reason}"
    );
    assert!(
        !out.join("c").join("summary.json").exists(),
        "a refused variant runs nothing"
    );

    // The drawing project holds no mesh, so there is no deviation grid,
    // and the JSON says why.
    let deviations = read_json(&out.join("a").join("deviations.json"));
    assert_eq!(deviations["written"], false);
    assert!(
        deviations["reason"]
            .as_str()
            .is_some_and(|r| r.contains("mesh")),
        "{deviations}"
    );

    let _ = std::fs::remove_dir_all(&work);
}
