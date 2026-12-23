//! G-ZIGZAGSLOT (repair 3g of `planning/cut_safety_review_2026-12-23/`): a
//! raster cuts each slot part of its rows at the unlifted feed
//! (`dressup::slot_rows`, stage `session/compute/slot_rows.rs`).
//!
//! The op feed holds the chip-thinning lift of the stepover. A place on a
//! row with no earlier row beside it has a full cut, so the lift is not
//! true there. The first row is such a place. A reorder of the rows, an
//! angled boundary, an island and a lobe make more of them.
//!
//! The replay ([`Wood`]) reads the emitted G-code of a new op with its
//! default dressups. It does not read the rows of the generator.
//!
//! 1. no slot part runs above the unlifted feed, for each shape and
//!    stepover, for an angled raster and for a Face with three offsets;
//! 2. the pieces of a split row lie on the row, in its direction, and none
//!    of them prints as a point;
//! 3. each slot piece has wood that is wider than the stepover, so no
//!    other row pays for the rule;
//! 4. the stage reads each level cut as a row. It does nothing, with no
//!    message, at a cut that is not a row;
//! 5. the stage only lowers feeds: no piece of a split row runs above the
//!    op feed, which is the feed of the whole row before the stage.
//!
//! The rows, the block and the moves are in the frame of the setup. Each
//! claim holds on a setup with a 90 degree rotation, and on the bottom face,
//! with a stock origin that is not 0 ([`Place`]).
//!
//! Red: no stage (1); a cap on the first row of each level only (1); the
//! op feed in place of the unlifted feed (1); no `feed_cap` (1: the feed
//! optimisation puts the op feed back); the slot parts from the order of the
//! generator, before the dressups (1: the island and the lobes); an angle
//! or a block in the frame of the drawing (4, 1: the turned setups); no cap
//! on the other pieces of a split row (5: the feed optimisation lifts a
//! piece that the entry ramp cut before).
//!
//! ```text
//! cargo test -p rs_cam_core --test a_raster_feeds_its_slot_line_unlifted_g_zigzagslot
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::f64::consts::TAU;

use common::session::{generate, polygon_model, single_op_session};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::fixture_values::fixture_op;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::transform::{FaceUp, ZRotation};
use rs_cam_core::geo::{P2, P3, V3};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{Command, SetSetupFaceArgs, SetSetupRotationArgs};
use rs_cam_core::toolpath::{Move, MoveType};

/// The tool radius (mm).
const R: f64 = 3.0;
/// The block (mm): `0..W`, `0..D`, `-H..0` from its own top corner.
const W: f64 = 70.0;
const D: f64 = 50.0;
const H: f64 = 24.0;
const DPP: f64 = 3.0;
/// The two stepovers of the review: 0.1 D and 0.25 D.
const STEPOVERS: [f64; 2] = [0.2 * R, 0.5 * R];
/// The longest step (mm) of the replay along a move. Wood nearer to the
/// tool axis than this is a slot.
const STEP: f64 = 0.25;
/// The cell of the replay (mm). A step below the cell can find no new cell in
/// front of the tool, so the cell is the shortest step of a piece that is
/// longer than [`STEP`].
const CELL: f64 = STEP / 2.0;
/// The replay holds this much air (mm) beside the block.
const AIR: f64 = 8.0;
const EPS: f64 = 1e-6;
/// The post prints a feed as a whole mm/min.
const FEED_PRINT: f64 = 0.5 + EPS;

/// The shortest piece (mm) that two printed points can hold: two steps of
/// the three decimals of the writer.
const SHORTEST_PIECE: f64 = 0.002;

/// The setup of the op, and the stock origin in the drawing (mm).
#[derive(Clone, Copy, Debug)]
struct Place {
    face_up: FaceUp,
    z_rotation: ZRotation,
    origin: [f64; 3],
}

impl Place {
    /// The drawing frame is the frame of the block.
    const PLAIN: Self = Self {
        face_up: FaceUp::Top,
        z_rotation: ZRotation::Deg0,
        origin: [0.0, 0.0, -H],
    };

    const fn new(face_up: FaceUp, z_rotation: ZRotation) -> Self {
        Self {
            face_up,
            z_rotation,
            origin: [-20.0, -25.0, -7.0],
        }
    }

    /// The top face with no rotation keeps the frame of the drawing.
    fn is_drawing_frame(self) -> bool {
        self.face_up == FaceUp::Top && self.z_rotation == ZRotation::Deg0
    }

    /// The block across X and Y in the setup.
    fn block(self) -> (f64, f64) {
        match self.z_rotation {
            ZRotation::Deg0 | ZRotation::Deg180 => (W, D),
            ZRotation::Deg90 | ZRotation::Deg270 => (D, W),
        }
    }

    /// From a generated move to the G-code zero: the low corner of the
    /// block, at its top. A turned setup has its zero at the low corner
    /// of the block already, at the bottom.
    fn to_program(self) -> V3 {
        if self.is_drawing_frame() {
            let [x, y, z] = self.origin;
            V3::new(-x, -y, -(z + H))
        } else {
            V3::new(0.0, 0.0, -H)
        }
    }
}

/// Garr's lift at the width `ae` on the tool.
fn garr_lift(ae: f64) -> f64 {
    1.0 / (1.0 - (1.0 - ae.min(R) / R).powi(2)).sqrt()
}

/// One fed move.
#[derive(Clone, Copy)]
struct Cut {
    a: P3,
    b: P3,
    feed: f64,
}

impl Cut {
    fn length(&self) -> f64 {
        (self.b.x - self.a.x).hypot(self.b.y - self.a.y)
    }

    fn is_level(&self) -> bool {
        (self.a.z - self.b.z).abs() < EPS && self.length() > EPS
    }
}

/// One step of the replay along a level move.
struct Step {
    cut: usize,
    length: f64,
    /// The distance (mm) from the tool axis to the nearest wood on the
    /// front half of the tool, read at cell centres. Never below the true
    /// one by more than half a cell. `None`: no wood.
    nearest: Option<f64>,
}

/// The height grid of the replay.
struct Wood {
    nx: usize,
    ny: usize,
    top: Vec<f64>,
}

impl Wood {
    fn new((w, d): (f64, f64)) -> Self {
        let count = |mm: f64| ((mm + 2.0 * AIR) / CELL).round() as usize;
        let (nx, ny) = (count(w), count(d));
        let mut top = vec![f64::NEG_INFINITY; nx * ny];
        for (i, top) in top.iter_mut().enumerate() {
            let (x, y) = (Self::at(i % nx), Self::at(i / nx));
            if x > 0.0 && x < w && y > 0.0 && y < d {
                *top = 0.0;
            }
        }
        Self { nx, ny, top }
    }

    /// The place (mm) of the centre of the cell `i`.
    fn at(i: usize) -> f64 {
        (i as f64 + 0.5) * CELL - AIR
    }

    /// Remove the wood under the tool at `p`; the nearest wood on the front
    /// half for the unit direction `dir`.
    fn stamp(&mut self, p: P3, dir: Option<(f64, f64)>) -> Option<f64> {
        let mut nearest: Option<f64> = None;
        let span = |c: f64, n: usize| {
            let lo = ((c - R + AIR) / CELL).floor().max(0.0) as usize;
            let hi = ((c + R + AIR) / CELL).ceil().max(0.0) as usize;
            lo..hi.min(n)
        };
        for j in span(p.y, self.ny) {
            for i in span(p.x, self.nx) {
                let top = &mut self.top[j * self.nx + i];
                if *top <= p.z + EPS {
                    continue;
                }
                let (dx, dy) = (Self::at(i) - p.x, Self::at(j) - p.y);
                if dx.hypot(dy) >= R {
                    continue;
                }
                *top = p.z;
                if let Some((ux, uy)) = dir
                    && dx * ux + dy * uy > 0.0
                {
                    let side = (dy * ux - dx * uy).abs();
                    nearest = Some(nearest.map_or(side, |n| n.min(side)));
                }
            }
        }
        nearest
    }

    /// The steps of the level moves of `cuts` in a block of `(X, Y)` mm.
    /// `entries`: the ramps cut too.
    fn replay(block: (f64, f64), cuts: &[Cut], entries: bool) -> Vec<Step> {
        let mut wood = Self::new(block);
        let mut steps = Vec::new();
        for (cut, c) in cuts.iter().enumerate() {
            if !c.is_level() && !entries {
                continue;
            }
            let run = c.length();
            // The start, the middle and the end of a piece at least.
            let n = (run / STEP - EPS).ceil().max(2.0) as usize;
            let dir = c
                .is_level()
                .then(|| ((c.b.x - c.a.x) / run, (c.b.y - c.a.y) / run));
            for k in 0..=n {
                let nearest = wood.stamp(c.a + (c.b - c.a) * (k as f64 / n as f64), dir);
                // The wood at the start of a piece belongs to the piece.
                if dir.is_some() && (k > 0 || nearest.is_some()) {
                    steps.push(Step {
                        cut,
                        length: if k > 0 { run / n as f64 } else { 0.0 },
                        nearest,
                    });
                }
            }
        }
        steps
    }
}

/// How far (mm) the front of the tool meets the wood past the round end of
/// the row beside it before the axis gets there, for wood that starts one
/// [`STEP`] from the axis. Every row end has this engagement. It is not a slot
/// part.
fn round_end(stepover: f64) -> f64 {
    let half_chord = |y: f64| (R * R - y * y).max(0.0).sqrt();
    half_chord(STEP) - half_chord(STEP + stepover)
}

/// The fed moves of a G-code program.
fn fed_moves(gcode: &str) -> Vec<Cut> {
    let mut cuts = Vec::new();
    let (mut at, mut feed, mut fed) = ([None::<f64>; 3], 0.0, false);
    for line in gcode.lines() {
        let line = line.split(['(', ';']).next().unwrap_or_default().trim();
        let words: Vec<(&str, f64)> = line
            .split_whitespace()
            .filter_map(|w| Some((w.get(..1)?, w.get(1..)?.parse().ok()?)))
            .collect();
        if words.iter().any(|&w| w == ("G", 53.0) || w == ("G", 28.0)) {
            continue;
        }
        let from = at;
        let mut moved = false;
        for &(letter, value) in &words {
            match letter {
                "G" if value == 0.0 => fed = false,
                "G" if value == 1.0 => fed = true,
                "G" if value == 2.0 || value == 3.0 => panic!("a raster has no arc: {line}"),
                "F" => feed = value,
                "X" | "Y" | "Z" => {
                    let axis = usize::from(letter != "X") + usize::from(letter == "Z");
                    at[axis] = Some(value);
                    moved = true;
                }
                _ => {}
            }
        }
        if let ([Some(ax), Some(ay), Some(az)], [Some(bx), Some(by), Some(bz)], true, true) =
            (from, at, fed, moved)
        {
            cuts.push(Cut {
                a: P3::new(ax, ay, az),
                b: P3::new(bx, by, bz),
                feed,
            });
        }
    }
    cuts
}

/// Every claim, for one op on one outline. `outline` is from the low corner
/// of the stock in the drawing.
fn check(what: &str, place: Place, outline: &Polygon2, op: OperationConfig) {
    let rows = op.raster_rows().expect("a raster states its rows");
    let [origin_x, origin_y, origin_z] = place.origin;
    let shift = |ring: &[P2]| -> Vec<P2> {
        let moved = ring.iter().map(|p| P2::new(p.x + origin_x, p.y + origin_y));
        moved.collect()
    };
    let drawing = Polygon2::with_holes(
        shift(&outline.exterior),
        outline.holes.iter().map(|hole| shift(hole)).collect(),
    );
    let stepover = op.stepover().expect("a stated stepover");
    let op_feed = op.feed_rate().expect("a stated feed");
    let slot_feed = op_feed / garr_lift(stepover);
    assert!(slot_feed < 0.9 * op_feed, "non-vacuity: the op has a lift");
    let mut session = single_op_session(
        StockConfig {
            x: W,
            y: D,
            z: Some(H),
            origin_x,
            origin_y,
            origin_z,
            auto_from_model: false,
            ..StockConfig::default()
        },
        endmill_tool_config(2.0 * R),
        polygon_model(vec![drawing], "an outline"),
        "Raster",
        op,
    );
    let dressups = &session.toolpath_configs()[0].dressups;
    assert!(dressups.feed_optimization, "{what}: a default dressup");
    assert!(dressups.optimize_rapid_order, "{what}: a default dressup");
    let _effects = session
        .apply(Command::SetSetupFace(SetSetupFaceArgs {
            setup_index: 0,
            face_up: place.face_up,
        }))
        .expect("the setup takes its face");
    let _effects = session
        .apply(Command::SetSetupRotation(SetSetupRotationArgs {
            setup_index: 0,
            z_rotation: place.z_rotation,
        }))
        .expect("the setup takes its rotation");
    generate(&mut session, 0);
    let gcode = session
        .export_gcode_checked(None)
        .expect("the export runs")
        .gcode;
    let cuts = fed_moves(&gcode);

    // Claim 4.
    let toolpath = session.result_at(0).expect("a result").toolpath();
    let found = rows.count_rows(toolpath);
    assert!(found.level_cuts > 0, "{what}: non-vacuity: no level cut");
    assert_eq!(
        found.rows, found.level_cuts,
        "{what}: the stage reads {} of {} level cuts as rows",
        found.rows, found.level_cuts
    );

    // Claim 1. A run of slot steps above the slot feed, over the pieces of
    // one row.
    let allowed = round_end(stepover) + STEP;
    let (mut slot, mut run, mut too_fast) = (0.0, 0.0, Vec::new());
    let mut last: Option<usize> = None;
    let steps = Wood::replay(place.block(), &cuts, true);
    for (i, step) in steps.iter().enumerate() {
        let cut = &cuts[step.cut];
        if last.is_some_and(|l| l != step.cut && (cuts[l].b - cut.a).norm() > EPS) {
            run = 0.0;
        }
        last = Some(step.cut);
        let is_slot = step.nearest.is_some_and(|y| y <= STEP);
        slot += if is_slot { step.length } else { 0.0 };
        run = if is_slot && cut.feed > slot_feed + FEED_PRINT {
            run + step.length
        } else {
            0.0
        };
        let ends = steps
            .get(i + 1)
            .is_none_or(|next| next.nearest.is_none_or(|y| y > STEP) || next.cut != step.cut);
        if run > allowed && ends {
            too_fast.push(format!(
                "{run:.2} mm of {:?} to {:?} at F{:.0}",
                cut.a, cut.b, cut.feed
            ));
        }
    }
    assert!(slot > 2.0 * R, "{what}: non-vacuity: {slot} mm of slot");
    assert!(
        too_fast.is_empty(),
        "{what}: {} slot parts are above F{slot_feed:.0}:\n{}",
        too_fast.len(),
        too_fast.join("\n")
    );

    // Claims 2 and 5. Only a split row has two level cuts end to end.
    for pair in cuts.windows(2) {
        let [p, q] = pair else { continue };
        if p.is_level() && q.is_level() && (p.b - q.a).norm() < EPS {
            let (u, v) = (p.b - p.a, q.b - q.a);
            // Each printed end is at most half a print step off the row.
            let off = u.cross(&v).norm() / u.norm().max(v.norm());
            assert!(u.dot(&v) > 0.0 && off < 2e-3, "{what}: a bent row: {off}");
            let feed = p.feed.max(q.feed);
            assert!(
                feed <= op_feed + FEED_PRINT,
                "{what}: a piece of a split row at {:?} runs at F{feed:.0}, above F{op_feed:.0}",
                p.b
            );
        }
    }

    // Claims 3 and 5, on the moves, which hold the cap. A slot piece has a
    // cap below the op feed. The ramps cut nothing here:
    // the rule does not know them, and it stays on the safe side.
    let moves: &[Move] = &toolpath.moves;
    let to_program = place.to_program();
    let fed: Vec<(Cut, Option<f64>)> = moves
        .windows(2)
        .filter_map(|m| {
            let MoveType::Linear { feed_rate } = m[1].move_type else {
                return None;
            };
            let cut = Cut {
                a: m[0].target + to_program,
                b: m[1].target + to_program,
                feed: feed_rate,
            };
            Some((cut, m[1].feed_cap))
        })
        .collect();
    for pair in fed.windows(2) {
        let [(p, p_cap), (q, q_cap)] = pair else {
            continue;
        };
        let split = p_cap.is_some() || q_cap.is_some();
        if split && p.is_level() && (p.b - q.a).norm() < EPS {
            let shortest = p.length().min((q.b - q.a).norm());
            assert!(
                shortest > SHORTEST_PIECE - EPS,
                "{what}: a piece of a row prints as a point: {shortest} mm"
            );
        }
    }
    let plain: Vec<Cut> = fed.iter().map(|(cut, _)| *cut).collect();
    let mut wide = vec![0.0; fed.len()];
    for step in Wood::replay(place.block(), &plain, false) {
        if step.nearest.is_some_and(|y| y < R - stepover - EPS) {
            wide[step.cut] += step.length;
        }
    }
    for ((cut, cap), wide) in fed.iter().zip(wide) {
        let Some(cap) = *cap else { continue };
        assert!(cut.is_level(), "{what}: a cap on an entry");
        assert!(
            cut.feed <= cap && cap <= op_feed,
            "{what}: a piece at F{:.0} with the cap {cap}",
            cut.feed
        );
        let is_slot = cap < op_feed - EPS;
        // The front of the tool is one radius before its axis.
        assert!(
            !is_slot || cut.length() - wide <= R + allowed,
            "{what}: {:?} to {:?} is a slot piece and {wide} mm of it is wide",
            cut.a,
            cut.b
        );
    }
}

fn outline(points: &[(f64, f64)]) -> Polygon2 {
    Polygon2::new(points.iter().map(|&(x, y)| P2::new(x, y)).collect())
}

fn square() -> Polygon2 {
    Polygon2::rectangle(10.0, 5.0, 60.0, 45.0)
}

/// Two lobes on one bridge: the rows of a lobe have a gap between them.
fn lobes() -> Polygon2 {
    outline(&[
        (10.0, 5.0),
        (28.0, 5.0),
        (28.0, 30.0),
        (40.0, 30.0),
        (40.0, 14.0),
        (60.0, 14.0),
        (60.0, 45.0),
        (10.0, 45.0),
    ])
}

/// The rows of an island are longer than the rows beside it.
fn square_with_an_island() -> Polygon2 {
    Polygon2::with_holes(
        square().exterior,
        vec![vec![
            P2::new(30.0, 18.0),
            P2::new(30.0, 30.0),
            P2::new(42.0, 30.0),
            P2::new(42.0, 18.0),
        ]],
    )
}

fn zigzag(stepover: f64, angle: f64) -> OperationConfig {
    let mut op = fixture_op(OperationType::Zigzag);
    let OperationConfig::Zigzag(cfg) = &mut op else {
        panic!("the fixture is a Zigzag");
    };
    cfg.stepover = Some(stepover);
    cfg.angle = angle;
    cfg.depth_per_pass = Some(DPP);
    cfg.floor = Floor::StockTop { depth: 2.0 * DPP };
    op
}

#[test]
fn a_zigzag_cuts_each_slot_part_at_the_unlifted_feed_g_zigzagslot() {
    let circle: Vec<(f64, f64)> = (0..120)
        .map(|i| {
            let (sin, cos) = (TAU * f64::from(i) / 120.0).sin_cos();
            (35.0 + 20.0 * cos, 25.0 + 20.0 * sin)
        })
        .collect();
    let shapes = [
        ("square", square()),
        ("circle", outline(&circle)),
        (
            "triangle",
            outline(&[(10.0, 5.0), (60.0, 5.0), (35.0, 45.0)]),
        ),
        ("island", square_with_an_island()),
        ("lobes", lobes()),
    ];
    for stepover in STEPOVERS {
        for (name, shape) in &shapes {
            check(
                &format!("{name}, stepover {stepover}"),
                Place::PLAIN,
                shape,
                zigzag(stepover, 0.0),
            );
        }
    }
}

#[test]
fn an_angled_zigzag_cuts_each_slot_part_at_the_unlifted_feed_g_zigzagslot() {
    for stepover in STEPOVERS {
        check(
            &format!("lobes at 30 degrees, stepover {stepover}"),
            Place::PLAIN,
            &lobes(),
            zigzag(stepover, 30.0),
        );
    }
}

fn face(stepover: f64, offset: f64) -> OperationConfig {
    let mut op = fixture_op(OperationType::Face);
    let OperationConfig::Face(cfg) = &mut op else {
        panic!("the fixture is a Face");
    };
    cfg.stepover = Some(stepover);
    cfg.stock_offset = Some(offset);
    cfg.depth = 1.0;
    cfg.depth_per_pass = Some(0.5);
    op
}

/// The first row of a Face is `R - offset` inside the block edge. It cuts
/// `2 R - offset` of wood, a full cut up to the offset `R`.
#[test]
fn a_face_cuts_its_first_row_by_its_width_g_zigzagslot() {
    for stepover in STEPOVERS {
        for offset in [0.0, 0.5 * R, R] {
            check(
                &format!("face, offset {offset}, stepover {stepover}"),
                Place::PLAIN,
                &square(),
                face(stepover, offset),
            );
        }
    }
}

/// The declared angle, the block and the moves have one
/// frame. The angle of 30 degrees is no symmetry of the lobes, and the Face
/// reads the block edge for its width.
#[test]
fn a_turned_setup_cuts_each_slot_part_at_the_unlifted_feed_g_zigzagslot() {
    let places = [
        ("the stock origin", FaceUp::Top, ZRotation::Deg0),
        ("a 90 degree rotation", FaceUp::Top, ZRotation::Deg90),
        ("the bottom face", FaceUp::Bottom, ZRotation::Deg0),
        ("both", FaceUp::Bottom, ZRotation::Deg90),
    ];
    for (name, face_up, z_rotation) in places {
        let place = Place::new(face_up, z_rotation);
        for stepover in STEPOVERS {
            for (shape, op) in [
                ("lobes at 30 degrees", zigzag(stepover, 30.0)),
                ("face", face(stepover, 0.5 * R)),
            ] {
                let what = format!("{name}: {shape}, stepover {stepover}");
                check(&what, place, &lobes(), op);
            }
        }
    }
}
