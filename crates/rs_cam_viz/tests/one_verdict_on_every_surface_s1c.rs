//! S1C step S2: one verdict on every GUI surface
//! (`planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` section 4).
//!
//! The test builds the two-setup dome job of
//! `a_bottom_face_into_the_dome_is_to_act_on_s1c` through the session
//! doors, puts it in an `AppState`, and reads each GUI surface through its
//! public function. Every surface must give the word, the count and the
//! headline of the one core report (`ProjectSession::verdict_report`).
//!
//! Pass A reads the simulated job. Pass B changes the feed of op 0 through
//! `AppState::apply`, so op 0 is out of date, and reads again.
//!
//! Step S4 adds the MCP surfaces to both passes (`assert_mcp`):
//! `list_toolpaths`, `get_diagnostics` and `project_summary` give the
//! verdict, the words and the counts of the same report. The CLI line is in
//! `rs_cam_cli/tests/the_cli_prints_the_one_verdict_s1c.rs`: `rs_cam_viz`
//! has no `rs_cam_cli` dependency.
//!
//! `cargo test -p rs_cam_viz -q --test one_verdict_on_every_surface_s1c`

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rs_cam_core::ToolpathId;
use rs_cam_core::compute::FaceUp;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{FaceConfig, ScallopConfig};
use rs_cam_core::diagnostics::{Danger, Severity, ids};
use rs_cam_core::session::{
    AddSetupArgs, AddToolpathArgs, Command, OpVerdict, ProjectSession, ReplaceToolpathConfigArgs,
    RunState, SimulationOptions, SimulationResolution, VerdictReport, toolpath_run_state,
};
use rs_cam_viz::compute::{
    CollisionRequest, ComputeBackend, ComputeLane, ComputeMessage, ComputeRequest,
    GenerationControl, LaneSnapshot, SimulationRequest, ToolpathSubmitOutcome,
};
use rs_cam_viz::controller::AppController;
use rs_cam_viz::state::runtime::{ToolpathRun, ToolpathRuntime};
use rs_cam_viz::state::simulation::{SimulationResults, SimulationRunMeta, SimulationState};
use rs_cam_viz::state::toolpath::ToolpathResult;
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::components::TabBadge;
use rs_cam_viz::ui::{
    properties, readiness, sim_diagnostics, sim_op_list, status_bar, verdict, workspace_bar,
};

/// A compute backend that accepts every submission and returns nothing.
/// The MCP `get_diagnostics` reply is a function of the controller.
struct SilentBackend;

impl ComputeBackend for SilentBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        Vec::new()
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> GenerationControl {
        GenerationControl::detached()
    }
}

/// The depth of the bottom face (mm below the presented top), as in
/// `a_bottom_face_into_the_dome_is_to_act_on_s1c` (design section 4
/// step 3).
const BOTTOM_FACE_DEPTH: f64 = 8.0;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stale_cards/face_and_rest_rough.toml")
}

/// Design steps 1 to 4: a copy of the helper of
/// `a_bottom_face_into_the_dome_is_to_act_on_s1c`.
fn two_setup_dome(depth: f64) -> ProjectSession {
    let mut session = ProjectSession::load(&fixture()).expect("the dome fixture loads");
    let _effects = session
        .apply(Command::AddSetup(AddSetupArgs {
            name: Some("Bottom side".to_owned()),
            face_up: FaceUp::Bottom,
        }))
        .expect("the bottom setup adds");
    let template = session
        .toolpath_config_at(0)
        .expect("the fixture holds Face 5")
        .clone();
    let OperationConfig::Face(face_5) = &template.operation else {
        panic!("op 0 of the fixture is a face op");
    };
    let mut face = template.clone();
    face.name = "Bottom face".to_owned();
    face.operation = OperationConfig::Face(FaceConfig {
        depth,
        depth_per_pass: Some(1.0),
        feed_rate: Some(1000.0),
        ..face_5.clone()
    });
    let _effects = session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 1,
            config: Box::new(face),
        }))
        .expect("the bottom face adds");

    let mut scallop = template;
    scallop.name = "Scallop blocked".to_owned();
    scallop.operation = OperationConfig::Scallop(ScallopConfig::default());
    let _effects = session
        .apply(Command::AddToolpath(AddToolpathArgs {
            setup_index: 1,
            config: Box::new(scallop),
        }))
        .expect("the scallop op adds");
    session
}

/// Design step 5 and the `AppState` of `limits_fixture::simulated_state`:
/// generate ops 0 to 2, simulate without the scallop op, and seed the GUI
/// runs with the results of the session.
fn simulated_state() -> AppState {
    let mut session = two_setup_dome(BOTTOM_FACE_DEPTH);
    let scallop = session.toolpath_configs()[3].id;
    let cancel = AtomicBool::new(false);
    for index in 0..3 {
        // The rest rough (op 1) can wait on the simulation of op 0; the
        // anchors read its run state, whatever it is.
        let _generated = session.generate_toolpath(index, &cancel);
    }
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        skip_ids: vec![scallop],
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("the simulation completes");

    let sim_result = session.simulation_result().expect("a simulation result");
    let mut simulation = SimulationState::new();
    simulation.results = Some(SimulationResults {
        mesh: Arc::new(rs_cam_core::stock::stock_mesh::StockMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            colors: Vec::new(),
            material_slots: Vec::new(),
        }),
        total_moves: sim_result.total_moves,
        boundaries: sim_result.boundaries.clone(),
        setup_boundaries: Vec::new(),
        checkpoints: Vec::new(),
        selected_toolpaths: None,
        playback_data: Vec::new(),
        stock_bbox: session.stock_bbox(),
        cut_trace: sim_result.cut_trace.clone(),
        cut_trace_path: None,
        column_grid_cell_mm: sim_result.column_grid_cell_mm,
        prior_stocks: HashMap::new(),
    });
    // The view record of the GUI adopt: the view shows the core run (S7-L12 amended: identity).
    simulation.last_run = Some(SimulationRunMeta {
        epoch: None,
        core_run: session.simulation_run(),
    });

    // The GUI runs: `Done` with the session result where the session holds
    // one, else a pending run.
    let mut runs = Vec::new();
    for (index, tc) in session.toolpath_configs().iter().enumerate() {
        let mut rt = ToolpathRuntime::new(true);
        if let Some(result) = session.result_at(index) {
            rt.run = ToolpathRun::Done(ToolpathResult {
                annotated: Arc::clone(result.annotated()),
                stats: result.stats.clone(),
                debug_trace: None,
                semantic_trace: result.semantic_trace.clone(),
                debug_trace_path: None,
                drill_op: None,
                lineage: Arc::clone(&result.lineage),
            });
        }
        runs.push((tc.id, rt));
    }

    let mut state = AppState::new();
    state.replace_session(session);
    state.simulation = simulation;
    for (id, rt) in runs {
        let _previous = state.gui.toolpath_rt.insert(id, rt);
    }
    state.workspace = Workspace::Readiness;
    state
}

/// The core report, as the GUI surfaces read it.
fn report_of(state: &AppState) -> VerdictReport {
    rs_cam_viz::state::freshness::verdict_report(state.session(), &state.gui, &state.simulation)
}

/// The count rule, computed here from `report.ops`: a finding counts when
/// it has no op, or when its op has a `Done` run.
fn counted_here(report: &VerdictReport) -> usize {
    report
        .findings
        .to_act_on
        .iter()
        .filter(|f| match f.op {
            None => true,
            Some(id) => report
                .ops
                .iter()
                .any(|op| op.id == id && op.run == RunState::Done),
        })
        .count()
}

/// The ops current, computed here from THE run state of each enabled op.
fn ops_current_here(state: &AppState) -> usize {
    let session = state.session();
    session
        .toolpath_configs()
        .iter()
        .filter(|tc| tc.enabled)
        .filter(|tc| toolpath_run_state(session, tc.id, false) == Some(RunState::Done))
        .count()
}

/// The asserts that every pass runs: each surface against the one report.
fn assert_surfaces(state: &AppState, pass: &str) {
    let session = state.session();
    let report = report_of(state);
    let headline = report.headline();

    // Parity per op: the "Run order" row word and the inspector banner are
    // the word of the report. F07 (Stage 5 P1, L10): the inspector status
    // line paints the status text of the report (the line when it holds a
    // reason), and its hover starts with the line.
    for op in &report.ops {
        let row = sim_op_list::op_row_word(session, &state.gui, &state.simulation, op.id);
        let banner = properties::inspector_banner(op.id, state);
        let (painted, hover) = properties::inspector_status_text(op.id, state);
        assert_eq!(
            painted,
            op.status_text(),
            "{pass}: the inspector status line of {} paints another text",
            op.name
        );
        assert!(
            hover.starts_with(&op.line()),
            "{pass}: the inspector hover of {} is not the report line: {hover:?}",
            op.name
        );
        assert_eq!(
            row,
            Some(op.verdict),
            "{pass}: the Run order word of {} is not the report word",
            op.name
        );
        assert_eq!(
            banner.as_ref().map(|b| b.verdict),
            row,
            "{pass}: the Run order word and the banner word of {} differ",
            op.name
        );
        assert_eq!(
            banner.as_ref().map(|b| b.line.clone()),
            Some(op.line()),
            "{pass}: the banner line of {} is not the report line",
            op.name
        );
        assert_eq!(
            banner.map(|b| b.text),
            Some(op.status_text()),
            "{pass}: the banner text of {} is not the report status text",
            op.name
        );
    }

    // The headline on every surface.
    let header = sim_diagnostics::header_line(session, &state.gui, &state.simulation);
    let page = readiness::rows(state);
    let status = status_bar::toolpath_label(state).expect("4 ops are enabled");
    assert!(header.contains(&headline), "{pass}: inspector {header:?}");
    assert!(
        page.headline.contains(&headline),
        "{pass}: Readiness {:?}",
        page.headline
    );
    assert!(status.hover.contains(&headline), "{pass}: status hover");

    // The counts: the test count, the report count, the badge, the
    // Readiness rows and the status bar.
    let counted = counted_here(&report);
    assert_eq!(
        report.counts.to_act_on, counted,
        "{pass}: the report count breaks the count rule"
    );
    let badge = sim_diagnostics::warnings_badge(session, &state.gui, &state.simulation);
    let badge_count = match badge {
        None => 0,
        Some(TabBadge::Count(n, _)) => n,
        Some(TabBadge::Dot(_)) => usize::MAX,
    };
    assert_eq!(badge_count, counted, "{pass}: the Warnings badge");
    assert_eq!(page.to_act_on.len(), counted, "{pass}: the Readiness rows");
    assert_eq!(status.to_act_on, counted, "{pass}: the status bar count");

    // The status text: the ops line from THE run state, then the act line.
    let ops_line = format!(
        "Ops {}/{} current",
        ops_current_here(state),
        report.counts.ops_enabled
    );
    assert!(
        status.text.starts_with(&ops_line),
        "{pass}: the status bar says {:?}, the run states give {ops_line:?}",
        status.text
    );
    assert!(
        status.text.contains(&report.counts.act_line()),
        "{pass}: status act line"
    );

    // Every finding id has a row kind (the consequence table).
    for finding in report
        .findings
        .to_act_on
        .iter()
        .chain(&report.findings.notes)
    {
        assert!(
            ids::row_kind(finding.id.as_str()).is_some(),
            "{pass}: the finding id {} has no row kind",
            finding.id.as_str()
        );
    }

    // The tab dots of Toolpaths and Readiness carry the headline and the
    // tone of the project verdict.
    let expected = Some((headline, verdict::tone_role(report.project.tone())));
    assert_eq!(
        workspace_bar::tab_dot(state, Workspace::Toolpaths),
        expected,
        "{pass}: the Toolpaths dot"
    );
    assert_eq!(
        workspace_bar::tab_dot(state, Workspace::Readiness),
        expected,
        "{pass}: the Readiness dot"
    );
}

/// S4: the MCP surfaces against the one report. Each reply reads the GUI
/// door (`mcp_bridge::verdict_report_of`), so the verdict, the words and
/// the counts are those of the GUI.
fn assert_mcp(controller: &AppController<SilentBackend>, pass: &str) {
    let state = &controller.state;
    let report = report_of(state);
    let verdict_of = |v: OpVerdict| serde_json::to_value(v).expect("a verdict serialises");

    // `list_toolpaths`: the verdict and the line of each op.
    let rows: serde_json::Value = serde_json::from_str(
        &rs_cam_viz::mcp_bridge::build_list_toolpaths_response(state),
    )
    .expect("the list is JSON");
    let rows = rows.as_array().expect("the list is an array");
    assert_eq!(rows.len(), report.ops.len(), "{pass}: one row per op");
    for op in &report.ops {
        let row = rows
            .iter()
            .find(|r| r["id"] == serde_json::to_value(op.id).expect("an id serialises"))
            .unwrap_or_else(|| panic!("{pass}: no `list_toolpaths` row for {}", op.name));
        assert_eq!(
            row["verdict"],
            verdict_of(op.verdict),
            "{pass}: the `list_toolpaths` verdict of {}",
            op.name
        );
        assert_eq!(
            row["verdict_line"].as_str(),
            Some(op.line().as_str()),
            "{pass}: the `list_toolpaths` line of {}",
            op.name
        );
        assert!(
            row.get("stale").is_none() && row.get("status").is_none(),
            "{pass}: the old `stale` and `status` keys are gone: {row}"
        );
    }

    // `get_diagnostics` and `project_summary`: the project verdict, the
    // headline and the counts.
    let diag = controller.build_mcp_diagnostics();
    let summary =
        rs_cam_viz::mcp_bridge::verdict_json(&rs_cam_viz::mcp_bridge::verdict_report_of(state));
    let counts = serde_json::to_value(report.counts).expect("the counts serialise");
    for (surface, reply) in [("get_diagnostics", &diag), ("project_summary", &summary)] {
        assert_eq!(
            reply["verdict"],
            verdict_of(report.project),
            "{pass}: the `{surface}` verdict"
        );
        assert_eq!(
            reply["verdict_line"].as_str(),
            Some(report.headline().as_str()),
            "{pass}: the `{surface}` verdict line"
        );
        assert_eq!(reply["counts"], counts, "{pass}: the `{surface}` counts");
        assert_eq!(
            reply["counts"]["to_act_on"].as_u64(),
            u64::try_from(counted_here(&report)).ok(),
            "{pass}: the `{surface}` count against the count rule"
        );
    }
    // Non-vacuity: the job has an op that is not clear and a finding to
    // act on, so a reply that says "clear" or zero goes red.
    assert!(
        report.ops.iter().any(|op| op.verdict != OpVerdict::Clear),
        "{pass}: every op is clear"
    );
    assert!(report.counts.to_act_on > 0, "{pass}: nothing to act on");
}

/// A job with no simulation run shows the rapid "not checked" line, one
/// line, with no other text.
#[test]
fn a_check_that_did_not_run_says_not_checked_s1c() {
    let mut state = AppState::new();
    state.replace_session(two_setup_dome(BOTTOM_FACE_DEPTH));
    let page = readiness::rows(&state);
    assert_eq!(
        page.not_checked,
        vec![readiness::RAPID_NOT_CHECKED],
        "no simulation ran: {:?}",
        state.simulation_freshness()
    );
    assert_eq!(
        readiness::RAPID_NOT_CHECKED,
        "Rapid collisions: not checked"
    );
}

#[test]
fn one_verdict_on_every_surface_s1c() {
    let mut controller = AppController::with_backend(SilentBackend);
    controller.state = simulated_state();
    let state = &controller.state;
    let op_ids: Vec<ToolpathId> = state
        .session()
        .toolpath_configs()
        .iter()
        .map(|tc| tc.id)
        .collect();
    assert_eq!(op_ids.len(), 4, "Face 5, rest rough, bottom face, scallop");
    let (face_5, rest, bottom, scallop) = (op_ids[0], op_ids[1], op_ids[2], op_ids[3]);

    // ---- Pass A: the simulated job. ----
    let report = report_of(state);

    // Anchors.
    assert!(
        report
            .findings
            .to_act_on
            .iter()
            .any(|f| f.id.as_str() == ids::SAFETY_CUTS_INTO_MODEL
                && f.op == Some(bottom)
                && f.danger == Some(Danger::Part)),
        "{} must be to act on for the bottom face: {:?}",
        ids::SAFETY_CUTS_INTO_MODEL,
        report.findings.to_act_on
    );
    assert_eq!(report.project, OpVerdict::ActOn, "{}", report.headline());
    assert_eq!(
        report.op(bottom).map(|op| op.verdict),
        Some(OpVerdict::ActOn)
    );
    assert_eq!(
        report.op(scallop).map(|op| op.verdict),
        Some(OpVerdict::Blocked)
    );
    assert_eq!(
        report.op(rest).map(|op| op.run.clone()),
        toolpath_run_state(state.session(), rest, false),
        "the rest rough follows its own run state"
    );
    assert_eq!(report.counts.ops_enabled, 4);

    assert_mcp(&controller, "pass A");
    assert_surfaces(state, "pass A");

    // Ruling R-A (follow-up): the cut into the model is the FIRST row of
    // Readiness, above the Tool findings (row 49, core
    // `FindingSet::split`: Machine, then the worst severity, then Part
    // before Tool). This job has no Machine finding.
    let page = readiness::rows(state);
    let order: Vec<(String, Option<Danger>, Severity)> = page
        .to_act_on
        .iter()
        .map(|row| {
            let f = &row.finding;
            (f.id.as_str().to_owned(), f.danger, f.severity)
        })
        .collect();
    assert_eq!(
        page.to_act_on.first().map(|row| row.finding.id.as_str()),
        Some(ids::SAFETY_CUTS_INTO_MODEL),
        "the cut into the model is the first Readiness row: {order:?}"
    );
    assert!(
        order
            .iter()
            .any(|(_, danger, _)| *danger == Some(Danger::Tool)),
        "the order assert needs a Tool row, or it is vacuous: {order:?}"
    );
    // The rows follow the list order.
    let rank = |danger: Option<Danger>| match danger {
        Some(Danger::Machine) => Some(0),
        Some(Danger::Part) => Some(1),
        Some(Danger::Tool) => Some(2),
        None => None,
    };
    let ranks: Vec<_> = order
        .iter()
        .filter_map(|(_, danger, severity)| {
            let rank = rank(*danger)?;
            Some((rank != 0, std::cmp::Reverse(*severity), rank))
        })
        .collect();
    assert!(
        ranks.windows(2).all(|w| w[0] <= w[1]),
        "the Readiness rows break the Machine, severity, Part before Tool order: {order:?}"
    );

    // A check that has not run: the simulation ran on this job, so the
    // rapid check ran, and Readiness shows no "not checked" line for it.
    assert!(
        !page.not_checked.contains(&readiness::RAPID_NOT_CHECKED),
        "the rapid check ran, the line must go: {:?} ({:?})",
        page.not_checked,
        state.simulation_freshness()
    );

    // F14: every export warning is a finding of the report.
    let export =
        rs_cam_viz::io::export::preflight_warnings(state.session(), &state.gui, &state.simulation);
    for warning in &export {
        assert!(
            report
                .findings
                .to_act_on
                .iter()
                .chain(&report.findings.notes)
                .any(|f| f.id.as_str() == warning.id && f.op == warning.toolpath_id),
            "the export row {} of {:?} is no finding of the report",
            warning.id,
            warning.toolpath_id
        );
    }

    // Every limit row over its limit has a to-act-on finding of its op.
    let rows = state.simulation.cached_limit_rows(state.session());
    for op_rows in rows.iter() {
        for row in &op_rows.rows {
            if row.tone().exceeds() {
                assert!(
                    report
                        .findings
                        .to_act_on
                        .iter()
                        .any(|f| f.op == Some(op_rows.toolpath_id)),
                    "{} has a limit row over its limit and no finding to act on",
                    op_rows.name
                );
            }
        }
    }

    // ---- Pass B: op 0 is out of date. ----
    let state = &mut controller.state;
    let mut config = state.session().toolpath_config_at(0).expect("op 0").clone();
    let OperationConfig::Face(face) = &mut config.operation else {
        panic!("op 0 is a face op");
    };
    let old_feed = face.feed_rate.expect("Face 5 states a feed");
    face.feed_rate = Some(old_feed + 100.0);
    let _effects = state
        .apply(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
            index: 0,
            config: Box::new(config),
        }))
        .expect("the feed edit applies");

    let state = &controller.state;
    let report = report_of(state);
    assert_eq!(
        report.op(face_5).map(|op| op.verdict),
        Some(OpVerdict::Stale),
        "op 0 is out of date after the feed edit"
    );
    assert_eq!(
        report.op(scallop).map(|op| op.verdict),
        Some(OpVerdict::Blocked)
    );
    assert_eq!(
        report.op(rest).map(|op| op.run.clone()),
        toolpath_run_state(state.session(), rest, false),
        "the rest rough follows its own run state"
    );
    assert_eq!(report.counts.ops_enabled, 4);

    assert_mcp(&controller, "pass B");
    assert_surfaces(state, "pass B");

    // The edit dropped the simulation: the rapid check has not run on the
    // job on screen.
    assert!(
        readiness::rows(state)
            .not_checked
            .contains(&readiness::RAPID_NOT_CHECKED),
        "pass B: the edit dropped the simulation, the rapid line must show"
    );

    // The GUI still holds the old run of op 0. No surface may count it as
    // current.
    assert!(
        state
            .gui
            .toolpath_rt
            .get(&face_5)
            .is_some_and(|rt| matches!(rt.run, ToolpathRun::Done(_))),
        "the test needs the old GUI run of op 0, or the ops line arm is vacuous"
    );
}
