//! Sentry (run book, `planning/runbook_2026-11-23/DESIGN.md`): **the run
//! book of an export lists every setup of the exported scope in order,
//! its tool segments follow the M6 lines of the emitted G-code, and each op
//! time is the one cycle-time decision over the trace of the export.**
//!
//! The fixture: a 60 x 70 x 12 stock at origin (-20, -25, 5) (a non-zero
//! `origin_z`, so the Z0 text reads the geometry and not the datum label),
//! two setups (Top, then Bottom) and two tools. The ops run T1, T2, T1 in
//! the first setup and T2 in the second, so a T-number comes back and each
//! segment starts with a tool change. The post is grblHAL: its preamble
//! writes the M6 of the first tool, so the program has one M6 per segment.
//!
//! An evidence run (ignored) writes the run book of a project file:
//! `RS_CAM_RUNBOOK_PROJECT` (default: the testpiece_mini fixture) and
//! `RS_CAM_RUNBOOK_OUT` (default under `CARGO_TARGET_TMPDIR`).

#![expect(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the evidence run prints where it wrote"
)]

mod common;
use common::session::{polygon_model, toolpath_config};

use std::sync::atomic::AtomicBool;

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::TraceConfig;
use rs_cam_core::compute::transform::FaceUp;
use rs_cam_core::compute::{ToolConfig, ToolType};
use rs_cam_core::export::runbook::{self, RunBookOptions, RunBookRequest, ToolStart, ZeroHeight};
use rs_cam_core::geo::P2;
use rs_cam_core::ids::{ModelId, ObstacleId, ToolId, ToolpathId};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    AddObstacleArgs, Command, Obstacle, ObstacleGeometry, ProjectSession, ProjectSessionBuilder,
    SimulationOptions,
};

fn endmill(number: u32, diameter: f64, name: &str) -> ToolConfig {
    ToolConfig::builder(ToolId::from_raw(0), ToolType::EndMill)
        .diameter(diameter)
        .flute_mm(20.0)
        .shank_mm(6.0)
        .stickout_mm(30.0)
        .flutes(2)
        .tool_number(number)
        .name(name)
        .build()
}

fn square(x0: f64, y0: f64, side: f64) -> Polygon2 {
    Polygon2::new(vec![
        P2::new(x0, y0),
        P2::new(x0 + side, y0),
        P2::new(x0 + side, y0 + side),
        P2::new(x0, y0 + side),
    ])
}

fn trace(name: &str, tool: ToolId, model: ModelId) -> rs_cam_core::session::ToolpathConfig {
    let mut tc = toolpath_config(
        name,
        OperationConfig::Trace(TraceConfig {
            depth: Some(2.0),
            depth_per_pass: Some(1.0),
            ..TraceConfig::default()
        }),
        tool,
        model,
    );
    tc.dressups.lead_in_out = None;
    tc
}

const SETUP_TOP: &str = "Side top";
const SETUP_FLIP: &str = "Side flip";

fn build_session() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new();
    builder = builder.stock(StockConfig {
        x: 60.0,
        y: 70.0,
        z: Some(12.0),
        origin_x: -20.0,
        origin_y: -25.0,
        origin_z: 5.0,
        auto_from_model: false,
        ..StockConfig::default()
    });
    let post = rs_cam_core::gcode::PostConfig {
        format: rs_cam_core::gcode::PostFormat::GrblHal,
        ..rs_cam_core::gcode::PostConfig::default()
    };
    builder = builder.post(post);
    let t1 = builder.add_tool(endmill(1, 6.0, "6 mm flat"));
    let t2 = builder.add_tool(endmill(2, 3.0, "3 mm flat"));
    let t1 = builder.tools()[t1].id;
    let t2 = builder.tools()[t2].id;
    let model = builder.add_model(polygon_model(
        vec![square(0.0, 0.0, 30.0), square(5.0, 5.0, 10.0)],
        "squares",
    ));
    builder
        .add_toolpath(0, trace("A outer 6", t1, model))
        .unwrap();
    builder
        .add_toolpath(0, trace("B inner 3", t2, model))
        .unwrap();
    builder
        .add_toolpath(0, trace("C outer 6 again", t1, model))
        .unwrap();
    let flip = builder.add_setup(SETUP_FLIP.to_owned(), FaceUp::Bottom);
    builder
        .add_toolpath(flip, trace("D flip 3", t2, model))
        .unwrap();
    let mut session = builder.build();
    let _ = session.apply(Command::SetSetupName(
        rs_cam_core::session::SetSetupNameArgs {
            setup_index: 0,
            name: SETUP_TOP.to_owned(),
        },
    ));
    let _ = session
        .apply(Command::AddObstacle(AddObstacleArgs {
            setup_index: 0,
            obstacle: Box::new(Obstacle {
                id: ObstacleId::from_raw(1),
                name: "Clamp".to_owned(),
                enabled: true,
                clearance: 1.0,
                geometry: ObstacleGeometry::Box {
                    min: [-45.0, -10.0, 17.0],
                    max: [-30.0, 10.0, 30.0],
                },
            }),
        }))
        .expect("add the clamp");
    session
}

fn generate_and_simulate(session: &mut ProjectSession) {
    let cancel = AtomicBool::new(false);
    for i in 0..session.toolpath_configs().len() {
        session
            .generate_toolpath(i, &cancel)
            .unwrap_or_else(|e| panic!("generate {i}: {e}"));
    }
    session
        .run_simulation(
            &SimulationOptions::default(),
            &cancel,
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("simulate");
}

fn m6_numbers(gcode: &str) -> Vec<u32> {
    gcode
        .lines()
        .filter_map(|l| {
            let code = l.split('(').next().unwrap_or("");
            let mut words = code.split_whitespace();
            let first = words.next()?;
            if first != "M6" && first != "M06" {
                return None;
            }
            words.find_map(|w| w.strip_prefix('T')?.parse().ok())
        })
        .collect()
}

#[test]
fn a_run_book_lists_every_setup_and_tool_change_runbook() {
    let mut session = build_session();
    generate_and_simulate(&mut session);
    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone());
    let exported = session
        .export_gcode_checked(trace.as_deref())
        .expect("export");
    let emitted: Vec<usize> = (0..session.toolpath_configs().len()).collect();
    let sim = session.simulation_result().expect("a simulation");
    let boundary_ids: Vec<ToolpathId> = sim.boundaries.iter().map(|b| b.id).collect();
    let book = runbook::build(
        &session,
        &RunBookRequest {
            exported: &exported,
            emitted: &emitted,
            sim_trace: trace.as_deref(),
            boundary_ids: &boundary_ids,
            checkpoints: &sim.checkpoints,
            program_file: "job.nc",
            date: "2026-11-23".to_owned(),
            options: RunBookOptions {
                images: true,
                split: true,
                image_width: 320,
            },
        },
    );
    let data = &book.data;

    // (a) Every setup, in order.
    let names: Vec<&str> = data.setups.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec![SETUP_TOP, SETUP_FLIP]);

    // (b) The segments follow the M6 lines.
    let segments: Vec<(Option<u32>, ToolStart)> = data
        .setups
        .iter()
        .flat_map(|s| s.segments.iter().map(|g| (g.tool_number, g.start)))
        .collect();
    assert_eq!(
        segments,
        vec![
            (Some(1), ToolStart::First),
            (Some(2), ToolStart::Change),
            (Some(1), ToolStart::Change),
            (Some(2), ToolStart::Change),
        ]
    );
    let m6 = m6_numbers(&exported.gcode);
    let seg_numbers: Vec<u32> = segments.iter().filter_map(|s| s.0).collect();
    assert_eq!(m6, seg_numbers, "the M6 lines of the program: {m6:?}");

    // (c) Each op time is the one decision over the trace of the export.
    let mut ops = 0;
    for seg in data.setups.iter().flat_map(|s| s.segments.iter()) {
        for op in &seg.ops {
            let tc = &session.toolpath_configs()[op.index];
            let result = session.result_at(op.index).expect("a result");
            let want = rs_cam_core::session::toolpath_cycle_time(
                trace.as_deref(),
                tc.id,
                result.stats.cutting_distance,
                tc.operation.feed_rate().expect("a feed"),
            );
            assert_eq!(op.time, want, "{}", op.name);
            assert!(
                op.time.basis.is_some() && op.time.seconds > 0.0,
                "{}",
                op.name
            );
            ops += 1;
        }
    }
    assert_eq!(ops, 4);

    // (d) The Z0 text reads the geometry: the default datum puts Z0 at the
    // stock top on both setups.
    for setup in &data.setups {
        assert_eq!(setup.zero, ZeroHeight::StockTop, "{}", setup.name);
    }

    // (e) The page names every setup and op; the images and the split
    // files exist.
    for name in [
        "A outer 6",
        "B inner 3",
        "C outer 6 again",
        "D flip 3",
        SETUP_TOP,
        SETUP_FLIP,
    ] {
        assert!(book.html.contains(name), "the page names {name}");
    }
    for setup in &data.setups {
        assert!(setup.overview.as_ref().is_some_and(|f| !f.png.is_empty()));
        for seg in &setup.segments {
            assert!(seg.sim.as_ref().is_some_and(|f| !f.png.is_empty()));
        }
    }
    assert_eq!(book.split_files.len(), 4, "{:?}", data.split_note);
    for (file, want) in book.split_files.iter().zip(&seg_numbers) {
        assert_eq!(m6_numbers(&file.gcode), vec![*want], "{}", file.name);
        assert!(file.gcode.trim_end().ends_with("M30"), "{}", file.name);
        assert!(
            file.gcode
                .starts_with(exported.gcode.lines().next().unwrap())
        );
    }
}

/// Evidence: write the run book of a project file (see the module text).
#[test]
#[ignore = "evidence: generates and simulates a whole project; minutes on a real job"]
fn write_the_run_book_of_a_project_file() {
    let project = std::env::var("RS_CAM_RUNBOOK_PROJECT").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/testpiece_mini_2026-10-20_c3808eb0/testpiece_mini.toml")
        },
        std::path::PathBuf::from,
    );
    let out = std::env::var("RS_CAM_RUNBOOK_OUT").map_or_else(
        |_| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runbook"),
        std::path::PathBuf::from,
    );
    let mut session = ProjectSession::load(&project).expect("load the project");
    let cancel = AtomicBool::new(false);
    let opts = SimulationOptions {
        resolution: session.simulation_resolution(),
        ..SimulationOptions::default()
    };
    let steps = rs_cam_core::session::generation_plan::plan(
        &session,
        rs_cam_core::session::generation_plan::Scope::Project,
    );
    for step in &steps {
        match *step {
            rs_cam_core::session::generation_plan::Step::Simulate { .. } => {
                session
                    .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
                    .expect("simulate");
            }
            rs_cam_core::session::generation_plan::Step::Generate { index, .. } => {
                if let Err(e) = session.generate_toolpath(index, &cancel) {
                    eprintln!("generate {index}: {e}");
                }
            }
        }
    }
    session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("simulate");
    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone());
    // `RS_CAM_RUNBOOK_SETUP` (setup names, comma separated) times the book
    // of each named setup: the emitted set of that setup. The program text
    // stays the whole program, so its split may refuse. Unset: the whole
    // program.
    let scopes: Vec<Option<String>> = std::env::var("RS_CAM_RUNBOOK_SETUP").map_or_else(
        |_| vec![None],
        |list| list.split(',').map(|n| Some(n.trim().to_owned())).collect(),
    );
    let exported = session
        .export_gcode_checked(trace.as_deref())
        .expect("export");
    let sim = session.simulation_result().expect("a simulation");
    let boundary_ids: Vec<ToolpathId> = sim.boundaries.iter().map(|b| b.id).collect();
    let project_stem = project.file_stem().map_or_else(
        || "project".to_owned(),
        |s| s.to_string_lossy().replace(' ', "_"),
    );
    std::fs::create_dir_all(&out).expect("the output folder");
    for only in &scopes {
        let emitted: Vec<usize> = (0..session.toolpath_configs().len())
            .filter(|i| session.result_at(*i).is_some() && session.toolpath_configs()[*i].enabled)
            .filter(|i| {
                only.as_deref().is_none_or(|name| {
                    session
                        .list_setups()
                        .iter()
                        .any(|s| s.name == name && s.toolpath_indices().contains(i))
                })
            })
            .collect();
        let stem = only.as_deref().map_or_else(
            || project_stem.clone(),
            |n| format!("{project_stem}_{}", n.replace(' ', "_")),
        );
        let program_file = format!("{stem}.nc");
        use rs_cam_core::budget::UsageProbe;
        let rss = || rs_cam_core::budget::ProcessRss.used_bytes().unwrap_or(0);
        let rss_before = rss();
        let started = std::time::Instant::now();
        let prepared = runbook::prepare(
            &session,
            &RunBookRequest {
                exported: &exported,
                emitted: &emitted,
                sim_trace: trace.as_deref(),
                boundary_ids: &boundary_ids,
                checkpoints: &sim.checkpoints,
                program_file: &program_file,
                date: runbook::today_utc(),
                options: RunBookOptions::default(),
            },
        );
        let prepare_s = started.elapsed().as_secs_f64();
        // The peak RSS of the render step, sampled every 5 ms.
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let sampler = {
            let done = std::sync::Arc::clone(&done);
            std::thread::spawn(move || {
                let mut peak = 0u64;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    peak = peak.max(rs_cam_core::budget::ProcessRss.used_bytes().unwrap_or(0));
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                peak
            })
        };
        let finish_start = std::time::Instant::now();
        let book = prepared.finish(&std::sync::atomic::AtomicBool::new(false));
        let finish_s = finish_start.elapsed().as_secs_f64();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        let peak = sampler.join().expect("the sampler");
        eprintln!(
            "run book {}: prepare {prepare_s:.2} s, finish {finish_s:.2} s, RSS before {:.0} MB, \
             peak during finish {:.0} MB (+{:.0} MB)",
            only.as_deref().unwrap_or("all"),
            rss_before as f64 / 1e6,
            peak as f64 / 1e6,
            peak.saturating_sub(rss_before) as f64 / 1e6,
        );
        let paths = book
            .write_beside(&out.join(&program_file))
            .expect("write the run book");
        eprintln!(
            "page {}, {} split files",
            paths.page.display(),
            paths.split_files.len()
        );
        for (si, setup) in book.data.setups.iter().enumerate() {
            if let Some(f) = &setup.overview {
                std::fs::write(out.join(format!("{stem}_setup{si}.png")), &f.png).expect("png");
            }
            for seg in &setup.segments {
                if let Some(f) = &seg.sim {
                    std::fs::write(
                        out.join(format!("{stem}_setup{si}_{}.png", seg.letter)),
                        &f.png,
                    )
                    .expect("png");
                }
            }
        }
    }
    eprintln!("wrote the run book to {}", out.display());
}

/// The order rule (`gcode::program_order`): a reorder in a one-setup
/// project changes only the setup's `toolpath_indices`. The single-file
/// program and the run book both follow the setup order, not the index
/// order of the configs.
#[test]
fn a_reorder_in_one_setup_moves_the_program_and_the_run_book_runbook() {
    let mut builder = ProjectSessionBuilder::new();
    builder = builder.stock(StockConfig {
        x: 60.0,
        y: 70.0,
        z: Some(12.0),
        auto_from_model: false,
        ..StockConfig::default()
    });
    let t1 = builder.add_tool(endmill(1, 6.0, "6 mm flat"));
    let t2 = builder.add_tool(endmill(2, 3.0, "3 mm flat"));
    let t1 = builder.tools()[t1].id;
    let t2 = builder.tools()[t2].id;
    let model = builder.add_model(polygon_model(vec![square(0.0, 0.0, 30.0)], "square"));
    builder
        .add_toolpath(0, trace("First 6", t1, model))
        .unwrap();
    builder
        .add_toolpath(0, trace("Second 3", t2, model))
        .unwrap();
    let mut session = builder.build();
    let _ = session
        .apply(Command::ReorderToolpath(
            rs_cam_core::session::ReorderToolpathArgs {
                from_index: 1,
                to_index: 0,
            },
        ))
        .expect("reorder");
    let cancel = AtomicBool::new(false);
    for i in 0..2 {
        session.generate_toolpath(i, &cancel).expect("generate");
    }
    let exported = session.export_gcode_checked(None).expect("export");
    let first = exported
        .gcode
        .find("(Second 3)")
        .expect("the second op label");
    let second = exported
        .gcode
        .find("(First 6)")
        .expect("the first op label");
    assert!(first < second, "the program follows the setup order");
    let book = runbook::build(
        &session,
        &RunBookRequest {
            exported: &exported,
            emitted: &[0, 1],
            sim_trace: None,
            boundary_ids: &[],
            checkpoints: &[],
            program_file: "one.nc",
            date: "2026-11-23".to_owned(),
            options: RunBookOptions {
                images: false,
                split: false,
                image_width: 64,
            },
        },
    );
    let names: Vec<&str> = book.data.setups[0]
        .segments
        .iter()
        .flat_map(|s| s.ops.iter().map(|o| o.name.as_str()))
        .collect();
    assert_eq!(names, vec!["Second 3", "First 6"]);
}

/// The book of one setup (the default MCP export on grblHAL writes one file
/// per setup, and the CLI `--setup`): it keeps the project number of the
/// setup and the flip from the setup before, and its one segment splits to
/// one file.
#[test]
fn the_run_book_of_one_setup_names_its_flip_and_number_runbook() {
    let mut session = build_session();
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(3, &cancel)
        .expect("generate the flipped op");
    let exported = session.export_gcode_checked(None).expect("export");
    let book = runbook::build(
        &session,
        &RunBookRequest {
            exported: &exported,
            emitted: &[3],
            sim_trace: None,
            boundary_ids: &[],
            checkpoints: &[],
            program_file: "flip.nc",
            date: "2026-11-23".to_owned(),
            options: RunBookOptions {
                images: true,
                split: true,
                image_width: 160,
            },
        },
    );
    let data = &book.data;
    let names: Vec<&str> = data.setups.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec![SETUP_FLIP]);
    let page = &data.setups[0];
    assert_eq!(page.number, Some(2), "the project number of the setup");
    assert!(page.flip.is_some(), "the flip from the setup before");
    assert!(book.html.contains("Setup 2: Side flip"), "the heading");
    assert_eq!(page.segments.len(), 1);
    assert_eq!(page.segments[0].start, ToolStart::First);
    assert_eq!(m6_numbers(&exported.gcode), vec![2]);
    assert_eq!(book.split_files.len(), 1, "{:?}", data.split_note);
    assert_eq!(m6_numbers(&book.split_files[0].gcode), vec![2]);
}

/// The book of a one-setup job with a D18 and a D6 end mill, both on a
/// 6 mm shank, with images and split files off.
fn collet_book(collet: Option<rs_cam_core::machine::collet::ColletSpec>) -> runbook::RunBook {
    let mut builder = ProjectSessionBuilder::new();
    builder = builder.stock(StockConfig {
        x: 60.0,
        y: 60.0,
        z: Some(12.0),
        auto_from_model: false,
        ..StockConfig::default()
    });
    let big = builder.add_tool(endmill(1, 18.0, "18 mm flat"));
    let small = builder.add_tool(endmill(2, 6.0, "6 mm flat"));
    let big = builder.tools()[big].id;
    let small = builder.tools()[small].id;
    let model = builder.add_model(polygon_model(vec![square(10.0, 10.0, 40.0)], "square"));
    builder.add_toolpath(0, trace("big", big, model)).unwrap();
    builder
        .add_toolpath(0, trace("small", small, model))
        .unwrap();
    let mut session = builder.build();
    generate_and_simulate(&mut session);
    // The collet moves no toolpath: the command drops no result and no
    // simulation.
    let effects = session
        .apply(Command::SetMachineCollet(
            rs_cam_core::session::SetMachineColletArgs { collet },
        ))
        .expect("set the collet");
    assert!(effects.stale.is_empty(), "the collet drops no result");
    assert!(session.result_at(0).is_some() && session.result_at(1).is_some());
    assert!(
        session.simulation_result().is_some(),
        "the collet drops no simulation"
    );
    assert_eq!(session.machine().collet, collet);
    let exported = session.export_gcode_checked(None).expect("export");
    runbook::build(
        &session,
        &RunBookRequest {
            exported: &exported,
            emitted: &[0, 1],
            sim_trace: None,
            boundary_ids: &[],
            checkpoints: &[],
            program_file: "collet.nc",
            date: "2026-11-24".to_owned(),
            options: RunBookOptions {
                images: false,
                split: false,
                image_width: 160,
            },
        },
    )
}

/// The texts of the collet lines of the card named `name`.
fn card_notes<'a>(book: &'a runbook::RunBook, name: &str) -> Vec<&'a runbook::ToolNote> {
    book.data
        .tools
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no card {name}"))
        .notes
        .iter()
        .collect()
}

/// Collet grip (`planning/research_2026-11-24/COLLET_GRIP.md`): with an
/// ER11 standard nut the card of a 6 mm shank prints 24 Nm (PreciseBits);
/// with no collet it prints the rows for the shank and says the profile
/// states none. The lever caution (D/d >= 2) is on the D18 card only.
#[test]
fn each_tool_card_prints_the_collet_nut_torque_runbook() {
    use rs_cam_core::export::runbook::ToolNoteKind;
    use rs_cam_core::machine::collet::{ColletNut, ColletSpec, ColletSystem};
    let er11 = collet_book(Some(ColletSpec {
        system: ColletSystem::Er11,
        nut: ColletNut::Standard,
    }));
    for name in ["18 mm flat", "6 mm flat"] {
        let notes = card_notes(&er11, name);
        let torque = &notes[0];
        assert_eq!(torque.kind, ToolNoteKind::Collet);
        assert!(
            torque.text.contains(
                "Collet: ER11 standard nut (hex, std, UM), nut torque 24 Nm for a 6 mm shank"
            ),
            "{name}: {}",
            torque.text
        );
        assert!(
            notes
                .iter()
                .any(|n| n.kind == ToolNoteKind::Check && n.text.contains("6 mm (not 1/4\"")),
            "{name}: {notes:?}"
        );
    }
    assert!(er11.html.contains("nut torque 24 Nm for a 6 mm shank"));
    let caution = |book: &runbook::RunBook, name: &str| {
        card_notes(book, name)
            .iter()
            .any(|n| n.kind == ToolNoteKind::Caution)
    };
    assert!(caution(&er11, "18 mm flat"), "D18 on a 6 mm shank");
    assert!(!caution(&er11, "6 mm flat"), "D6 on a 6 mm shank");
    assert!(er11.html.contains("lever ratio is D/d = 3.0"));

    let none = collet_book(None);
    let text = &card_notes(&none, "6 mm flat")[0].text;
    assert!(
        text.contains("the machine profile states no collet"),
        "{text}"
    );
    for row in [
        "ER11 standard 24 Nm",
        "ER11 mini 16 Nm",
        "ER20 standard 32 Nm",
    ] {
        assert!(text.contains(row), "{row}: {text}");
    }
    assert!(
        !text.contains("ER20 standard 80 Nm"),
        "the 7-13 mm ER20 row: {text}"
    );
}
