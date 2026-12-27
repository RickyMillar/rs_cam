//! G-BOUNDARYHOLE: a hole that the machining boundary takes out of a Drill
//! or a Bore is named in the program, and no view of the op counts it as a
//! drilled hole
//! (`planning/cut_safety_review_2026-12-23/fix_6e_boundary_holes_report.md`).
//!
//! The clip to the boundary dropped the strokes of the hole. The summary
//! then said "2 of 2 holes", the simulation took the wood of both holes out,
//! and no warning named the lost hole.
//!
//! Each job is a drawing of points in the setup frame. The stock box is
//! 44 mm square about X0 Y0, so the offset `-o` puts the edge of the
//! boundary at `22 - o`.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::session::{
    TestHole, drawing_items, generate, polygon_model, polygon_model_with_points,
    single_op_session_with, square_polygon, stock_under, toolpath_config,
};
use common::tools::endmill_tool_config;

use rs_cam_core::compute::alignment_pins::AlignmentPin;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, StockSource,
};
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::obstacle::{Obstacle, ObstacleGeometry};
use rs_cam_core::compute::operation_configs::{
    AlignmentPinDrillConfig, BoreConfig, DrillConfig, PocketConfig,
};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::selection::NoteCause;
use rs_cam_core::session::{
    AddObstacleArgs, Command, LoadedModel, ProjectSession, ProjectSessionBuilder,
};
use rs_cam_core::toolpath::MoveIntent;

/// Half the side of the drawing (mm). The stock is 2 mm wider on each side.
const HALF: f64 = 20.0;
/// Half the side of the stock (mm).
const STOCK_HALF: f64 = HALF + 2.0;
/// The board thickness (mm).
const BOARD: f64 = 10.0;
/// The tool diameter (mm).
const TOOL_D: f64 = 6.0;

/// A boundary with its edge at `edge` mm from the centre on each side.
fn boundary(edge: f64) -> BoundaryConfig {
    BoundaryConfig {
        enabled: true,
        source: BoundarySource::Stock,
        containment: BoundaryContainment::Center,
        offset: edge - STOCK_HALF,
    }
}

fn drill() -> OperationConfig {
    let mut op = OperationConfig::Drill(DrillConfig {
        floor: Floor::top(6.0),
        ..DrillConfig::default()
    });
    rs_cam_core::compute::fixture_values::fill_unset_geometry(&mut op);
    op
}

/// A job of one op on `model`, not generated.
fn job(op: OperationConfig, model: LoadedModel, boundary: BoundaryConfig) -> ProjectSession {
    single_op_session_with(
        stock_under(HALF, BOARD),
        endmill_tool_config(TOOL_D),
        model,
        "Holes",
        op,
        |tc| {
            tc.boundary = boundary;
            tc.boundary_inherit = false;
        },
    )
}

fn points(holes: &[[f64; 2]]) -> LoadedModel {
    polygon_model_with_points(Vec::new(), holes, "holes")
}

/// A generated Drill of `holes` inside the boundary `edge`.
fn drilled_job(holes: &[[f64; 2]], edge: f64) -> ProjectSession {
    let mut session = job(drill(), points(holes), boundary(edge));
    generate(&mut session, 0);
    session
}

/// The XY of each hole that the emitted moves drill, sorted.
fn emitted(session: &ProjectSession, index: usize) -> Vec<[f64; 2]> {
    let result = session.result_at(index).expect("a result");
    let mut holes: Vec<[f64; 2]> = result
        .toolpath()
        .moves
        .iter()
        .filter(|m| m.move_type.is_cutting() && m.intent == MoveIntent::Drilling)
        .map(|m| [m.target.x, m.target.y])
        .collect();
    holes.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    holes.dedup();
    holes
}

/// The count (drilled, selected) of the drill gates. The drill view, which
/// the simulation cuts, holds the holes of the emitted moves: no more and no
/// less.
#[track_caller]
fn hole_count(session: &ProjectSession, index: usize) -> (usize, usize) {
    let result = session.result_at(index).expect("a result");
    let view = result.op_data.drill_op().expect("a drill view");
    let mut stated: Vec<[f64; 2]> = view.holes.iter().map(|h| h.xy).collect();
    stated.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    assert_eq!(stated, emitted(session, index), "the view and the moves");
    (view.holes.len(), view.holes.len() + view.holes_left_out)
}

/// The places of the boundary notes of the op.
fn outside(session: &ProjectSession, index: usize) -> Vec<[f64; 2]> {
    let result = session.result_at(index).expect("a result");
    let note = result.stats.selection_note.as_ref();
    note.map(|f| f.outside_boundary().collect())
        .unwrap_or_default()
}

/// The details of the header rows of `id`. The header has one line for each.
fn header(session: &ProjectSession, id: &str) -> Vec<String> {
    let program = session
        .export_gcode_checked(None)
        .expect("no finding refuses an export");
    let rows: Vec<String> = program
        .warnings
        .iter()
        .filter(|w| w.id == id)
        .map(|w| w.detail.clone())
        .collect();
    let lines = program
        .gcode
        .lines()
        .filter(|line| line.contains("WARNING") && line.contains(id))
        .count();
    assert_eq!(rows.len(), lines, "{id}: one header line for each row");
    rows
}

#[track_caller]
fn note_line(session: &ProjectSession) -> String {
    let rows = header(session, ids::GEOM_SELECTION_NOTE);
    assert_eq!(rows.len(), 1, "one line for the op: {rows:?}");
    rows.into_iter().next().expect("the one row")
}

fn add_clamp(session: &mut ProjectSession, x: f64) {
    let _ = session
        .apply(Command::AddObstacle(AddObstacleArgs {
            setup_index: 0,
            obstacle: Box::new(Obstacle {
                id: rs_cam_core::ids::ObstacleId::from_raw(0),
                name: "Clamp".to_owned(),
                enabled: true,
                clearance: 1.0,
                geometry: ObstacleGeometry::Box {
                    min: [x - 2.0, -2.0, -BOARD],
                    max: [x + 2.0, 2.0, 5.0],
                },
            }),
        }))
        .expect("a valid clamp");
}

const LEFT: [f64; 2] = [-12.0, 0.0];
const MIDDLE: [f64; 2] = [0.0, 0.0];
const RIGHT: [f64; 2] = [12.0, 3.0];

/// The boundary shrinks over three holes. The control is the boundary off.
/// A hole on the edge is inside, as the clip has it.
#[test]
fn a_hole_outside_the_boundary_is_in_the_header_g_boundaryhole() {
    let holes = [LEFT, MIDDLE, RIGHT];
    let mut off = job(drill(), points(&holes), BoundaryConfig::default());
    generate(&mut off, 0);
    assert_eq!(hole_count(&off, 0), (3, 3));
    assert!(header(&off, ids::GEOM_SELECTION_NOTE).is_empty());

    for edge in [13.0, 12.0] {
        let all = drilled_job(&holes, edge);
        assert_eq!(hole_count(&all, 0), (3, 3), "edge {edge}");
        assert!(outside(&all, 0).is_empty());
        assert!(header(&all, ids::GEOM_SELECTION_NOTE).is_empty());
    }

    let session = drilled_job(&holes, 11.0);
    assert_eq!(emitted(&session, 0), [MIDDLE]);
    assert_eq!(hole_count(&session, 0), (1, 3));
    assert_eq!(outside(&session, 0), [LEFT, RIGHT]);
    let line = note_line(&session);
    for part in [
        "2 holes are not cut",
        "outside the machining boundary",
        "X-12.000 Y0.000, X12.000 Y3.000",
        "setup frame",
        "The other items are cut.",
    ] {
        assert!(line.contains(part), "{part}: {line}");
    }
}

/// The boundary takes every hole: the text does not say that the other
/// items are cut. The Drill has no `project.generated_empty` row (an empty
/// drill cycle is legitimate), so this line is the one that says it.
#[test]
fn a_drill_with_no_hole_left_says_so_g_boundaryhole() {
    let session = drilled_job(&[LEFT, RIGHT], 11.0);
    assert!(emitted(&session, 0).is_empty());
    assert_eq!(hole_count(&session, 0), (0, 2));
    let line = note_line(&session);
    assert!(line.contains("2 holes are not cut"), "{line}");
    assert!(line.contains("The operation cuts no item."), "{line}");
    assert!(!line.contains("other items"), "{line}");
    assert!(header(&session, ids::PROJECT_GENERATED_EMPTY).is_empty());
}

/// Seven lost holes give the count and the first five places.
#[test]
fn many_lost_holes_give_the_count_and_five_places_g_boundaryhole() {
    let mut holes = vec![MIDDLE];
    holes.extend((0..7).map(|i| [-15.0 + 5.0 * f64::from(i), 15.0]));
    let session = drilled_job(&holes, 11.0);
    assert_eq!(hole_count(&session, 0), (1, 8));
    let line = note_line(&session);
    assert!(line.contains("7 holes are not cut"), "{line}");
    assert!(line.contains("The first 5, in the setup frame"), "{line}");
    assert_eq!(line.matches("Y15.000").count(), 5, "{line}");
}

/// A point drawn two times is one hole: it counts one time.
#[test]
fn a_repeated_hole_counts_one_time_g_boundaryhole() {
    let session = drilled_job(&[MIDDLE, RIGHT, RIGHT], 11.0);
    assert_eq!(hole_count(&session, 0), (1, 2));
    assert_eq!(outside(&session, 0), [RIGHT]);
}

/// One hole gets one reason. The clamp stands over a hole that is outside
/// the boundary, then over a hole inside it (the boundary leaves out each
/// obstacle). Each time the hole counts one time, with one line. The control
/// is the clamp with the boundary off: the obstacle line has it.
#[test]
fn a_hole_under_a_clamp_gets_one_reason_g_boundaryhole() {
    let holes = [LEFT, MIDDLE, [12.0, 0.0]];
    let clamped = |x: f64, boundary: BoundaryConfig| {
        let mut session = job(drill(), points(&holes), boundary);
        add_clamp(&mut session, x);
        generate(&mut session, 0);
        session
    };
    let both = clamped(12.0, boundary(11.0));
    assert_eq!(hole_count(&both, 0), (1, 3));
    assert_eq!(outside(&both, 0), [LEFT, [12.0, 0.0]]);
    assert!(header(&both, ids::GEOM_OBSTACLE_REMOVED_CUT).is_empty());

    let inside = clamped(0.0, boundary(13.0));
    assert_eq!(hole_count(&inside, 0), (2, 3));
    assert_eq!(outside(&inside, 0), [MIDDLE]);
    assert!(note_line(&inside).contains("leaves out each obstacle"));
    assert!(header(&inside, ids::GEOM_OBSTACLE_REMOVED_CUT).is_empty());

    let off = clamped(12.0, BoundaryConfig::default());
    assert_eq!(hole_count(&off, 0), (2, 3));
    assert!(outside(&off, 0).is_empty());
    assert_eq!(header(&off, ids::GEOM_OBSTACLE_REMOVED_CUT).len(), 1);
}

/// A through pocket opens the board at the right hole, which is also outside
/// the boundary. The hole has the reason "no stock" and counts one time; the
/// left hole has the reason "outside the boundary".
#[test]
fn a_hole_with_no_stock_gets_one_reason_g_boundaryhole() {
    let mut stock = stock_under(HALF, BOARD);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let tool = builder.add_tool(endmill_tool_config(TOOL_D));
    let tool = builder.tools().get(tool).map(|t| t.id).expect("the tool");
    let mut square = square_polygon(5.0);
    for p in &mut square.exterior {
        p.x += RIGHT[0];
        p.y += RIGHT[1];
    }
    let square = builder.add_model(polygon_model(vec![square], "square"));
    let holes = builder.add_model(points(&[LEFT, MIDDLE, RIGHT]));
    let opening = OperationConfig::Pocket(PocketConfig {
        floor: Floor::top(BOARD),
        ..PocketConfig::default()
    });
    let _ = builder
        .add_toolpath(0, toolpath_config("Opening", opening, tool, square))
        .expect("a fresh session takes the op");
    let mut rest = toolpath_config("Holes", drill(), tool, holes);
    rest.stock_source = StockSource::FromRemainingStock;
    rest.boundary = boundary(11.0);
    rest.boundary_inherit = false;
    let _ = builder
        .add_toolpath(0, rest)
        .expect("a fresh session takes the op");
    let mut session = builder.build();
    generate(&mut session, 0);
    let opts = rs_cam_core::session::SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..rs_cam_core::session::SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
    generate(&mut session, 1);

    assert_eq!(hole_count(&session, 1), (1, 3));
    assert_eq!(outside(&session, 1), [LEFT]);
    let result = session.result_at(1).expect("a result");
    let notes = &result.stats.selection_note.as_ref().expect("notes").notes;
    let no_stock = notes.iter().filter(|n| n.cause == NoteCause::NoStock);
    assert_eq!(no_stock.count(), 1);
    assert_eq!(notes.len(), 2, "one note for each lost hole: {notes:?}");
}

/// The boundary does not clip a Pin Drill, so each pin stays and no note
/// comes.
#[test]
fn a_pin_drill_keeps_its_holes_g_boundaryhole() {
    let mut stock = stock_under(HALF, BOARD);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    // Stock-relative: at X-18 and X18 in the setup frame.
    stock.alignment_pins = [4.0, 40.0]
        .iter()
        .map(|&x| AlignmentPin::new(x, STOCK_HALF, TOOL_D))
        .collect();
    let op = OperationConfig::AlignmentPinDrill(AlignmentPinDrillConfig {
        diameter: TOOL_D,
        ..AlignmentPinDrillConfig::default()
    });
    let mut session = single_op_session_with(
        stock,
        endmill_tool_config(TOOL_D),
        points(&[]),
        "Pins",
        op,
        |tc| {
            tc.boundary = boundary(11.0);
            tc.boundary_inherit = false;
        },
    );
    generate(&mut session, 0);
    assert_eq!(hole_count(&session, 0), (2, 2));
    assert!(header(&session, ids::GEOM_SELECTION_NOTE).is_empty());
}

/// A Bore: the boundary takes the right circle, and it keeps a part of a
/// circle on its edge. The full loss has this note; a clipped helix still cuts,
/// so it has the note of G-BOREPART. Two bores of different size on one centre stay apart.
#[test]
fn a_bore_outside_the_boundary_is_in_the_header_g_boundaryhole() {
    let circles = |circles: &[([f64; 2], f64)]| {
        let holes: Vec<TestHole> = circles
            .iter()
            .map(|&([x, y], d)| TestHole {
                x,
                y,
                layer: "holes".to_owned(),
                diameter: Some(d),
            })
            .collect();
        let mut model = points(&[]);
        model.items = std::sync::Arc::new(drawing_items(Vec::new(), &holes));
        model
    };
    let bore = |model: LoadedModel, edge: f64| {
        let op = OperationConfig::Bore(BoreConfig {
            floor: Floor::top(4.0),
            ..BoreConfig::default()
        });
        let mut session = job(op, model, boundary(edge));
        generate(&mut session, 0);
        session
    };
    // The tool centre of a 10 mm circle runs at 2 mm from its centre.
    let on_the_edge = [0.0, 10.0];
    let three = [(MIDDLE, 10.0), (on_the_edge, 10.0), (RIGHT, 10.0)];
    let session = bore(circles(&three), 9.5);
    assert_eq!(outside(&session, 0), [RIGHT]);
    let line = note_line(&session);
    assert!(line.contains("1 hole is not cut"), "{line}");
    assert!(line.contains("X12.000 Y3.000"), "{line}");

    // The clip keeps an arc only when both of its ends are inside. The bore
    // at 11 mm keeps no arc, although a part of its circle is inside.
    let no_arc = bore(circles(&[(MIDDLE, 10.0), ([0.0, 11.0], 10.0)]), 9.5);
    let result = no_arc.result_at(0).expect("a result");
    let mut cuts = result.toolpath().moves.iter();
    assert!(cuts.all(|m| !m.move_type.is_cutting() || m.target.y < 7.0));
    assert_eq!(outside(&no_arc, 0), [[0.0, 11.0]]);

    let all = bore(circles(&three), 15.0);
    assert!(outside(&all, 0).is_empty());

    // The tool centre runs at 1 mm and at 2 mm; the edge is at 1.2 mm.
    let nested = bore(circles(&[(MIDDLE, 8.0), (MIDDLE, 11.0)]), 1.2);
    let result = nested.result_at(0).expect("a result");
    let notes = &result.stats.selection_note.as_ref().expect("a note").notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes.iter().all(|n| n.first.to_string().contains("11")));
}
