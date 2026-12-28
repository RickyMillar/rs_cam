//! Row 55 (cut safety review 2026-12-23, `brief_55.md`): in a 3D Rough, no ramp
//! or helix entry goes down faster than the slope for which the op made its
//! ramp feed.
//!
//! Two kinds of entry move are steeper than that slope:
//!
//! - The model lifts some samples of an entry over high ground, and the next
//!   move goes back down to the planned line. On the rivmap100 job such moves
//!   went down at up to 1944 mm/min, with a plunge rate of 500. Fixture
//!   `hills`: a small surface of hills, and one level that is deep enough for
//!   the ramps to touch the hills.
//! - Where there is little room, Geodesic Adaptive makes a bore that keeps the
//!   stated pitch on a smaller radius. On the same job the bores were up to
//!   45.9 degrees steep. Fixture `slot`: entries near the wall of a slot.
//!
//! The tool has a diameter of 6 mm. The feeds are those of the rivmap100 rough.
//!
//! The hills have no helix: there each steep move of a helix is near vertical,
//! and `EntryFeedRule` holds it at the plunge rate without the row 55 rule.
//! `dressup/tests.rs` holds the claims for each emitter
//! (`an_entry_move_steeper_than_its_plan_holds_the_z_rate_row55`).
//!
//! - Claim 1: no entry move has a Z rate over the limit. The limit is the plunge
//!   rate or the Z rate of the stated slope at the ramp feed. Here the plunge
//!   rate is the higher one.
//! - Claim 2: a move that holds the limit at the ramp feed keeps the ramp feed.
//! - Claim 3: claim 1 stays true after the feed modulation in the full mode,
//!   which can raise the feed of an entry.

#![expect(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "test code: an expect is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{mesh_model, single_op_session_with, stock_over};
use common::tools::endmill_tool_config;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy,
};
use rs_cam_core::feeds::entry_rule::EntryAngle;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    Command, FeedModulationSwitch, FeedStage, ProjectSession, SetFeedModulationArgs,
    SetMachineKinematicsArgs, SimulationOptions, SimulationResolution,
};
use rs_cam_core::toolpath::{MoveIntent, MoveType};

const DIAMETER: f64 = 6.0;
const HALF: f64 = 20.0;
const TOP: f64 = 12.0;
// The feeds and the entry of the rivmap100 rough
// (`planning/cut_safety_review_2026-12-23/brief_55.md`, "Fault").
const PLUNGE: f64 = 500.0;
const RAMP: f64 = 2400.0;
const ANGLE_DEG: f64 = 10.0;
const HELIX_RADIUS_FACTOR: f64 = 0.3;
const HELIX_PITCH: f64 = 2.0;
const SLOT_EXTRA: f64 = 8.0;
const SLOT_HALF_LENGTH: f64 = 12.0;
/// Under the first level (`TOP` less the depth per pass), so that the level
/// cuts the slot.
const SLOT_FLOOR: f64 = 2.0;
/// The rounding of a rate that the test makes from the shipped points.
const NOISE: f64 = 1e-6;

fn hills() -> TriangleMesh {
    height_field(HALF, 0.5, |x, y| {
        4.0 + 3.0 * (x / 5.0).sin() * (y / 6.0).cos() + 0.5 * x.sin() * (y / 1.3).cos()
    })
}

/// A closed slot along Y in a plate. The plate stands as high as the stock.
/// The slot is wider than the tool by `SLOT_EXTRA`, so an entry near its wall
/// has room for only a small bore.
fn slot() -> TriangleMesh {
    height_field(HALF, 0.25, |x, y| {
        if x.abs() < 0.5 * (DIAMETER + SLOT_EXTRA) && y.abs() < SLOT_HALF_LENGTH {
            SLOT_FLOOR
        } else {
            TOP
        }
    })
}

fn rough(mesh: TriangleMesh, entry_style: Adaptive3dEntryStyle) -> ProjectSession {
    let op = OperationConfig::Adaptive3d(Adaptive3dConfig {
        stepover: Some(1.2),
        depth_per_pass: Some(8.0),
        feed_rate: Some(2400.0),
        plunge_rate: Some(PLUNGE),
        ramp_feed_rate: Some(RAMP),
        ramp_angle_deg: EntryAngle::Stated(ANGLE_DEG),
        tolerance: 0.1,
        clearing_strategy: ClearingStrategy::GeodesicAdaptive,
        entry_style,
        helix_radius_factor: HELIX_RADIUS_FACTOR,
        helix_pitch: HELIX_PITCH,
        ..Adaptive3dConfig::default()
    });
    single_op_session_with(
        stock_over(HALF, TOP),
        endmill_tool_config(DIAMETER),
        mesh_model(mesh, "part"),
        "rough",
        op,
        |tc| tc.dressups.arc_fitting = None,
    )
}

/// The entry moves of the result: (drop per mm of travel, feed).
fn entry_moves(session: &ProjectSession) -> Vec<(f64, f64)> {
    let result = session.result_at(0).expect("a result");
    result
        .toolpath()
        .moves
        .windows(2)
        .filter_map(|pair| {
            let [a, b] = pair else { return None };
            if !matches!(b.intent, MoveIntent::EntryRamp | MoveIntent::EntryHelix) {
                return None;
            }
            let MoveType::Linear { feed_rate } = b.move_type else {
                unreachable!("the fixture sets no arc fit")
            };
            let length = (b.target - a.target).norm();
            (length > 1e-9).then(|| ((a.target.z - b.target.z) / length, feed_rate))
        })
        .collect()
}

#[test]
fn a_lifted_ramp_goes_down_no_faster_than_its_slope_row55() {
    check(
        hills(),
        Adaptive3dEntryStyle::Ramp,
        ANGLE_DEG.to_radians().tan(),
    );
}

/// The bore near a wall is steeper than the stated helix over its whole
/// length, so a limit from the planned slope alone does not hold it.
#[test]
fn a_bore_near_a_wall_holds_the_stated_slope_row55() {
    check(
        slot(),
        Adaptive3dEntryStyle::Helix,
        HELIX_PITCH / (std::f64::consts::TAU * HELIX_RADIUS_FACTOR * DIAMETER),
    );
}

fn check(mesh: TriangleMesh, entry_style: Adaptive3dEntryStyle, stated_slope: f64) {
    assert!(
        RAMP * stated_slope.atan().sin() < PLUNGE,
        "the plunge rate is the limit of the entry"
    );
    let mut reds = Vec::new();
    let mut session = rough(mesh, entry_style);
    for command in [
        Command::SetFeedModulation(SetFeedModulationArgs {
            switch: FeedModulationSwitch::Full,
        }),
        Command::SetMachineKinematics(SetMachineKinematicsArgs {
            kinematics: Box::new(
                rs_cam_core::machine::kinematics::MachineKinematics::shapeoko_xxl_stock(),
            ),
        }),
    ] {
        let _ = session.apply(command).expect("the setting applies");
    }
    let cancel = AtomicBool::new(false);
    let _ = session
        .generate_toolpath(0, &cancel)
        .expect("the rough generates");

    for stage in ["planned", "modulated"] {
        if stage == "modulated" {
            let opts = SimulationOptions {
                resolution: SimulationResolution::Fixed(0.5),
                adaptive_feed_modulation: true,
                ..SimulationOptions::default()
            };
            let _ = session
                .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
                .expect("the simulation runs");
            assert!(
                matches!(
                    session.feed_stage(0),
                    Some(FeedStage::ModulatedCurrent { .. })
                ),
                "non-vacuity: the modulation wrote the feeds"
            );
        }
        let moves = entry_moves(&session);
        let steep = moves
            .iter()
            .filter(|(drop, _)| RAMP * drop > PLUNGE * (1.0 + NOISE))
            .count();
        let fast: Vec<f64> = moves
            .iter()
            .map(|(drop, feed)| drop * feed)
            .filter(|z_rate| *z_rate > PLUNGE * (1.0 + NOISE))
            .collect();
        let peak = moves.iter().map(|(d, f)| d * f).fold(0.0, f64::max);
        eprintln!(
            "{stage}: {} entry moves, {steep} steeper than the limit at the ramp feed; \
             {} too fast, highest Z rate {peak:.0}",
            moves.len(),
            fast.len()
        );
        if steep == 0 || steep == moves.len() {
            reds.push(format!(
                "non-vacuity: {steep} of {} entry moves are steep",
                moves.len()
            ));
        }
        if !fast.is_empty() {
            reds.push(format!(
                "claim 1, {stage}: {} of {steep} steep entry moves go down over \
                 {PLUNGE}; the highest Z rate is {peak:.0}",
                fast.len()
            ));
        }
        if stage == "planned" {
            let slow = moves
                .iter()
                .filter(|(drop, feed)| {
                    RAMP * drop < PLUNGE * (1.0 - NOISE) && feed.total_cmp(&RAMP).is_ne()
                })
                .count();
            if slow > 0 {
                reds.push(format!(
                    "claim 2: {slow} entry moves hold the limit but lost the ramp feed"
                ));
            }
        }
    }
    assert!(reds.is_empty(), "{reds:#?}");
}
