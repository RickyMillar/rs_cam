//! `rs_cam_cli variants`: the prefix runs one time, each variant runs on a
//! clone of the session, and the clone path gives the numbers of a plain
//! `project` run.
//!
//! The fixture is the G-RESTRES rest cascade: a pocket (the prefix), then
//! a rest pocket (the tail). Variant `a` is the base file. Variant `b` has
//! another stepover in the tail. Variant `c` has another stepover in the
//! PREFIX, so the command refuses it and names the operation.
//!
//! G-DEVMODEL: `--deviations` compares with the one mesh model of the setup's simulated
//! toolpaths, never with the first mesh of the project. A second test runs
//! two face passes on a mesh that is not the first model of the project.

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

/// An ASCII STL of a 40 mm square plane at height `z`.
fn mesh_stl(z: f64) -> String {
    format!(
        "solid square\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 {z}\n      vertex 40 0 {z}\n      vertex 40 40 {z}\n    endloop\n  endfacet\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 {z}\n      vertex 40 40 {z}\n      vertex 0 40 {z}\n    endloop\n  endfacet\nendsolid square\n"
    )
}

/// The two `rows * cols` f32 grids of a `deviations.bin`: `(dev, top_z)`.
fn read_grids(path: &Path, rows: usize, cols: usize) -> (Vec<f32>, Vec<f32>) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let cells = rows * cols;
    assert_eq!(bytes.len(), cells * 8, "two f32 grids of {rows}x{cols}");
    let at = |i: usize| f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    (
        (0..cells).map(at).collect(),
        (cells..2 * cells).map(at).collect(),
    )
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
    // A decoy mesh is a second model of the project: no toolpath cuts it,
    // so `--deviations` must not compare with it.
    let fixture_text = std::fs::read_to_string(fixture_dir().join("project.toml")).unwrap();
    std::fs::copy(fixture_dir().join("square.svg"), work.join("square.svg")).unwrap();
    std::fs::write(work.join("decoy.stl"), mesh_stl(-1.75)).unwrap();
    let svg_model = "[[models]]\nid = 0\npath = \"square.svg\"\nname = \"Square\"\nkind = \"svg\"\nunits = { kind = \"millimeters\" }\n";
    assert!(
        fixture_text.contains(svg_model),
        "the fixture holds its one SVG model"
    );
    let base_text = fixture_text.replace(
        svg_model,
        &format!(
            "{svg_model}\n[[models]]\nid = 1\npath = \"decoy.stl\"\nname = \"Decoy mesh\"\nkind = \"stl\"\nunits = {{ kind = \"millimeters\" }}\n"
        ),
    );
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

    // The toolpaths cut only the drawing, model 0, which has no mesh. The
    // decoy mesh (model 1) is the only mesh of the project, and the command
    // does not fall back to it: there is no deviation grid, and the JSON
    // says why.
    let deviations = read_json(&out.join("a").join("deviations.json"));
    assert_eq!(deviations["written"], false, "{deviations}");
    assert!(
        deviations["reason"].as_str().is_some_and(|r| {
            r.contains("0 (Square)") && r.contains("none of them holds a mesh")
        }),
        "{deviations}"
    );
    assert!(
        !out.join("a").join("deviations.bin").exists(),
        "no grid is written"
    );

    let _ = std::fs::remove_dir_all(&work);
}

/// A project of two flat face passes. The first pass cuts model 1; the
/// second cuts `tail_model`. Model 0 is a decoy mesh far above the stock, so
/// a comparison with the first mesh of the project has no sample at all.
/// Model 2 is a drawing, a 2D model.
fn face_project(tail_model: u64) -> String {
    let fixture_text = std::fs::read_to_string(fixture_dir().join("project.toml")).unwrap();
    let head = &fixture_text[..fixture_text
        .find("[[models]]")
        .expect("the fixture holds models")];
    let models = "[[models]]\nid = 0\npath = \"decoy.stl\"\nname = \"Decoy mesh\"\nkind = \"stl\"\nunits = { kind = \"millimeters\" }\n\n[[models]]\nid = 1\npath = \"selected.stl\"\nname = \"Selected mesh\"\nkind = \"stl\"\nunits = { kind = \"millimeters\" }\n\n[[models]]\nid = 2\npath = \"square.svg\"\nname = \"Square\"\nkind = \"svg\"\nunits = { kind = \"millimeters\" }\n\n";
    let op = |id: u64, name: &str, model: u64, source: &str, depth: f64| {
        format!(
            "[[setups.toolpaths]]\nid = {id}\nname = \"{name}\"\nenabled = true\ntool_id = 0\nmodel_id = {model}\nstock_source = \"{source}\"\n\n[setups.toolpaths.operation]\nkind = \"face\"\n\n[setups.toolpaths.operation.params]\nstepover = 3.0\ndepth = {depth:.1}\ndepth_per_pass = {depth:.1}\nfeed_rate = 1000.0\nplunge_rate = 500.0\nspindle_rpm = 18000\ndirection = \"zigzag\"\n\n"
        )
    };
    format!(
        "{head}{models}[[setups]]\nname = \"Setup 1\"\n\n{}{}",
        op(0, "Face", 1, "fresh", 1.0),
        op(1, "Face deeper", tail_model, "from_remaining_stock", 1.5)
    )
}

/// G-DEVMODEL: the deviations of a setup compare with the one mesh model
/// that its simulated toolpaths name. A 2D model does not count, and two
/// mesh models are ambiguous.
#[test]
fn deviations_compare_with_the_model_the_setup_cuts() {
    let work = std::env::temp_dir().join(format!(
        "rs_cam_variants_cli_deviations_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();

    // The stock is 40 x 40 mm, its top at Z 0. The decoy plane is at Z 1234,
    // more than the 2 mm relevance threshold from every column top. The
    // selected plane is at Z -1.75, 0.25 mm below the floor of the deeper
    // face pass (Z -1.5).
    std::fs::write(work.join("decoy.stl"), mesh_stl(1234.0)).unwrap();
    std::fs::write(work.join("selected.stl"), mesh_stl(-1.75)).unwrap();
    std::fs::copy(fixture_dir().join("square.svg"), work.join("square.svg")).unwrap();
    let base = work.join("base.toml");
    std::fs::write(&base, face_project(1)).unwrap();
    // The tail of `mixed` cuts the drawing: the setup names one mesh model
    // and one 2D model, so the mesh model is the reference.
    let mixed = work.join("mixed.toml");
    std::fs::write(&mixed, face_project(2)).unwrap();
    // The tail of `ambiguous` cuts the decoy: the setup names two mesh
    // models.
    let ambiguous = work.join("ambiguous.toml");
    std::fs::write(&ambiguous, face_project(0)).unwrap();

    let out = work.join("out");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("variants")
        .arg("--base")
        .arg(&base)
        .args(["--setup", "Setup 1", "--keep-through", "0"])
        .arg("--variant")
        .arg(format!("selected={}", base.display()))
        .arg("--variant")
        .arg(format!("mixed={}", mixed.display()))
        .arg("--variant")
        .arg(format!("ambiguous={}", ambiguous.display()))
        .arg("--output-dir")
        .arg(&out)
        .arg("--deviations")
        .output()
        .expect("the CLI runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "every variant runs: {stderr}");

    // The reference is model 1, the mesh model of the toolpaths, and not
    // model 0, the first mesh of the project.
    // The tail of `mixed` on the drawing has moves, so the simulation
    // carves it and the setup does name the 2D model.
    let mixed_summary = read_json(&out.join("mixed").join("summary.json"));
    assert!(
        summary_row(&mixed_summary, 1)["move_count"]
            .as_u64()
            .is_some_and(|count| count > 0),
        "{mixed_summary}"
    );
    for name in ["selected", "mixed"] {
        assert_written_against_the_selected_mesh(&out.join(name));
    }

    // Two mesh models in one setup: no grid, and the reason names them.
    let deviations = read_json(&out.join("ambiguous").join("deviations.json"));
    assert_eq!(deviations["written"], false, "{deviations}");
    assert!(
        deviations["reason"].as_str().is_some_and(|r| {
            r.contains("more than one mesh model")
                && r.contains("0 (Decoy mesh)")
                && r.contains("1 (Selected mesh)")
        }),
        "{deviations}"
    );
    assert!(
        !out.join("ambiguous").join("deviations.bin").exists(),
        "no grid is written"
    );

    let _ = std::fs::remove_dir_all(&work);
}

/// The variant in `dir` wrote its deviations against model 1 (the plane at
/// Z -1.75), and the deeper face pass left Z -1.5 in every sampled cell.
fn assert_written_against_the_selected_mesh(dir: &Path) {
    let deviations = read_json(&dir.join("deviations.json"));
    assert_eq!(deviations["written"], true, "{deviations}");
    assert_eq!(deviations["reference_model"]["id"], 1, "{deviations}");
    assert_eq!(
        deviations["reference_model"]["name"], "Selected mesh",
        "{deviations}"
    );
    assert_eq!(deviations["group_ordinal"], 0, "{deviations}");
    let rows = deviations["rows"].as_u64().expect("rows") as usize;
    let cols = deviations["cols"].as_u64().expect("cols") as usize;
    assert_eq!((rows, cols), (81, 81), "40 mm / 0.5 mm + 1: {deviations}");

    // The payload has no header: dev is followed by top_z.
    let (dev, top_z) = read_grids(&dir.join("deviations.bin"), rows, cols);
    let sample_count = deviations["sample_count"].as_u64().expect("sample_count") as usize;
    assert_eq!(
        sample_count,
        dev.iter().filter(|value| value.is_finite()).count(),
        "sample_count is the count of finite dev cells: {deviations}"
    );
    assert!(
        sample_count > 0,
        "the selected plane is sampled: {deviations}"
    );
    for (index, (deviation, top)) in dev.iter().zip(top_z.iter()).enumerate() {
        assert_eq!(
            deviation.is_nan(),
            top.is_nan(),
            "cell {index}: dev {deviation} and top_z {top} are both NaN or neither"
        );
        if deviation.is_finite() {
            assert!(
                (deviation - (top + 1.75)).abs() < 1e-4,
                "cell {index}: dev {deviation} is not top_z {top} minus the model Z -1.75"
            );
            assert!(
                (top + 1.5).abs() < 1e-4,
                "cell {index}: the deeper face pass leaves Z -1.5, not {top}"
            );
        }
    }
}
