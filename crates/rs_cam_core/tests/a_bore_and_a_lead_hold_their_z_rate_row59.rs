//! Rows 59 and 58 (cut safety review 2026-12-23, `brief_59_58.md`): the helix
//! of a Bore and the moves of a lead arc go down no faster than the tool may
//! plunge.
//!
//! - Row 59: a Bore cuts each hole with one pitch. A narrow hole has a small
//!   helix, so its slope is steep, and the ramp feed is for the slope of the
//!   entry dressup. Before the repair the narrow hole of this fixture went
//!   down at over two times the plunge rate.
//! - Row 58: the lift over the model can put a point of a lead high over the
//!   next one. The lead went down from there at its own feed.
//!
//! The limit of the Bore is the entry law of row 55: the plunge rate, or the Z
//! rate of the ramp feed on the smaller of the planned and the stated slope. A
//! lead has no stated slope, so its limit is the plunge rate.
//!
//! - Bore, claim 1: no helix goes down over the limit, in the toolpath and in
//!   the exported program.
//! - Bore, claim 2: a hole that is not steeper than the limit keeps the full
//!   ramp feed.
//! - Bore, claim 3: claim 1 stays true after the feed optimiser, and after the
//!   feed modulation in the full mode. Each can raise the feed of a cut.
//! - Lead, claim 1: no lead move goes down over the plunge rate.
//! - Lead, claim 2: a lead move under the limit keeps the feed of its lead.
//! - Lead, claim 3: a held lead move has a `feed_cap` that is its feed.
//!
//! Red proof (each one run, red, restored): the Bore with no limit; the
//! lead-out with no limit; the lead-in with no limit; no `feed_cap`; a Bore cap
//! on the held moves only (the middle hole); no `entry_ramp_feed` in the context.

#![expect(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "test code: an expect is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{
    TestHole, drawing_items, mesh_model, polygon_model, single_op_session_with, stock_over,
    stock_under,
};
use common::tools::{ball_tool_config, endmill_tool_config};

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::LeadParams;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::{BoreConfig, ScallopConfig};
use rs_cam_core::feeds::entry_rule::EntryAngle;
use rs_cam_core::session::{
    Command, FeedModulationSwitch, FeedStage, ProjectSession, SetFeedModulationArgs,
    SetMachineKinematicsArgs, SimulationOptions, SimulationResolution,
};
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType};

/// The rounding of a rate that the test makes from points.
const NOISE: f64 = 1e-6;

// ── Row 59: the Bore ────────────────────────────────────────────────────

const TOOL_D: f64 = 6.0;
const DEPTH: f64 = 6.0;
const PITCH: f64 = 2.0;
const BORE_FEED: f64 = 1500.0;
const BORE_PLUNGE: f64 = 300.0;
const BORE_RAMP: f64 = 1000.0;
/// A stated slope whose Z rate at the ramp feed is over the plunge rate.
const STEEP_ANGLE_DEG: f64 = 25.0;
/// The holes: the X of the centre, the diameter. The narrow hole (1.1 D) is
/// too steep for the ramp feed. The middle hole (8 mm) holds the plunge rate at
/// the ramp feed and not at the cut feed, so it needs its `feed_cap`. The wide
/// hole (2 D) is flat.
const NARROW: (f64, f64) = (-14.0, 1.1 * TOOL_D);
const MIDDLE: (f64, f64) = (0.0, 8.0);
const WIDE: (f64, f64) = (14.0, 2.0 * TOOL_D);
/// The dressups join up to three steps of 10 degrees of the narrow helix into
/// one chord. The chord is shorter than the three steps, and it keeps their
/// feed, so its Z rate is higher by up to `sin(5) / (sin(15) / 3)`, in degrees.
/// The path of a chord is in the tolerance of the join, so the test accepts it.
fn chord_join() -> f64 {
    3.0 * 5.0_f64.to_radians().sin() / 15.0_f64.to_radians().sin()
}

fn bore_session(ramp_angle: EntryAngle, optimise: bool) -> ProjectSession {
    let holes = [NARROW, MIDDLE, WIDE].map(|(x, diameter)| TestHole {
        x,
        y: 0.0,
        layer: "HOLES".to_owned(),
        diameter: Some(diameter),
    });
    let mut model = polygon_model(Vec::new(), "row59_holes");
    model.items = Arc::new(drawing_items(Vec::new(), &holes));
    let op = OperationConfig::Bore(BoreConfig {
        floor: Floor::top(DEPTH),
        pitch: PITCH,
        feed_rate: Some(BORE_FEED),
        plunge_rate: Some(BORE_PLUNGE),
        ramp_feed_rate: Some(BORE_RAMP),
        ..BoreConfig::default()
    });
    let mut session = single_op_session_with(
        stock_under(30.0, 10.0),
        endmill_tool_config(TOOL_D),
        model,
        "bore",
        op,
        |tc| {
            tc.dressups.arc_fitting = None;
            tc.dressups.ramp_angle = ramp_angle;
            tc.dressups.feed_optimization = optimise;
        },
    );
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
    session
}

/// One helix down: its drop, its length and its time (min), the highest Z rate
/// of a move, the lowest and the highest feed.
#[derive(Debug, Default)]
struct Helix {
    drop: f64,
    length: f64,
    minutes: f64,
    peak: f64,
    feeds: Option<(f64, f64)>,
}

impl Helix {
    fn add(&mut self, from: [f64; 3], to: [f64; 3], feed: f64) {
        let [dx, dy, dz] = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let length = (dx * dx + dy * dy + dz * dz).sqrt();
        self.drop -= dz;
        self.length += length;
        self.minutes += length / feed;
        self.peak = self.peak.max(-dz / length * feed);
        let (low, high) = self.feeds.unwrap_or((feed, feed));
        self.feeds = Some((low.min(feed), high.max(feed)));
    }

    fn slope_sin(&self) -> f64 {
        self.drop / self.length
    }
}

/// The helix down of the hole at `x`, from `(from, to, feed)` lines. The
/// approach goes straight down, so it is not a part of the helix.
fn helix_at(x: f64, lines: &[([f64; 3], [f64; 3], f64)]) -> Helix {
    let mut helix = Helix::default();
    for &(from, to, feed) in lines {
        let turns = (from[0] - to[0]).hypot(from[1] - to[1]) > 1e-3;
        if turns && to[2] < from[2] - 1e-6 && (to[0] - x).abs() < TOOL_D {
            helix.add(from, to, feed);
        }
    }
    helix
}

/// The fed lines of the toolpath.
fn planned_lines(session: &ProjectSession) -> Vec<([f64; 3], [f64; 3], f64)> {
    let result = session.result_at(0).expect("a result");
    result
        .toolpath()
        .moves
        .windows(2)
        .filter_map(|pair| {
            let [a, b] = pair else { return None };
            let MoveType::Linear { feed_rate } = b.move_type else {
                return None;
            };
            let [p, q] = [a.target, b.target].map(|p| [p.x, p.y, p.z]);
            Some((p, q, feed_rate))
        })
        .collect()
}

/// The fed lines of the exported program: G1 lines with modal X, Y, Z and F.
fn program_lines(session: &ProjectSession) -> Vec<([f64; 3], [f64; 3], f64)> {
    let program = session
        .export_gcode_checked(None)
        .expect("the program exports")
        .gcode;
    let mut at = [0.0_f64; 3];
    let mut feed = 0.0;
    let mut lines = Vec::new();
    for line in program.lines() {
        let mut words = line.split_whitespace();
        let code = words.next().unwrap_or_default();
        assert!(!matches!(code, "G2" | "G3"), "the fixture sets no arc fit");
        if !matches!(code, "G0" | "G1") {
            continue;
        }
        let from = at;
        for word in words {
            let Some((letter, value)) = word.split_at_checked(1) else {
                continue;
            };
            let Ok(value) = value.parse::<f64>() else {
                continue;
            };
            match letter {
                "X" => at[0] = value,
                "Y" => at[1] = value,
                "Z" => at[2] = value,
                "F" => feed = value,
                _ => {}
            }
        }
        if code == "G1" {
            lines.push((from, at, feed));
        }
    }
    lines
}

/// Holds the claims of the Bore for one entry angle of the dressup. `limit` is
/// the highest Z rate (mm/min).
fn check_bore(ramp_angle: EntryAngle, limit: f64) {
    let mut reds = check_stages(ramp_angle, limit, false);
    reds.extend(check_stages(ramp_angle, limit, true));
    assert!(reds.is_empty(), "{reds:#?}");
}

fn check_stages(ramp_angle: EntryAngle, limit: f64, optimise: bool) -> Vec<String> {
    let mut reds = Vec::new();
    let mut session = bore_session(ramp_angle, optimise);
    let cancel = AtomicBool::new(false);
    let _ = session
        .generate_toolpath(0, &cancel)
        .expect("the bore generates");
    let first = if optimise { "optimised" } else { "planned" };
    for stage in [first, "modulated"] {
        if stage == "modulated" {
            let opts = SimulationOptions {
                resolution: SimulationResolution::Fixed(0.25),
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
        let toolpath = planned_lines(&session);
        // The program has its origin at another point of the stock, so the
        // test finds the holes by their distance from the first helix.
        let program = program_lines(&session);
        let first_x = program.first().map(|(_, to, _)| to[0]).expect("a fed line");
        let radius = |(_, d): (f64, f64)| 0.5 * (d - TOOL_D);
        let first_centre = first_x - radius(NARROW);
        for (name, hole) in [("narrow", NARROW), ("middle", MIDDLE), ("wide", WIDE)] {
            let moves = helix_at(hole.0, &toolpath);
            let shipped = helix_at(first_centre + hole.0 - NARROW.0, &program);
            let mean = shipped.drop / shipped.minutes;
            eprintln!(
                "{stage}, {name}: slope {:.1} deg, peak Z rate {:.1}, program Z rate {mean:.1}, \
                 feeds {:?}, limit {limit:.1}",
                moves.slope_sin().asin().to_degrees(),
                moves.peak,
                moves.feeds,
            );
            for helix in [&moves, &shipped] {
                assert!(
                    helix.drop > DEPTH,
                    "non-vacuity: the {name} helix goes from over the top to the floor, \
                     got {helix:?}"
                );
            }
            if moves.peak > limit * chord_join() * (1.0 + NOISE) {
                reds.push(format!(
                    "claim 1, {stage}: the {name} hole goes down at {:.1}, over {limit:.1}",
                    moves.peak
                ));
            }
            if mean > limit * chord_join() * (1.0 + NOISE) {
                reds.push(format!(
                    "claim 1, {stage}, program: the {name} hole goes down at {mean:.1}, over \
                     {limit:.1}"
                ));
            }
            let steep = BORE_RAMP * moves.slope_sin() > limit;
            assert_eq!(
                steep,
                name == "narrow",
                "non-vacuity: only the narrow hole is steeper than the limit at the ramp feed"
            );
            if stage == "planned" && !steep && moves.feeds != Some((BORE_RAMP, BORE_RAMP)) {
                reds.push(format!(
                    "claim 2: the {name} hole lost the ramp feed: {:?}",
                    moves.feeds
                ));
            }
            // One slope, one feed: the arc fit joins only equal feeds.
            if stage == "planned" && moves.feeds.is_none_or(|(low, high)| low < high) {
                reds.push(format!(
                    "the {name} hole has more than one feed: {:?}",
                    moves.feeds
                ));
            }
        }
    }
    reds
}

#[test]
fn a_narrow_bore_goes_down_no_faster_than_the_plunge_rate_row59() {
    // A slope of 10 degrees at the ramp feed is under the plunge rate.
    const ANGLE_DEG: f64 = 10.0;
    assert!(BORE_RAMP * ANGLE_DEG.to_radians().sin() < BORE_PLUNGE);
    check_bore(EntryAngle::Stated(ANGLE_DEG), BORE_PLUNGE);
}

#[test]
fn a_narrow_bore_holds_the_z_rate_of_the_stated_slope_row59() {
    let limit = BORE_RAMP * STEEP_ANGLE_DEG.to_radians().sin();
    assert!(limit > BORE_PLUNGE);
    check_bore(EntryAngle::Stated(STEEP_ANGLE_DEG), limit);
}

// ── Row 58: the leads ───────────────────────────────────────────────────

const LEAD_CUT_FEED: f64 = 2000.0;
const LEAD_PLUNGE: f64 = 100.0;
const LEAD_IN_FEED: f64 = 1500.0;

/// A Scallop over a flat floor with bumps, with lead arcs. A pass gets a lead
/// where it starts and ends level, thus on the floor; the arc then goes over a
/// bump. The lead-out has no stated feed, so it goes at the cut feed.
fn lead_session() -> ProjectSession {
    let bumps = height_field(12.0, 0.25, |x, y| {
        3.0 + 2.0 * (x.sin() * y.cos() - 0.4).max(0.0)
    });
    let op = OperationConfig::Scallop(ScallopConfig {
        feed_rate: Some(LEAD_CUT_FEED),
        plunge_rate: Some(LEAD_PLUNGE),
        continuous: false,
        iso_field: true,
        intra_pass_hookup_mm: 0.0,
        ..ScallopConfig::default()
    });
    single_op_session_with(
        stock_over(12.0, 6.0),
        ball_tool_config(3.0),
        mesh_model(bumps, "bumps"),
        "leads",
        op,
        |tc| {
            tc.dressups.arc_fitting = None;
            tc.dressups.lead_in_out = Some(LeadParams {
                radius: 2.0,
                in_feed_rate: Some(LEAD_IN_FEED),
                out_feed_rate: None,
            });
        },
    )
}

#[test]
fn a_lifted_lead_goes_down_no_faster_than_the_plunge_rate_row58() {
    let mut session = lead_session();
    let cancel = AtomicBool::new(false);
    let _ = session
        .generate_toolpath(0, &cancel)
        .expect("the scallop generates");
    let moves: &[Move] = &session.result_at(0).expect("a result").toolpath().moves;
    let mut reds = Vec::new();
    for (intent, lead_feed) in [
        (MoveIntent::LeadIn, LEAD_IN_FEED),
        (MoveIntent::LeadOut, LEAD_CUT_FEED),
    ] {
        let (mut total, mut steep, mut fast, mut slow, mut uncapped) = (0, 0, 0, 0, 0);
        let mut peak = 0.0_f64;
        for pair in moves.windows(2) {
            let [a, b] = pair else { continue };
            let MoveType::Linear { feed_rate } = b.move_type else {
                continue;
            };
            let length = (b.target - a.target).norm();
            if b.intent != intent || length < 1e-9 {
                continue;
            }
            total += 1;
            let drop = (a.target.z - b.target.z) / length;
            peak = peak.max(drop * feed_rate);
            if drop * feed_rate > LEAD_PLUNGE * (1.0 + NOISE) {
                fast += 1;
            }
            if drop * lead_feed > LEAD_PLUNGE * (1.0 + NOISE) {
                steep += 1;
                if b.feed_cap != Some(feed_rate) {
                    uncapped += 1;
                }
            } else if drop * lead_feed < LEAD_PLUNGE * (1.0 - NOISE)
                && feed_rate.total_cmp(&lead_feed).is_ne()
            {
                slow += 1;
            }
        }
        eprintln!(
            "{intent:?}: {total} moves, {steep} steeper than the plunge rate at {lead_feed}, \
             {fast} too fast, highest Z rate {peak:.1}"
        );
        assert!(
            steep > 0 && steep < total,
            "non-vacuity: {steep} of {total} {intent:?} moves are steep"
        );
        if fast > 0 {
            reds.push(format!(
                "claim 1: {fast} of {steep} steep {intent:?} moves go down over {LEAD_PLUNGE}; \
                 the highest Z rate is {peak:.1}"
            ));
        }
        if slow > 0 {
            reds.push(format!("claim 2: {slow} {intent:?} moves lost their feed"));
        }
        if uncapped > 0 {
            reds.push(format!(
                "claim 3: {uncapped} held {intent:?} moves have no cap at their feed"
            ));
        }
    }
    assert!(reds.is_empty(), "{reds:#?}");
}
