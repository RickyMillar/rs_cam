//! G-BOREPART (cut safety row 6f): a hole of a Bore that the machining
//! boundary cuts in part is named in the program.
//!
//! The clip leaves out each part of the helix with the tool centre outside
//! the area of the boundary. Before, a hole with one arc left counted as cut,
//! and no warning named it (`edge2` of the design: 60 of 180 cutting moves
//! stay).
//!
//! The measure is the XY length of the cuts of each hole, before the clip and
//! after it. A re-entry goes straight down, so it adds no length.
//!
//! Red: a length that counts the vertical moves (the many re-entries make
//! good the lost arcs), and a rule that names only a hole with no cut left.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::session::{
    TestHole, drawing_items, generate, polygon_model_with_points, single_op_session_with,
    stock_under,
};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{BoundaryConfig, BoundaryContainment, BoundarySource};
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::BoreConfig;
use rs_cam_core::diagnostics::ids;
use rs_cam_core::selection::NoteCause;
use rs_cam_core::session::{LoadedModel, ProjectSession};

/// Half the side of the drawing (mm). The stock is 2 mm wider on each side.
const HALF: f64 = 48.0;
const STOCK_HALF: f64 = HALF + 2.0;
/// The board thickness (mm).
const BOARD: f64 = 25.0;
/// The tool diameter (mm). It cuts at its centre.
const TOOL_D: f64 = 18.0;
/// The hole diameter (mm): the centre of the tool runs at 1 mm.
const HOLE_D: f64 = 20.0;

fn circles(holes: &[[f64; 2]]) -> LoadedModel {
    let items: Vec<TestHole> = holes
        .iter()
        .map(|&[x, y]| TestHole {
            x,
            y,
            layer: "holes".to_owned(),
            diameter: Some(HOLE_D),
        })
        .collect();
    let mut model = polygon_model_with_points(Vec::new(), &[], "holes");
    model.items = std::sync::Arc::new(drawing_items(Vec::new(), &items));
    model
}

/// A generated Bore of `holes`, 3 mm deep, with the edge of the boundary at
/// `edge` mm from the centre on each side.
fn bore(holes: &[[f64; 2]], edge: f64, arcs: bool) -> ProjectSession {
    let op = OperationConfig::Bore(BoreConfig {
        floor: Floor::top(3.0),
        pitch: 1.0,
        ..BoreConfig::default()
    });
    let mut session = single_op_session_with(
        stock_under(HALF, BOARD),
        common::tools::endmill_tool_config(TOOL_D),
        circles(holes),
        "Bore",
        op,
        |tc| {
            tc.boundary = BoundaryConfig {
                enabled: true,
                source: BoundarySource::Stock,
                containment: BoundaryContainment::Center,
                offset: edge - STOCK_HALF,
            };
            tc.boundary_inherit = false;
            if !arcs {
                tc.dressups.arc_fitting = None;
            }
        },
    );
    generate(&mut session, 0);
    session
}

/// The places of the holes that the notes name: outside, then cut in part.
fn named(session: &ProjectSession) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let result = session.result_at(0).expect("a result");
    let notes = result.stats.selection_note.iter().flat_map(|f| &f.notes);
    let (mut outside, mut in_part) = (Vec::new(), Vec::new());
    for note in notes {
        if let NoteCause::OutsideBoundary { at } = note.cause {
            outside.push(at);
        }
        if let NoteCause::CutInPart { at } = note.cause {
            in_part.push(at);
        }
    }
    (outside, in_part)
}

/// The header rows of the note. Each has one line in the program.
fn note_rows(session: &ProjectSession) -> Vec<String> {
    let program = session
        .export_gcode_checked(None)
        .expect("no finding refuses an export");
    let id = ids::GEOM_SELECTION_NOTE;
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
    assert_eq!(rows.len(), lines, "one header line for each row");
    rows
}

#[track_caller]
fn one_row(session: &ProjectSession) -> String {
    let rows = note_rows(session);
    assert_eq!(rows.len(), 1, "one line for the op: {rows:?}");
    rows.into_iter().next().expect("the one row")
}

const MIDDLE: [f64; 2] = [0.0, 0.0];

/// The `edge2` job of the design: the edge is 0.8 mm from the centre of the
/// hole, and the centre of the tool runs at 1 mm.
#[test]
fn a_bore_cut_in_part_is_in_the_header_g_borepart() {
    let session = bore(&[MIDDLE], 0.8, false);
    let result = session.result_at(0).expect("a result");
    let cuts = result.toolpath().moves.iter();
    assert!(
        cuts.clone().filter(|m| m.move_type.is_cutting()).count() > 0,
        "a part of the hole is cut"
    );
    assert_eq!(named(&session), (vec![], vec![MIDDLE]));
    let row = one_row(&session);
    for part in [
        "1 hole is cut in part",
        "outside the machining boundary",
        "X0.000 Y0.000",
        "setup frame",
    ] {
        assert!(row.contains(part), "{part}: {row}");
    }
    assert!(!row.contains("not cut:"), "the hole has a cut: {row}");
}

/// The boundary leaves the whole circle in, or it is off the hole: no note.
#[test]
fn a_whole_bore_is_silent_g_borepart() {
    for arcs in [false, true] {
        for edge in [1.5, 20.0] {
            let session = bore(&[MIDDLE], edge, arcs);
            assert_eq!(named(&session), (vec![], vec![]), "edge {edge}");
            assert!(note_rows(&session).is_empty(), "edge {edge}, arcs {arcs}");
        }
    }
}

/// A whole hole, a hole on the edge and a hole outside: one line for the op.
/// It names the last two, each with its own fact, one time. The arc fit
/// changes no name.
#[test]
fn one_line_names_each_hole_with_its_fact_g_borepart() {
    let on_the_edge = [0.0, 30.0];
    let outside = [35.0, 0.0];
    for arcs in [false, true] {
        let holes = [MIDDLE, on_the_edge, on_the_edge, outside];
        let session = bore(&holes, 29.5, arcs);
        let (lost, in_part) = named(&session);
        // The clip keeps an arc only when both of its ends are inside, so
        // with arcs it can take all of a hole on the edge.
        assert_eq!(lost.contains(&on_the_edge), in_part.is_empty());
        if !arcs {
            assert_eq!(in_part, [on_the_edge]);
        }
        let row = one_row(&session);
        assert!(!row.contains("X0.000 Y0.000"), "{row}");
        assert_eq!(row.matches("X0.000 Y30.000").count(), 1, "{row}");
        assert!(row.contains("The other items are cut."), "{row}");
    }
}

/// Seven holes cut in part give the count and the first five places.
#[test]
fn many_holes_cut_in_part_give_the_count_and_five_places_g_borepart() {
    let holes: Vec<[f64; 2]> = (0..7)
        .map(|i| [-30.0 + 10.0 * f64::from(i), 32.0])
        .collect();
    let session = bore(&holes, 32.8, false);
    let row = one_row(&session);
    assert!(row.contains("7 holes are cut in part"), "{row}");
    assert!(row.contains("The first 5, in the setup frame"), "{row}");
    assert_eq!(row.matches("Y32.000").count(), 5, "{row}");
}
