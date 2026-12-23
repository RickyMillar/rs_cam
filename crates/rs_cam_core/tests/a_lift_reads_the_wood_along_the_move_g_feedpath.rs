//! G-FEEDPATH (repair 3c of `planning/cut_safety_review_2026-12-23/`): the
//! feed optimisation (`dressup::feedopt`) reads the wood that the front half
//! of the tool meets ALONG a move, not the wood at the end of the move.
//!
//! The law. A tooth at the angle `a` from the feed direction cuts a chip of
//! `fz cos(a)`. The foremost wood gives the peak chip `fz F`, with `F` the
//! largest `cos(a)` over the wood on the front half of the tool. So the feed
//! that keeps the peak chip at `fz` is at most `nominal / F`. A feed above
//! that value is a chip above the stated chip.
//!
//! Before the repair the pass read the wood at the target only, and it cut
//! its stock at the target only. A slot that ends in a hole left the pass at
//! the feed ceiling through full-width wood.
//!
//! Each case prepares a block with cuts of its own, then asserts the feed of
//! ONE named move against the law. The test computes `F` from the geometry
//! of the case, not from the code of the pass. The change of feed per mm is
//! set so high that the smoothing holds no move.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::dressup::feedopt::{FeedOptParams, optimize_feed_rates};
use rs_cam_core::feeds::ToolGeometryHint;
use rs_cam_core::feeds::engagement::EngagedDiameter;
use rs_cam_core::feeds::geometry::{RadialThinning, UnliftedFeed};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{MoveIntent, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

const NOMINAL: f64 = 1500.0;
const CEILING: f64 = 4000.0;
/// The tool radius (mm).
const R: f64 = 3.0;
/// The block: `0..SIDE` in X and Y, its top at Z 0. The cuts run at `CUT_Z`.
const SIDE: f64 = 60.0;
const CUT_Z: f64 = -3.0;
const SAFE_Z: f64 = 5.0;
/// The most that the grid of the pass may widen a cut (mm): `sqrt(2)` cells
/// of `D / 24`. It bounds the feed from below: a coarse grid with a margin
/// loses feed here.
const WIDEST_ERROR: f64 = std::f64::consts::SQRT_2 * 2.0 * R / 24.0;

/// The law at the wood that starts `y` mm beside the path: `nominal / F`.
fn law(y: f64) -> f64 {
    let f = (1.0 - (y / R).powi(2)).sqrt();
    (NOMINAL / f).min(CEILING)
}

/// A toolpath of straight cuts and hops at the cut depth.
struct Path(Toolpath);

impl Path {
    fn new() -> Self {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, SAFE_Z));
        Self(tp)
    }

    /// A hop to `(x, y)` and a plunge.
    fn at(mut self, x: f64, y: f64) -> Self {
        let here = self.0.moves.last().expect("a move").target;
        self.0.rapid_to(P3::new(here.x, here.y, SAFE_Z));
        self.0.rapid_to(P3::new(x, y, SAFE_Z));
        self.0
            .feed_to_with_intent(P3::new(x, y, CUT_Z), NOMINAL, MoveIntent::EntryPlunge);
        self
    }

    fn cut(mut self, x: f64, y: f64) -> Self {
        self.0
            .feed_to_with_intent(P3::new(x, y, CUT_Z), NOMINAL, MoveIntent::ClearingCut);
        self
    }

    /// A full circle of radius `r` that starts and ends here, with its
    /// centre at `-r` in X.
    fn circle(mut self, r: f64) -> Self {
        let here = self.0.moves.last().expect("a move").target;
        self.0
            .arc_ccw_to_with_intent(here, -r, 0.0, NOMINAL, MoveIntent::ClearingCut);
        self
    }

    /// An arc of radius `r` to the left, from the heading +X, over `turn`.
    fn left(mut self, r: f64, turn: f64) -> Self {
        let here = self.0.moves.last().expect("a move").target;
        let to = P3::new(
            here.x + r * turn.sin(),
            here.y + r * (1.0 - turn.cos()),
            here.z,
        );
        self.0
            .arc_ccw_to_with_intent(to, 0.0, r, NOMINAL, MoveIntent::ClearingCut);
        self
    }

    /// Open ground: plunges at each point of a 1.5 mm lattice about `(x, y)`
    /// that `keep` holds. Plunges, and not rows: a pass that cuts its stock
    /// at the targets only opens the same ground.
    fn open(mut self, x: f64, y: f64, keep: impl Fn(f64, f64) -> bool) -> Self {
        for row in -12..=12 {
            for col in -12..=12 {
                let (du, dv) = (1.5 * f64::from(col), 1.5 * f64::from(row));
                if keep(du, dv) {
                    self = self.at(x + du, y + dv);
                }
            }
        }
        self
    }

    /// An open hole of radius 9 about `(x, y)`.
    fn hole(self, x: f64, y: f64) -> Self {
        self.open(x, y, |du, dv| du.hypot(dv) <= 6.0)
    }

    /// The feed that the pass gives to the last move.
    fn last_feed(self) -> f64 {
        let block = BoundingBox3 {
            min: P3::new(0.0, 0.0, -10.0),
            max: P3::new(SIDE, SIDE, 0.0),
        };
        let params = FeedOptParams {
            nominal_feed_rate: NOMINAL,
            // The op feed holds no lift: the law starts from it.
            unlifted_feed: UnliftedFeed::at_cut(
                NOMINAL,
                RadialThinning::Applied,
                2.0 * R,
                EngagedDiameter::of_hint(ToolGeometryHint::Flat, 2.0 * R, 2.0 * R, -CUT_Z),
            ),
            max_feed_rate: CEILING,
            ramp_rate: 1e9,
            entry_feed: None,
        };
        let out = optimize_feed_rates(
            AnnotatedToolpath::new(self.0.clone()),
            &FlatEndmill::new(2.0 * R, 25.0),
            &block,
            &params,
            &[],
        )
        .toolpath;
        assert_eq!(out.moves.len(), self.0.moves.len());
        for (a, b) in self.0.moves.iter().zip(&out.moves) {
            assert_eq!(a.target, b.target, "the pass moves no target");
            assert_eq!(a.intent, b.intent);
            assert_eq!(
                a.move_type.with_feed_rate(1.0),
                b.move_type.with_feed_rate(1.0)
            );
        }
        let last = out.moves.last().expect("a move");
        last.move_type.feed_rate().expect("a fed move")
    }
}

/// The feed holds the law at `y`, and it gives away no more than the grid
/// error of [`WIDEST_ERROR`] mm.
fn assert_law(what: &str, feed: f64, y: f64) {
    let most = law(y);
    let least = law((y - WIDEST_ERROR).max(0.0));
    assert!(
        feed <= most + 1e-6,
        "{what}: {feed} mm/min is above the law {most} mm/min"
    );
    assert!(
        feed >= least - 1e-6,
        "{what}: {feed} mm/min is under {least} mm/min, the law at a grid \
         error of {WIDEST_ERROR} mm"
    );
}

#[test]
fn a_slot_into_a_hole_keeps_the_nominal_feed_g_feedpath() {
    let feed = Path::new()
        .hole(42.0, 30.0)
        .at(10.0, 30.0)
        .cut(42.0, 30.0)
        .last_feed();
    assert_law("a slot into a hole", feed, 0.0);
}

#[test]
fn a_circle_that_ends_in_a_hole_keeps_the_nominal_feed_g_feedpath() {
    let feed = Path::new()
        .hole(45.0, 30.0)
        .at(45.0, 30.0)
        .circle(15.0)
        .last_feed();
    assert_law("a circle that ends in a hole", feed, 0.0);
}

#[test]
fn a_slot_across_a_hole_keeps_the_nominal_feed_g_feedpath() {
    let feed = Path::new()
        .hole(30.0, 30.0)
        .at(8.0, 30.0)
        .cut(52.0, 30.0)
        .last_feed();
    assert_law("a slot across a hole", feed, 0.0);
}

#[test]
fn a_move_in_air_runs_at_the_ceiling_g_feedpath() {
    let in_the_hole = Path::new()
        .hole(30.0, 30.0)
        .at(27.0, 30.0)
        .cut(33.0, 30.0)
        .last_feed();
    assert_eq!(in_the_hole, CEILING, "a move inside an open hole");
    let off_the_block = Path::new().at(-10.0, 5.0).cut(-10.0, 55.0).last_feed();
    assert_eq!(off_the_block, CEILING, "a move beside the block");
}

/// Two rows from edge to edge: the second takes `ae`.
#[test]
fn a_cut_beside_a_cut_row_lifts_by_the_law_g_feedpath() {
    for ae in [0.6, 1.2, 2.4, 3.6] {
        let feed = Path::new()
            .at(-5.0, 20.0)
            .cut(65.0, 20.0)
            .at(-5.0, 20.0 + ae)
            .cut(65.0, 20.0 + ae)
            .last_feed();
        assert_law(&format!("a side cut of {ae} mm"), feed, (R - ae).max(0.0));
    }
}

/// Two rows with a rib of `width` between them, then a row whose path is
/// `offset` mm from the near face of the rib.
fn along_a_rib(width: f64, offset: f64) -> f64 {
    let (low, high) = (30.0 - R, 30.0 + width + R);
    Path::new()
        .at(-5.0, low)
        .cut(65.0, low)
        .at(-5.0, high)
        .cut(65.0, high)
        .at(-5.0, 30.0 - offset)
        .cut(65.0, 30.0 - offset)
        .last_feed()
}

/// The wood is 0.2 D wide, and it stands in front of the tool centre: its
/// chip is the full advance. The width alone would permit a lift.
#[test]
fn a_centred_rib_takes_no_lift_g_feedpath() {
    assert_law("a centred rib of 0.2 D", along_a_rib(1.2, -0.6), 0.0);
}

#[test]
fn a_thin_rib_is_wood_g_feedpath() {
    assert_law("a thin centred rib", along_a_rib(0.5, -0.25), 0.0);
    // Off the centre, at places that no cell of a 0.25 mm or a 0.5 mm grid
    // has as its edge.
    for offset in [0.6, 1.1, 1.57, 2.03, 2.4] {
        assert_law(
            &format!("a thin rib {offset} mm beside the path"),
            along_a_rib(0.5, offset),
            offset,
        );
    }
}

/// The tool turns on an arc of 1 mm and meets the corner of a block of wood.
/// The feed direction turns with the tool, so a pass that reads the arc as
/// coarse chords reads the corner too far from the feed direction.
#[test]
fn a_tight_arc_onto_a_corner_holds_the_law_g_feedpath() {
    const TIGHT: f64 = 1.0;
    let cell = 2.0 * R / 24.0;
    // One chord turns the rim by one cell at most: half a cell of margin,
    // and the sagitta is under 1/8 cell.
    let error = WIDEST_ERROR + (0.5 + 0.125) * cell;
    for place in 0..8 {
        // Two rows leave the wood `x > corner, y > corner`.
        let corner = 30.0 + f64::from(place) / 8.0 * cell;
        for degrees in (20..=80).step_by(5) {
            let turn = 0.6_f64;
            let side = f64::from(degrees).to_radians();
            let (x, y) = (
                corner - (R + 0.05) * side.cos(),
                corner - (R + 0.05) * side.sin(),
            );
            let feed = Path::new()
                .at(-5.0, corner - R)
                .cut(65.0, corner - R)
                .at(corner - R, -5.0)
                .cut(corner - R, 65.0)
                .at(x, y)
                .left(TIGHT, turn)
                .last_feed();
            // The least lateral distance of wood on the front of the rim,
            // with the wood grown by `grow`, by a dense walk of the arc.
            let nearest = |grow: f64| {
                let mut least = R;
                for step in 0..=200 {
                    let t = turn * f64::from(step) / 200.0;
                    let (cx, cy) = (x + TIGHT * t.sin(), y + TIGHT * (1.0 - t.cos()));
                    for k in -900..=900 {
                        let a = f64::from(k).to_radians() / 10.0;
                        let (px, py) = (cx + R * (t + a).cos(), cy + R * (t + a).sin());
                        if px > corner - grow && py > corner - grow {
                            least = least.min(R * a.abs().sin());
                        }
                    }
                }
                least
            };
            let what = format!("a corner at {degrees} degrees, {corner} mm");
            let (most, least) = (law(nearest(0.0)), law(nearest(error)));
            assert!(
                feed <= most * 1.001,
                "{what}: {feed} is above {most} mm/min"
            );
            assert!(
                feed >= least * 0.999,
                "{what}: {feed} is under {least} mm/min"
            );
        }
    }
}

/// The tool crosses open ground and presses 0.5 mm into a wall at the end.
#[test]
fn a_wall_met_head_on_takes_no_lift_g_feedpath() {
    // The wall stands at X 40: the last column of plunges is at X 37.
    let path = Path::new().open(22.0, 30.0, |du, dv| du.abs() <= 15.0 && dv.abs() <= 12.0);
    let feed = path.at(12.0, 30.0).cut(37.5, 30.0).last_feed();
    assert_law("a wall met head-on", feed, 0.0);
}
