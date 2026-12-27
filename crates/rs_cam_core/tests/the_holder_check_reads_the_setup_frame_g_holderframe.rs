//! G-HOLDERFRAME (row 45 of
//! `planning/cut_safety_review_2026-12-23/QUEUE.md`): the holder check
//! compares the path of a setup with the model in the frame of that setup.
//!
//! Before row 45 the check compared the path with the raw model mesh. The
//! two are in one frame only in a Top setup at 0 degrees. In each other
//! setup the check walked beside the model: it gave 0 for a real strike and
//! invented strikes on a clean path.
//!
//! The reference here is an independent check. This file moves the path back
//! to the model frame with its own maps ([`to_model`]) and reads no
//! transform of the product. The first test proves the maps: the ball rides
//! on the solid.
//!
//! The GUI door is in
//! `rs_cam_viz/src/controller/holder_clearance_scope_g_holderscope.rs`, the
//! module `the_holder_check_reads_the_setup_frame_g_holderframe`.
//!
//! `cargo test -p rs_cam_core -q --test the_holder_check_reads_the_setup_frame_g_holderframe`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

#[path = "common/holder_strike_project.rs"]
mod holder_strike_project;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use holder_strike_project::{
    LONG_STICKOUT, SHORT_STICKOUT, SOLID, TURNED_STOCK, TURNS, ball, turn, turned_generated,
};
use rs_cam_core::compute::collision_check::{CollisionCheckRequest, run_collision_check};
use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::compute::obstacle::JoinStart;
use rs_cam_core::compute::transform::{FaceUp, ZRotation};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{AdoptResultArgs, Command, ProjectSession};
use rs_cam_core::stock::collision::HolderCollisionCheck;
use rs_cam_core::toolpath::{MoveType, Toolpath};

static NO_CANCEL: AtomicBool = AtomicBool::new(false);

/// The radius of the ball (mm), of the 6 mm ball of the fixture.
const BALL_RADIUS: f64 = 3.0;

/// A point of the setup frame in the model frame. Each arm is written by
/// hand from the turn of the block. The stock corner is the model origin.
fn to_model((face, rotation): (FaceUp, ZRotation), p: P3) -> P3 {
    let [w, d, h] = TURNED_STOCK;
    match (face, rotation) {
        (FaceUp::Top, ZRotation::Deg0) => p,
        (FaceUp::Top, ZRotation::Deg90) => P3::new(p.y, d - p.x, p.z),
        (FaceUp::Top, ZRotation::Deg180) => P3::new(w - p.x, d - p.y, p.z),
        (FaceUp::Top, ZRotation::Deg270) => P3::new(w - p.y, p.x, p.z),
        (FaceUp::Bottom, ZRotation::Deg0) => P3::new(p.x, d - p.y, h - p.z),
        (FaceUp::Left, ZRotation::Deg0) => P3::new(w - p.z, p.y, p.x),
        other => panic!("no turn of the fixture: {other:?}"),
    }
}

/// The kernel holds the tool upright. This proper rotation of the MODEL
/// frame stands the tool of a `face` setup up. The reference applies it to
/// the raw mesh and to the moved path alike, so their relation stays.
fn stand_up(face: FaceUp, p: P3) -> P3 {
    match face {
        FaceUp::Top => p,
        FaceUp::Bottom => P3::new(-p.x, p.y, -p.z),
        FaceUp::Left => P3::new(p.z, p.y, -p.x),
        other @ (FaceUp::Front | FaceUp::Back | FaceUp::Right) => {
            panic!("no turn of the fixture: {other:?}")
        }
    }
}

/// `path` with each target moved. The fixture has no arc.
fn moved(path: &Toolpath, map: impl Fn(P3) -> P3) -> Toolpath {
    let mut out = path.clone();
    for mv in &mut out.moves {
        assert!(
            matches!(mv.move_type, MoveType::Linear { .. } | MoveType::Rapid),
            "a line keeps its shape under a turn"
        );
        mv.target = map(mv.target);
    }
    out
}

fn raw_mesh(session: &ProjectSession) -> &TriangleMesh {
    session
        .models()
        .first()
        .and_then(|model| model.mesh.as_deref())
        .expect("the model has a mesh")
}

/// The kernel on `path` and `mesh`, with no obstacle and no stock box.
fn kernel(path: &Toolpath, mesh: &TriangleMesh, stickout_mm: f64) -> usize {
    let request = CollisionCheckRequest {
        toolpath: path,
        tool: build_cutter(&ball(stickout_mm)).expect("the ball builds"),
        mesh: Some(mesh),
        obstacles: Arc::default(),
        join: JoinStart::Unknown,
        index: None,
        head: Default::default(),
        stock: None,
    };
    run_collision_check(&request, &NO_CANCEL)
        .expect("the check runs")
        .collision_report
        .collisions
        .len()
}

fn path_of(session: &ProjectSession, index: usize) -> &Toolpath {
    session.result_at(index).expect("generated").toolpath()
}

/// The independent count: the path back in the model frame against the raw
/// mesh.
fn reference(session: &ProjectSession, index: usize, stickout_mm: f64) -> usize {
    let turn = TURNS[index];
    let path = moved(path_of(session, index), |p| {
        stand_up(turn.0, to_model(turn, p))
    });
    let raw = raw_mesh(session);
    let mesh = TriangleMesh::from_raw(
        raw.vertices.iter().map(|&p| stand_up(turn.0, p)).collect(),
        raw.triangles.clone(),
    );
    kernel(&path, &mesh, stickout_mm)
}

/// The count of the defect: the path as it is against the raw mesh.
fn unmoved(session: &ProjectSession, index: usize, stickout_mm: f64) -> usize {
    kernel(path_of(session, index), raw_mesh(session), stickout_mm)
}

/// The count of the single check of the core door.
fn door(session: &ProjectSession, index: usize) -> usize {
    session
        .collision_check(index, &NO_CANCEL)
        .expect("the check runs")
        .expect("the op has a mesh")
        .collision_report
        .collisions
        .len()
}

/// The distance from `p` to the solid; 0 inside it.
fn distance(p: P3) -> f64 {
    SOLID
        .iter()
        .map(|(min, max)| {
            [p.x, p.y, p.z]
                .iter()
                .zip(min.iter().zip(max))
                .map(|(v, (lo, hi))| (lo - v).max(v - hi).max(0.0).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The maps of this file are right: in the model frame the ball never cuts
/// into the solid, and it touches the solid on most of the path.
#[test]
fn the_ball_rides_on_the_solid_in_the_model_frame_g_holderframe() {
    let session = turned_generated(SHORT_STICKOUT);
    for (index, turn) in TURNS.into_iter().enumerate() {
        let cuts: Vec<f64> = path_of(&session, index)
            .moves
            .iter()
            .filter(|mv| matches!(mv.move_type, MoveType::Linear { .. }))
            .map(|mv| {
                let tip = mv.target;
                distance(to_model(turn, P3::new(tip.x, tip.y, tip.z + BALL_RADIUS)))
            })
            .collect();
        let nearest = cuts.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(
            nearest > BALL_RADIUS - 0.01,
            "{turn:?}: the ball is {nearest} mm from the solid"
        );
        let touches = cuts.iter().filter(|d| **d < BALL_RADIUS + 0.01).count();
        assert!(
            2 * touches > cuts.len(),
            "{turn:?}: {touches} of {} moves touch",
            cuts.len()
        );
    }
}

/// THE sentry: in each setup the door gives the count of the independent
/// check. In each turned setup the raw mesh gives another count, so the
/// fixture can see the defect. The sweep of a batch surface shares its
/// indices across six setups on one model, and gives the same counts.
#[test]
fn each_setup_gives_the_strikes_of_its_own_frame_g_holderframe() {
    let mut session = turned_generated(SHORT_STICKOUT);
    let expected: Vec<usize> = (0..TURNS.len())
        .map(|index| reference(&session, index, SHORT_STICKOUT))
        .collect();
    let raw: Vec<usize> = (0..TURNS.len())
        .map(|index| unmoved(&session, index, SHORT_STICKOUT))
        .collect();
    for (index, turn) in TURNS.into_iter().enumerate() {
        assert!(expected[index] > 0, "{turn:?} strikes: {expected:?}");
        if index > 0 {
            assert_ne!(
                raw[index], expected[index],
                "{turn:?}: the raw mesh must give another count"
            );
        }
    }

    let single: Vec<usize> = (0..TURNS.len()).map(|i| door(&session, i)).collect();
    assert_eq!(single, expected, "the single check; the raw mesh: {raw:?}");

    let swept: Vec<HolderCollisionCheck> = session
        .holder_collision_counts(&NO_CANCEL)
        .into_iter()
        .map(|(_, check)| check)
        .collect();
    let measured: Vec<HolderCollisionCheck> = expected
        .iter()
        .map(|&n| HolderCollisionCheck::Measured(n))
        .collect();
    assert_eq!(swept, measured, "the sweep; the raw mesh: {raw:?}");

    let _ = session
        .run_holder_checks(&NO_CANCEL)
        .expect("the answers fit the session");
    for (tc, want) in session.toolpath_configs().iter().zip(&measured) {
        assert_eq!(
            session.current_holder_check(tc.id).map(|o| o.check()),
            Some(*want),
            "{}",
            tc.name
        );
    }
}

/// The Left view of the solid is 60 mm high, so the 60 mm stick-out is clean
/// there. The raw mesh is 90 mm high and invents strikes on that path.
#[test]
fn a_clean_turned_setup_has_no_invented_strike_g_holderframe() {
    let session = turned_generated(LONG_STICKOUT);
    let left = TURNS
        .iter()
        .position(|turn| turn.0 == FaceUp::Left)
        .expect("the fixture has a Left setup");
    assert_eq!(reference(&session, left, LONG_STICKOUT), 0, "really clean");
    assert!(
        unmoved(&session, left, LONG_STICKOUT) > 0,
        "the raw mesh invents a strike"
    );
    for (index, turn) in TURNS.into_iter().enumerate() {
        assert_eq!(
            door(&session, index),
            reference(&session, index, LONG_STICKOUT),
            "{turn:?}"
        );
    }
}

/// The stamp names the frame. Top at 0 degrees and Top at 180 degrees have
/// one stock box, so the box alone does not see the turn. The turn drops the
/// result; the test puts the SAME path back, so only the frame part moves.
#[test]
fn a_turned_setup_reads_as_not_checked_g_holderframe() {
    let mut session = turned_generated(SHORT_STICKOUT);
    let _ = session
        .run_holder_checks(&NO_CANCEL)
        .expect("the answers fit the session");
    let id = session.toolpath_configs().first().expect("an op").id;
    let result = session.result_at(0).expect("generated").clone();
    let stock_box = session.setup_stock_box_for_toolpath(0);
    assert!(session.current_holder_check(id).is_some(), "checked");

    turn(&mut session, 0, ZRotation::Deg180);
    assert_eq!(session.current_holder_check(id), None, "the path is gone");
    let revision = session.toolpath_revision_at(0);
    let _ = session
        .apply(Command::AdoptResult(AdoptResultArgs {
            index: 0,
            revision,
            result: Box::new(result),
        }))
        .expect("the session takes the path");
    let turned_box = session.setup_stock_box_for_toolpath(0);
    assert_eq!(turned_box.min, stock_box.min);
    assert_eq!(turned_box.max, stock_box.max);
    assert_eq!(
        session.current_holder_check(id),
        None,
        "the check is of another frame"
    );
}
