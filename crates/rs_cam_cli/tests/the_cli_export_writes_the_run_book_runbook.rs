//! `rs_cam_cli project --emit-gcode <path>` writes the run book beside the
//! cut file, as the GUI and MCP export do (`export::runbook`, design
//! `planning/runbook_2026-11-23/DESIGN.md`): the page `<stem>.runbook.html`
//! and the folder `<stem>_by_tool/` with one program per tool segment.
//!
//! The fixture: a copy of the G-RESTRES rest cascade with a grblHAL post
//! (its preamble writes the M6 of the first tool) and a 3 mm end mill on
//! the rest pocket (cell 0.3 mm, the rest rule of a 3 mm tool). So the program has two tool segments and one M6 per
//! segment, and the run book can split it.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_core/tests/fixtures/rest_cascade_g_restres")
}

/// The second tool of the copy: the rest pocket cuts with it.
const SECOND_TOOL: &str = r#"
[[tools]]
id = 1
name = "3 mm End Mill"
type = "end_mill"
diameter = 3.0
cutting_length = { estimated = 12.0, basis = "test fixture" }
flute_count = { estimated = 2, basis = "test fixture" }
tool_number = 2
centre_cutting = { stated = "yes" }
"#;

/// Write the two-tool grblHAL copy of the fixture into `dir` and answer
/// its path.
fn write_two_tool_project(dir: &Path) -> PathBuf {
    let text =
        std::fs::read_to_string(fixture_dir().join("project.toml")).expect("the fixture exists");
    let text = text.replacen(
        "[job.simulation]",
        "[job.post]\nformat = \"grblhal\"\n\n[job.simulation]",
        1,
    );
    // The rest of a 3 mm tool needs a cell of its tip radius / 5 = 0.3 mm.
    let text = text.replacen("resolution_mm = 0.5", "resolution_mm = 0.3", 1);
    let text = text.replacen("[[models]]", &format!("{SECOND_TOOL}\n[[models]]"), 1);
    let rest = text
        .find("name = \"Rest pocket\"")
        .expect("the rest pocket row");
    let (head, tail) = text.split_at(rest);
    let text = format!("{head}{}", tail.replacen("tool_id = 0", "tool_id = 1", 1));
    std::fs::copy(fixture_dir().join("square.svg"), dir.join("square.svg")).expect("the model");
    let project = dir.join("project.toml");
    std::fs::write(&project, text).expect("the project copy");
    project
}

#[test]
fn the_cli_export_writes_the_run_book_runbook() {
    let out =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli_runbook_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("the scratch folder");
    let project = write_two_tool_project(&out);
    let program = out.join("job.nc");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("project")
        .arg(&project)
        .arg("--output-dir")
        .arg(out.join("report"))
        .arg("--emit-gcode")
        .arg(&program)
        .arg("--summary")
        .output()
        .expect("the CLI runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the project run succeeds: {stderr}"
    );
    assert!(program.is_file(), "the cut file exists");

    // The page sits beside the cut file and names the cut file.
    let page = out.join("job.runbook.html");
    let html = std::fs::read_to_string(&page).expect("the run book page exists");
    assert!(html.contains("job.nc"), "the page names the cut file");
    assert!(
        html.contains("Setup 1"),
        "the page lists the setup of the fixture"
    );

    // The by-tool folder holds one program per tool segment (T1, then
    // T2), and each one ends the program.
    let dir = out.join("job_by_tool");
    let files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("the by-tool folder exists")
        .map(|e| e.expect("an entry").path())
        .collect();
    assert_eq!(files.len(), 2, "one program per tool segment: {files:?}");
    for file in &files {
        let text = std::fs::read_to_string(file).expect("a split program");
        assert!(text.contains("M30"), "{} ends the program", file.display());
    }

    // The summary prints the run book path.
    assert!(
        stderr.contains(&format!("Run book: {}", page.display())),
        "the summary prints the run book path: {stderr}"
    );

    let _ = std::fs::remove_dir_all(&out);
}
