//! B-1 (cut safety review 2026-12-23): a Profile with no radial stock to
//! leave cuts EVERY ring that the tool offset gives, and it reports a
//! split.
//!
//! The defect: a neck narrower than the tool splits the inside offset. The
//! op cut the first ring only, with no message. Which ring came first
//! depended on the start vertex of the drawing. With a radial stock to
//! leave the op already cut each ring (P35 D,
//! `a_profile_leaves_radial_stock_p35`).
//!
//! # The claims, measured on the emitted moves
//!
//! - (a) Two lobes and a neck narrower than the tool, side `Inside`: the
//!   motion goes round both lobes, and one note
//!   (`geom.profile_loop_split`) names the split and the tool radius.
//! - (b) Another start vertex and the reversed point order give the same
//!   set of rings. Three lobes give three rings.
//! - (c) A rectangle, and the side `Outside` of the two lobes, give one
//!   ring and no note.
//! - (d) An offset that gives no ring does not refuse in the kernel.
//! - (e) Each ring takes its automatic tabs.
//! - (f) The hole of a region gives no ring, in either winding.
//!
//! Red proof: keep only the first ring in `offset_rings`
//! (`ops/profile.rs`), or give `split: None` in `profile_path_reported`.
//! For (f): offset the polygon as it comes, with no `ensure_winding`.
//!
//! ```text
//! cargo test -p rs_cam_core -q --test a_profile_cuts_every_ring_b1
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::op_fixtures::{EACH_FACE_UPPER_Z, each_face_model, no_dressups};
use common::session::{polygon_model, single_op_session_with};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::ProfileConfig;
use rs_cam_core::geo::P2;
use rs_cam_core::ops::profile::{ProfileParams, ProfileSide, profile_path_reported};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::selection::{Selection, SelectionEdit, Shape};
use rs_cam_core::session::{
    Command, EditSelectionArgs, LoadedModel, ProjectSession, SelectionTarget,
};
use rs_cam_core::toolpath::{MoveType, Toolpath};

/// Tool diameter and radius (mm).
const TOOL_D: f64 = 6.0;
const R: f64 = TOOL_D / 2.0;
/// Cut depth (mm), one level.
const DEPTH: f64 = 3.0;
/// The offset library puts a corner arc on points within 0.010 mm of the
/// arc (`FlattenPolicy::UNTOLERANCED_MM`).
const RING_TOL: f64 = 0.011;

/// The box of a lobe: low X, low Y, high X, high Y (mm).
type Lobe = [f64; 4];

/// The drawing of the finding: a 35 x 20 lobe and a 20 x 20 lobe with a
/// neck 4 mm wide (Y 8 to 12) between them.
const TWO_LOBES: [Lobe; 2] = [[0.0, 0.0, 35.0, 20.0], [50.0, 0.0, 70.0, 20.0]];

fn points(xy: &[(f64, f64)]) -> Vec<P2> {
    xy.iter().map(|&(x, y)| P2::new(x, y)).collect()
}

fn two_lobes() -> Vec<P2> {
    points(&[
        (0.0, 0.0),
        (35.0, 0.0),
        (35.0, 8.0),
        (50.0, 8.0),
        (50.0, 0.0),
        (70.0, 0.0),
        (70.0, 20.0),
        (50.0, 20.0),
        (50.0, 12.0),
        (35.0, 12.0),
        (35.0, 20.0),
        (0.0, 20.0),
    ])
}

/// Three lobes of three sizes and two necks 4 mm wide.
const THREE_LOBES: [Lobe; 3] = [
    [0.0, 0.0, 20.0, 20.0],
    [30.0, 2.0, 46.0, 18.0],
    [56.0, -5.0, 86.0, 25.0],
];

fn three_lobes() -> Vec<P2> {
    points(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 8.0),
        (30.0, 8.0),
        (30.0, 2.0),
        (46.0, 2.0),
        (46.0, 8.0),
        (56.0, 8.0),
        (56.0, -5.0),
        (86.0, -5.0),
        (86.0, 25.0),
        (56.0, 25.0),
        (56.0, 12.0),
        (46.0, 12.0),
        (46.0, 18.0),
        (30.0, 18.0),
        (30.0, 12.0),
        (20.0, 12.0),
        (20.0, 20.0),
        (0.0, 20.0),
    ])
}

/// The kernel parameters of one level.
fn kernel_params(side: ProfileSide, leave: f64) -> ProfileParams {
    ProfileParams {
        tool_radius: R,
        side,
        cut_depth: -DEPTH,
        feed_rate: 1000.0,
        plunge_rate: 500.0,
        safe_z: 10.0,
        climb: false,
        compensate_in_controller: false,
        stock_to_leave_radial: leave,
    }
}

/// A session with one Profile on `model`, and no radial stock to leave.
fn session_of(model: LoadedModel, side: ProfileSide, tab_count: usize) -> ProjectSession {
    let cfg = ProfileConfig {
        side,
        floor: Floor::top(DEPTH),
        depth_per_pass: Some(DEPTH),
        stock_to_leave_radial: None,
        tab_count,
        tab_width: 2.0,
        ..ProfileConfig::default()
    };
    single_op_session_with(
        StockConfig {
            x: 160.0,
            y: 120.0,
            z: Some(10.0),
            origin_x: -40.0,
            origin_y: -50.0,
            origin_z: -10.0,
            auto_from_model: false,
            ..StockConfig::default()
        },
        endmill_tool_config(TOOL_D),
        model,
        "b1",
        OperationConfig::Profile(cfg),
        |tc| tc.dressups = no_dressups(),
    )
}

fn generate(session: &mut ProjectSession) {
    session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the op generates");
}

/// The generated Profile of one drawn loop.
fn generated(outline: Vec<P2>, side: ProfileSide, tab_count: usize) -> ProjectSession {
    let model = polygon_model(vec![Polygon2::new(outline)], "b1");
    let mut session = session_of(model, side, tab_count);
    generate(&mut session);
    session
}

fn toolpath(session: &ProjectSession) -> &Toolpath {
    &session.result_at(0).expect("a result").annotated().toolpath
}

/// The rings that the motion cuts: the XY of each unbroken run of fed
/// moves at the cut depth.
fn cut_rings(tp: &Toolpath) -> Vec<Vec<P2>> {
    rings_at(tp, -DEPTH)
}

/// [`cut_rings`] at the level `z`.
fn rings_at(tp: &Toolpath, z: f64) -> Vec<Vec<P2>> {
    let mut rings = Vec::new();
    let mut run: Vec<P2> = Vec::new();
    for m in &tp.moves {
        if m.move_type != MoveType::Rapid && (m.target.z - z).abs() < 1e-6 {
            run.push(P2::new(m.target.x, m.target.y));
        } else if !run.is_empty() {
            rings.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        rings.push(run);
    }
    rings
}

/// The bounding box of a ring.
fn box_of(ring: &[P2]) -> Lobe {
    ring.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[x0, y0, x1, y1], p| [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
    )
}

/// The rings as a set that has no start point, no direction and no order:
/// the distinct points of each ring in micrometres, sorted.
fn ring_set(rings: &[Vec<P2>]) -> Vec<Vec<(String, String)>> {
    let text = |v: f64| format!("{:.3}", v + 0.0);
    let mut set: Vec<Vec<(String, String)>> = rings
        .iter()
        .map(|ring| {
            let mut key: Vec<_> = ring.iter().map(|p| (text(p.x), text(p.y))).collect();
            key.sort();
            key.dedup();
            key
        })
        .collect();
    set.sort();
    set
}

/// The motion holds one closed ring for each lobe, one tool radius inside
/// the walls of the lobe, and no other ring. A ring may reach into the
/// mouth of a neck, so the box is compared on the sides with no neck: Y.
/// In X the ring stays nearer to its lobe than one radius past the mouth.
#[track_caller]
fn assert_each_lobe_is_cut(rings: &[Vec<P2>], lobes: &[Lobe], what: &str) {
    let boxes: Vec<Lobe> = rings.iter().map(|r| box_of(r)).collect();
    for lobe in lobes {
        let [x0, y0, x1, y1] = *lobe;
        let hits = boxes
            .iter()
            .filter(|b| {
                (b[1] - (y0 + R)).abs() < RING_TOL
                    && (b[3] - (y1 - R)).abs() < RING_TOL
                    && (b[0] - (x0 + R)).abs() < R
                    && (b[2] - (x1 - R)).abs() < R
            })
            .count();
        assert_eq!(
            hits, 1,
            "{what}: {hits} rings go round the lobe {lobe:?}; the motion cuts {boxes:?}"
        );
    }
    assert_eq!(rings.len(), lobes.len(), "{what}: the rings are {boxes:?}");
    for ring in rings {
        let (first, last) = (ring[0], ring[ring.len() - 1]);
        assert!(
            (first.x - last.x).hypot(first.y - last.y) < 1e-6,
            "{what}: a ring does not close"
        );
    }
}

/// The messages of `geom.profile_loop_split`.
fn split_messages(session: &ProjectSession) -> Vec<String> {
    session
        .diagnose_toolpath_with_trace(0, None)
        .expect("diagnose")
        .iter()
        .filter(|d| d.id.as_str() == "geom.profile_loop_split")
        .map(|d| d.message.clone())
        .collect()
}

/// The count of notes that the op recorded.
fn note_count(session: &ProjectSession) -> usize {
    session
        .result_at(0)
        .expect("a result")
        .stats
        .tab_placement
        .as_ref()
        .map_or(0, |f| f.notes.len())
}

/// (a) Both lobes are cut, and one note names the split and its cause.
#[test]
fn an_inside_profile_cuts_both_lobes_of_a_narrow_neck_b1() {
    let session = generated(two_lobes(), ProfileSide::Inside, 0);
    assert_each_lobe_is_cut(&cut_rings(toolpath(&session)), &TWO_LOBES, "two lobes");
}

/// (a) The note is present, and its text is true with no leave.
#[test]
fn a_split_by_the_tool_radius_gives_one_note_b1() {
    let session = generated(two_lobes(), ProfileSide::Inside, 0);
    assert_eq!(note_count(&session), 1, "one note for the loop");
    let messages = split_messages(&session);
    assert_eq!(messages.len(), 1, "{messages:?}");
    let text = &messages[0];
    assert!(
        text.contains("2 rings") && text.contains("X0.00 Y0.00"),
        "{text}"
    );
    assert!(text.contains("tool radius of 3.000 mm"), "{text}");
    assert!(
        !text.contains("stock to leave"),
        "the job has no radial stock to leave: {text}"
    );
}

/// (b) The start vertex and the point order do not choose the rings.
#[test]
fn the_start_vertex_and_the_point_order_keep_the_rings_b1() {
    for (outline, lobes) in [
        (two_lobes(), TWO_LOBES.as_slice()),
        (three_lobes(), THREE_LOBES.as_slice()),
    ] {
        let expected = ring_set(&cut_rings(toolpath(&generated(
            outline.clone(),
            ProfileSide::Inside,
            0,
        ))));
        for start in 0..outline.len() {
            for reversed in [false, true] {
                let mut drawn = outline.clone();
                drawn.rotate_left(start);
                if reversed {
                    drawn.reverse();
                }
                let what = format!("{} lobes, start {start}, reversed {reversed}", lobes.len());
                let session = generated(drawn, ProfileSide::Inside, 0);
                let rings = cut_rings(toolpath(&session));
                assert_each_lobe_is_cut(&rings, lobes, &what);
                assert_eq!(ring_set(&rings), expected, "{what}: the set of rings");
                assert_eq!(split_messages(&session).len(), 1, "{what}: one note");
            }
        }
    }
}

/// (c) One ring gives no note: a rectangle, and the outside of the lobes.
#[test]
fn one_ring_gives_no_note_b1() {
    let rectangle = points(&[(0.0, 0.0), (35.0, 0.0), (35.0, 20.0), (0.0, 20.0)]);
    let session = generated(rectangle, ProfileSide::Inside, 0);
    assert_each_lobe_is_cut(
        &cut_rings(toolpath(&session)),
        &[TWO_LOBES[0]],
        "a rectangle",
    );
    assert_eq!(note_count(&session), 0, "a rectangle: no note");
    assert!(split_messages(&session).is_empty());

    let session = generated(two_lobes(), ProfileSide::Outside, 0);
    let rings = cut_rings(toolpath(&session));
    assert_eq!(rings.len(), 1, "side Outside: one ring");
    let outer = box_of(&rings[0]);
    for (got, want) in outer.iter().zip([-R, -R, 70.0 + R, 20.0 + R]) {
        assert!((got - want).abs() < RING_TOL, "side Outside: {outer:?}");
    }
    assert_eq!(note_count(&session), 0, "side Outside: no note");
}

/// (f) The hole of a region is no ring of the Profile, in either winding.
/// `each_face_model` holds an upper face with a counter-clockwise hole and
/// a lower face that fills the hole: two regions, so two rings. Before the
/// winding rule of `offset_rings` the hole gave one more ring, in the
/// material of the upper face.
#[test]
fn a_hole_of_a_face_gives_no_ring_b1() {
    let upper = each_face_model()
        .items
        .iter()
        .next()
        .and_then(|item| match item.shape() {
            Shape::Face(face) => Some(face.rings.clone()),
            Shape::Loop(_) | Shape::Circle { .. } | Shape::Path(_) | Shape::Point(_) => None,
        })
        .expect("the first item is the upper face");
    assert!(
        !upper.has_correct_winding(),
        "non-vacuity: the hole of the fixture face is counter-clockwise"
    );
    let mut wound = upper.clone();
    wound.ensure_winding();
    for side in [ProfileSide::Outside, ProfileSide::Inside] {
        for leave in [0.0, 0.5] {
            let params = kernel_params(side, leave);
            let drawn = profile_path_reported(&upper, &params).expect("no refusal");
            let right = profile_path_reported(&wound, &params).expect("no refusal");
            // The hole stands 6 mm from the two long walls. A radius of 3 mm
            // passes on each side; with 0.5 mm of leave it does not, and the
            // Inside loop is a real split in two.
            let count = if side == ProfileSide::Inside && leave > 0.0 {
                2
            } else {
                1
            };
            assert_eq!(drawn.rings.len(), count, "{side:?}, leave {leave}");
            assert_eq!(drawn, right, "{side:?}, leave {leave}: the winding");
        }

        let mut session = session_of(each_face_model(), side, 0);
        let picks = each_face_model()
            .items
            .iter()
            .map(|item| item.key().clone())
            .collect();
        let _ = session
            .apply(Command::EditSelection(EditSelectionArgs {
                index: 0,
                target: SelectionTarget::Op,
                edit: SelectionEdit::Replace(Box::new(Selection::from_picks(picks))),
            }))
            .expect("pick both faces");
        generate(&mut session);
        // `Floor::Top` measures from the highest picked face.
        let rings = rings_at(toolpath(&session), EACH_FACE_UPPER_Z - DEPTH);
        let boxes: Vec<Lobe> = rings.iter().map(|r| box_of(r)).collect();
        assert_eq!(
            rings.len(),
            2,
            "{side:?}: one ring for each face: {boxes:?}"
        );
        assert_eq!(note_count(&session), 0, "{side:?}: no loop splits");
    }
}

/// (d) A loop with no room for the tool gives no ring, no note and no
/// refusal when the op has no radial stock to leave.
#[test]
fn a_collapse_with_no_leave_is_no_refusal_b1() {
    let params = kernel_params(ProfileSide::Inside, 0.0);
    let rings = profile_path_reported(&Polygon2::rectangle(0.0, 0.0, 5.0, 5.0), &params)
        .unwrap_or_else(|e| panic!("a collapse with no leave does not refuse: {e}"));
    assert!(rings.rings.is_empty() && rings.split.is_none());
}

/// (e) The automatic tabs go on each ring: the motion lifts to the tab top
/// (the floor plus the default tab height) on both lobes.
#[test]
fn each_ring_takes_its_tabs_b1() {
    let session = generated(two_lobes(), ProfileSide::Inside, 2);
    let tab_top = -DEPTH + ProfileConfig::default().tab_height;
    let lifts: Vec<f64> = toolpath(&session)
        .moves
        .iter()
        .filter(|m| m.move_type != MoveType::Rapid && (m.target.z - tab_top).abs() < 1e-6)
        .map(|m| m.target.x)
        .collect();
    // Two tabs, two lift moves each, on each lobe.
    let left = lifts.iter().filter(|x| **x < 42.5).count();
    let right = lifts.len() - left;
    assert!(
        left >= 4 && right >= 4,
        "{left} lift moves on the left lobe, {right} on the right lobe"
    );
}
