//! G-BOREPOST (cut safety row 16d): a Bore with a tool that does not cut at
//! its centre names the post that it leaves under the core, also with no
//! simulation.
//!
//! The centre of the tool runs on a circle of radius `r = (d - D) / 2`, less
//! the finish allowance on the way down. The blades cut from the core radius
//! `c` outward. With `r < c` no turn cuts the disc of radius `c - r` at the
//! centre of the hole, so the core goes down onto that post.
//!
//! Before: with no simulation the program had no warning. The 18 mm tool in
//! a 20 mm hole pressed its core 3 mm into wood.
//!
//! The rules:
//!
//! 1. The post is a fact of the circle of the tool centre, not of the hole.
//! 2. A post no higher than the blade protrusion meets no core.
//! 3. A fresh simulation gives the one answer.
//! 4. A hole that the program does not cut, and a hole that is open under the
//!    core, has no post.
//! 5. The helix can also be too steep: it goes down more per turn than
//!    `CoreZone::max_helix_pitch_mm` permits. The rule reads the pitch of the
//!    emitted moves, not the dial, and it stands in the same row as the post.
//!
//! Red: the core against the radius of the hole (rule 1), a limit of 0 in
//! place of the protrusion (rule 2), and the static gate with no read of the
//! simulation (rule 3). For rule 5: the pitch against the protrusion, and no
//! read of the depth.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::session::{
    TestHole, drawing_items, generate, polygon_model_with_points, single_op_session_with,
    stock_under, toolpath_config,
};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{
    ArcFitParams, BoundaryConfig, BoundaryContainment, BoundarySource, StockSource,
};
use rs_cam_core::compute::feasibility::PhysicalRule;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::BoreConfig;
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact,
};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::session::{
    LoadedModel, ProjectSession, ProjectSessionBuilder, SimulationOptions, SimulationResolution,
};
use rs_cam_core::toolpath::MoveType;

/// Half the side of the drawing (mm). The stock is 2 mm wider on each side.
const HALF: f64 = 50.0;
/// The board thickness (mm). Its top is at Z 0.
const BOARD: f64 = 25.0;
/// The tool: 18 mm, with a core of 8 mm, 1 mm above the blades (tool 6 of
/// nz-wanaka-21, as in the G-COREDESCENT sentry).
const TOOL_D: f64 = 18.0;
const CORE_D: f64 = 8.0;
const PROTRUSION: f64 = 1.0;
/// The hole that has no post: the centre of the tool runs on the edge of the
/// core.
const NO_POST_D: f64 = TOOL_D + CORE_D;

/// The two static or measured rows of one fact.
const POST_IDS: [&str; 2] = [
    ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE,
    ids::SAFETY_NON_CENTRE_CUTTING_DESCENT,
];

fn tool(centre: bool) -> ToolConfig {
    let mut tool = common::tools::endmill_tool_config(TOOL_D);
    tool.set_centre_cutting(ToolFact::Stated(if centre {
        CentreCutting::Yes
    } else {
        CentreCutting::No(NonCentreCuttingGeometry {
            centre_core_diameter_mm: CORE_D,
            blade_protrusion_mm: PROTRUSION,
        })
    }));
    tool
}

/// A drawing of circles: the centre and the diameter of each.
fn circles(holes: &[([f64; 2], f64)]) -> LoadedModel {
    let items: Vec<TestHole> = holes
        .iter()
        .map(|&([x, y], d)| TestHole {
            x,
            y,
            layer: "holes".to_owned(),
            diameter: Some(d),
        })
        .collect();
    let mut model = polygon_model_with_points(Vec::new(), &[], "holes");
    model.items = std::sync::Arc::new(drawing_items(Vec::new(), &items));
    model
}

fn bore_op(depth: f64, pitch: f64, allowance: f64) -> OperationConfig {
    OperationConfig::Bore(BoreConfig {
        floor: Floor::top(depth),
        pitch,
        finish_allowance: allowance,
        ..BoreConfig::default()
    })
}

fn bore(holes: &[([f64; 2], f64)], op: OperationConfig, centre: bool) -> ProjectSession {
    let mut session = single_op_session_with(
        stock_under(HALF, BOARD),
        tool(centre),
        circles(holes),
        "Bore",
        op,
        |_| {},
    );
    generate(&mut session, 0);
    session
}

/// One hole of `diameter` at the centre, 3 mm deep.
fn one(diameter: f64) -> ProjectSession {
    bore(&[([0.0, 0.0], diameter)], bore_op(3.0, 1.0, 0.0), false)
}

fn simulate(session: &mut ProjectSession) {
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation runs");
}

/// The rows (id, text) of the one fact on toolpath `index`, in the
/// diagnostics. The export names the same ids for a job of one op.
fn rows(session: &ProjectSession, index: usize) -> Vec<(String, String)> {
    let trace = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.clone());
    let shown: Vec<(String, String)> = session
        .diagnose_toolpath_with_trace(index, trace.as_deref())
        .expect("the diagnostics")
        .into_iter()
        .filter(|d| POST_IDS.contains(&d.id.0.as_ref()))
        .map(|d| (d.id.0.clone(), d.message))
        .collect();
    if session.toolpath_count() == 1 {
        let program = session
            .export_gcode_checked(trace.as_deref())
            .expect("no finding refuses an export");
        let named: Vec<&str> = program
            .warnings
            .iter()
            .map(|w| w.id)
            .filter(|id| POST_IDS.contains(id))
            .collect();
        let ids: Vec<&str> = shown.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(named, ids, "the export and the diagnostics");
    }
    shown
}

/// The one static row of a job that no simulation measured.
#[track_caller]
fn post_row(session: &ProjectSession) -> String {
    let rows = rows(session, 0);
    assert_eq!(rows.len(), 1, "one row for the toolpath: {rows:?}");
    let (id, text) = rows.into_iter().next().expect("the one row");
    assert_eq!(id, ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE);
    text
}

/// Rule 1: the 20 mm hole leaves a post at each pitch. The text gives the
/// count, the depth, the centre of the hole and the protrusion.
#[test]
fn a_small_bore_names_its_post_with_no_simulation_g_borepost() {
    for pitch in [1.0, 3.0] {
        let session = bore(&[([5.0, -4.0], 20.0)], bore_op(3.0, pitch, 0.0), false);
        let row = post_row(&session);
        for part in [
            "1 bored hole(s)",
            "3.00 mm",
            "X5.000 Y-4.000 Z-3.000",
            "1.00 mm below the centre",
        ] {
            assert!(row.contains(part), "pitch {pitch}, {part}: {row}");
        }
        let result = session.result_at(0).expect("a result");
        let rule = result
            .lineage
            .rules
            .iter()
            .find(|r| r.rule() == PhysicalRule::CentreCut)
            .expect("the CentreCut row in the lineage");
        assert!(rule.text().contains(": 1 descent(s)"), "{}", rule.text());
    }
}

/// Rule 1, the edge of the rule: the circle of the tool centre just inside
/// the core has a post, and the circle on its edge has none.
#[test]
fn a_bore_as_wide_as_the_core_allows_is_silent_g_borepost() {
    assert!(post_row(&one(NO_POST_D - 1.0)).contains("1 bored hole(s)"));
    for d in [NO_POST_D, NO_POST_D + 4.0] {
        let mut session = one(d);
        assert!(rows(&session, 0).is_empty(), "{d} mm");
        // The simulation agrees: it measures no wood on the core.
        simulate(&mut session);
        assert!(rows(&session, 0).is_empty(), "{d} mm, simulated");
    }
    let centre = bore(&[([0.0, 0.0], 20.0)], bore_op(3.0, 1.0, 0.0), true);
    assert!(rows(&centre, 0).is_empty(), "the tool cuts at its centre");
}

/// The rough helix goes down, so the finish allowance makes its circle
/// smaller.
#[test]
fn the_finish_allowance_counts_g_borepost() {
    let hole = [([0.0, 0.0], NO_POST_D + 1.0)];
    let plain = bore(&hole, bore_op(3.0, 1.0, 0.0), false);
    assert!(rows(&plain, 0).is_empty());
    let allowance = bore(&hole, bore_op(3.0, 1.0, 1.0), false);
    assert!(post_row(&allowance).contains("1 bored hole(s)"));
}

/// Rule 2: the post of a hole no deeper than the protrusion meets no core.
#[test]
fn a_shallow_bore_is_silent_g_borepost() {
    let hole = [([0.0, 0.0], 20.0)];
    let shallow = bore(&hole, bore_op(PROTRUSION, 0.5, 0.0), false);
    assert!(rows(&shallow, 0).is_empty(), "{:?}", rows(&shallow, 0));
    let deeper = bore(&hole, bore_op(PROTRUSION + 0.5, 0.5, 0.0), false);
    assert!(post_row(&deeper).contains("1.50 mm"));
}

/// Rule 3: before the simulation the static row, after it the measured row,
/// and never the two.
#[test]
fn a_fresh_simulation_gives_the_one_row_g_borepost() {
    let mut session = one(20.0);
    let _ = post_row(&session);
    simulate(&mut session);
    let rows = rows(&session, 0);
    let ids: Vec<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, [ids::SAFETY_NON_CENTRE_CUTTING_DESCENT], "{rows:?}");
}

/// Each hole with a post counts one time. A hole with no post does not
/// count, and a circle drawn two times is one hole.
#[test]
fn each_hole_with_a_post_counts_one_time_g_borepost() {
    let session = bore(
        &[
            ([-30.0, 0.0], 20.0),
            ([0.0, 0.0], NO_POST_D),
            ([30.0, 0.0], 22.0),
            ([30.0, 0.0], 22.0),
        ],
        bore_op(3.0, 1.0, 0.0),
        false,
    );
    assert!(post_row(&session).contains("2 bored hole(s)"));
}

/// Rule 4: the machining boundary takes one hole out of the program. The
/// program does not go down there, so the record names the other hole only.
#[test]
fn a_hole_outside_the_boundary_has_no_post_g_borepost() {
    let holes = [([-30.0, 0.0], 20.0), ([0.0, 0.0], 20.0)];
    let mut session = single_op_session_with(
        stock_under(HALF, BOARD),
        tool(false),
        circles(&holes),
        "Bore",
        bore_op(3.0, 1.0, 0.0),
        |tc| {
            tc.boundary = BoundaryConfig {
                enabled: true,
                source: BoundarySource::Stock,
                containment: BoundaryContainment::Center,
                offset: 15.0 - (HALF + 2.0),
            };
            tc.boundary_inherit = false;
        },
    );
    generate(&mut session, 0);
    let row = post_row(&session);
    assert!(row.contains("1 bored hole(s)"), "{row}");
    assert!(row.contains("X0.000 Y0.000"), "{row}");
}

/// Rule 4: an earlier op opens a pilot hole as wide as the post. The core
/// meets no wood. The control is the same Bore on the closed board.
#[test]
fn a_bore_over_an_open_pilot_is_silent_g_borepost() {
    // The post of the 20 mm hole: radius 4 - 1 = 3 mm.
    let pilot_d = 8.0;
    let run = |pilot_at: [f64; 2]| {
        let mut builder = ProjectSessionBuilder::new().stock({
            let mut stock = stock_under(HALF, BOARD);
            rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
            stock
        });
        let mut add = |tool| {
            let index = builder.add_tool(tool);
            builder.tools().get(index).expect("the added tool").id
        };
        let small = add(common::tools::endmill_tool_config(5.0));
        let bulk = add(tool(false));
        let pilot = builder.add_model(circles(&[(pilot_at, pilot_d)]));
        let hole = builder.add_model(circles(&[([0.0, 0.0], 20.0)]));
        let first = toolpath_config("Pilot", bore_op(5.0, 1.0, 0.0), small, pilot);
        let _ = builder.add_toolpath(0, first).expect("add the pilot");
        // A pitch that this circle permits (0.78 mm, rule 5).
        let mut second = toolpath_config("Bore", bore_op(3.0, 0.5, 0.0), bulk, hole);
        second.stock_source = StockSource::FromRemainingStock;
        let _ = builder.add_toolpath(0, second).expect("add the bore");
        let mut session = builder.build();
        generate(&mut session, 0);
        simulate(&mut session);
        generate(&mut session, 1);
        session
    };
    let open = run([0.0, 0.0]);
    let cuts = open.result_at(1).expect("a result").toolpath();
    assert!(cuts.moves.iter().any(|m| m.move_type.is_cutting()));
    assert!(rows(&open, 1).is_empty(), "{:?}", rows(&open, 1));
    assert_eq!(rows(&run([30.0, 0.0]), 1).len(), 1, "the control");
}

/// The hole and the pitch of a job for rule 5, one hole at the centre.
///
/// The helix starts 0.5 mm above the wood (`ENTRY_CONTACT_CLEARANCE`) and
/// goes down in whole turns, so a hole 8.5 mm deep is 9 mm of helix: 3 turns
/// of 3 mm, or 5 turns of 1.8 mm.
const STEEP_DEPTH: f64 = 8.5;

fn helix(diameter: f64, depth: f64, pitch: f64) -> ProjectSession {
    bore(&[([0.0, 0.0], diameter)], bore_op(depth, pitch, 0.0), false)
}

/// Rule 5: the circle on the edge of the core has no post. A cell stays under
/// the core for half a turn, so the tool permits two protrusions per turn.
#[test]
fn a_steep_bore_names_its_pitch_with_no_simulation_g_borepost() {
    let row = post_row(&helix(NO_POST_D, STEEP_DEPTH, 3.0));
    for part in [
        "too steep in 1 bored hole(s)",
        "goes down 3.00 mm per turn",
        "permits 2.00 mm",
        "8.50 mm deep at X0.000 Y0.000 Z-8.500",
        "Use a pitch of 2.00 mm or less",
    ] {
        assert!(row.contains(part), "{part}: {row}");
    }
    assert!(!row.contains("post"), "{row}");

    let session = helix(NO_POST_D, STEEP_DEPTH, 1.8);
    assert!(rows(&session, 0).is_empty(), "{:?}", rows(&session, 0));
    let hole = [([0.0, 0.0], NO_POST_D)];
    let centre = bore(&hole, bore_op(STEEP_DEPTH, 3.0, 0.0), true);
    assert!(rows(&centre, 0).is_empty(), "the tool cuts at its centre");
}

/// Rule 5 reads the emitted pitch. The dial is the upper limit of a turn.
#[test]
fn the_pitch_is_the_emitted_one_g_borepost() {
    // 4 mm of helix at a dial of 2.2 mm: 2 turns of 2 mm.
    let session = helix(NO_POST_D, 3.5, 2.2);
    assert!(rows(&session, 0).is_empty(), "{:?}", rows(&session, 0));
    // 10 mm of helix at a dial of 3 mm: 4 turns of 2.5 mm.
    let row = post_row(&helix(NO_POST_D, 9.5, 3.0));
    assert!(row.contains("goes down 2.50 mm per turn"), "{row}");
}

/// Arc fitting writes the helix as arcs. The pitch stays the same.
#[test]
fn the_arcs_of_a_helix_have_the_same_pitch_g_borepost() {
    let run = |pitch: f64| {
        let mut session = single_op_session_with(
            stock_under(HALF, BOARD),
            tool(false),
            circles(&[([0.0, 0.0], NO_POST_D)]),
            "Bore",
            bore_op(STEEP_DEPTH, pitch, 0.0),
            |tc| tc.dressups.arc_fitting = Some(ArcFitParams::default()),
        );
        generate(&mut session, 0);
        let moves = &session.result_at(0).expect("a result").toolpath().moves;
        assert!(
            moves.iter().any(|m| matches!(
                m.move_type,
                MoveType::ArcCW { .. } | MoveType::ArcCCW { .. }
            )),
            "an arc"
        );
        session
    };
    assert!(post_row(&run(3.0)).contains("goes down 3.00 mm per turn"));
    assert!(rows(&run(1.8), 0).is_empty());
}

/// Rules 2 and 5: a steep helix in a hole no deeper than the protrusion puts
/// no wood on the core.
#[test]
fn a_shallow_steep_bore_is_silent_g_borepost() {
    // One turn of 1.5 mm. The circle of the 20 mm hole permits 0.78 mm.
    let session = helix(20.0, PROTRUSION, 3.0);
    assert!(rows(&session, 0).is_empty(), "{:?}", rows(&session, 0));
}

/// Rules 3 and 5: after the simulation only the measured row stands.
#[test]
fn a_fresh_simulation_gives_the_one_row_of_a_steep_bore_g_borepost() {
    let mut session = helix(NO_POST_D, STEEP_DEPTH, 3.0);
    let _ = post_row(&session);
    simulate(&mut session);
    let rows = rows(&session, 0);
    let ids: Vec<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, [ids::SAFETY_NON_CENTRE_CUTTING_DESCENT], "{rows:?}");
}

/// Rule 5: one row states the post and the pitch. The 20 mm hole has the two
/// facts, the 26 mm hole only the pitch. Each hole counts one time.
#[test]
fn one_row_names_the_post_and_the_pitch_g_borepost() {
    let session = bore(
        &[([-20.0, 0.0], 20.0), ([20.0, 0.0], NO_POST_D)],
        bore_op(STEEP_DEPTH, 3.0, 0.0),
        false,
    );
    let row = post_row(&session);
    for part in [
        "leaves a post under its centre in 1 bored hole(s)",
        "too steep in 2 bored hole(s)",
        // The circle of 1 mm: 36 chords at the straight-line limit 1 / 8,
        // 36 x 2 x sin(5 deg) / 8.
        "goes down 3.00 mm per turn where this tool permits 0.78 mm",
    ] {
        assert!(row.contains(part), "{part}: {row}");
    }
    let result = session.result_at(0).expect("a result");
    let rule = result
        .lineage
        .rules
        .iter()
        .find(|r| r.rule() == PhysicalRule::CentreCut)
        .expect("the CentreCut row in the lineage");
    assert!(rule.text().contains(": 2 descent(s)"), "{}", rule.text());
    // The post alone: a pitch that the circle permits.
    let post = post_row(&helix(20.0, STEEP_DEPTH, 0.5));
    assert!(!post.contains("per turn"), "{post}");
}
