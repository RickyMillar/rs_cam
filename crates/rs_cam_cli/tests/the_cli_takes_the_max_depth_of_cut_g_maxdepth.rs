//! G-MAXDEPTH C4: the CLI doors take `max_depth_of_cut`.
//!
//! - The `project` door: one small project (the plate of the core sentry
//!   `a_finish_takes_depth_steps_through_the_session_g_maxdepth`), with
//!   `max_depth_of_cut = 2.0` and `"auto"`. `rs_cam_cli project` publishes
//!   the move count and the cut and rapid lengths (`tp_*.json`) that an
//!   in-process `ProjectSession` gives for the same file. The option adds
//!   moves over the option off.
//! - The `job` door: the key in the `[operation.dressups]` table of an op
//!   is a dressup field (`DressupConfig::FIELD_DEFS`, no hand list): 2.0
//!   and "auto" run, a bad value refuses by the field name.
//!
//! The `job` door generates each op alone, as a `Fresh` op, so the stage
//! has no remaining stock there and warns (`load.max_depth.no_prior_stock`).
//! The `project` door walks `session::generation_plan` and simulates first,
//! so the extra cuts come out of that door.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{DressupConfig, StockSource};
use rs_cam_core::compute::operation_configs::DropCutterConfig;
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits, StockConfig};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolType};
use rs_cam_core::geo::P3;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{
    Command, LoadedModel, ProjectSession, ProjectSessionBuilder, SetDressupFieldArgs,
    SetSimulationResolutionArgs, SimulationOptions, SimulationResolution, ToolpathConfig,
};

/// The plate top (mm), the core sentry value.
const PLATE_Z_MM: f64 = 10.0;
/// The half width of the plate (mm).
const HALF_MM: f64 = 6.0;
/// The stock over the plate, the Wanaka peak depth (G-FINISHDEPTH).
const THICK_MM: f64 = 5.75;
/// The simulation cell (mm). The `project` door refuses a cell coarser
/// than the rest rule (`ProjectSession::rest_resolution_refusal`: the tip
/// radius / 5 = 1 mm / 5), so the file stores that cell.
const CELL_MM: f64 = 1.0 / 5.0;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rs_cam_cli_g_maxdepth_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn plate() -> (Vec<P3>, Vec<[u32; 3]>) {
    let h = HALF_MM;
    let z = PLATE_Z_MM;
    (
        vec![
            P3::new(-h, -h, z),
            P3::new(h, -h, z),
            P3::new(h, h, z),
            P3::new(-h, h, z),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
}

/// A binary STL of the plate.
fn write_plate_stl(path: &Path) {
    let (vertices, triangles) = plate();
    let mut bytes = vec![0_u8; 80];
    bytes.extend_from_slice(&u32::try_from(triangles.len()).unwrap().to_le_bytes());
    for tri in &triangles {
        for value in [0.0_f32, 0.0, 1.0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        for &i in tri {
            let p = vertices[i as usize];
            for value in [p.x, p.y, p.z] {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "test: an STL stores f32; the plate values are exact in f32"
                )]
                let value = value as f32;
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&0_u16.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

/// The Wanaka R1 x 6 x 20 mm 2F tapered ball (G-FINISHDEPTH).
fn wanaka_tool() -> ToolConfig {
    let mut t = ToolConfig::test_default(
        rs_cam_core::compute::ToolId::from_raw(1),
        ToolType::TaperedBallNose,
    );
    t.diameter = 2.0;
    t.set_flute_count(ToolFact::Stated(2));
    t.set_cutting_length(ToolFact::Stated(20.0));
    t.set_taper_half_angle(ToolFact::Stated(5.7106));
    t.set_shank_diameter(ToolFact::Stated(6.0));
    t.shaft_diameter = 6.0;
    t.set_stickout(ToolFact::Stated(28.0));
    t
}

/// The plate project with the max depth `value` (the JSON form of the
/// field setter; `null` = off), saved to `dir/<name>.toml`.
fn save_project(dir: &Path, stl: &Path, name: &str, value: serde_json::Value) -> PathBuf {
    let (vertices, triangles) = plate();
    let mut builder = ProjectSessionBuilder::new()
        .tool(wanaka_tool())
        .stock(StockConfig {
            x: 2.0 * HALF_MM + 4.0,
            y: 2.0 * HALF_MM + 4.0,
            z: Some(PLATE_Z_MM + THICK_MM),
            origin_x: -HALF_MM - 2.0,
            origin_y: -HALF_MM - 2.0,
            origin_z: 0.0,
            auto_from_model: false,
            material: Material::SolidWood {
                species: WoodSpecies::WhiteOak,
            },
            ..StockConfig::default()
        });
    let model_id = builder.add_model(LoadedModel {
        id: rs_cam_core::ids::ModelId::from_raw(0),
        path: stl.to_path_buf(),
        name: "plate".to_owned(),
        kind: Some(ModelKind::Stl),
        mesh: Some(Arc::new(rs_cam_core::mesh::TriangleMesh::from_raw(
            vertices, triangles,
        ))),
        items: Default::default(),
        enriched_mesh: None,
        units: Some(ModelUnits::Millimeters),
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    });
    let _ = builder
        .add_toolpath(
            0,
            ToolpathConfig {
                shoe: Default::default(),
                feeds_lock: Default::default(),
                id: rs_cam_core::compute::ToolpathId::from_raw(0),
                name: "Finish".to_owned(),
                enabled: true,
                operation: OperationConfig::DropCutter(DropCutterConfig {
                    stepover: Some(0.5),
                    feed_rate: Some(3657.0),
                    plunge_rate: Some(240.0),
                    spindle_rpm: Some(24_000),
                    ..DropCutterConfig::default()
                }),
                dressups: DressupConfig::default(),
                heights: Default::default(),
                tool_id: Some(rs_cam_core::ids::ToolId::from_raw(1)),
                model_id,
                pre_gcode: None,
                post_gcode: None,
                boundary: Default::default(),
                boundary_inherit: true,
                stock_source: StockSource::FromRemainingStock,
                coolant: Default::default(),
                debug_options: Default::default(),
                feeds_provenance: Default::default(),
                rest_analysis: Default::default(),
                planner_origin: None,
            },
        )
        .expect("the fixture toolpath is addable");
    let mut session = builder.build();
    let _ = session
        .apply(Command::SetSimulationResolution(
            SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(CELL_MM),
            },
        ))
        .expect("the resolution is in its domain");
    let _ = session
        .apply(Command::SetDressupField(SetDressupFieldArgs {
            index: 0,
            key: "max_depth_of_cut".to_owned(),
            value,
        }))
        .expect("the setter takes the value");
    let path = dir.join(format!("{name}.toml"));
    session.save(&path).expect("the project saves");
    path
}

/// The numbers of one toolpath: move count, cut length, rapid length.
type Numbers = (u64, f64, f64);

/// Two lengths are one length. `summary` writes the shortest text that
/// reads back to the same f64, but the `serde_json` parser of the test (no
/// `float_roundtrip` feature) can land one unit in the last place off, so
/// the test allows four units in the last place.
fn same_length(a: f64, b: f64) -> bool {
    (a - b).abs() <= 4.0 * f64::EPSILON * a.abs().max(b.abs())
}

/// `rs_cam_cli project` on `project`: the numbers of its one `tp_*.json`.
fn cli_numbers(project: &Path, out: &Path) -> Numbers {
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("project")
        .arg(project)
        .arg("--output-dir")
        .arg(out)
        .output()
        .expect("the CLI runs");
    assert!(
        run.status.success(),
        "the project runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let tp: Vec<PathBuf> = std::fs::read_dir(out)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("tp_") && n.ends_with(".json"))
        })
        .collect();
    assert_eq!(tp.len(), 1, "one toolpath file: {tp:?}");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&tp[0]).unwrap()).unwrap();
    (
        json["move_count"].as_u64().expect("a move count"),
        json["cutting_distance_mm"].as_f64().expect("a cut length"),
        json["rapid_distance_mm"].as_f64().expect("a rapid length"),
    )
}

/// The same file through `ProjectSession`: load, then generate in plan
/// order (a rest op simulates first).
fn session_numbers(project: &Path) -> Numbers {
    use rs_cam_core::session::generation_plan::{Scope, Step, plan};
    let mut session = ProjectSession::load(project).expect("the project loads");
    let cancel = AtomicBool::new(false);
    for step in plan(&session, Scope::Project) {
        match step {
            Step::Simulate { .. } => {
                let options = SimulationOptions {
                    resolution: session.simulation_resolution(),
                    ..SimulationOptions::default()
                };
                session
                    .run_simulation(
                        &options,
                        &cancel,
                        &rs_cam_core::budget::MemoryRoom::UNLIMITED,
                    )
                    .expect("the session simulates");
            }
            Step::Generate { index, .. } => {
                session
                    .generate_toolpath(index, &cancel)
                    .expect("the op generates");
            }
        }
    }
    let stats = &session.result_at(0).expect("a result").stats;
    (
        u64::try_from(stats.move_count).unwrap(),
        stats.cutting_distance,
        stats.rapid_distance,
    )
}

#[test]
fn the_project_door_gives_the_session_moves_g_maxdepth() {
    let dir = scratch("project");
    let stl = dir.join("plate.stl");
    write_plate_stl(&stl);

    let off = save_project(&dir, &stl, "off", serde_json::Value::Null);
    let text = std::fs::read_to_string(&off).unwrap();
    assert!(!text.contains("max_depth_of_cut"), "Off writes no key");
    let off_numbers = session_numbers(&off);

    for (name, value) in [
        ("stated", serde_json::json!(2.0)),
        ("auto", serde_json::json!("auto")),
    ] {
        let project = save_project(&dir, &stl, name, value.clone());
        let text = std::fs::read_to_string(&project).unwrap();
        assert!(
            text.contains("max_depth_of_cut"),
            "{name}: the file holds the key"
        );
        let cli = cli_numbers(&project, &dir.join(format!("out_{name}")));
        let session = session_numbers(&project);
        assert_eq!(cli.0, session.0, "{name}: one move count");
        assert!(same_length(cli.1, session.1), "{name}: one cut length");
        assert!(same_length(cli.2, session.2), "{name}: one rapid length");
        assert!(
            session.0 > off_numbers.0,
            "{name}: the option adds the extra cuts ({} > {})",
            session.0,
            off_numbers.0
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Run one job on the plate STL with `dressups` in the dressups table.
fn run_job(dir: &Path, stl: &Path, name: &str, dressups: &str) -> std::process::Output {
    let job = format!(
        r#"
[job]
output = "{name}.nc"

[tools.wanaka]
type = "tapered_ball_nose"
diameter = 2.0
flute_count = {{ stated = 2 }}
taper_angle = {{ stated = 5.7106 }}
shaft_diameter = 6.0
shank_diameter = {{ stated = 6.0 }}
stickout = {{ stated = 28.0 }}
centre_cutting = {{ stated = "yes" }}

[[operation]]
type = "drop_cutter"
input = "{input}"
tool = "wanaka"
stock_z = {stock_z}
stepover = 0.5
feed_rate = 3657
plunge_rate = 240

[operation.dressups]
{dressups}
"#,
        input = stl.display(),
        stock_z = PLATE_Z_MM + THICK_MM,
    );
    let path = dir.join(format!("{name}.toml"));
    std::fs::write(&path, job).unwrap();
    std::process::Command::new(env!("CARGO_BIN_EXE_rs_cam_cli"))
        .arg("job")
        .arg(&path)
        .output()
        .expect("the CLI runs")
}

#[test]
fn a_job_file_carries_the_max_depth_g_maxdepth() {
    let dir = scratch("job");
    let stl = dir.join("plate.stl");
    write_plate_stl(&stl);
    for (name, line) in [
        ("stated", "max_depth_of_cut = 2.0"),
        ("auto", "max_depth_of_cut = \"auto\""),
        ("off", "max_depth_of_cut = \"off\""),
    ] {
        let run = run_job(&dir, &stl, name, line);
        assert!(
            run.status.success(),
            "{name}: the job runs: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(dir.join(format!("{name}.nc")).exists(), "{name}: G-code");
    }
    let run = run_job(&dir, &stl, "bad", "max_depth_of_cut = \"deep\"");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "a bad value refuses: {stderr}");
    assert!(
        stderr.contains("max_depth_of_cut"),
        "the refusal names the field: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
