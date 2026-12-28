//! Sim perf item C (`planning/sim_perf_2026-12-09/CEILING_W3_W6_DESIGN.md`
//! section 5): one core door for the memory preflight.
//!
//! 1. The session door is a batch surface (mesh on request): its need books
//!    no display terms, so it has no display stride to degrade. A viewer
//!    twin of the same need degrades the stride before it refuses. That the
//!    stride does not reach the stock or the cut trace (PC4) is proved by
//!    `a_display_stride_degrades_before_a_refusal_d` on a viewer run.
//! 2. A refusal keeps the old simulation and allocates no grid (PC2).
//! 3. The plan-start need reads every grid box of the run, not only the
//!    world box (the lateral setup of the fixture).
//!    Row 48: a viewer plan books the moved copy of each model that its
//!    enabled operations cut.
//! 4. No limit, or a limit with no idle baseline, admits at stride 1 (PC5).
//! 5. No product source skips the preflight (PC1): a scan of the product
//!    sources of core, viz and the CLI.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(clippy::panic, reason = "test code: a failed match is a failed test")]
#![expect(
    clippy::indexing_slicing,
    reason = "test code: the scan indexes lines it has counted"
)]

mod common;

use std::collections::{BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rs_cam_core::budget::estimate::{
    Admission, PreflightJob, SimulationNeed, admit, index_stride_floor, triangle_mesh_bytes,
};
use rs_cam_core::budget::{MemoryBudget, MemoryRoom};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::PocketConfig;
use rs_cam_core::compute::simulate::{SimReadsKind, SimulationResult};
use rs_cam_core::compute::stock_config::StockConfig;
use rs_cam_core::compute::transform::FaceUp;
use rs_cam_core::dexel_stock::TriDexelStock;
use rs_cam_core::session::{
    AddSetupArgs, AddToolpathArgs, Command, ProjectSession, SessionError, SimulationOptions,
    SimulationResolution,
};

/// The cell of the session fixture, in mm.
const CELL_MM: f64 = 0.5;

/// The session of `a_rerun_releases_the_old_simulation_g_simmem`: one
/// pocket, generated.
fn pocket_session() -> ProjectSession {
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
    session
}

/// Modulation off: the trace of the run is the trace of the simulation.
fn options() -> SimulationOptions {
    SimulationOptions {
        resolution: SimulationResolution::Fixed(CELL_MM),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    }
}

/// A room with this limit and an idle baseline of 0 bytes.
fn room_with_limit(limit_bytes: u64) -> MemoryRoom {
    MemoryRoom {
        budget: MemoryBudget::with_limit(limit_bytes),
        idle_baseline_bytes: Some(0),
        system_bytes: None,
    }
}

fn stock_bits(stock: &TriDexelStock) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let g = &stock.z_grid;
    g.rows.hash(&mut h);
    g.cols.hash(&mut h);
    g.cell_size.to_bits().hash(&mut h);
    for ray in g.rays() {
        ray.len().hash(&mut h);
        for seg in ray.iter() {
            seg.enter.to_bits().hash(&mut h);
            seg.exit.to_bits().hash(&mut h);
        }
    }
    for t in &g.conservative_top {
        t.to_bits().hash(&mut h);
    }
    h.finish()
}

/// The trace bytes, the prior stock hashes by id and the checkpoint stock
/// hashes (`None`: the run kept no stock there).
type CutRecord = (Vec<u8>, Vec<(usize, u64)>, Vec<Option<u64>>);

/// Every stock and the cut record of a result, as bits.
///
/// Kept grids (stage 2): the session door is a batch run, so a checkpoint
/// can hold no stock (`None`). Both runs keep the same slots.
fn cut_record(result: &SimulationResult) -> CutRecord {
    let trace = serde_json::to_vec(result.cut_trace.as_ref().expect("a trace").as_ref())
        .expect("the trace serialises");
    let mut prior: Vec<(usize, u64)> = result
        .prior_stocks
        .iter()
        .map(|(id, stock)| (id.raw(), stock_bits(stock)))
        .collect();
    prior.sort_unstable();
    let checkpoints = result
        .checkpoints
        .iter()
        .map(|checkpoint| checkpoint.stock.held().map(|stock| stock_bits(stock)))
        .collect();
    (trace, prior, checkpoints)
}

#[test]
fn the_session_door_degrades_before_it_refuses() {
    let mut session = pocket_session();
    let opts = options();
    let need = session.simulation_need(&opts).expect("the need builds");
    // The session door is a batch surface: the need books no display terms.
    assert_eq!(need.load.display, SimReadsKind::Batch);
    assert_eq!(need.display_stride_cap(), 1, "a batch need has no stride");
    assert_eq!(
        need.bytes_at_stride(2),
        need.bytes(),
        "a batch need does not change with the display stride"
    );

    // The viewer twin of the same need: the display terms come back, and the
    // one decision degrades the stride before it refuses.
    let mut viewer = need;
    viewer.load.display = SimReadsKind::Viewer;
    assert!(
        viewer.bytes_at_stride(2) < viewer.bytes(),
        "the fixture must save bytes at stride 2"
    );
    assert!(need.bytes() < viewer.bytes(), "the batch need is lower");
    let tight = room_with_limit(viewer.bytes_at_stride(2));
    assert_eq!(admit(&tight, &viewer).map(Admission::display_stride), Ok(2));

    let full = {
        let result = session
            .run_simulation(&opts, &AtomicBool::new(false), &MemoryRoom::UNLIMITED)
            .expect("the unlimited run simulates");
        assert_eq!(result.display_degrade, None, "no limit: stride 1");
        assert!(result.display.is_none(), "the session door builds no mesh");
        cut_record(result)
    };
    // Non-vacuity: the fixture cuts.
    {
        let trace = session
            .simulation_result()
            .and_then(|result| result.cut_trace.as_ref())
            .expect("a trace");
        assert!(trace.samples.len() > 100, "{} samples", trace.samples.len());
        assert!(trace.summary.total_removed_volume_est_mm3 > 10.0);
    }

    // The room that makes the viewer degrade is more than the batch need: the
    // session door runs at stride 1 there, and gives the same stocks.
    assert!(need.bytes() <= viewer.bytes_at_stride(2));
    let same = {
        let result = session
            .run_simulation(&opts, &AtomicBool::new(false), &tight)
            .expect("the batch need fits");
        assert_eq!(result.display_degrade, None, "a batch run does not degrade");
        cut_record(result)
    };
    assert!(full.0 == same.0, "the cut trace reads the room");
    assert_eq!(full.1, same.1, "a prior stock reads the room");
    assert_eq!(full.2, same.2, "a checkpoint stock reads the room");
}

#[test]
fn a_refusal_keeps_the_old_simulation() {
    let mut session = pocket_session();
    let opts = options();
    let first_trace = session
        .run_simulation(&opts, &AtomicBool::new(false), &MemoryRoom::UNLIMITED)
        .expect("the unlimited run simulates")
        .cut_trace
        .clone()
        .expect("a trace");

    let need = session.simulation_need(&opts).expect("the need builds");
    let room = room_with_limit(need.bytes_at_stride(need.display_stride_cap()) - 1);
    let Err(error) = session.run_simulation(&opts, &AtomicBool::new(false), &room) else {
        panic!("one byte under the estimate at the stride cap must refuse");
    };
    let SessionError::OverMemoryBudget { job, refusal } = &error else {
        panic!("the refusal is typed: {error}");
    };
    assert_eq!(*job, PreflightJob::Simulation);
    assert_eq!(
        error.to_string(),
        refusal.describe(PreflightJob::Simulation)
    );
    let kept = session
        .simulation_result()
        .and_then(|result| result.cut_trace.as_ref())
        .expect("the old simulation stays");
    assert!(
        std::sync::Arc::ptr_eq(kept, &first_trace),
        "the refusal replaced the old simulation"
    );
}

/// A stock of 100 x 40 x 60 mm (X, Y, Z) with a Top setup and one Front
/// setup. The Front setup's grid spans X by Z, so its footprint is
/// 100 x 60 mm, larger than the world box (100 x 40 mm).
fn lateral_session() -> ProjectSession {
    let stock = StockConfig {
        x: 100.0,
        y: 40.0,
        z: Some(60.0),
        origin_x: -50.0,
        origin_y: -20.0,
        origin_z: -60.0,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let mut session = common::session::single_op_session(
        stock,
        common::tools::endmill_tool_config(6.0),
        common::session::polygon_model(vec![common::session::square_polygon(15.0)], "square"),
        "Pocket top",
        OperationConfig::Pocket(PocketConfig {
            floor: rs_cam_core::compute::floor::Floor::top(2.0),
            depth_per_pass: Some(1.0),
            ..PocketConfig::default()
        }),
    );
    common::session::generate(&mut session, 0);
    let tool_id = session.tools()[0].id;
    let model_id = session.models()[0].id;
    let setup_index = session
        .apply(Command::AddSetup(AddSetupArgs {
            name: Some("Front".to_owned()),
            face_up: FaceUp::Front,
        }))
        .expect("the session accepts a setup")
        .created
        .expect("AddSetup reports the new setup index");
    let config = common::session::toolpath_config(
        "Pocket front",
        OperationConfig::Pocket(PocketConfig {
            floor: rs_cam_core::compute::floor::Floor::top(2.0),
            depth_per_pass: Some(1.0),
            ..PocketConfig::default()
        }),
        tool_id,
        model_id,
    );
    let _ = session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index,
            config: Box::new(config),
        }))
        .expect("the Front setup accepts a toolpath");
    session
}

#[test]
fn the_plan_need_reads_every_grid_box() {
    let session = lateral_session();
    let need = session.plan_simulation_need(1, SimReadsKind::Batch);
    // E, G and the moves of the old viz loop: two enabled operations in
    // two setups, and the moves of the one result that exists.
    let moves = session
        .result_at(0)
        .map(|result| result.toolpath().moves.len())
        .expect("the Top pocket generated");
    assert!(moves > 0, "the fixture has moves");
    assert_eq!(need.load.simulated_toolpaths, 2);
    assert_eq!(need.load.setup_groups, 2);
    assert_eq!(need.load.moves, u64::try_from(moves).expect("a count"));
    assert_eq!(need.load.trace_samples, 0, "a plan start counts no trace");
    assert_eq!(
        need.cell_mm.to_bits(),
        session.simulation_resolution_mm().to_bits()
    );
    // The footprint is the Front grid (100 x 60), not the world box.
    assert_eq!(need.footprint_w.to_bits(), 100.0_f64.to_bits());
    assert_eq!(need.footprint_d.to_bits(), 60.0_f64.to_bits());
    // The plan need over setup 0 alone is the world box.
    let top_only = session.plan_simulation_need(0, SimReadsKind::Batch);
    assert_eq!(top_only.footprint_d.to_bits(), 40.0_f64.to_bits());
}

/// Row 48: a viewer plan on a stock that is not at the world origin books
/// the moved copy of each mesh model that its enabled operations cut, one
/// time each. The first model of the project has no enabled operation. A
/// Project Curve cuts its surface model. A batch plan compares with no model.
#[test]
fn a_viewer_plan_books_the_models_that_it_cuts_row48() {
    use rs_cam_core::compute::catalog::OperationType;
    use rs_cam_core::compute::fixture_values::fixture_op;
    use rs_cam_core::mesh::make_test_hemisphere;
    use rs_cam_core::session::{AddModelArgs, SetToolpathEnabledArgs};

    // The meshes have different sizes, so the sum names the models.
    let [unused, part, surface] = [4, 6, 9].map(|n| make_test_hemisphere(10.0, n));
    let sizes = [&unused, &part, &surface].map(triangle_mesh_bytes);
    let mut stock = common::session::stock_over(20.0, 6.0);
    stock.origin_x = 5.0;
    let mut session = common::session::single_op_session(
        stock,
        common::tools::endmill_tool_config(6.0),
        common::session::mesh_model(unused, "unused"),
        "Off",
        fixture_op(OperationType::Adaptive3d),
    );
    let tool = session.tools()[0].id;
    let add_model = |session: &mut ProjectSession, model| {
        let _ = session
            .apply(Command::AddModel(AddModelArgs {
                model: Box::new(model),
            }))
            .expect("the session takes the model");
        session.models().last().expect("a model").id
    };
    let part = add_model(&mut session, common::session::mesh_model(part, "part"));
    let surface = add_model(
        &mut session,
        common::session::mesh_model(surface, "surface"),
    );
    let curve = add_model(
        &mut session,
        common::session::polygon_model(vec![common::session::square_polygon(5.0)], "curve"),
    );
    let _ = session
        .apply(Command::SetToolpathEnabled(SetToolpathEnabledArgs {
            index: 0,
            enabled: false,
        }))
        .expect("the operation turns off");
    let viewer = |session: &ProjectSession| {
        let need = session.plan_simulation_need(0, SimReadsKind::Viewer);
        need.load.model_copy_bytes
    };
    // No enabled operation cuts a model: the first mesh model.
    assert_eq!(viewer(&session), sizes[0]);

    let mut project_curve = fixture_op(OperationType::ProjectCurve);
    if let OperationConfig::ProjectCurve(cfg) = &mut project_curve {
        cfg.surface_model_id = Some(surface);
    }
    let rough = || fixture_op(OperationType::Adaptive3d);
    for (op, model) in [(rough(), part), (project_curve, curve), (rough(), part)] {
        let _ = session
            .apply(Command::AddToolpath(AddToolpathArgs {
                setup_index: 0,
                config: Box::new(common::session::toolpath_config("On", op, tool, model)),
            }))
            .expect("the setup takes the operation");
    }
    assert_eq!(viewer(&session), sizes[1] + sizes[2]);
    let batch = session.plan_simulation_need(0, SimReadsKind::Batch);
    assert_eq!(batch.load.model_copy_bytes, 0);
}

#[test]
fn no_room_and_no_baseline_admit_at_the_index_floor() {
    let session = pocket_session();
    let need = session
        .simulation_need(&options())
        .expect("the need builds");
    // Sim perf item A: every answer starts at the index floor; a grid of
    // this size has floor 1.
    assert_eq!(index_stride_floor(&need), 1);
    assert_eq!(
        admit(&MemoryRoom::UNLIMITED, &need).map(Admission::display_stride),
        Ok(1)
    );
    let no_baseline = MemoryRoom {
        budget: MemoryBudget::with_limit(1),
        idle_baseline_bytes: None,
        system_bytes: None,
    };
    assert_eq!(
        admit(&no_baseline, &need).map(Admission::display_stride),
        Ok(1),
        "a limit with no idle baseline admits, as the viz backend did"
    );
    let fits = room_with_limit(need.bytes());
    assert_eq!(admit(&fits, &need).map(Admission::display_stride), Ok(1));
    let _need: &SimulationNeed = &need;
}

// ── 5. The scan ────────────────────────────────────────────────────────

/// The crates folder.
fn crates_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crates folder")
        .to_path_buf()
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read a source folder")
        .map(|entry| entry.expect("a folder entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// One source text with every `//` comment removed (line-wise; no needle
/// of this scan sits in a string literal).
fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|line| line.find("//").map_or(line, |at| &line[..at]))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The index of the item line that the attribute at `attribute` (and the
/// attributes after it) introduces.
fn item_line_after_attributes(lines: &[&str], attribute: usize) -> Option<usize> {
    let mut index = attribute + 1;
    let mut depth = 0_i64;
    while index < lines.len() {
        let text = lines[index].trim();
        if depth == 0 && !text.is_empty() && !text.starts_with("#[") {
            return Some(index);
        }
        let opens = text.matches('(').count() + text.matches('[').count();
        let closes = text.matches(')').count() + text.matches(']').count();
        depth += i64::try_from(opens).expect("a count");
        depth -= i64::try_from(closes).expect("a count");
        index += 1;
    }
    None
}

/// The `#[path = ".."]` value among the attribute lines `from..item`.
fn path_attribute(lines: &[&str], from: usize, item: usize) -> Option<String> {
    lines[from..item].iter().find_map(|line| {
        let text = line.trim();
        let rest = text.strip_prefix("#[path = \"")?;
        rest.strip_suffix("\"]").map(str::to_owned)
    })
}

/// The file of `mod <name>;` declared in `parent`.
fn child_module_file(parent: &Path, name: &str, path_attr: Option<&str>) -> Option<PathBuf> {
    let dir = parent.parent()?;
    if let Some(path) = path_attr {
        return Some(dir.join(path));
    }
    let stem = parent.file_stem()?.to_str()?;
    let base = if matches!(stem, "mod" | "lib" | "main") {
        dir.to_path_buf()
    } else {
        dir.join(stem)
    };
    [
        base.join(format!("{name}.rs")),
        base.join(name).join("mod.rs"),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
}

/// The files that a parent declares as `#[cfg(test)] mod <name>;`, and
/// every file below such a file.
fn test_module_files(files: &[PathBuf]) -> HashSet<PathBuf> {
    let mut tests: HashSet<PathBuf> = HashSet::new();
    for file in files {
        let text = std::fs::read_to_string(file).expect("read a source file");
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if line.trim() != "#[cfg(test)]" {
                continue;
            }
            let Some(item) = item_line_after_attributes(&lines, index) else {
                continue;
            };
            let item_text = lines[item].trim();
            let Some(name) = item_text
                .strip_prefix("pub(crate) mod ")
                .or_else(|| item_text.strip_prefix("pub mod "))
                .or_else(|| item_text.strip_prefix("mod "))
                .and_then(|rest| rest.strip_suffix(';'))
            else {
                continue;
            };
            let path_attr = path_attribute(&lines, index, item);
            if let Some(child) = child_module_file(file, name.trim(), path_attr.as_deref()) {
                let _ = tests.insert(child);
            }
        }
    }
    // A file below a test module is a test module too.
    let roots: Vec<PathBuf> = tests.iter().cloned().collect();
    for file in files {
        let below = roots.iter().any(|root| {
            let Some(stem_dir) = root.file_stem().map(|stem| root.with_file_name(stem)) else {
                return false;
            };
            let dir_of_mod_rs = root
                .file_name()
                .is_some_and(|name| name == "mod.rs")
                .then(|| root.parent().map(Path::to_path_buf))
                .flatten();
            file.starts_with(&stem_dir) || dir_of_mod_rs.is_some_and(|dir| file.starts_with(dir))
        });
        if below {
            let _ = tests.insert(file.clone());
        }
    }
    tests
}

/// One source text with every inline `#[cfg(test)] mod .. { .. }` removed.
fn without_inline_test_modules(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut kept: Vec<&str> = Vec::with_capacity(lines.len());
    let mut index = 0_usize;
    while index < lines.len() {
        let opens_a_test_module = lines[index].trim() == "#[cfg(test)]"
            && item_line_after_attributes(&lines, index).is_some_and(|item| {
                let item_text = lines[item].trim();
                (item_text.starts_with("mod ") || item_text.starts_with("pub(crate) mod "))
                    && item_text.ends_with('{')
            });
        if !opens_a_test_module {
            kept.push(lines[index]);
            index += 1;
            continue;
        }
        let mut depth = 0_i64;
        let mut opened = false;
        while index < lines.len() {
            let current = lines[index];
            depth += i64::try_from(current.matches('{').count()).expect("a count");
            opened |= current.contains('{');
            depth -= i64::try_from(current.matches('}').count()).expect("a count");
            index += 1;
            if opened && depth <= 0 {
                break;
            }
        }
    }
    kept.join("\n")
}

/// The product files (relative to the crates folder) whose product code
/// names `needle`.
fn product_files_naming(needle: &str) -> (BTreeSet<String>, usize) {
    let root = crates_root();
    let mut files = Vec::new();
    for krate in ["rs_cam_core", "rs_cam_viz", "rs_cam_cli"] {
        collect_rs(&root.join(krate).join("src"), &mut files);
    }
    let tests = test_module_files(&files);
    let mut product = BTreeSet::new();
    let mut in_tests = 0_usize;
    for file in &files {
        let text = strip_comments(&std::fs::read_to_string(file).expect("read a source file"));
        let total = text.matches(needle).count();
        if total == 0 {
            continue;
        }
        let relative = file
            .strip_prefix(&root)
            .expect("under the crates folder")
            .to_string_lossy()
            .replace('\\', "/");
        if tests.contains(file) {
            in_tests += total;
            continue;
        }
        let kept = without_inline_test_modules(&text).matches(needle).count();
        in_tests += total - kept;
        if kept > 0 {
            let _ = product.insert(relative);
        }
    }
    (product, in_tests)
}

#[test]
fn no_product_source_skips_the_preflight() {
    // The definitions live in `budget/`; nothing else in product code may
    // name the two test values.
    let definitions: BTreeSet<String> = [
        "rs_cam_core/src/budget/estimate.rs",
        "rs_cam_core/src/budget/mod.rs",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    let (unbudgeted, unbudgeted_in_tests) = product_files_naming("Admission::unbudgeted");
    let (unlimited, unlimited_in_tests) = product_files_naming("MemoryRoom::UNLIMITED");
    // Non-vacuity: the tests do name both values, so the scan reads them.
    assert!(
        unbudgeted_in_tests > 0,
        "the scan finds no test use of `Admission::unbudgeted`"
    );
    assert!(
        unlimited_in_tests > 0,
        "the scan finds no test use of `MemoryRoom::UNLIMITED`"
    );
    let stray: Vec<&String> = unbudgeted
        .union(&unlimited)
        .filter(|file| !definitions.contains(*file))
        .collect();
    assert!(
        stray.is_empty(),
        "product code skips the memory preflight in {stray:?}"
    );

    // The one product caller of the policy-cap admission.
    let (policy, _) = product_files_naming("Admission::under_policy_cap");
    let policy: Vec<String> = policy.into_iter().collect();
    assert_eq!(policy, ["rs_cam_core/src/session/compute.rs"]);

    // Non-vacuity of the test-module walk: the viz worker tests are a
    // whole-file test module, and the walk finds them.
    let root = crates_root();
    let mut files = Vec::new();
    collect_rs(&root.join("rs_cam_viz").join("src"), &mut files);
    let tests = test_module_files(&files);
    assert!(
        tests.contains(&root.join("rs_cam_viz/src/compute/worker/tests.rs")),
        "the walk misses the viz worker tests"
    );
    assert!(
        !tests.contains(&root.join("rs_cam_viz/src/compute/worker.rs")),
        "the walk takes a product file for a test file"
    );
}
