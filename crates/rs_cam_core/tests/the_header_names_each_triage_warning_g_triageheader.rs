//! G-TRIAGEHEADER (rows 6a-3 and 6d, stage S3 of
//! `planning/cut_safety_review_2026-12-23/design_21_missing_warnings.md`):
//! each warning that only the simulation triage makes is in the G-code
//! header, and one memo (`session/triage_memo.rs`) feeds each reader.
//!
//! The project is a 10 mm block over a flat model at Z 2. Each op has a
//! path that this file writes, with one defect in it. The simulation, the
//! triage and the export are the real ones. So each finding must name its
//! own op, and no other op.
//!
//! Falsifiers, each done once by hand:
//!
//! 1. Remove the read of the triage in `Gate::CurrentFindings`: the five
//!    lines are missing.
//! 2. Remove the freshness filter there: `Link` keeps the line of the old
//!    run.
//! 3. Build the triage in the walk and not from the memo: the build count
//!    test fails.
//! 4. Class `project.rest_slower_than_fresh` as a warning: the header holds
//!    a line for an INFO finding.
//!
//! `cargo test -p rs_cam_core -q --test the_header_names_each_triage_warning_g_triageheader`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;
#[path = "common/holder_strike_project.rs"]
mod holder_strike_project;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::session::{mesh_model, stock_over, toolpath_config};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::StockSource;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::compute::toolpath_stats::{FreshTwinTime, ToolpathStats};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::geo::P3;
use rs_cam_core::ids::ModelId;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    AdoptRestFreshComparisonArgs, AdoptResultArgs, AdoptSimulationArgs, Command, ProjectEvidence,
    ProjectSession, ProjectSessionBuilder, SimulationOptions, SimulationResolution,
    ToolpathComputeResult,
};
use rs_cam_core::stock::sim_triage::SimulationTriage;
use rs_cam_core::toolpath::{MoveIntent, Toolpath};

/// Half the side of the model, the top of the block and the model Z (mm).
const HALF: f64 = 30.0;
const TOP: f64 = 10.0;
const MODEL_Z: f64 = 2.0;
/// The cell of the simulation (mm). The rough coverage abstains when the
/// cell is above the stock to leave, so the cell is below [`LEAVE`].
const CELL: f64 = 0.25;
const LEAVE: f64 = 0.5;
/// The commanded depth per pass, and the depth that each good pass cuts.
const STEP: f64 = 1.0;
const CUT_Z: f64 = TOP - 0.5;
/// The depth of the defect: 5 mm under the top, five steps.
const DEEP_Z: f64 = TOP - 5.0;
/// The stated plunge rate, a feed under it for each good descent, and one
/// over it for the defect (mm/min).
const PLUNGE: f64 = 500.0;
const SLOW: f64 = 300.0;
const FAST: f64 = 1200.0;
const FEED: f64 = 1000.0;
/// The planned cycle time that each adopted result states (s).
const REST_S: f64 = 20.0;

/// The ops in index order, with the one warning that each must raise.
const OPS: [(&str, &str); 5] = [
    ("Link", ids::PROJECT_LINK_CUTS_STOCK),
    ("Standing", ids::PROJECT_CROSSES_STANDING_MATERIAL),
    ("Entry", ids::PROJECT_ENTRY_LOAD),
    ("Descent", ids::PROJECT_PLUNGE_CLASS_LOAD),
    ("Rough", ids::PROJECT_ROUGH_LEAVES_ISLANDS),
];
const LINK: usize = 0;
const ENTRY: usize = 2;

/// The path of the op `index`, on its own line in Y.
fn path(index: usize) -> Toolpath {
    use MoveIntent::{EntryPlunge, EntryRamp, FinishingCut, Linking};
    let y = -20.0 + 10.0 * index as f64;
    let at = |x: f64, z: f64| P3::new(x, y, z);
    let mut tp = Toolpath::new();
    tp.rapid_to_with_intent(at(-20.0, TOP + 5.0), Linking);
    let mut feed = |x: f64, z: f64, rate: f64, intent: MoveIntent| {
        tp.feed_to_with_intent(at(x, z), rate, intent);
    };
    match OPS[index].0 {
        // Two good passes, and a fed link that goes through the block.
        "Link" => {
            feed(-20.0, CUT_Z, SLOW, EntryPlunge);
            feed(-5.0, CUT_Z, FEED, FinishingCut);
            feed(-5.0, DEEP_Z, SLOW, Linking);
            feed(5.0, DEEP_Z, FEED, Linking);
            feed(5.0, CUT_Z, SLOW, Linking);
            feed(20.0, CUT_Z, FEED, FinishingCut);
        }
        // A pass that cuts five steps in one.
        "Standing" => {
            feed(-20.0, DEEP_Z, SLOW, EntryPlunge);
            feed(20.0, DEEP_Z, FEED, FinishingCut);
        }
        // A ramp to five steps, then the pass at its own depth.
        "Entry" => {
            feed(-20.0, TOP, SLOW, EntryPlunge);
            feed(-10.0, DEEP_Z, SLOW, EntryRamp);
            feed(-10.0, CUT_Z, SLOW, Linking);
            feed(20.0, CUT_Z, FEED, FinishingCut);
        }
        // A descent with no intent, faster than the stated plunge rate.
        "Descent" => {
            tp.feed_to(at(-20.0, CUT_Z), FAST);
            tp.feed_to(at(20.0, CUT_Z), FEED);
        }
        // One pass. The rest of the block stays above the target.
        _ => {
            feed(-20.0, CUT_Z, SLOW, EntryPlunge);
            feed(20.0, CUT_Z, FEED, FinishingCut);
        }
    }
    tp.rapid_to_with_intent(at(20.0, TOP + 5.0), Linking);
    tp
}

fn adopt(session: &mut ProjectSession, index: usize, tp: Toolpath) {
    let revision = session.toolpath_revision_at(index);
    let _ = session
        .apply(Command::AdoptResult(AdoptResultArgs {
            index,
            revision,
            result: Box::new(ToolpathComputeResult {
                op_data: rs_cam_core::ops::drill_op::OpData::Toolpath(Arc::new(
                    rs_cam_core::trace::toolpath_spans::AnnotatedToolpath::new(tp),
                )),
                // The comparison of a rest op with its fresh twin is current
                // only for this planned time.
                stats: ToolpathStats {
                    planned_cycle_time_s: Some(REST_S),
                    ..ToolpathStats::default()
                },
                debug_trace: None,
                semantic_trace: None,
                provenance: rs_cam_core::session::ResultProvenance::Dressed,
                lineage: Arc::new(rs_cam_core::trace::lineage::Lineage::unrecorded()),
            }),
        }))
        .expect("the revision is current");
}

/// The block over the flat model, and the id of the model.
fn block() -> (ProjectSessionBuilder, ModelId) {
    let corner = |x: f64, y: f64| P3::new(x * HALF, y * HALF, MODEL_Z);
    let flat = TriangleMesh::from_raw(
        vec![
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    let mut stock = stock_over(HALF, TOP);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let model = builder.add_model(mesh_model(flat, "flat"));
    (builder, model)
}

/// A 2D op with a stated step and a stated plunge rate.
fn trace_op() -> OperationConfig {
    let mut op = OperationConfig::new_default(OperationType::Trace);
    if let OperationConfig::Trace(params) = &mut op {
        params.depth = Some(STEP);
        params.depth_per_pass = Some(STEP);
        params.plunge_rate = Some(PLUNGE);
    }
    op
}

/// The project with each path adopted, and no simulation.
fn adopted() -> ProjectSession {
    let (mut builder, model) = block();
    let tool = builder.add_tool(
        ToolConfig::builder(ToolId::from_raw(0), ToolType::EndMill)
            .diameter(2.0)
            .build(),
    );
    let tool = builder.tools()[tool].id;
    for (name, id) in OPS {
        let op = if id == ids::PROJECT_ROUGH_LEAVES_ISLANDS {
            let mut op = OperationConfig::new_default(OperationType::Adaptive3d);
            if let OperationConfig::Adaptive3d(params) = &mut op {
                params.depth_per_pass = Some(STEP);
                params.stock_to_leave_axial = LEAVE;
                params.plunge_rate = Some(PLUNGE);
            }
            op
        } else {
            trace_op()
        };
        let mut config = toolpath_config(name, op, tool, model);
        if id == ids::PROJECT_ENTRY_LOAD {
            // The rule reads a rest op only.
            config.stock_source = StockSource::FromRemainingStock;
        }
        let _ = builder
            .add_toolpath(0, config)
            .expect("a fresh session takes the op");
    }
    let mut session = builder.build();
    for index in 0..OPS.len() {
        adopt(&mut session, index, path(index));
    }
    session
}

fn simulate(session: &mut ProjectSession) {
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(CELL),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
}

fn simulated() -> ProjectSession {
    let mut session = adopted();
    simulate(&mut session);
    session
}

/// The program of the door that the CLI, the GUI and the MCP server use,
/// with the trace of the stored run.
fn program(session: &ProjectSession) -> String {
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.as_deref());
    session
        .export_gcode_checked(trace)
        .expect("no finding refuses an export")
        .gcode
}

/// The ops that the header names with `id`, one entry for each line.
fn named(gcode: &str, id: &str) -> Vec<String> {
    gcode
        .lines()
        .filter(|line| line.starts_with("(WARNING "))
        .filter_map(|line| line.split_once(&format!(" {id} ")))
        .filter_map(|(_, rest)| rest.split(':').next())
        .map(str::to_owned)
        .collect()
}

fn has(triage: &SimulationTriage, index: usize, session: &ProjectSession, id: &str) -> bool {
    let op = session.toolpath_configs()[index].id;
    triage
        .own_toolpath_findings(op)
        .any(|finding| finding.id.as_str() == id)
}

/// THE sentry: one case for each of the five ids.
#[test]
fn each_triage_warning_is_in_the_header_with_its_op_g_triageheader() {
    let session = simulated();
    let gcode = program(&session);
    for (index, (name, id)) in OPS.iter().enumerate() {
        assert!(
            has(&session.triage(), index, &session, id),
            "non-vacuity: the triage has {id} on {name}"
        );
        assert_eq!(named(&gcode, id), [*name], "{id}\n{gcode}");
    }
}

/// An op whose path changed after the run has no line of the old run. The
/// stored run stays: a caller can adopt it with the current epoch.
#[test]
fn an_op_that_is_not_fresh_has_no_old_finding_g_triageheader() {
    let mut session = simulated();
    let old_run = session.simulation_result().expect("a run").clone();
    // The new path of `Link` has no link in the block.
    let mut clean = Toolpath::new();
    clean.rapid_to_with_intent(P3::new(-20.0, -20.0, TOP + 5.0), MoveIntent::Linking);
    clean.feed_to_with_intent(P3::new(-20.0, -20.0, CUT_Z), SLOW, MoveIntent::EntryPlunge);
    clean.feed_to_with_intent(P3::new(20.0, -20.0, CUT_Z), FEED, MoveIntent::FinishingCut);
    adopt(&mut session, LINK, clean);
    let _ = session
        .apply(Command::AdoptSimulation(AdoptSimulationArgs {
            result: Box::new(old_run),
            coverage_checkpoints: Vec::new(),
            epoch: session.simulation_epoch(),
            modulation: None,
        }))
        .expect("the epoch is current");
    assert!(
        has(
            &session.triage(),
            LINK,
            &session,
            ids::PROJECT_LINK_CUTS_STOCK
        ),
        "non-vacuity: the old run still has the finding"
    );
    let gcode = program(&session);
    assert!(named(&gcode, ids::PROJECT_LINK_CUTS_STOCK).is_empty());
    assert!(
        gcode.contains(ids::EXPORT_NOT_SIMULATED),
        "the header says that the op has no current simulation"
    );
    // The op that did not change keeps its line.
    assert_eq!(
        named(&gcode, ids::PROJECT_CROSSES_STANDING_MATERIAL),
        ["Standing"]
    );
}

/// The class table decides. The triage has the finding, and an INFO row
/// writes no line.
#[test]
fn an_info_finding_of_the_triage_writes_no_line_g_triageheader() {
    let mut session = simulated();
    let revision = session.toolpath_revision_at(ENTRY);
    let _ = session
        .apply(Command::AdoptRestFreshComparison(
            AdoptRestFreshComparisonArgs {
                index: ENTRY,
                revision,
                times: FreshTwinTime {
                    rest_s: REST_S,
                    fresh_s: REST_S / 2.0,
                },
            },
        ))
        .expect("the comparison is recorded");
    let id = ids::PROJECT_REST_SLOWER_THAN_FRESH;
    assert!(
        has(&session.triage(), ENTRY, &session, id),
        "non-vacuity: the triage has the finding"
    );
    assert!(!program(&session).contains(id));
}

/// One state of the session, one build. The per-op diagnostics, the triage
/// and the export walk read one `Arc`.
#[test]
fn one_state_builds_the_triage_one_time_g_triageheader() {
    let session = simulated();
    let before = session.triage_builds();
    let first = session.triage();
    let sim = session.simulation_result().expect("a run");
    let evidence = ProjectEvidence::from_simulation_with_holder_collisions(
        sim,
        session.holder_checks_with_stock(),
    );
    for index in 0..OPS.len() {
        let _ = session
            .diagnose_toolpath_with_evidence(index, &evidence)
            .expect("the op exists");
    }
    let gcode = program(&session);
    assert!(!named(&gcode, ids::PROJECT_LINK_CUTS_STOCK).is_empty());
    assert_eq!(session.triage_builds() - before, 1);
    assert!(Arc::ptr_eq(&first, &session.triage()));
}

/// Lead decision 2, case 1: with no simulation the triage is empty, also
/// with a holder hit. The hit stays in the project findings and in the
/// header.
#[test]
fn no_simulation_with_a_holder_hit_g_triageheader() {
    let mut session = holder_strike_project::generated(holder_strike_project::SHORT_STICKOUT);
    let _ = session
        .run_holder_checks(&AtomicBool::new(false))
        .expect("the answers fit the session");
    assert!(session.simulation_result().is_none());
    let report = session.tool_load_report_for(None);
    let triage = session.triage_held(None, &report);
    assert_eq!(triage.findings().count(), 0, "no trace, no triage");

    let id = ids::PROJECT_HOLDER_COLLISION;
    let evidence = ProjectEvidence {
        holder_collisions: session.holder_checks_with_stock(),
        ..ProjectEvidence::default()
    };
    let findings = session.verdict_findings(&evidence, None);
    assert!(findings.to_act_on.iter().any(|f| f.id.as_str() == id));
    assert_eq!(
        named(&program(&session), id),
        [holder_strike_project::NAME],
        "one line, and the triage adds no second one"
    );
}

/// Lead ruling 3: the row of the rapid moves through stock gives the count
/// of the moves on which the holder meets the stock, above 0 only.
#[test]
fn the_rapid_row_counts_the_holder_contacts_g_triageheader() {
    // The rapid goes at 5 mm under the top. A stick-out of 3 mm puts the
    // holder 2 mm in the wood. A stick-out of 40 mm keeps it clear.
    const CASES: [(&str, f64, f64); 2] = [("Clear", 40.0, -10.0), ("Holder", 3.0, 10.0)];
    let (mut builder, model) = block();
    for (name, stickout_mm, _) in CASES {
        let tool = builder.add_tool(
            ToolConfig::builder(ToolId::from_raw(0), ToolType::EndMill)
                .diameter(2.0)
                .stickout_mm(stickout_mm)
                .build(),
        );
        let tool = builder.tools()[tool].id;
        let _ = builder
            .add_toolpath(0, toolpath_config(name, trace_op(), tool, model))
            .expect("a fresh session takes the op");
    }
    let mut session = builder.build();
    for (index, (_, _, y)) in CASES.into_iter().enumerate() {
        let at = |x: f64, z: f64| P3::new(x, y, z);
        let mut tp = Toolpath::new();
        tp.rapid_to(at(-20.0, TOP + 5.0));
        tp.feed_to(at(-20.0, DEEP_Z), SLOW);
        tp.rapid_to(at(20.0, DEEP_Z));
        tp.rapid_to(at(20.0, TOP + 5.0));
        adopt(&mut session, index, tp);
    }
    simulate(&mut session);
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.as_deref());
    let program = session
        .export_gcode_checked(trace)
        .expect("no finding refuses an export");
    let details: Vec<&str> = program
        .warnings
        .iter()
        .filter(|row| row.id == ids::PROJECT_RAPID_COLLISION)
        .map(|row| row.detail.as_str())
        .collect();
    assert_eq!(
        details,
        [
            "Toolpath 'Clear': 1 rapid move(s) go through stock",
            "Toolpath 'Holder': 1 rapid move(s) go through stock, 1 by the holder",
        ]
    );
}
